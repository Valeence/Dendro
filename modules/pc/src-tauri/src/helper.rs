//! The link with the sensor reader, the only part that has administrator rights. It is started for
//! one session, over a pipe of its own. Closing that pipe is enough for it to give the fans back.

use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Foundation::{
        GetLastError, LocalFree, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
    },
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
        GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_SHARE_READ, PIPE_ACCESS_DUPLEX},
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PeekNamedPipe,
            PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS,
        },
        Threading::{GetCurrentProcess, GetProcessId, OpenProcessToken, WaitForSingleObject},
    },
    UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    },
};

use crate::{
    curves::Order,
    problem::Problem,
    sample::Sample,
    words::{text_at, wide},
};

const NAME: &str = "DendroPCSensors.exe";
/// Empty when it was not there while building.
const HASH: &str = env!("SENSORS_SHA256");
const LONGEST: usize = 8192;

pub struct Helper {
    pipe: Option<File>,
    process: OwnedHandle,
}

fn path() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(NAME);
    (!HASH.is_empty() && path.is_file()).then_some(path)
}

pub fn present() -> bool {
    path().is_some()
}

/// The program, which nothing can change any more while this is held.
fn hold(path: &Path) -> Result<File, Problem> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|_| Problem::Missing)?;
    let mut content = Vec::new();
    file.read_to_end(&mut content)
        .map_err(|_| Problem::Missing)?;
    let hash = Sha256::digest(content);
    let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    (hash == HASH).then_some(file).ok_or(Problem::Missing)
}

/// The identifier of the current user, the way the rules of access write it.
fn user() -> Option<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut data = [0usize; 32];
        let mut length = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            data.as_mut_ptr().cast(),
            size_of_val(&data) as u32,
            &mut length,
        ) == 0
        {
            return None;
        }
        let sid = (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut text = null_mut();
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return None;
        }
        let found = text_at(text);
        LocalFree(text.cast());
        Some(found)
    }
}

/// A pipe for one client, on this PC, open to this user and to nobody else.
fn private_pipe(nonce: &str) -> Option<File> {
    let name = wide(&format!(r"\\.\pipe\Dendro.PC.Sensors.{nonce}"));
    let rules = wide(&format!("D:P(A;;GA;;;SY)(A;;GA;;;{})", user()?));
    let mut security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rules.as_ptr(),
            SDDL_REVISION_1,
            &mut security.lpSecurityDescriptor,
            null_mut(),
        ) == 0
        {
            return None;
        }
        let pipe = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            LONGEST as u32,
            LONGEST as u32,
            0,
            &security,
        );
        LocalFree(security.lpSecurityDescriptor);
        (pipe != INVALID_HANDLE_VALUE).then(|| File::from_raw_handle(pipe))
    }
}

/// Windows asks the user first. This waits for the answer.
fn launch(path: &Path, parameters: &str) -> Result<OwnedHandle, Problem> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let parameters = wide(parameters);
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: windows_sys::w!("runas"),
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: 0,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut launch) == 0 || launch.hProcess.is_null() {
            return Err(Problem::Refused);
        }
        Ok(OwnedHandle::from_raw_handle(launch.hProcess))
    }
}

