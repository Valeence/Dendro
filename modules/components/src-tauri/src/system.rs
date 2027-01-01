//! Small answers from Windows that several files need.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::w;
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ,
    REG_BINARY, REG_DWORD, REG_QWORD, RRF_RT_ANY, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::policy::{hex, is_token};

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&wide[..end.unwrap_or(wide.len())])
}

pub fn registry_text(key: &str, name: &str) -> String {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if found == 0 {
        text(&buffer)
    } else {
        String::new()
    }
}

pub fn registry_number(key: &str, name: &str) -> Option<u64> {
    let mut value = 0u64;
    let mut size = size_of::<u64>() as u32;
    let mut kind = 0;
    let found = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_ANY,
            &mut kind,
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (found == 0 && matches!(kind, REG_DWORD | REG_QWORD | REG_BINARY)).then_some(value)
}

/// The names of the keys inside another one.
pub fn registry_keys(key: &str) -> Vec<String> {
    let mut opened = null_mut();
    let path = wide(key);
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut opened) != 0 {
            return Vec::new();
        }
        let names = (0..)
            .map_while(|index| {
                // Windows allows no longer name.
                let mut name = [0u16; 256];
                let mut size = name.len() as u32;
                let found = RegEnumKeyExW(
                    opened,
                    index,
                    name.as_mut_ptr(),
                    &mut size,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                (found == 0).then(|| text(&name))
            })
            .collect();
        RegCloseKey(opened);
        names
    }
}

/// System32, asked of Windows rather than read from the environment, which can be changed.
pub fn system_folder() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    let folder = PathBuf::from(OsString::from_wide(buffer.get(..length)?));
    folder.is_absolute().then_some(folder)
}

/// Where one operation keeps the drivers from before, for all the accounts of the PC.
pub fn backup_folder(token: &str) -> Option<PathBuf> {
    if !is_token(token, 32) {
        return None;
    }
    let mut raw = null_mut();
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, null_mut(), &mut raw);
        let base = (result >= 0 && !raw.is_null()).then(|| {
            let length = (0..).take_while(|&index| *raw.add(index) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, length)))
        });
        CoTaskMemFree(raw.cast());
        base.filter(|base| base.is_absolute())
            .map(|base| base.join(format!("Dendro-Components-{token}")))
    }
}

pub fn new_token() -> Option<String> {
    let mut bytes = [0u8; 16];
    let made = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    (made >= 0).then(|| hex(&bytes))
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Opens a folder in the Explorer.
pub fn open_folder(folder: &Path) -> bool {
    folder.is_dir() && open(folder.as_os_str())
}

/// Opens an address in the browser. It must come from the program, never from the page.
pub fn open_page(address: &str) -> bool {
    // Some are made with what a site answered, and Windows opens much more than pages.
    address.starts_with("https://")
        && address.bytes().all(|c| c.is_ascii_graphic())
        && open(OsStr::new(address))
}

fn open(target: &OsStr) -> bool {
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            wide(target).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}
