//! The drives inside the PC: model, space and, when they tell Windows, temperature.

use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::Duration,
};

use windows_sys::Win32::{
    Storage::FileSystem::{
        BusTypeFileBackedVirtual, BusTypeUsb, BusTypeVirtual, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetLogicalDrives, FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
    System::{
        Ioctl::{
            PropertyStandardQuery, StorageDeviceProperty, StorageDeviceTemperatureProperty,
            IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY,
            STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER, STORAGE_PROPERTY_ID,
            STORAGE_PROPERTY_QUERY, STORAGE_TEMPERATURE_DATA_DESCRIPTOR,
        },
        WindowsProgramming::DRIVE_FIXED,
        IO::DeviceIoControl,
    },
};

use crate::{
    readings::{Part, Reading},
    words::wide,
};

const EVERY: Duration = Duration::from_secs(60);
const MOST: u32 = 24;

/// Opened without any right on its content, which is all a question needs.
fn open(path: &str) -> Option<File> {
    OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(path)
        .ok()
}

/// Asks a question of a drive. The answer is written in `answer`, and its length returned.
fn ask(drive: &File, code: u32, query: Option<STORAGE_PROPERTY_ID>, answer: &mut [u64]) -> usize {
    let query = query.map(|property| STORAGE_PROPERTY_QUERY {
        PropertyId: property,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    });
    let (input, size) = match &query {
        Some(query) => (
            (query as *const STORAGE_PROPERTY_QUERY).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>(),
        ),
        None => (null(), 0),
    };
    let mut length = 0;
    let done = unsafe {
        DeviceIoControl(
            drive.as_raw_handle(),
            code,
            input,
            size as u32,
            answer.as_mut_ptr().cast(),
            size_of_val(answer) as u32,
            &mut length,
            null_mut(),
        )
    };
    if done == 0 {
        return 0;
    }
    length as usize
}

/// The model, unless it is a USB, virtual or removable drive.
fn model(drive: &File) -> Option<String> {
    let mut answer = [0u64; 128];
    let length = ask(
        drive,
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(StorageDeviceProperty),
        &mut answer,
    );
    if length < size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
        return None;
    }
    let found = unsafe { &*answer.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
    #[allow(non_upper_case_globals)]
    let elsewhere = matches!(
        found.BusType,
        BusTypeUsb | BusTypeVirtual | BusTypeFileBackedVirtual
    );
    if found.RemovableMedia || elsewhere {
        return None;
    }
    let start = found.ProductIdOffset as usize;
    let bytes: Vec<u8> = answer.iter().flat_map(|part| part.to_ne_bytes()).collect();
    let name = bytes.get(start..length).filter(|_| start > 0)?;
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    Some(String::from_utf8_lossy(&name[..end]).trim().into())
}

fn temperature(drive: &File) -> Option<f32> {
    let mut answer = [0u64; 64];
    let length = ask(
        drive,
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(StorageDeviceTemperatureProperty),
        &mut answer,
    );
    if length < size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() {
        return None;
    }
    let found = unsafe {
        &*answer
            .as_ptr()
            .cast::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>()
    };
    let degrees = found.TemperatureInfo[0].Temperature;
    (found.InfoCount > 0 && (1..=110).contains(&degrees)).then_some(f32::from(degrees))
}

/// The used and total space of each drive, by its number.
fn spaces() -> HashMap<u32, (u64, u64)> {
    let letters = unsafe { GetLogicalDrives() };
    let mut spaces: HashMap<u32, (u64, u64)> = HashMap::new();
    for letter in (0..26).filter(|i| letters & (1 << i) != 0) {
        let letter = char::from(b'A' + letter);
        let root = wide(&format!("{letter}:\\"));
        if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let Some(volume) = open(&format!(r"\\.\{letter}:")) else {
            continue;
        };
        let mut answer = [0u64; 2];
        if ask(&volume, IOCTL_STORAGE_GET_DEVICE_NUMBER, None, &mut answer)
            < size_of::<STORAGE_DEVICE_NUMBER>()
        {
            continue;
        }
        let number = unsafe { &*answer.as_ptr().cast::<STORAGE_DEVICE_NUMBER>() }.DeviceNumber;
        let (mut total, mut free) = (0, 0);
        if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut total, &mut free) } != 0 {
            let space = spaces.entry(number).or_default();
            space.0 += total - free;
            space.1 += total;
        }
    }
    spaces
}

fn read() -> Vec<Reading> {
    let spaces = spaces();
    (0..MOST)
        .filter_map(|number| {
            let drive = open(&format!(r"\\.\PhysicalDrive{number}"))?;
            let space = spaces.get(&number);
            Some(Reading {
                id: format!("drive{number}"),
                part: Part::Drive,
                name: model(&drive)?,
                temperature: temperature(&drive),
                load: space.map(|(used, total)| 100. * *used as f32 / (*total).max(1) as f32),
                used: space.map(|space| space.0),
                total: space.map(|space| space.1),
                ..Default::default()
            })
        })
        .collect()
}

/// The last reading of the drives.
pub struct Drives(Arc<Mutex<Vec<Reading>>>);

impl Drives {
    /// Reads them from time to time on a thread of its own: a sleeping disk takes seconds to answer.
    pub fn watch() -> Self {
        let last = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::downgrade(&last);
        std::thread::spawn(move || {
            while let Some(last) = kept.upgrade() {
                let found = read();
                *last.lock().unwrap_or_else(|p| p.into_inner()) = found;
                drop(last);
                std::thread::sleep(EVERY);
            }
        });
        Self(last)
    }

    pub fn read(&self) -> Vec<Reading> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}
