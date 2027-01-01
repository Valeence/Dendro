//! The devices Windows sees now. Read again right before each operation, so nothing depends on
//! what was true when the user looked.

use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_Status, DiRollbackDriver, SetupDiCreateDeviceInfoList,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, SetupDiOpenDeviceInfoW,
    SetupGetInfDriverStoreLocationW, CR_SUCCESS, DIGCF_ALLCLASSES, DIGCF_PRESENT, DN_HAS_PROBLEM,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_Class, DEVPKEY_Device_CompatibleIds, DEVPKEY_Device_DeviceDesc,
    DEVPKEY_Device_Driver, DEVPKEY_Device_DriverDate, DEVPKEY_Device_DriverInfPath,
    DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion, DEVPKEY_Device_FriendlyName,
    DEVPKEY_Device_HardwareIds, DEVPROP_TYPE_FILETIME, DEVPROP_TYPE_STRING,
    DEVPROP_TYPE_STRING_LIST,
};
use windows_sys::Win32::Foundation::{
    GetLastError, DEVPROPKEY, ERROR_CANCELLED, ERROR_NO_MORE_ITEMS,
};

use crate::hardware::driver_date;
use crate::policy::Device;
use crate::system::{text, wide};
use crate::transaction::Status;

/// Far more than any PC has. Only there so a faulty driver cannot keep it going for ever.
const MOST_DEVICES: u32 = 16_384;

pub struct List(pub HDEVINFO);

impl List {
    /// A list to open devices in.
    pub fn empty() -> Option<Self> {
        let list = unsafe { SetupDiCreateDeviceInfoList(null(), null_mut()) };
        (list != -1).then_some(Self(list))
    }
}

impl Drop for List {
    fn drop(&mut self) {
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

pub fn empty_node() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    }
}

struct Node<'a>(&'a List, SP_DEVINFO_DATA);

impl Node<'_> {
    fn strings(&self, key: &DEVPROPKEY) -> Vec<String> {
        let mut buffer = vec![0u16; 256];
        for _ in 0..2 {
            let (mut kind, mut used) = (0, 0);
            let size = buffer.len() * 2;
            let read = unsafe {
                SetupDiGetDevicePropertyW(
                    self.0 .0,
                    &self.1,
                    key,
                    &mut kind,
                    buffer.as_mut_ptr().cast(),
                    size as u32,
                    &mut used,
                    0,
                )
            };
            let used = used as usize;
            if read != 0 {
                if !matches!(kind, DEVPROP_TYPE_STRING | DEVPROP_TYPE_STRING_LIST) || used > size {
                    break;
                }
                return buffer[..used / 2]
                    .split(|&unit| unit == 0)
                    .take_while(|part| !part.is_empty())
                    .map(String::from_utf16_lossy)
                    .collect();
            }
            if used <= size || used > 65_536 {
                break;
            }
            buffer.resize(used.div_ceil(2), 0);
        }
        Vec::new()
    }

    fn string(&self, key: &DEVPROPKEY) -> String {
        self.strings(key).into_iter().next().unwrap_or_default()
    }

    fn driver_date(&self) -> String {
        let (mut value, mut kind, mut used) = (0u64, 0, 0);
        let read = unsafe {
            SetupDiGetDevicePropertyW(
                self.0 .0,
                &self.1,
                &DEVPKEY_Device_DriverDate,
                &mut kind,
                (&raw mut value).cast(),
                size_of::<u64>() as u32,
                &mut used,
                0,
            )
        };
        if read != 0 && kind == DEVPROP_TYPE_FILETIME {
            driver_date(value)
        } else {
            String::new()
        }
    }

    fn code(&self) -> u32 {
        let (mut status, mut problem) = (0, 0);
        let read = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, self.1.DevInst, 0) };
        if read != CR_SUCCESS {
            u32::MAX
        } else if status & DN_HAS_PROBLEM != 0 {
            problem
        } else {
            0
        }
    }

    fn device(&self) -> Option<Device> {
        let mut id = [0u16; 512];
        let read = unsafe {
            SetupDiGetDeviceInstanceIdW(
                self.0 .0,
                &self.1,
                id.as_mut_ptr(),
                id.len() as u32,
                null_mut(),
            )
        };
        if read == 0 {
            return None;
        }
        let name = [DEVPKEY_Device_FriendlyName, DEVPKEY_Device_DeviceDesc]
            .iter()
            .map(|key| self.string(key))
            .find(|name| !name.trim().is_empty());
        Some(Device {
            id: text(&id),
            name: name.unwrap_or_default(),
            class: self.string(&DEVPKEY_Device_Class),
            hardware: self.strings(&DEVPKEY_Device_HardwareIds),
            compatible: self.strings(&DEVPKEY_Device_CompatibleIds),
            provider: self.string(&DEVPKEY_Device_DriverProvider),
            inf: self.string(&DEVPKEY_Device_DriverInfPath),
            version: self.string(&DEVPKEY_Device_DriverVersion),
            date: self.driver_date(),
            driver: self.string(&DEVPKEY_Device_Driver),
            code: self.code(),
        })
    }
}

/// All of them, or `None`: a missing one could make an offer look like it is for another.
pub fn present() -> Option<Vec<Device>> {
    let list = unsafe {
        SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_ALLCLASSES | DIGCF_PRESENT)
    };
    if list == -1 {
        return None;
    }
    let list = List(list);
    let mut devices = Vec::new();
    for index in 0..MOST_DEVICES {
        let mut node = empty_node();
        if unsafe { SetupDiEnumDeviceInfo(list.0, index, &mut node) } == 0 {
            let complete = unsafe { GetLastError() } == ERROR_NO_MORE_ITEMS;
            devices.sort_by_cached_key(|device: &Device| {
                (device.name.to_lowercase(), device.id.to_ascii_uppercase())
            });
            return (complete && !devices.is_empty()).then_some(devices);
        }
        devices.push(Node(&list, node).device()?);
    }
    None
}

/// Puts back the driver Windows kept from before. Answers whether it has to be restarted.
pub fn go_back(device: &Device) -> Result<bool, Status> {
    let list = List::empty().ok_or(Status::Return)?;
    let mut node = Node(&list, empty_node());
    let id = wide(&device.id);
    if unsafe { SetupDiOpenDeviceInfoW(list.0, id.as_ptr(), null_mut(), 0, &mut node.1) } == 0 {
        return Err(Status::Changed);
    }
    let same = node
        .device()
        .is_some_and(|fresh| fresh.can_go_back() && fresh.fingerprint() == device.fingerprint());
    if !same {
        return Err(Status::Changed);
    }
    // Asking for `restart` is what keeps Windows from restarting by itself.
    let mut restart = 0;
    if unsafe { DiRollbackDriver(list.0, &node.1, null_mut(), 0, &mut restart) } == 0 {
        return Err(match unsafe { GetLastError() } {
            ERROR_NO_MORE_ITEMS => Status::NoPrevious,
            ERROR_CANCELLED => Status::Declined,
            _ => Status::Return,
        });
    }
    Ok(restart != 0)
}

/// Where Windows keeps the original of an installed driver.
pub fn stored_inf(name: &str) -> Option<PathBuf> {
    let mut path = [0u16; 512];
    let found = unsafe {
        SetupGetInfDriverStoreLocationW(
            wide(name).as_ptr(),
            null(),
            null(),
            path.as_mut_ptr(),
            path.len() as u32,
            null_mut(),
        )
    };
    (found != 0).then(|| PathBuf::from(text(&path)))
}
