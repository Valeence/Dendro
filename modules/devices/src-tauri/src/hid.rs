//! The USB ports of the devices we know. Only their control channel is opened, never the one that
//! carries the moves and the clicks.

use std::{
    io,
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
        Foundation::*,
        Storage::FileSystem::*,
        System::{
            Threading::{CreateEventW, WaitForSingleObject},
            IO::*,
        },
    },
};

use crate::{
    bus::Bus,
    problem::{Problem, Result},
};

const LOGITECH: u16 = 0x046d;
/// The wireless receiver, which other mice of the maker use too.
pub const RECEIVER: u16 = 0xc54f;
const MOUSE: u16 = 0xc0a9;
const BASE: u16 = 0x0b0b;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open(path: &[u16], access: u32) -> Result<Handle> {
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        Err(Problem::Gone)
    } else {
        Ok(Handle(handle))
    }
}

/// One channel of a device.
pub struct Collection {
    path: Vec<u16>,
    pub product: u16,
    page: u16,
    usage: u16,
    input: usize,
    output: usize,
}

impl Collection {
    fn inspect(raw: &[u16]) -> Option<Self> {
        let id = String::from_utf16_lossy(raw).to_ascii_lowercase();
        let rest = id.strip_prefix(r"\\?\hid#vid_046d&pid_")?;
        let product = u16::from_str_radix(rest.get(..4)?, 16).ok()?;
        if !matches!(product, RECEIVER | MOUSE | BASE) {
            return None;
        }
        let path: Vec<_> = raw.iter().copied().chain([0]).collect();
        // Without any access right, which is enough to ask what it is.
        let handle = open(&path, 0).ok()?;
        let mut attributes = HIDD_ATTRIBUTES {
            Size: size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        let mut data = 0;
        let mut caps = HIDP_CAPS::default();
        unsafe {
            if !HidD_GetAttributes(handle.0, &mut attributes)
                || (attributes.VendorID, attributes.ProductID) != (LOGITECH, product)
                || !HidD_GetPreparsedData(handle.0, &mut data)
            {
                return None;
            }
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            if status != HIDP_STATUS_SUCCESS {
                return None;
            }
        }
        Some(Self {
            path,
            product,
            page: caps.UsagePage,
            usage: caps.Usage,
            input: caps.InputReportByteLength.into(),
            output: caps.OutputReportByteLength.into(),
        })
        .filter(|found| found.mouse() || found.headset())
    }

    /// The control channels of the devices we know.
    pub fn all() -> Result<Vec<Self>> {
        let mut id = GUID::default();
        unsafe {
            HidD_GetHidGuid(&mut id);
        }
        // The list can grow between the two calls.
        for _ in 0..3 {
            let mut size = 0;
            let status = unsafe { CM_Get_Device_Interface_List_SizeW(&mut size, &id, null(), 0) };
            if status != CR_SUCCESS || size > 4 * 1024 * 1024 {
                break;
            }
            let mut list = vec![0; size as usize];
            match unsafe { CM_Get_Device_Interface_ListW(&id, null(), list.as_mut_ptr(), size, 0) }
            {
                CR_BUFFER_SMALL => {}
                CR_SUCCESS => {
                    return Ok(list
                        .split(|&letter| letter == 0)
                        .filter(|path| !path.is_empty())
                        .filter_map(Self::inspect)
                        .collect())
                }
                _ => break,
            }
        }
        Err(Problem::Inventory)
    }

    pub fn mouse(&self) -> bool {
        matches!(self.product, RECEIVER | MOUSE)
            && (self.page, self.usage) == (0xff43, 0x302)
            && (self.input, self.output) == (20, 20)
    }

    pub fn headset(&self) -> bool {
        self.product == BASE
            && (self.page, self.usage) == (0xff32, 0x74)
            && (self.input, self.output) == (64, 64)
    }

    /// Ends with a zero.
    pub fn path(&self) -> &[u16] {
        &self.path
    }

    pub fn connect(&self) -> Result<Port> {
        let file = open(&self.path, GENERIC_READ | GENERIC_WRITE)?;
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(Problem::Gone);
        }
        Ok(Port {
            file,
            event: Handle(event),
            input: self.input,
            output: self.output,
        })
    }
}

pub struct Port {
    file: Handle,
    event: Handle,
    input: usize,
    output: usize,
}

impl Port {
    fn transfer(&self, bytes: &mut [u8], send: bool, timeout: Duration) -> Result<usize> {
        let mut state = OVERLAPPED {
            hEvent: self.event.0,
            ..Default::default()
        };
        let file = self.file.0;
        let length = bytes.len() as u32;
        let mut done = 0;
        unsafe {
            let started = if send {
                WriteFile(file, bytes.as_ptr(), length, &mut done, &mut state)
            } else {
                ReadFile(file, bytes.as_mut_ptr(), length, &mut done, &mut state)
            };
            if started == 0 {
                if io::Error::last_os_error().raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                    return Err(Problem::Gone);
                }
                let wait = timeout.as_millis().clamp(1, 3000) as u32;
                let outcome = WaitForSingleObject(state.hEvent, wait);
                if outcome != WAIT_OBJECT_0 {
                    CancelIoEx(file, &state);
                }
                // Always waits for the real end, even once cancelled: Windows writes in `bytes` and
                // in `state` until then. It can also have finished just before being cancelled.
                if GetOverlappedResult(file, &state, &mut done, 1) == 0 {
                    return Err(if outcome == WAIT_TIMEOUT {
                        Problem::Slow
                    } else {
                        Problem::Gone
                    });
                }
            }
        }
        match done as usize {
            0 => Err(Problem::Gone),
            done => Ok(done),
        }
    }
}

impl Bus for Port {
    fn send(&mut self, request: &[u8], timeout: Duration) -> Result<()> {
        if request.len() != self.output {
            return Err(Problem::Invalid);
        }
        if self.transfer(&mut request.to_vec(), true, timeout)? != request.len() {
            return Err(Problem::Gone);
        }
        Ok(())
    }

    fn transact(
        &mut self,
        request: &[u8],
        matches: impl Fn(&[u8]) -> bool,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        let start = Instant::now();
        self.send(request, timeout)?;
        let mut answer = vec![0; self.input];
        while let Some(left) = timeout.checked_sub(start.elapsed()) {
            let length = self.transfer(&mut answer, false, left)?;
            if matches(&answer[..length]) {
                answer.truncate(length);
                return Ok(answer);
            }
        }
        Err(Problem::Slow)
    }
}
