//! The Bluetooth driver names, in its INF, a service and a second driver for the sound. Windows
//! would only notice that one of their files is missing halfway through the installation.

use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::core::PCWSTR;
use windows_sys::w;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupCloseInfFile, SetupFindFirstLineW, SetupGetLineByIndexW, SetupGetLineCountW,
    SetupGetStringFieldW, SetupOpenInfFileW, INFCONTEXT, INF_STYLE_WIN4,
};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Security::WinTrust::{
    WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
    WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
    WTD_UI_NONE,
};

use super::is_signed;
use crate::realtek::archive::{relative, SERVICE};
use crate::system::{text, wide};

const FILTER: &str = "rtkbtfilter.inf";
const SOUND: &str = "RtkBthLeVDsp.inf";

pub fn is_filter(inf: &Path) -> bool {
    inf.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(FILTER))
}

/// Whether everything the INF needs is beside it, and signed.
pub fn is_complete(inf: &Path) -> bool {
    let (Some(folder), Some(filter)) = (inf.parent(), Inf::open(inf)) else {
        return false;
    };
    let service = folder.join(SERVICE);
    let sound = folder.join(SOUND);
    filter.has_files(folder, true)
        && is_trusted(&service)
        && match filter.companion() {
            None => true,
            Some(name) => {
                name.eq_ignore_ascii_case(SOUND)
                    && is_signed(&sound)
                    && Inf::open(&sound).is_some_and(|sound| sound.has_files(folder, false))
            }
        }
}

/// Whether Windows trusts who signed this program.
fn is_trusted(program: &Path) -> bool {
    let path = wide(program);
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        ..Default::default()
    };
    let mut trust = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let data = (&raw mut trust).cast();
        let result = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut policy, data);
        (*data.cast::<WINTRUST_DATA>()).dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(INVALID_HANDLE_VALUE, &mut policy, data);
        result == 0
    }
}

/// Read by Windows itself, which is the one that will follow it.
struct Inf(*mut c_void);

impl Drop for Inf {
    fn drop(&mut self) {
        unsafe { SetupCloseInfFile(self.0) };
    }
}

impl Inf {
    fn open(path: &Path) -> Option<Self> {
        let path = wide(path);
        let inf = unsafe { SetupOpenInfFileW(path.as_ptr(), null(), INF_STYLE_WIN4, null_mut()) };
        (inf != INVALID_HANDLE_VALUE && !inf.is_null()).then_some(Self(inf))
    }

    fn field(line: &INFCONTEXT, index: u32) -> Option<String> {
        let mut buffer = [0u16; 260];
        let size = buffer.len() as u32;
        let read =
            unsafe { SetupGetStringFieldW(line, index, buffer.as_mut_ptr(), size, null_mut()) };
        (read != 0).then(|| text(&buffer))
    }

    /// Whether all the files it copies are in the folder. The service has to be one of them, or
    /// none of them.
    fn has_files(&self, folder: &Path, service: bool) -> bool {
        let section: PCWSTR = w!("SourceDisksFiles");
        let count = unsafe { SetupGetLineCountW(self.0, section) };
        let names = (0..count).map(|index| {
            let mut line = INFCONTEXT::default();
            let read = unsafe { SetupGetLineByIndexW(self.0, section, index as u32, &mut line) };
            Self::field(&line, 0).filter(|_| read != 0)
        });
        let Some(names) = names.collect::<Option<Vec<_>>>() else {
            return false;
        };
        let present = |name: &String| {
            relative(name)
                .filter(|path| path.components().count() == 1)
                .and_then(|path| fs::symlink_metadata(folder.join(path)).ok())
                .is_some_and(|file| file.is_file() && file.len() > 0)
        };
        let services = names
            .iter()
            .filter(|name| name.eq_ignore_ascii_case(SERVICE));
        (1..=128).contains(&names.len())
            && names.iter().all(present)
            && services.count() == usize::from(service)
    }

    /// The other INF this one installs, if it does.
    fn companion(&self) -> Option<String> {
        let mut line = INFCONTEXT::default();
        let (section, key) = (w!("RsBthFilter.NT"), w!("CopyINF"));
        let found = unsafe { SetupFindFirstLineW(self.0, section, key, &mut line) };
        // A name that cannot be read is not the expected one.
        (found != 0).then(|| Self::field(&line, 1).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_inf_needs_is_read_without_installing() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let path = folder.join(FILTER);
        let sample = "[Version]\r\nSignature = \"$Windows NT$\"\r\nClass=Bluetooth\r\n\
            [RsBthFilter.NT]\r\nCopyINF = RtkBthLeVDsp.INF\r\n\
            [SourceDisksFiles]\r\nfilter.sys=1\r\nRtkBtManServ.exe=1\r\n";
        fs::write(&path, sample).unwrap();
        let inf = Inf::open(&path).unwrap();
        assert!(inf.companion().unwrap().eq_ignore_ascii_case(SOUND));
        assert!(!inf.has_files(folder, true));
        fs::write(folder.join("filter.sys"), "test").unwrap();
        assert!(!inf.has_files(folder, true));
        fs::write(folder.join(SERVICE), "test").unwrap();
        assert!(inf.has_files(folder, true));
        assert!(!inf.has_files(folder, false));
        assert!(!is_trusted(&folder.join(SERVICE)));
        drop(inf);
        assert!(!is_complete(&path));
    }
}
