//! Starts a program as administrator, after Windows asked the user, and waits for its answer: the
//! elevated side of the module, or the restart of Windows.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::elevated::PROGRESS_FILE;
use crate::games;
use crate::system::{backup_folder, system_folder, wide};
use crate::transaction::{Progress, Report, Request, Status};

const TICK: u32 = 300;

/// `owner` is the window the question of Windows belongs to.
pub fn run(request: &Request, owner: isize, tell: impl Fn(Progress)) -> Report {
    if games::running() {
        return Report::failure(Status::Game);
    }
    match elevate(request, owner, tell) {
        Ok(code) => Report::decode(code, &request.task),
        Err(status) => Report::failure(status),
    }
}

fn elevate(request: &Request, owner: isize, tell: impl Fn(Progress)) -> Result<u32, Status> {
    let program = std::env::current_exe().map_err(|_| Status::Admin)?;
    // Held until the end: another program cannot replace it while the user reads the question.
    let _held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&program)
        .map_err(|_| Status::Admin)?;
    let progress = backup_folder(&request.folder)
        .ok_or(Status::Admin)?
        .join(PROGRESS_FILE);
    let process = start(&program, &request.arguments(), owner)?;

    let mut shown = None;
    let ended = loop {
        match unsafe { WaitForSingleObject(process, TICK) } {
            WAIT_TIMEOUT => {
                let now = read(&progress);
                if now.is_some() && now != shown {
                    shown = now;
                    now.into_iter().for_each(&tell);
                }
            }
            result => break result == WAIT_OBJECT_0,
        }
    };
    finish(process, ended).ok_or(Status::Lost)
}

/// Restarts the PC into its BIOS.
pub fn restart_into_bios(owner: isize) -> Result<(), Status> {
    /// Windows answers at once: the restart comes after.
    const PATIENCE: u32 = 30_000;
    let program = system_folder().ok_or(Status::Admin)?.join("shutdown.exe");
    // Any other delay than 0 would force the programs to close, and lose what is not saved.
    let process = start(&program, "/r /fw /t 0", owner)?;
    let ended = unsafe { WaitForSingleObject(process, PATIENCE) } == WAIT_OBJECT_0;
    match finish(process, ended) {
        Some(0) => Ok(()),
        _ => Err(Status::Restart),
    }
}

/// Starts a program as administrator, unless the user says no.
fn start(program: &Path, arguments: &str, owner: isize) -> Result<HANDLE, Status> {
    let folder = system_folder().ok_or(Status::Admin)?;
    let (program, folder) = (wide(program), wide(folder));
    let arguments = wide(arguments);
    unsafe {
        let com = CoInitializeEx(
            null_mut(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let mut start = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: owner as _,
            lpVerb: w!("runas"),
            lpFile: program.as_ptr(),
            lpParameters: arguments.as_ptr(),
            lpDirectory: folder.as_ptr(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        let started = ShellExecuteExW(&mut start);
        let error = GetLastError();
        if com >= 0 {
            CoUninitialize();
        }
        if started == 0 || start.hProcess.is_null() {
            return Err(if error == ERROR_CANCELLED {
                Status::Declined
            } else {
                Status::Admin
            });
        }
        Ok(start.hProcess)
    }
}

/// Lets go of a program, with its exit code if it ended.
fn finish(process: HANDLE, ended: bool) -> Option<u32> {
    let mut code = 0;
    let answered = ended && unsafe { GetExitCodeProcess(process, &mut code) } != 0;
    unsafe { CloseHandle(process) };
    answered.then_some(code)
}

fn read(file: &Path) -> Option<Progress> {
    let mut text = String::new();
    File::open(file)
        .ok()?
        .take(64)
        .read_to_string(&mut text)
        .ok()?;
    Progress::parse(&text)
}
