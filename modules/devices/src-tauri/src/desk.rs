//! What the page asks for. The page always sends back what it showed: the device is read again, and
//! nothing is written when it is no longer the same.

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use serde::Serialize;
use tauri::{State as Managed, WebviewWindow};

use crate::{
    audio, guard, headset,
    hid::{Collection, Port, RECEIVER},
    iocenter,
    levels::Levels,
    mouse::{self, keyboard, memory},
    problem::{Problem, Result},
    profiles::{self, Profile, Shelf},
};

pub struct Desk {
    folder: PathBuf,
    /// One exchange at a time with the devices. Holds when the memory was last written.
    devices: Mutex<Option<Instant>>,
    shelf: Mutex<Shelf>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Desk {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            shelf: Mutex::new(Shelf::load(&folder)),
            devices: Mutex::new(None),
            folder,
        }
    }

    /// Waits for the end of what is being written, then lets nothing else start.
    pub fn finish(&self) {
        std::mem::forget(lock(&self.devices));
    }

    fn copies(&self) -> PathBuf {
        self.folder.join("backups")
    }

    fn keep(&self, change: impl FnOnce(&Shelf) -> Result<Shelf>) -> Result<Vec<Profile>> {
        let mut shelf = lock(&self.shelf);
        let next = change(&shelf)?;
        next.save(&self.folder)?;
        *shelf = next;
        Ok(shelf.profiles.clone())
    }
}

/// Neither a reading nor a problem when the device is not plugged in.
#[derive(Serialize)]
pub struct Found<T> {
    reading: Option<T>,
    problem: Option<Problem>,
}

impl<T> Found<T> {
    fn new(present: bool, read: impl FnOnce() -> Result<T>) -> Self {
        let (reading, problem) = match present.then(read) {
            None => (None, None),
            Some(Ok(reading)) => (Some(reading), None),
            Some(Err(problem)) => (None, Some(problem)),
        };
        Self { reading, problem }
    }
}

#[derive(Serialize)]
pub struct Devices {
    mouse: Found<mouse::Reading>,
    headset: Found<headset::Reading>,
    levels: Levels,
    /// Why nothing can be written, if so.
    blocked: Option<Problem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    profiles: Vec<Profile>,
    /// The codes of the letters A to Z on this keyboard.
    letters: Vec<u8>,
    io_center: bool,
}

#[derive(Serialize)]
pub struct Memory {
    image: memory::Image,
    banks: [Option<memory::Bank>; 5],
    /// Each profile as it was before its last write.
    previous: [Option<memory::Bank>; 5],
}

fn mouse_link(devices: &[Collection]) -> Result<mouse::Link<Port>> {
    let ports: Vec<_> = devices.iter().filter(|device| device.mouse()).collect();
    let links: Vec<_> = ports
        .iter()
        .filter_map(|device| {
            let slot = if device.product == RECEIVER {
                mouse::WIRELESS
            } else {
                mouse::WIRED
            };
            Some(mouse::Link::new(device.connect().ok()?, slot))
        })
        .collect();
    if links.is_empty() {
        return Err(Problem::Gone);
    }
    mouse::pick(links)
}

fn headset_link(devices: &[Collection]) -> Result<headset::Link<Port>> {
    let mut bases = devices.iter().filter(|device| device.headset());
    let base = bases.next().ok_or(Problem::NoBase)?;
    if bases.next().is_some() {
        return Err(Problem::TwoBases);
    }
    Ok(headset::Link(base.connect()?))
}

// `async` runs these off the main thread, which a device slow to answer would block.

#[tauri::command(async)]
pub fn devices_setup(desk: Managed<'_, Desk>) -> Setup {
    Setup {
        profiles: lock(&desk.shelf).profiles.clone(),
        letters: keyboard::letters(),
        io_center: iocenter::installed(),
    }
}

