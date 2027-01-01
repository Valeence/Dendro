//! Windows Update, through its own agent. Windows keeps deciding where drivers come from, and it is
//! Windows that downloads them and checks their signature.

use serde::Serialize;
use windows::core::{Error, Interface, Result, BSTR};
use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::UpdateAgent::{
    daInstallation, daOptionalInstallation, orcSucceeded, utDriver, ISystemInformation, IUpdate,
    IUpdate3, IUpdateCollection, IUpdateInstaller2, IUpdateSession, IWindowsDriverUpdate,
    IWindowsDriverUpdate4, SystemInformation, UpdateCollection, UpdateSession,
};

use crate::devices;
use crate::policy::{is_firmware, Candidate, Offer, Reason, Scan};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cause {
    /// Turned off, on this PC or by the company it belongs to.
    Service,
    Connection,
    Busy,
    /// Windows did not give the list of devices.
    Devices,
    Other,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Failure {
    pub cause: Cause,
    pub code: u32,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let code = error.code().0 as u32;
        let cause = match code {
            0x8024_002E | 0x8007_0422 => Cause::Service,
            0x8024_402C | 0x8007_2EE7 | 0x8007_2EFD | 0x8007_2EE2 | 0x8024_001F => {
                Cause::Connection
            }
            0x8024_0016 | 0x8024_0009 => Cause::Busy,
            _ => Cause::Other,
        };
        Self { cause, code }
    }
}

/// Keeps COM open on this thread.
pub struct Com;

impl Com {
    pub fn start() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

/// One conversation with Windows Update. It stays on the thread that opened it.
pub struct Session {
    api: IUpdateSession,
    /// In the same order as the offers of the last scan.
    updates: Vec<IUpdate>,
    // Last, so it is dropped after everything that needs it.
    _com: Com,
}

/// What an update says about itself, or `None` when it is not a driver to install.
fn offer(update: &IUpdate) -> Result<Option<Offer>> {
    unsafe {
        let action = update.DeploymentAction()?;
        if update.Type()? != utDriver
            || (action != daInstallation && action != daOptionalInstallation)
            || update.IsHidden()?.as_bool()
            || update.IsInstalled()?.as_bool()
        {
            return Ok(None);
        }
        let identity = update.Identity()?;
        let driver: IWindowsDriverUpdate = update.cast()?;
        let mut ids = vec![driver.DriverHardwareID()?.to_string().to_ascii_uppercase()];
        let mut firmware = is_firmware(&driver.DriverModel()?.to_string());
        // One package can be for several devices, and only one of them may be firmware.
        let entries = driver
            .cast::<IWindowsDriverUpdate4>()?
            .WindowsDriverUpdateEntries()?;
        let count = entries.Count()?;
        if !(0..=1024).contains(&count) {
            return Ok(None);
        }
        for index in 0..count {
            let entry = entries.get_Item(index)?;
            firmware |= is_firmware(&entry.DriverClass()?.to_string())
                || is_firmware(&entry.DriverModel()?.to_string());
            ids.push(entry.DriverHardwareID()?.to_string().to_ascii_uppercase());
        }
        ids.sort();
        ids.dedup();
        let browse_only = update
            .cast::<IUpdate3>()
            .and_then(|update| update.BrowseOnly())
            .is_ok_and(|only| only.as_bool());
        Ok(Some(Offer {
            id: identity.UpdateID()?.to_string(),
            revision: identity.RevisionNumber()?,
            title: update.Title()?.to_string(),
            class: driver.DriverClass()?.to_string(),
            maker: driver.DriverProvider()?.to_string(),
            ids,
            site: None,
            optional: action == daOptionalInstallation || browse_only,
            beta: update.IsBeta()?.as_bool(),
            licensed: update.EulaAccepted()?.as_bool(),
            assisted: update.CanRequireSource()?.as_bool(),
            bundle: update.BundledUpdates()?.Count()? != 0,
            firmware,
        }))
    }
}

fn restart_required() -> Result<bool> {
    unsafe {
        let system: ISystemInformation =
            CoCreateInstance(&SystemInformation, None, CLSCTX_INPROC_SERVER)?;
        Ok(system.RebootRequired()?.as_bool())
    }
}

impl Session {
    pub fn open() -> std::result::Result<Self, Failure> {
        let com = Com::start()?;
        let api: IUpdateSession =
            unsafe { CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER) }?;
        unsafe { api.SetClientApplicationID(&BSTR::from("Dendro Components")) }?;
        Ok(Self {
            api,
            updates: Vec::new(),
            _com: com,
        })
    }