impl Helper {
    pub fn start() -> Result<Self, Problem> {
        let path = path().ok_or(Problem::Missing)?;
        let held = hold(&path)?;
        let mut random = [0u8; 16];
        let status = unsafe {
            BCryptGenRandom(
                null_mut(),
                random.as_mut_ptr(),
                random.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            return Err(Problem::Start);
        }
        let nonce = format!("{:032x}", u128::from_ne_bytes(random));
        let pipe = private_pipe(&nonce).ok_or(Problem::Start)?;
        let process = launch(&path, &format!("{nonce} {}", std::process::id()))?;
        drop(held);
        let mut helper = Self {
            pipe: Some(pipe),
            process,
        };
        helper.wait_for_it()?;
        // The first reading of every part is long.
        if helper.receive(Duration::from_secs(25))? != "READY 1" {
            return Err(Problem::Start);
        }
        Ok(helper)
    }

    /// Waits until the program that was started, and no other one, is at the end of the pipe.
    fn wait_for_it(&mut self) -> Result<(), Problem> {
        let pipe = self.pipe.as_ref().ok_or(Problem::Start)?.as_raw_handle();
        let started = Instant::now();
        unsafe {
            while ConnectNamedPipe(pipe, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED
            {
                if started.elapsed() >= Duration::from_secs(10) || self.stopped() {
                    return Err(Problem::Start);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut client = 0;
            if GetNamedPipeClientProcessId(pipe, &mut client) == 0
                || client == 0
                || client != GetProcessId(self.process.as_raw_handle())
            {
                return Err(Problem::Start);
            }
        }
        Ok(())
    }

    fn stopped(&self) -> bool {
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) != WAIT_TIMEOUT }
    }

    fn receive(&mut self, patience: Duration) -> Result<String, Problem> {
        let pipe = self.pipe.as_mut().ok_or(Problem::Closed)?;
        let mut buffer = [0u8; LONGEST];
        let mut length = 0;
        let started = Instant::now();
        while started.elapsed() < patience {
            let mut waiting = 0;
            let open = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut waiting,
                    null_mut(),
                )
            };
            if open == 0 || waiting as usize > LONGEST - length {
                return Err(Problem::Closed);
            }
            if waiting == 0 {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            }
            length += pipe
                .read(&mut buffer[length..])
                .map_err(|_| Problem::Closed)?;
            let Some(line) = buffer[..length].strip_suffix(b"\n") else {
                continue;
            };
            let line = std::str::from_utf8(line).map_err(|_| Problem::Hardware)?;
            return match line.strip_prefix("ERR ") {
                Some(code) => Err(Problem::from_helper(code)),
                None => Ok(line.into()),
            };
        }
        Err(Problem::Closed)
    }

    fn ask(&mut self, line: &str) -> Result<String, Problem> {
        let pipe = self.pipe.as_mut().ok_or(Problem::Closed)?;
        // It may have said why it stopped before this was asked.
        let sent = pipe.write_all(format!("{line}\n").as_bytes());
        self.receive(Duration::from_millis(3200))
            .and_then(|answer| sent.map(|()| answer).map_err(|_| Problem::Closed))
    }

    fn tell(&mut self, line: &str) -> Result<(), Problem> {
        match self.ask(line)?.as_str() {
            "OK" => Ok(()),
            _ => Err(Problem::Hardware),
        }
    }

    pub fn read(&mut self) -> Result<Sample, Problem> {
        Sample::parse(&self.ask("read")?)
    }

    pub fn set(&mut self, order: &Order) -> Result<(), Problem> {
        let Order { index, kind, duty } = *order;
        self.tell(&format!("set {index} {} {duty}", kind as u8))
    }

    pub fn release(&mut self, index: usize) -> Result<(), Problem> {
        self.tell(&format!("release {index}"))
    }

    pub fn reset(&mut self) -> Result<(), Problem> {
        self.tell("reset")
    }

    pub fn idle(&mut self) -> Result<(), Problem> {
        self.tell("idle")
    }

    pub fn stop(mut self) -> Result<(), Problem> {
        self.tell("stop")
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.pipe.take();
        // So that the next one does not find it still there.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 800) };
    }
}

/// Whether the driver that reads the motherboard is installed, as LibreHardwareMonitor checks it.
pub fn pawnio() -> bool {
    crate::basic::registry(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
        "DisplayVersion",
    )
    .is_some()
}

/// Opens the official site of the driver.
pub fn open_pawnio() {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    unsafe {
        ShellExecuteW(
            null_mut(),
            windows_sys::w!("open"),
            windows_sys::w!("https://pawnio.eu/"),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}