#[tauri::command(async)]
pub fn devices_read(desk: Managed<'_, Desk>) -> Result<Devices> {
    let _turn = lock(&desk.devices);
    let devices = Collection::all()?;
    let base = devices.iter().any(Collection::headset);
    Ok(Devices {
        mouse: Found::new(devices.iter().any(Collection::mouse), || {
            mouse_link(&devices)?.read()
        }),
        headset: Found::new(base, || headset_link(&devices)?.read()),
        levels: if base {
            audio::read(&devices)
        } else {
            Levels::default()
        },
        blocked: guard::available().err(),
    })
}

#[tauri::command(async)]
pub fn devices_memory(desk: Managed<'_, Desk>) -> Result<Memory> {
    let _turn = lock(&desk.devices);
    let image = mouse_link(&Collection::all()?)?.image()?;
    let copies = desk.copies();
    Ok(Memory {
        banks: std::array::from_fn(|i| image.bank(i)),
        previous: std::array::from_fn(|i| memory::previous(&copies, i)),
        image,
    })
}

#[tauri::command(async)]
pub fn devices_mouse(
    desk: Managed<'_, Desk>,
    shown: mouse::Reading,
    wanted: mouse::Tune,
) -> Result<mouse::Reading> {
    let _turn = lock(&desk.devices);
    let mut link = mouse_link(&Collection::all()?)?;
    guard::available()?;
    link.apply(&shown, wanted)
}

#[tauri::command(async)]
pub fn devices_activate(
    desk: Managed<'_, Desk>,
    shown: mouse::Reading,
    image: memory::Image,
    place: usize,
) -> Result<mouse::Reading> {
    let _turn = lock(&desk.devices);
    let mut link = mouse_link(&Collection::all()?)?;
    link.activate(&shown, &image, place, guard::available)
}

#[tauri::command(async)]
pub fn devices_program(
    desk: Managed<'_, Desk>,
    shown: mouse::Reading,
    image: memory::Image,
    wanted: memory::Bank,
) -> Result<()> {
    let mut last = lock(&desk.devices);
    let mut link = mouse_link(&Collection::all()?)?;
    link.program(
        &shown,
        &image,
        &wanted,
        &desk.copies(),
        &mut last,
        guard::available,
    )
}

#[tauri::command(async)]
pub fn devices_headset(
    desk: Managed<'_, Desk>,
    shown: headset::Tune,
    wanted: headset::Tune,
) -> Result<headset::Reading> {
    let _turn = lock(&desk.devices);
    let mut link = headset_link(&Collection::all()?)?;
    guard::available()?;
    link.apply(&shown, &wanted)
}

#[tauri::command(async)]
pub fn devices_levels(desk: Managed<'_, Desk>, shown: Levels, wanted: Levels) -> Result<Levels> {
    let _turn = lock(&desk.devices);
    audio::change(&Collection::all()?, shown, wanted)
}

#[tauri::command(async)]
pub fn devices_keyboard() -> Result<()> {
    iocenter::open()
}

// --- Profiles. Each gives back all of them. ---

#[tauri::command(async)]
pub fn devices_save(
    desk: Managed<'_, Desk>,
    profile: Profile,
    old: Option<String>,
) -> Result<Vec<Profile>> {
    desk.keep(|shelf| shelf.with(profile, old.as_deref()))
}

#[tauri::command(async)]
pub fn devices_remove(desk: Managed<'_, Desk>, name: String) -> Result<Vec<Profile>> {
    desk.keep(|shelf| Ok(shelf.without(&name)))
}

/// Whether a file was written: the user can give up.
#[tauri::command]
pub async fn devices_export(
    window: WebviewWindow,
    desk: Managed<'_, Desk>,
    name: String,
) -> Result<bool> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("Dendro", &["json"])
        .set_file_name(profiles::file_name(&name))
        .save_file()
        .await;
    let Some(file) = file else { return Ok(false) };
    lock(&desk.shelf).export(&name, file.path())?;
    Ok(true)
}

/// `None` when the user gives up.
#[tauri::command]
pub async fn devices_import(
    window: WebviewWindow,
    desk: Managed<'_, Desk>,
) -> Result<Option<Vec<Profile>>> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("Dendro", &["json"])
        .pick_file()
        .await;
    let Some(file) = file else { return Ok(None) };
    desk.keep(|shelf| shelf.import(file.path())).map(Some)
}
