//! Reads what is inside the PC. Nothing here needs administrator rights, and each part is read on
//! its own: one that Windows does not describe leaves the others alone.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;

use windows_sys::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows_sys::Win32::Storage::FileSystem::{
    BusTypeFileBackedVirtual, BusTypeSd, BusTypeVirtual, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
    DEVICE_SEEK_PENALTY_DESCRIPTOR, DISK_GEOMETRY_EX, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
    IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY,
};
use windows_sys::Win32::System::SystemInformation::{
    FirmwareTypeUefi, FirmwareTypeUnknown, GetFirmwareType, GetLogicalProcessorInformationEx,
    GetSystemFirmwareTable, GlobalMemoryStatusEx, RelationProcessorCore, MEMORYSTATUSEX, RSMB,
};
use windows_sys::Win32::System::Threading::{GetActiveProcessorCount, ALL_PROCESSOR_GROUPS};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::hardware::{
    bios_date, clean, identity, tidy, Board, Card, Drive, DriveKind, Hardware, Memory, Processor,
    Screen, USB,
};
use crate::policy::Device;
use crate::smbios;
use crate::sources::Pc;
use crate::system::{registry_keys, registry_number, registry_text, text};
use crate::{bios, makers, places};

/// Where Windows keeps the settings of each driver.
const DRIVERS: &str = r"SYSTEM\CurrentControlSet\Control\Class";

pub fn read(devices: &[Device]) -> Hardware {
    Hardware {
        processor: processor(),
        graphics: graphics(devices),
        board: board(),
        memory: memory(),
        drives: (0..32).filter_map(drive).collect(),
        screens: screens(),
        network: cards(devices, "Net", &["PCI", "USB", "SD", "PCMCIA"]),
        sound: cards(
            devices,
            "MEDIA",
            &["HDAUDIO", "INTELAUDIO", "USB", "PCI", "ACPI"],
        ),
    }
}

fn processor() -> Processor {
    let key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    Processor {
        name: tidy(&registry_text(key, "ProcessorNameString")),
        cores: cores(),
        threads: unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) } as usize,
        megahertz: registry_number(key, "~MHz").unwrap_or(0) as u32,
    }
}

/// What the makers need to know to find the drivers of this PC.
pub fn pc(devices: &[Device]) -> Pc<'_> {
    let board = board();
    let windows = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry_text(windows, "CurrentBuildNumber").parse::<u32>();
    let radeon = devices
        .iter()
        .filter(|device| device.class.eq_ignore_ascii_case("Display"))
        .map(|device| format!(r"{DRIVERS}\{}", device.driver))
        .map(|key| registry_text(&key, "RadeonSoftwareVersion"))
        .find(|version| !version.is_empty());
    Pc {
        devices,
        processor: processor().name,
        maker: makers::of_board(&board.maker).map(|maker| maker.id),
        model: board.model,
        eleven: build.is_ok_and(|build| build >= 22_000),
        adrenalin: radeon.unwrap_or_default(),
        chipset: program_version("AMD Chipset Software"),
    }
}

/// The version of an installed program, as Windows lists it, or empty.
fn program_version(name: &str) -> String {
    [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ]
    .iter()
    .flat_map(|list| {
        registry_keys(list)
            .into_iter()
            .map(move |key| format!(r"{list}\{key}"))
    })
    .find(|key| registry_text(key, "DisplayName").trim() == name)
    .map(|key| registry_text(&key, "DisplayVersion"))
    .unwrap_or_default()
}

fn cores() -> usize {
    let mut size = 0;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut size) };
    // Made of `u64` so the structures Windows writes there are aligned.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let read = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if read == 0 {
        return 0;
    }
    // Each structure starts with its kind, then its own size.
    let sizes: Vec<u32> = buffer.iter().map(|two| (two >> 32) as u32).collect();
    let (mut at, mut count) = (0, 0);
    while at < size as usize {
        match sizes.get(at / 8) {
            Some(&length) if length > 0 => at += length as usize,
            _ => break,
        }
        count += 1;
    }
    count
}

pub fn board() -> Board {
    let read = |name| clean(&registry_text(r"HARDWARE\DESCRIPTION\System\BIOS", name));
    let maker = read("BaseBoardManufacturer");
    let system = [read("SystemManufacturer"), read("SystemProductName")];
    let support = makers::of_board(&maker).or_else(|| makers::of_board(&system[0]));
    let model = read("BaseBoardProduct");
    let updates = bios::is_known(makers::of_board(&maker).map(|maker| maker.id), &model);
    let mut firmware = FirmwareTypeUnknown;
    let asked = unsafe { GetFirmwareType(&mut firmware) } != 0;
    Board {
        // On a PC built from parts, the maker of the board repeats itself there.
        system: if system[1].is_empty() || system[1] == model {
            String::new()
        } else if system[1].starts_with(&system[0]) {
            system[1].clone()
        } else {
            system.join(" ").trim().to_owned()
        },
        maker,
        model,
        bios: read("BIOSVersion"),
        bios_date: bios_date(&read("BIOSReleaseDate")),
        updates,
        uefi: asked && firmware == FirmwareTypeUefi,
        encrypted: places::windows_letter().is_none_or(places::is_encrypted),
        support: support.map(|maker| maker.id),
    }
}

fn memory() -> Memory {
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, null_mut(), 0) };
    let mut table = vec![0u8; size as usize];
    let read = unsafe { GetSystemFirmwareTable(RSMB, 0, table.as_mut_ptr(), size) };
    table.truncate(read as usize);
    let (modules, slots) = smbios::memory(&table);
    let mut total = modules.iter().map(|module| module.size).sum();
    if total == 0 {
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
            total = status.ullTotalPhys;
        }
    }
    Memory {
        total,
        modules,
        slots,
    }
}

