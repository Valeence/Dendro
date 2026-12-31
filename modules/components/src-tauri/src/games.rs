//! Whether a game or a presentation is on, looked at once before each operation: a driver change
//! can cut the picture, the sound or the network.

/// These start from folders that say nothing.
const GAMES: &[&str] = &[
    "cod.exe",
    "cs2.exe",
    "csgo.exe",
    "cyberpunk2077.exe",
    "deadlock.exe",
    "diablo iv.exe",
    "dota2.exe",
    "eldenring.exe",
    "escapefromtarkov.exe",
    "flightsimulator.exe",
    "genshinimpact.exe",
    "gta5.exe",
    "gta5_enhanced.exe",
    "hytaleclient.exe",
    "javaw.exe",
    "league of legends.exe",
    "minecraft.exe",
    "minecraft.windows.exe",
    "overwatch.exe",
    "r5apex.exe",
    "rainbowsix.exe",
    "rdr2.exe",
    "robloxplayerbeta.exe",
    "rocketleague.exe",
    "rustclient.exe",
    "terraria.exe",
    "thedivision2.exe",
    "tslgame.exe",
    "valorant.exe",
    "vrchat.exe",
    "warframe.x64.exe",
    "wow.exe",
    "wowclassic.exe",
];

const FOLDERS: &[&str] = &[
    r"\steamapps\common\",
    r"\xboxgames\",
    r"\riot games\league of legends\game\",
    r"\ubisoft game launcher\games\",
];

fn is_game(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('\\').next().unwrap_or_default();
    GAMES.contains(&name)
        || name.ends_with("-shipping.exe")
        || name.starts_with("fortniteclient-")
        || (name.starts_with("fivem_") && name.contains("gameprocess"))
        || FOLDERS.iter().any(|folder| path.contains(folder))
        || (path.contains(r"\epic games\")
            && path.contains(r"\binaries\")
            && !path.contains(r"\launcher\"))
}

/// When Windows does not answer, the operation is better left for later.
#[cfg(windows)]
pub fn running() -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };

    let mut state = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } >= 0
        && matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
    {
        return true;
    }
    let list = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if list == INVALID_HANDLE_VALUE {
        return true;
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    let mut more = unsafe { Process32FirstW(list, &mut entry) };
    while more != 0 && !found {
        // The path is refused for the programs of Windows and of other accounts.
        let path =
            path_of(entry.th32ProcessID).unwrap_or_else(|| crate::system::text(&entry.szExeFile));
        found = is_game(&path);
        if !found {
            more = unsafe { Process32NextW(list, &mut entry) };
        }
    }
    let incomplete = !found && unsafe { GetLastError() } != ERROR_NO_MORE_FILES;
    unsafe { CloseHandle(list) };
    found || incomplete
}

#[cfg(windows)]
fn path_of(process: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if handle.is_null() {
        return None;
    }
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let read = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) };
    unsafe { CloseHandle(handle) };
    (read != 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_told_from_their_launchers() {
        for path in [
            "javaw.exe",
            "League of Legends.exe",
            r"C:\Games\cs2.exe",
            "VALORANT-Win64-Shipping.exe",
            r"D:\Games\SteamApps\common\Example\Example.exe",
        ] {
            assert!(is_game(path), "{path}");
        }
        for path in [
            "LeagueClientUx.exe",
            "RiotClientServices.exe",
            r"C:\Program Files (x86)\Steam\steam.exe",
            "MinecraftLauncher.exe",
            r"C:\Program Files\Epic Games\Launcher\Engine\Binaries\Win64\EpicGamesLauncher.exe",
        ] {
            assert!(!is_game(path), "{path}");
        }
    }
}
