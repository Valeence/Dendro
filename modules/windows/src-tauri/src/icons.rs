//! The icons of the windows, as PNG images.

use std::ptr::null_mut;

use base64::{prelude::BASE64_STANDARD, Engine};
use windows_sys::Win32::{
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    },
    Storage::FileSystem::GetDriveTypeW,
    UI::{
        Shell::ExtractIconExW,
        WindowsAndMessaging::{
            CopyIcon, DestroyIcon, DrawIconEx, GetClassLongPtrW, LoadIconW, DI_NORMAL, GCLP_HICON,
            GCLP_HICONSM, HICON, IDI_APPLICATION,
        },
    },
};

use crate::{desktop::executable_path, frame::identity};

const SIDE: i32 = 32;
const BYTES: usize = (SIDE * SIDE * 4) as usize;
const DRIVE_FIXED: u32 = 3;

/// The icon of a window as a `data:` address. The window is never asked for it, since it could be a
/// game or not answer.
pub fn icon(handle: isize, pid: u32) -> Option<String> {
    if handle == 0 || identity(handle).0 != pid {
        return None;
    }
    let image = unsafe { class_icon(handle) }.or_else(|| unsafe { file_icon(pid) })?;
    (identity(handle).0 == pid)
        .then(|| encode(&image))
        .flatten()
        .map(|png| format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png)))
}

fn encode(image: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, SIDE as u32, SIDE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(image).ok()?;
    writer.finish().ok()?;
    Some(png)
}

unsafe fn class_icon(handle: isize) -> Option<Vec<u8>> {
    // Some programs leave the generic icon of Windows there, or one that is fully transparent.
    let generic = LoadIconW(null_mut(), IDI_APPLICATION);
    let mut previous = null_mut();
    for index in [GCLP_HICON, GCLP_HICONSM] {
        let borrowed = GetClassLongPtrW(handle as _, index) as HICON;
        if borrowed.is_null() || borrowed == generic || borrowed == previous {
            continue;
        }
        previous = borrowed;
        if let Some(image) = read(CopyIcon(borrowed)) {
            return Some(image);
        }
    }
    None
}

unsafe fn file_icon(pid: u32) -> Option<Vec<u8>> {
    let mut path = executable_path(pid)?;
    // A file on the network could take a long time to answer.
    let root = [*path.first()?, u16::from(b':'), u16::from(b'\\'), 0];
    if path.get(1..3) != Some(&root[1..3]) || GetDriveTypeW(root.as_ptr()) != DRIVE_FIXED {
        return None;
    }
    path.push(0);
    let mut icon = null_mut();
    if ExtractIconExW(path.as_ptr(), 0, &mut icon, null_mut(), 1) != 1 {
        return None;
    }
    read(icon)
}

/// Reads an icon and destroys it.
unsafe fn read(icon: HICON) -> Option<Vec<u8>> {
    if icon.is_null() {
        return None;
    }
    let image = pixels(icon);
    DestroyIcon(icon);
    image
}

unsafe fn pixels(icon: HICON) -> Option<Vec<u8>> {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE,
            biHeight: -SIDE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut result = None;
    if !bitmap.is_null() {
        let old = SelectObject(dc, bitmap);
        let bytes = bits.cast::<u8>();
        let draw = |background: u8| {
            bytes.write_bytes(background, BYTES);
            DrawIconEx(dc, 0, 0, icon, SIDE, SIDE, 0, null_mut(), DI_NORMAL) != 0 && GdiFlush() != 0
        };
        // Older icons have a mask instead of transparency. Drawing on black, then on white, gives
        // the transparency of both.
        if !old.is_null() && draw(0) {
            let black = std::slice::from_raw_parts(bytes, BYTES).to_vec();
            if draw(255) {
                result = combine(black, std::slice::from_raw_parts(bytes, BYTES));
            }
        }
        if !old.is_null() {
            SelectObject(dc, old);
        }
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    result
}

fn combine(mut black: Vec<u8>, white: &[u8]) -> Option<Vec<u8>> {
    let mut visible = false;
    let (pixels, _) = black.as_chunks_mut::<4>();
    for (pixel, on_white) in pixels.iter_mut().zip(white.as_chunks::<4>().0) {
        *pixel = rgba(pixel[0], pixel[1], pixel[2], on_white[0]);
        visible |= pixel[3] != 0;
    }
    visible.then_some(black)
}

fn rgba(blue: u8, green: u8, red: u8, blue_on_white: u8) -> [u8; 4] {
    let alpha = 255 - blue_on_white.saturating_sub(blue);
    if alpha == 0 {
        return [0; 4];
    }
    let a = u32::from(alpha);
    let channel = |c: u8| ((u32::from(c) * 255 + a / 2) / a).min(255) as u8;
    [channel(red), channel(green), channel(blue), alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparency_comes_from_both_backgrounds() {
        assert_eq!(rgba(10, 20, 30, 10), [30, 20, 10, 255]);
        assert_eq!(rgba(0, 0, 0, 255), [0; 4]);
        assert_eq!(rgba(64, 0, 0, 191), [0, 0, 128, 128]);
        assert!(combine(vec![0; BYTES], &[255; BYTES]).is_none());
    }

    #[test]
    fn the_generic_icon_of_windows_can_be_read() {
        let image = unsafe { read(CopyIcon(LoadIconW(null_mut(), IDI_APPLICATION))) }.unwrap();
        assert_eq!(image.len(), BYTES);
        assert!(encode(&image).unwrap().starts_with(b"\x89PNG"));
        assert!(unsafe { read(null_mut()) }.is_none());
    }
}
