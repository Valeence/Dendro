//! The DARK MOUNT keyboard is set up with the software of its maker, which this only opens.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, process::Command};

use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath},
};

use crate::problem::{Problem, Result};

const PAGE: &str = "https://www.bequiet.com/en/software";

fn program() -> Option<PathBuf> {
    let folder = unsafe {
        let mut path = std::ptr::null_mut();
        let status =
            SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut path);
        let found = (status >= 0).then(|| {
            let length = (0..).take_while(|&i| *path.add(i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(path, length))
        });
        CoTaskMemFree(path.cast());
        PathBuf::from(found?)
    };
    Some(folder.join(r"IO Center\IO_Center.exe")).filter(|program| program.is_file())
}

pub fn installed() -> bool {
    program().is_some()
}

/// Opens the software, or its official page when it is not there.
pub fn open() -> Result<()> {
    let opened = match program() {
        Some(program) => {
            let folder = program.parent().unwrap_or(&program);
            Command::new(&program).current_dir(folder).spawn().is_ok()
        }
        None => tauri_plugin_opener::open_url(PAGE, None::<&str>).is_ok(),
    };
    if opened {
        Ok(())
    } else {
        Err(Problem::IoCenter)
    }
}
