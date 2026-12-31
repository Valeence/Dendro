//! The sounds of the headset in Windows. They are recognised by their direction, their name and the
//! device they belong to, so that no other sound card is ever touched.

use std::{ptr::null, thread};

use windows::Win32::{
    Media::Audio::{
        eCapture, eRender, Endpoints::IAudioEndpointVolume, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    },
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    },
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, Properties::*},
    Foundation::DEVPROPKEY,
};

use crate::{
    guard,
    hid::Collection,
    levels::{self, Controls, Levels, Value},
    problem::{Problem, Result},
};

/// What the base and its sounds have in common.
type Container = [u8; 16];

struct Com;

impl Com {
    fn new() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|_| Problem::NoChannels)?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn node(id: &[u16]) -> Option<u32> {
    if id.last() != Some(&0) {
        return None;
    }
    let mut node = 0;
    let status = unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    (status == CR_SUCCESS).then_some(node)
}

fn container(node: u32) -> Option<Container> {
    let mut value = [0; 16];
    let (mut size, mut kind) = (16, 0);
    let status = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &DEVPKEY_Device_ContainerId,
            &mut kind,
            value.as_mut_ptr(),
            &mut size,
            0,
        )
    };
    // All zeros or ones is for the devices that belong to none.
    (status == CR_SUCCESS
        && kind == DEVPROP_TYPE_GUID
        && size == 16
        && value != [0; 16]
        && value != [255; 16])
        .then_some(value)
}

/// Reads a text property through `read`, which receives the kind, the buffer and its size in bytes.
fn text(read: impl FnOnce(*mut u32, *mut u8, *mut u32) -> CONFIGRET) -> Option<Vec<u16>> {
    let mut value = [0_u16; 512];
    let (mut size, mut kind) = (1024, 0);
    let status = read(&mut kind, value.as_mut_ptr().cast(), &mut size);
    if status != CR_SUCCESS || kind != DEVPROP_TYPE_STRING {
        return None;
    }
    let end = value.iter().position(|&letter| letter == 0)?;
    Some(value[..=end].to_vec())
}

fn base(devices: &[Collection]) -> Option<Container> {
    let mut bases = devices.iter().filter(|device| device.headset());
    let (Some(base), None) = (bases.next(), bases.next()) else {
        return None;
    };
    let key: *const DEVPROPKEY = &DEVPKEY_Device_InstanceId;
    let id = text(|kind, value, size| unsafe {
        CM_Get_Device_Interface_PropertyW(base.path().as_ptr(), key, kind, value, size, 0)
    })?;
    container(node(&id)?)
}

/// Which sound of the headset this is, if it is one.
fn identify(device: &IMMDevice, capture: bool, owner: Container) -> Option<usize> {
    let id = unsafe {
        let pointer = device.GetId().ok()?;
        let id = pointer.to_string();
        CoTaskMemFree(Some(pointer.as_ptr().cast()));
        id.ok()?
    };
    let path: Vec<u16> = format!(r"SWD\MMDEVAPI\{id}")
        .encode_utf16()
        .chain([0])
        .collect();
    let node = node(&path)?;
    if container(node)? != owner {
        return None;
    }
    let name = text(|kind, value, size| unsafe {
        CM_Get_DevNode_PropertyW(node, &DEVPKEY_Device_FriendlyName, kind, value, size, 0)
    })?;
    levels::channel(
        String::from_utf16_lossy(&name).trim_end_matches('\0'),
        capture,
    )
}

/// `None` when two of them have the same name and could not be told apart.
fn find(owner: Container) -> windows::core::Result<Option<[Option<IAudioEndpointVolume>; 4]>> {
    let mut found: [Option<IAudioEndpointVolume>; 4] = Default::default();
    unsafe {
        let system: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        for (flow, capture) in [(eRender, false), (eCapture, true)] {
            let list = system.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            for i in 0..list.GetCount()? {
                let Ok(device) = list.Item(i) else { continue };
                let Some(place) = identify(&device, capture, owner) else {
                    continue;
                };
                if found[place].is_some() {
                    return Ok(None);
                }
                found[place] = device.Activate(CLSCTX_ALL, None).ok();
            }
        }
    }
    Ok(Some(found))
}

struct Audio {
    sounds: [Option<IAudioEndpointVolume>; 4],
    // Last, for the sounds to be let go of before COM.
    _com: Com,
}

impl Audio {
    fn open(devices: &[Collection]) -> Result<Self> {
        let owner = base(devices).ok_or(Problem::NoChannels)?;
        let com = Com::new()?;
        let sounds = find(owner).ok().flatten().ok_or(Problem::NoChannels)?;
        Ok(Self { sounds, _com: com })
    }

    fn read(&self) -> Levels {
        std::array::from_fn(|i| self.get(i).ok())
    }

    fn endpoint(&self, i: usize) -> Result<&IAudioEndpointVolume> {
        self.sounds[i].as_ref().ok_or(Problem::NoChannels)
    }
}

impl Controls for Audio {
    fn get(&self, i: usize) -> Result<Value> {
        let endpoint = self.endpoint(i)?;
        let read = || -> windows::core::Result<_> {
            unsafe {
                Ok((
                    endpoint.GetMasterVolumeLevelScalar()?,
                    endpoint.GetMute()?.as_bool(),
                ))
            }
        };
        let (level, muted) = read().map_err(|_| Problem::ChannelRefused)?;
        Ok(Value {
            level: (level.clamp(0.0, 1.0) * 100.0).round() as u8,
            muted,
        })
    }

    fn volume(&self, i: usize, level: u8) -> Result<()> {
        let level = f32::from(level) / 100.0;
        unsafe { self.endpoint(i)?.SetMasterVolumeLevelScalar(level, null()) }
            .map_err(|_| Problem::ChannelRefused)
    }

    fn mute(&self, i: usize, muted: bool) -> Result<()> {
        unsafe { self.endpoint(i)?.SetMute(muted, null()) }.map_err(|_| Problem::ChannelRefused)
    }
}

/// On a thread of its own, since COM keeps the mode of the first one who uses it on a thread.
fn apart<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| scope.spawn(work).join()).unwrap_or(Err(Problem::NoChannels))
}

/// Four times `None` when Windows does not show them.
pub fn read(devices: &[Collection]) -> Levels {
    apart(|| Ok(Audio::open(devices)?.read())).unwrap_or_default()
}

pub fn change(devices: &[Collection], shown: Levels, wanted: Levels) -> Result<Levels> {
    apart(|| {
        let audio = Audio::open(devices)?;
        guard::available()?;
        levels::apply(&audio, shown, wanted)?;
        Ok(audio.read())
    })
}