fn is_on(device: &Device, buses: &[&str]) -> bool {
    let bus = device.id.split('\\').next().unwrap_or_default();
    buses.iter().any(|one| one.eq_ignore_ascii_case(bus))
}

fn card(device: &Device) -> Card {
    Card {
        name: tidy(&device.name),
        provider: clean(&device.provider),
        version: device.version.clone(),
        date: device.date.clone(),
        memory: None,
        support: None,
    }
}

fn graphics(devices: &[Device]) -> Vec<Card> {
    let all: Vec<_> = devices
        .iter()
        .filter(|device| device.class.eq_ignore_ascii_case("Display"))
        .collect();
    // Programs that show the screen elsewhere add graphics cards that do not exist. In a virtual
    // machine, there is nothing else.
    let real: Vec<_> = all
        .iter()
        .copied()
        .filter(|device| is_on(device, &["PCI"]))
        .collect();
    let shown = if real.is_empty() { all } else { real };
    shown
        .into_iter()
        .map(|device| Card {
            memory: registry_number(
                &format!(r"{DRIVERS}\{}", device.driver),
                "HardwareInformation.qwMemorySize",
            )
            .filter(|&size| size > 0),
            support: makers::of_graphics(&device.hardware).map(|maker| maker.id),
            ..card(device)
        })
        .collect()
}

/// One line for each driver: a sound card can count as several devices.
fn cards(devices: &[Device], class: &str, buses: &[&str]) -> Vec<Card> {
    let mut cards: Vec<Card> = Vec::new();
    for device in devices {
        if device.class.eq_ignore_ascii_case(class) && is_on(device, buses) {
            let card = card(device);
            if !card.name.is_empty() && !cards.contains(&card) {
                cards.push(card);
            }
        }
    }
    cards
}

/// Asks a drive a question that needs no right to read what it holds.
fn ask<Q, A: Default>(drive: &File, code: u32, question: &Q) -> Option<A> {
    let mut answer = A::default();
    let mut size = 0;
    let answered = unsafe {
        DeviceIoControl(
            drive.as_raw_handle(),
            code,
            (question as *const Q).cast(),
            size_of::<Q>() as u32,
            (&raw mut answer).cast(),
            size_of::<A>() as u32,
            &mut size,
            null_mut(),
        )
    };
    (answered != 0).then_some(answer)
}

pub fn property<A: Default>(drive: &File, id: STORAGE_PROPERTY_ID) -> Option<A> {
    let question = STORAGE_PROPERTY_QUERY {
        PropertyId: id,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    ask(drive, IOCTL_STORAGE_QUERY_PROPERTY, &question)
}

/// What a drive says about itself, for `identity`.
pub struct Descriptor(pub [u8; 1024]);

impl Default for Descriptor {
    fn default() -> Self {
        Self([0; 1024])
    }
}

fn drive(number: u32) -> Option<Drive> {
    let file = OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(format!(r"\\.\PhysicalDrive{number}"))
        .ok()?;
    let descriptor: Descriptor = property(&file, StorageDeviceProperty)?;
    let found = identity(&descriptor.0)?;
    let bus = found.bus as i32;
    if [BusTypeVirtual, BusTypeFileBackedVirtual].contains(&bus) {
        return None;
    }
    // Room for the partitions Windows adds after the size.
    let geometry: [DISK_GEOMETRY_EX; 8] = ask(&file, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &())?;
    let size = u64::try_from(geometry[0].DiskSize)
        .ok()
        .filter(|&size| size > 0)?;
    let seeks: Option<DEVICE_SEEK_PENALTY_DESCRIPTOR> =
        property(&file, StorageDeviceSeekPenaltyProperty);
    let kind = match seeks.map(|answer| answer.IncursSeekPenalty) {
        _ if found.nvme => DriveKind::Nvme,
        _ if found.bus == USB => DriveKind::Usb,
        _ if bus == BusTypeSd => DriveKind::Other,
        Some(false) => DriveKind::Ssd,
        Some(true) => DriveKind::Disk,
        None => DriveKind::Other,
    };
    Some(Drive {
        name: found.name,
        size,
        kind,
    })
}

fn screens() -> Vec<Screen> {
    let (mut path_count, mut mode_count) = (0, 0);
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO>;
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO>;
    unsafe {
        let flags = QDC_ONLY_ACTIVE_PATHS;
        if GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count) != 0 {
            return Vec::new();
        }
        paths = vec![Default::default(); path_count as usize];
        modes = vec![Default::default(); mode_count as usize];
        if QueryDisplayConfig(
            flags,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            null_mut(),
        ) != 0
        {
            return Vec::new();
        }
    }
    paths.truncate(path_count as usize);
    modes.truncate(mode_count as usize);
    paths
        .iter()
        .filter(|path| {
            path.targetInfo.outputTechnology != DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL
        })
        .map(|path| screen(path, &modes))
        .collect()
}

fn screen(path: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> Screen {
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    let named = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } == 0;
    let mode = unsafe { path.sourceInfo.Anonymous.modeInfoIdx };
    let (width, height) = modes
        .get(mode as usize)
        .filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        .map_or((0, 0), |mode| {
            let source = unsafe { mode.Anonymous.sourceMode };
            (source.width, source.height)
        });
    let rate = path.targetInfo.refreshRate;
    Screen {
        name: if named {
            clean(&text(&name.monitorFriendlyDeviceName))
        } else {
            String::new()
        },
        width,
        height,
        refresh: (f64::from(rate.Numerator) / f64::from(rate.Denominator.max(1))).round() as u32,
    }
}
