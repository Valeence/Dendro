//! Installs a package of ASUS the way the Device Manager would: Windows reads the INF, checks its
//! signature and copies the files. No installer of the archive is ever started.

mod bluetooth;

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DiInstallDriverW, SetupDiBuildDriverInfoList, SetupDiEnumDriverInfoW,
    SetupDiGetDeviceInstallParamsW, SetupDiOpenDeviceInfoW, SetupDiSetDeviceInstallParamsW,
    SetupVerifyInfFileW, DI_ENUMSINGLEINF, DI_QUIETINSTALL, SPDIT_COMPATDRIVER,
    SP_DEVINSTALL_PARAMS_W, SP_DRVINFO_DATA_V2_W, SP_INF_SIGNER_INFO_V2_W,
};

use super::{archive, number, Package};
use crate::devices::{self, empty_node, List};
use crate::policy::Device;
use crate::system::{text, wide};
use crate::{games, web};

/// A package that was downloaded, checked, and is right for the device.
pub struct Prepared {
    inf: PathBuf,
    package: Package,
}

fn is_signed(inf: &Path) -> bool {
    let mut signer = SP_INF_SIGNER_INFO_V2_W {
        cbSize: size_of::<SP_INF_SIGNER_INFO_V2_W>() as u32,
        ..Default::default()
    };
    let checked = unsafe { SetupVerifyInfFileW(wide(inf).as_ptr(), null(), &mut signer) };
    checked != 0 && signer.DigitalSigner[0] != 0
}

/// Whether Windows itself finds, in this INF, this version of a Realtek driver for the device.
fn is_for(inf: &Path, device: &Device, version: [u16; 4]) -> bool {
    let path = wide(inf);
    let expected = version
        .into_iter()
        .fold(0u64, |all, part| (all << 16) | u64::from(part));
    let Some(list) = List::empty() else {
        return false;
    };
    let mut node = empty_node();
    let mut settings = SP_DEVINSTALL_PARAMS_W {
        cbSize: size_of::<SP_DEVINSTALL_PARAMS_W>() as u32,
        ..Default::default()
    };
    unsafe {
        let id = wide(&device.id);
        if SetupDiOpenDeviceInfoW(list.0, id.as_ptr(), null_mut(), 0, &mut node) == 0
            || SetupDiGetDeviceInstallParamsW(list.0, &node, &mut settings) == 0
        {
            return false;
        }
        let Some(place) = settings.DriverPath.get_mut(..path.len()) else {
            return false;
        };
        place.copy_from_slice(&path);
        settings.Flags |= DI_ENUMSINGLEINF | DI_QUIETINSTALL;
        if SetupDiSetDeviceInstallParamsW(list.0, &node, &settings) == 0
            || SetupDiBuildDriverInfoList(list.0, &mut node, SPDIT_COMPATDRIVER) == 0
        {
            return false;
        }
    }
    (0..128)
        .map_while(|index| {
            let mut driver = SP_DRVINFO_DATA_V2_W {
                cbSize: size_of::<SP_DRVINFO_DATA_V2_W>() as u32,
                ..Default::default()
            };
            let read = unsafe {
                SetupDiEnumDriverInfoW(list.0, &node, SPDIT_COMPATDRIVER, index, &mut driver)
            };
            (read != 0).then_some(driver)
        })
        .any(|driver| {
            let provider = text(&driver.ProviderName).to_ascii_lowercase();
            driver.DriverVersion == expected && provider.starts_with("realtek")
        })
}

/// Windows installs an INF on every device it fits. So the package is refused when it could change
/// another one.
fn is_only_for(inf: &Path, device: &Device, version: [u16; 4]) -> bool {
    let Some(present) = devices::present().filter(|_| is_signed(inf)) else {
        return false;
    };
    let target = device.fingerprint();
    present.iter().any(|other| other.fingerprint() == target)
        && is_for(inf, device, version)
        && !present.iter().any(|other| {
            !other.id.eq_ignore_ascii_case(&device.id)
                && (other.class.eq_ignore_ascii_case(&device.class)
                    || other.class.is_empty()
                    || other.has_no_driver())
                && is_for(inf, other, version)
        })
}

impl Prepared {
    /// Downloads the package in `folder`, where only administrators can write.
    pub fn new(package: &Package, device: &Device, folder: &Path) -> Option<Self> {
        let bytes = web::read(&package.address, archive::LARGEST)?;
        let found = archive::extract(&bytes, &package.digest, folder, package.bluetooth)?;
        let mut fitting = found
            .into_iter()
            .filter(|inf| !package.bluetooth || bluetooth::is_filter(inf))
            .filter(|inf| is_signed(inf) && is_for(inf, device, package.version));
        let (Some(inf), None) = (fitting.next(), fitting.next()) else {
            return None;
        };
        let prepared = Self {
            inf,
            package: package.clone(),
        };
        prepared.is_ready(device).then_some(prepared)
    }

    fn is_ready(&self, device: &Device) -> bool {
        is_only_for(&self.inf, device, self.package.version)
            && (!self.package.bluetooth || bluetooth::is_complete(&self.inf))
    }

    /// Whether it worked, and whether Windows has to be restarted.
    pub fn install(&self, device: &Device) -> (bool, bool) {
        if !self.is_ready(device) || games::running() {
            return (false, false);
        }
        // Without flags, Windows keeps the driver it has when it finds it better. Asking for
        // `restart` is what keeps it from restarting by itself.
        let mut restart = 0;
        let inf = wide(&self.inf);
        let done = unsafe { DiInstallDriverW(null_mut(), inf.as_ptr(), 0, &mut restart) };
        if done == 0 || restart != 0 {
            return (done != 0, restart != 0);
        }
        // A USB device can go away for a moment while its driver changes.
        let active = [0, 250, 500, 1000, 1500].into_iter().any(|delay| {
            std::thread::sleep(Duration::from_millis(delay));
            devices::present().is_some_and(|present| {
                present.iter().any(|now| {
                    now.id.eq_ignore_ascii_case(&device.id)
                        && now.code == 0
                        && number(&now.version) == Some(self.package.version)
                })
            })
        });
        (active, false)
    }
}
