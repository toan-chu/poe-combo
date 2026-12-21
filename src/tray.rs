//! Notification-area icon. Everything here runs on the input worker thread,
//! which owns the message loop that delivers the icon's clicks.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    GetDC, ReleaseDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    Pause,
    Quit,
}

const CALLBACK: u32 = WM_APP + 1;
const MENU_OPEN: usize = 1;
const MENU_PAUSE: usize = 2;
const MENU_QUIT: usize = 3;

struct Tray {
    window: HWND,
    icons: [HICON; 2],
    armed: bool,
    tip: String,
    taskbar_created: u32,
    handler: Rc<dyn Fn(Command)>,
    can_pause: Rc<dyn Fn() -> bool>,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Adds the icon. Returns false when Windows refuses, in which case minimizing stays ordinary.
pub fn create(handler: Rc<dyn Fn(Command)>, can_pause: Rc<dyn Fn() -> bool>) -> bool {
    let class = wide("PoEComboTray");
    // The class and the hidden window belong to this thread and are removed in `destroy`.
    let window = unsafe {
        let module = GetModuleHandleW(null());
        let description = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&description);
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    if window.is_null() {
        return false;
    }
    let tray = Tray {
        window,
        icons: [make_icon(false), make_icon(true)],
        armed: false,
        tip: "PoE Combo · Paused".into(),
        taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        handler,
        can_pause,
    };
    let added = notify(&tray, NIM_ADD);
    if !added {
        unsafe { DestroyWindow(window) };
        return false;
    }
    TRAY.with(|slot| *slot.borrow_mut() = Some(tray));
    true
}

/// Changes the icon colour and tooltip when the arm state changes.
pub fn sync(armed: bool, status: &str) {
    TRAY.with(|slot| {
        if let Some(tray) = slot.borrow_mut().as_mut() {
            let tip = format!("PoE Combo · {status}");
            if tray.armed != armed || tray.tip != tip {
                tray.armed = armed;
                tray.tip = tip;
                notify(tray, NIM_MODIFY);
            }
        }
    });
}

pub fn destroy() {
    if let Some(tray) = TRAY.with(|slot| slot.borrow_mut().take()) {
        notify(&tray, NIM_DELETE);
        // The icons and window were created by `create` on this thread.
        unsafe {
            DestroyWindow(tray.window);
            for icon in tray.icons {
                if !icon.is_null() {
                    DestroyIcon(icon);
                }
            }
        }
    }
}

fn notify(tray: &Tray, action: u32) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray.window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: CALLBACK,
        hIcon: tray.icons[usize::from(tray.armed)],
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip(tray.tip.encode_utf16().take(127)) {
        *slot = unit;
    }
    // The struct is fully initialised and lives for the duration of the call.
    unsafe { Shell_NotifyIconW(action, &data) != 0 }
}

fn run(command: Command) {
    // Cloned out first: the handler may call back into this module.
    let handler = TRAY.with(|slot| slot.borrow().as_ref().map(|tray| tray.handler.clone()));
    if let Some(handler) = handler {
        handler(command);
    }
}

fn show_menu(window: HWND) {
    let can_pause = TRAY
        .with(|slot| slot.borrow().as_ref().map(|tray| tray.can_pause.clone()))
        .is_some_and(|can_pause| can_pause());
    // The menu is created, shown and destroyed within this call.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, MENU_OPEN, wide("Open PoE Combo").as_ptr());
        let pause_flags = if can_pause {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        AppendMenuW(menu, pause_flags, MENU_PAUSE, wide("Pause").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_QUIT, wide("Quit").as_ptr());
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        // Windows requires the owner to be foreground so the menu closes on an outside click.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match chosen as usize {
            MENU_OPEN => run(Command::Open),
            MENU_PAUSE => run(Command::Pause),
            MENU_QUIT => run(Command::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == CALLBACK {
        match (lparam & 0xFFFF) as u32 {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => run(Command::Open),
            WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(window),
            _ => {}
        }
        return 0;
    }
    let restarted = TRAY.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|tray| tray.taskbar_created != 0 && message == tray.taskbar_created)
    });
    if restarted {
        // Explorer restarted and forgot the icon.
        TRAY.with(|slot| {
            if let Some(tray) = slot.borrow().as_ref() {
                notify(tray, NIM_ADD);
            }
        });
        return 0;
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The app diamond: gold centre while paused, green centre while armed.
fn make_icon(armed: bool) -> HICON {
    let image = crate::icon::fallback();
    let size = image.width as i32;
    let centre = if armed {
        [129, 216, 145]
    } else {
        [244, 207, 144]
    };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // Bitmaps are created, copied into the icon and deleted within this call.
    unsafe {
        let screen = GetDC(null_mut());
        let mut bits = null_mut();
        let color = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen);
        if color.is_null() || bits.is_null() {
            return null_mut();
        }
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), image.rgba.len());
        for (target, source) in pixels.chunks_mut(4).zip(image.rgba.chunks(4)) {
            let [r, g, b] = if source[..3] == [244, 207, 144] {
                centre
            } else {
                [source[0], source[1], source[2]]
            };
            target.copy_from_slice(&[b, g, r, source[3]]);
        }
        let mask_bytes = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bytes.as_ptr().cast());
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        DeleteObject(color);
        if !mask.is_null() {
            DeleteObject(mask);
        }
        icon
    }
}
