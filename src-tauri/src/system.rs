//! The few things asked directly to Windows. They do nothing on other systems, where Dendro only
//! runs during development.

#[cfg(windows)]
pub use windows::*;

#[cfg(windows)]
mod windows {
    use std::{mem::size_of, ptr::null};

    use windows_sys::{
        w,
        Win32::{
            Foundation::ERROR_SUCCESS,
            Globalization::GetUserDefaultUILanguage,
            System::Registry::{
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
                RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
            },
            UI::WindowsAndMessaging::{
                MessageBoxW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST,
                MB_YESNO,
            },
        },
    };

    const LANG_FRENCH: u16 = 0x0c;

    /// The uninstaller also removes this value, which has to carry the name of the product.
    const NAME: *const u16 = w!("Dendro");
    const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Where the Task Manager and the Windows settings note the entries they have turned off.
    const APPROVED: *const u16 =
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// `fr` or `en`, from the language of Windows.
    pub fn language() -> &'static str {
        // The low ten bits hold the language, whatever the country.
        if unsafe { GetUserDefaultUILanguage() } & 0x3ff == LANG_FRENCH {
            "fr"
        } else {
            "en"
        }
    }

    /// Whether Dendro starts with Windows.
    pub fn starts_with_windows() -> bool {
        let mut approved = [0u8; 12];
        let mut size = size_of::<[u8; 12]>() as u32;
        unsafe {
            if RegGetValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != ERROR_SUCCESS
            {
                return false;
            }
            RegGetValueW(
                HKEY_CURRENT_USER,
                APPROVED,
                NAME,
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                approved.as_mut_ptr().cast(),
                &mut size,
            );
        }
        // An odd first byte marks an entry turned off by the user.
        approved[0] & 1 == 0
    }

    pub fn start_with_windows(on: bool) {
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
            if !on {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
                return;
            }
            let Ok(program) = std::env::current_exe() else {
                return;
            };
            let command = wide(&format!("\"{}\" --hidden", program.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * size_of::<u16>()) as u32,
            );
        }
    }

    /// Asks a question and waits for the answer. Call it on a thread that has nothing else to do.
    pub fn confirm(question: &str) -> bool {
        message(question, MB_YESNO | MB_ICONWARNING) == IDYES
    }

    /// Tells why Dendro cannot open.
    pub fn alert(text: &str) {
        message(text, MB_ICONERROR);
    }

    fn message(text: &str, style: u32) -> i32 {
        unsafe {
            MessageBoxW(
                null::<core::ffi::c_void>().cast_mut(),
                wide(text).as_ptr(),
                w!("Dendro"),
                style | MB_SETFOREGROUND | MB_TOPMOST,
            )
        }
    }
}

#[cfg(not(windows))]
pub use elsewhere::*;

#[cfg(not(windows))]
mod elsewhere {
    pub fn language() -> &'static str {
        "fr"
    }

    pub fn starts_with_windows() -> bool {
        false
    }

    pub fn start_with_windows(_on: bool) {}

    pub fn confirm(_question: &str) -> bool {
        true
    }

    pub fn alert(text: &str) {
        eprintln!("{text}");
    }
}
