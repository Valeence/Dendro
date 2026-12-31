//! Two programs that drive the same devices would undo what the other does, or mix their answers.

/// The programs that send settings to Logitech devices. Their updater does not.
fn conflicts(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "lghub.exe"
            | "lghub_agent.exe"
            | "lghub_system_tray.exe"
            | "logimx-agent.exe"
            | "notlogi.exe"
            | "notlogi-agent.exe"
            | "onboard_memory_manager.exe"
    ) || name.starts_with("onboardmemorymanager")
}

/// Fails when one of them is running.
#[cfg(windows)]
pub fn available() -> crate::problem::Result<()> {
    use windows_sys::Win32::{Foundation::*, System::Diagnostics::ToolHelp::*};

    use crate::problem::Problem;

    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return Err(Problem::Unchecked);
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 && !found {
            let name = entry.szExeFile.split(|&letter| letter == 0).next();
            found = conflicts(&String::from_utf16_lossy(name.unwrap_or_default()));
            more = Process32NextW(list, &mut entry);
        }
        let end = GetLastError();
        CloseHandle(list);
        match (found, end) {
            (true, _) => Err(Problem::Conflict),
            (false, ERROR_NO_MORE_FILES) => Ok(()),
            _ => Err(Problem::Unchecked),
        }
    }
}

#[test]
fn known_managers() {
    for name in [
        "LGHUB.exe",
        "lghub_agent.exe",
        "logimx-agent.exe",
        "notlogi.exe",
        "OnboardMemoryManager_2.5.exe",
    ] {
        assert!(conflicts(name));
    }
    assert!(!conflicts("lghub_updater.exe"));
    assert!(!conflicts("DendroDevices.exe"));
}
