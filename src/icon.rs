use eframe::egui::IconData;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, SelectObject,
};
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON};

pub fn style_caption(handle: usize) {
    let colors: [(i32, u32); 2] = [
        (DWMWA_CAPTION_COLOR, 0x0023170B),
        (DWMWA_TEXT_COLOR, 0x00E5EEF1),
    ];
    for (attribute, color) in colors {
        // This changes only the caption of the window owned by this application.
        unsafe {
            DwmSetWindowAttribute(
                handle as HWND,
                attribute as u32,
                (&raw const color).cast(),
                size_of::<u32>() as u32,
            )
        };
    }
}

pub fn fallback() -> IconData {
    let size = 48;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0i32..size {
        for x in 0i32..size {
            let edge = (x - 23).abs() + (y - 23).abs();
            let center = [14i32, 23, 32]
                .iter()
                .any(|point| (x - point).abs() + (y - 23).abs() <= 3);
            let pixel = match edge {
                22..=24 => [202, 154, 91, 255],
                0..=21 if center => [244, 207, 144, 255],
                0..=21 => [39, 29, 24, 255],
                _ => [0, 0, 0, 0],
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

pub fn from_executable(path: &Path) -> Option<IconData> {
    if !crate::windows_input::is_game_executable(path) {
        return None;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut icon = null_mut();
    // Read the standard Windows shell icon resource from disk. No game process is accessed.
    unsafe { ExtractIconExW(wide.as_ptr(), 0, &mut icon, null_mut(), 1) };
    if icon.is_null() {
        return None;
    }
    let result = render(icon);
    unsafe { DestroyIcon(icon) };
    result
}

fn render(icon: HICON) -> Option<IconData> {
    const SIZE: i32 = 48;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // The memory DC and bitmap are owned here and remain valid until all pixels are copied.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let length = (SIZE * SIZE * 4) as usize;
        bits.cast::<u8>().write_bytes(0, length);
        let previous = SelectObject(dc, bitmap);
        let ok = !previous.is_null()
            && DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, null_mut(), DI_NORMAL) != 0;
        GdiFlush();
        let mut rgba = std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec();
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
        DeleteObject(bitmap);
        DeleteDC(dc);
        let pixels = rgba.as_chunks_mut::<4>().0;
        if !ok || !pixels.iter().any(|p| p[3] != 0) {
            return None;
        }
        for pixel in pixels {
            pixel.swap(0, 2);
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = (u16::from(*channel) * 255)
                    .checked_div(alpha)
                    .unwrap_or(0)
                    .min(255) as u8;
            }
        }
        Some(IconData {
            rgba,
            width: SIZE as u32,
            height: SIZE as u32,
        })
    }
}
