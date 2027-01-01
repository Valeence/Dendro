//! Where the BIOS of the PC can read a file: a USB stick in FAT32, or an NVMe SSD inside the PC that
//! is not encrypted. Nothing is ever formatted, and no file is ever replaced.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use serde::Serialize;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, MoveFileExW,
    FILE_SHARE_READ, FILE_SHARE_WRITE, MOVEFILE_WRITE_THROUGH,
};
use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::Ioctl::StorageDeviceProperty;
use windows_sys::Win32::System::SystemServices::FILE_READ_ONLY_VOLUME;
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};

use crate::hardware::{clean, identity, DriveKind, USB};
use crate::keeper::Problem;
use crate::parts::{property, Descriptor};
use crate::system::{new_token, system_folder, text, wide};
use crate::wua::Com;

/// On an SSD, the file goes in a folder of its own.
const FOLDER: &str = "Dendro-BIOS";
/// Left on the drive once the file is there.
const SPARE: u64 = 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub letter: char,
    /// A USB stick or an NVMe SSD.
    kind: DriveKind,
    /// Often empty.
    name: String,
    /// In bytes.
    free: u64,
    /// Where the file goes.
    #[serde(skip)]
    pub folder: PathBuf,
}

/// USB sticks first, since they are made for it, and the drive of Windows last.
pub fn all() -> Vec<Place> {
    // An empty card reader must not make Windows ask for a card.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, null_mut()) };
    let letters = unsafe { GetLogicalDrives() };
    let mut places: Vec<_> = ('A'..='Z')
        .enumerate()
        .filter(|(index, _)| letters & (1 << index) != 0)
        .filter_map(|(_, letter)| place(letter))
        .collect();
    let windows = windows_letter();
    places.sort_by_key(|place| (place.kind != DriveKind::Usb, Some(place.letter) == windows));
    places
}

fn place(letter: char) -> Option<Place> {
    let root = format!("{letter}:\\");
    let address = wide(&root);
    let volume = OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(format!(r"\\.\{letter}:"))
        .ok()?;
    let descriptor: Descriptor = property(&volume, StorageDeviceProperty)?;
    let drive = identity(&descriptor.0)?;

    let (mut name, mut system) = ([0u16; 64], [0u16; 16]);
    let (mut flags, mut free) = (0, 0);
    let read = unsafe {
        GetVolumeInformationW(
            address.as_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            null_mut(),
            null_mut(),
            &mut flags,
            system.as_mut_ptr(),
            system.len() as u32,
        ) != 0
            && GetDiskFreeSpaceExW(address.as_ptr(), &mut free, null_mut(), null_mut()) != 0
    };
    if !read || flags & FILE_READ_ONLY_VOLUME != 0 {
        return None;
    }
    let (kind, folder) = match (
        unsafe { GetDriveTypeW(address.as_ptr()) },
        text(&system).as_str(),
    ) {
        (DRIVE_REMOVABLE, "FAT" | "FAT32") if drive.bus == USB => {
            (DriveKind::Usb, PathBuf::from(root))
        }
        (DRIVE_FIXED, "NTFS") if drive.nvme && !is_encrypted(letter) => {
            (DriveKind::Nvme, Path::new(&root).join(FOLDER))
        }
        _ => return None,
    };
    Some(Place {
        letter,
        kind,
        name: clean(&text(&name)),
        free,
        folder,
    })
}

pub fn windows_letter() -> Option<char> {
    system_folder()?.to_str()?.chars().next()
}

/// Whether BitLocker may protect the drive. Only a clear no from Windows counts as one.
pub fn is_encrypted(letter: char) -> bool {
    /// The Explorer shows a padlock from the same answer.
    const OFF: u32 = 2;
    let Ok(_com) = Com::start() else {
        return true;
    };
    let answer = unsafe {
        let mut key = PROPERTYKEY::default();
        PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &mut key)
            .and_then(|()| {
                let root = HSTRING::from(format!("{letter}:\\"));
                SHCreateItemFromParsingName::<_, _, IShellItem2>(&root, None)
            })
            .and_then(|volume| volume.GetUInt32(&key))
    };
    answer.ok() != Some(OFF)
}

impl Place {
    /// Puts the file there, whole or not at all.
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<(), Problem> {
        if self.free < bytes.len() as u64 + SPARE && !self.folder.join(name).exists() {
            return Err(Problem::Space);
        }
        match fs::create_dir(&self.folder) {
            Err(error) if error.kind() != ErrorKind::AlreadyExists && !self.folder.is_dir() => {
                Err(Problem::Copy)
            }
            _ => write(&self.folder, name, bytes),
        }
    }
}

fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), Problem> {
    let target = folder.join(name);
    if target.exists() {
        // Already done, or something the user has to look at.
        return if holds(&target, bytes) {
            Ok(())
        } else {
            Err(Problem::Exists)
        };
    }
    let token = new_token().ok_or(Problem::Copy)?;
    let draft = folder.join(format!("Dendro-{token}.tmp"));
    let written = File::create_new(&draft)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .is_ok();
    // Without the flag that replaces, this fails if the name was taken in the meantime.
    let moved = written
        && holds(&draft, bytes)
        && unsafe {
            MoveFileExW(
                wide(&draft).as_ptr(),
                wide(&target).as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            )
        } != 0;
    if moved {
        Ok(())
    } else {
        let _ = fs::remove_file(&draft);
        Err(Problem::Copy)
    }
}

fn holds(file: &Path, bytes: &[u8]) -> bool {
    let same_size = fs::metadata(file).is_ok_and(|data| data.len() == bytes.len() as u64);
    same_size && fs::read(file).is_ok_and(|read| read == bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_once_and_never_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("example.cap");
        write(folder.path(), "example.cap", b"first").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"first");
        write(folder.path(), "example.cap", b"first").unwrap();
        let refused = write(folder.path(), "example.cap", b"other");
        assert!(matches!(refused, Err(Problem::Exists)));
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_place_makes_its_folder_and_keeps_some_room() {
        let parent = tempfile::tempdir().unwrap();
        let place = |free| Place {
            letter: 'D',
            kind: DriveKind::Nvme,
            name: String::new(),
            free,
            folder: parent.path().join(FOLDER),
        };
        assert!(matches!(place(5).write("a", b"bytes"), Err(Problem::Space)));
        assert!(!place(5).folder.exists());
        place(SPARE + 5).write("a", b"bytes").unwrap();
        place(0).write("a", b"bytes").unwrap();
        fs::remove_dir_all(parent.path().join(FOLDER)).unwrap();
        fs::write(parent.path().join(FOLDER), "a file").unwrap();
        let refused = place(SPARE + 5).write("a", b"bytes");
        assert!(matches!(refused, Err(Problem::Copy)));
    }

    #[test]
    fn looking_for_places_changes_nothing() {
        for place in all() {
            assert!(matches!(place.kind, DriveKind::Usb | DriveKind::Nvme));
            assert!(place.folder.starts_with(format!("{}:\\", place.letter)));
        }
    }
}