    /// Asks Windows Update itself, not what it remembers. Firmware is left out from the start.
    pub fn search(&mut self) -> std::result::Result<Scan, Failure> {
        self.updates.clear();
        let result = unsafe {
            let searcher = self.api.CreateUpdateSearcher()?;
            searcher.SetCanAutomaticallyUpgradeService(VARIANT_FALSE)?;
            searcher.SetOnline(VARIANT_TRUE)?;
            searcher.Search(&BSTR::from(
                "IsInstalled=0 and Type='Driver' and IsHidden=0",
            ))?
        };
        let devices = devices::present().ok_or(Failure {
            cause: Cause::Devices,
            code: 0,
        })?;
        let mut scan = Scan {
            devices,
            restart: restart_required()?,
            ..Default::default()
        };
        unsafe {
            scan.partial = result.ResultCode()? != orcSucceeded || result.Warnings()?.Count()? != 0;
            let updates = result.Updates()?;
            for index in 0..updates.Count()? {
                let update = updates.get_Item(index)?;
                match offer(&update) {
                    Ok(Some(offer)) => {
                        let candidate = Candidate::assess(offer, &scan.devices);
                        if candidate.reason != Some(Reason::Firmware) {
                            scan.offers.push(candidate);
                            self.updates.push(update);
                        }
                    }
                    Ok(None) => {}
                    Err(_) => scan.partial = true,
                }
            }
        }
        Ok(scan)
    }

    /// Whether this offer, compared with the devices as they are now, still has this key.
    pub fn current(&self, index: usize, key: &str) -> bool {
        let offer = self.updates.get(index).map(offer);
        let (Some(Ok(Some(offer))), Some(devices)) = (offer, devices::present()) else {
            return false;
        };
        let candidate = Candidate::assess(offer, &devices);
        candidate.allowed() && candidate.key == key
    }

    /// Whether Windows can install something now.
    pub fn ready(&self) -> bool {
        let free = || unsafe {
            let installer = self.api.CreateUpdateInstaller()?;
            Ok::<_, Error>(
                !installer.IsBusy()?.as_bool()
                    && !installer.RebootRequiredBeforeInstallation()?.as_bool(),
            )
        };
        matches!(restart_required(), Ok(false)) && matches!(free(), Ok(true))
    }

    fn only(&self, index: usize) -> Result<IUpdateCollection> {
        unsafe {
            let one: IUpdateCollection =
                CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER)?;
            one.Add(&self.updates[index])?;
            Ok(one)
        }
    }

    pub fn download(&self, index: usize) -> Result<bool> {
        let update = &self.updates[index];
        unsafe {
            if update.IsDownloaded()?.as_bool() {
                return Ok(true);
            }
            let downloader = self.api.CreateUpdateDownloader()?;
            downloader.SetUpdates(&self.only(index)?)?;
            let result = downloader.Download()?;
            let one = result.GetUpdateResult(0)?;
            Ok(result.ResultCode()? == orcSucceeded
                && one.ResultCode()? == orcSucceeded
                && one.HResult()? >= 0
                && update.IsDownloaded()?.as_bool())
        }
    }

    /// Whether it worked, and whether Windows has to be restarted.
    pub fn install(&self, index: usize) -> Result<(bool, bool)> {
        unsafe {
            let installer = self.api.CreateUpdateInstaller()?;
            installer.SetAllowSourcePrompts(VARIANT_FALSE)?;
            installer
                .cast::<IUpdateInstaller2>()?
                .SetForceQuiet(VARIANT_TRUE)?;
            installer.SetUpdates(&self.only(index)?)?;
            let result = installer.Install()?;
            let one = result.GetUpdateResult(0)?;
            let installed = result.ResultCode()? == orcSucceeded
                && one.ResultCode()? == orcSucceeded
                && one.HResult()? >= 0;
            let restart = result.RebootRequired()?.as_bool() || one.RebootRequired()?.as_bool();
            Ok((installed, restart))
        }
    }
}
