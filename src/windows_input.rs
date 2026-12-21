use crate::combo::{Button, Combo, Game, SLOTS, Session, Status, WindowId};
use crate::settings::Settings;
use eframe::egui;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const EDITOR_TITLE: &str = "PoE Combo";
pub const TEST_TITLE: &str = "PoE Combo - TXT test";
const OUTPUT_PREFIX: usize = 0x504F_4543_0000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// The start button of Combo 1 or 2.
    Trigger(usize),
    Toggle,
    /// Combo, then step.
    Step(usize, usize),
}

pub type Shared = Arc<Mutex<Controls>>;

pub struct TestScope {
    pub window: Option<WindowId>,
    /// Unsaved combos from the editor; None tests the saved ones.
    pub drafts: Option<[Option<Combo>; SLOTS]>,
}

pub struct Controls {
    pub settings: Settings,
    pub game: Game,
    pub test: Option<TestScope>,
    pub session: Session,
    pub capture: Option<(Capture, WindowId)>,
    pub picked: Option<(Capture, Button)>,
    /// True once the notification-area icon is in place, so minimizing can hide the window.
    pub tray_ready: bool,
    held: HashSet<Button>,
    swallowed: HashSet<Button>,
}

impl Controls {
    pub fn new(settings: Settings) -> Self {
        Self {
            game: settings.active_game,
            settings,
            test: None,
            session: Session::default(),
            capture: None,
            picked: None,
            tray_ready: false,
            held: HashSet::new(),
            swallowed: HashSet::new(),
        }
    }

    pub fn toggle(&mut self) -> bool {
        let active = foreground();
        if self.session.armed() {
            let in_target = self.session.in_target(active);
            self.session.pause(Status::Paused);
            return in_target;
        }
        if self.active_combos().iter().all(Option::is_none) {
            return false;
        }

        let valid = if let Some(test) = &self.test {
            test.window == Some(active)
        } else {
            self.settings.game_path(self.game).is_some_and(|expected| {
                is_game_executable(expected)
                    && executable_path(active.pid)
                        .is_some_and(|actual| same_path(&actual, expected))
            })
        };
        if valid && foreground() == active {
            self.session.arm(active);
            return true;
        }
        false
    }

    /// The two combos that respond right now: the editor's drafts in a TXT test,
    /// otherwise the saved combos of the current game.
    fn active_combos(&self) -> [Option<Combo>; SLOTS] {
        match self.test.as_ref().and_then(|test| test.drafts.as_ref()) {
            Some(drafts) => drafts.clone(),
            None => self.settings.slots(self.game).map(|slot| slot.cloned()),
        }
    }

    fn consume(&mut self, button: Button, pulse: bool) -> bool {
        if !pulse {
            self.swallowed.insert(button);
        }
        true
    }

    fn handle(&mut self, button: Button, down: bool, pulse: bool, active: WindowId) -> bool {
        if !down {
            self.held.remove(&button);
            return self.swallowed.remove(&button);
        }
        if self.swallowed.contains(&button) {
            return true;
        }

        if let Some((capture, editor)) = self.capture
            && active == editor
        {
            if button == Button::ESCAPE {
                self.capture = None;
                return self.consume(button, pulse);
            }
            // The dialog's own buttons use the first three mouse buttons.
            if button.bindable() && !matches!(button, Button::Mouse(1..=3)) {
                self.capture = None;
                self.picked = Some((capture, button));
                return self.consume(button, pulse);
            }
            return false;
        }

        if button == Button::ENTER {
            if self.session.armed() {
                self.session.pause(Status::Chat);
            }
            return false;
        }
        if button == self.settings.toggle {
            let first = pulse || self.held.insert(button);
            return first && self.toggle() && self.consume(button, pulse);
        }
        let started = self
            .active_combos()
            .into_iter()
            .enumerate()
            .find_map(|(slot, combo)| {
                combo
                    .filter(|combo| combo.trigger == button)
                    .map(|c| (slot, c))
            });
        // The start button only starts the steps; the game never receives it.
        if let Some((slot, combo)) = started
            && (pulse || self.held.insert(button))
            && self.session.in_target(active)
        {
            self.session.trigger(slot, &combo, Instant::now());
            return self.consume(button, pulse);
        }
        false
    }
}

pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire() -> io::Result<Option<Self>> {
        let mut name: Vec<u16> = "Local\\PoECombo.Rust".encode_utf16().collect();
        name.push(0);
        // The named mutex is only used to detect concurrent copies of this app.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let instance = Self(handle);
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Ok(None);
        }
        Ok(Some(instance))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

#[derive(Clone)]
struct WorkerData {
    shared: Shared,
    gui: egui::Context,
}

thread_local! {
    static WORKER: RefCell<Option<WorkerData>> = const { RefCell::new(None) };
    static KEY_RELEASE: RefCell<bool> = const { RefCell::new(false) };
    static MOUSE_RELEASE: RefCell<bool> = const { RefCell::new(false) };
}

pub struct InputWorker {
    id: u32,
    join: Option<JoinHandle<()>>,
}

impl InputWorker {
    pub fn start(shared: Shared, gui: egui::Context) -> io::Result<Self> {
        let (started, receive) = mpsc::sync_channel(0);
        let join = thread::Builder::new()
            .name("poe-input".into())
            .spawn(move || {
                let data = WorkerData { shared, gui };
                WORKER.with(|worker| *worker.borrow_mut() = Some(data.clone()));
                // Hooks and foreground events run on this thread's message queue.
                unsafe {
                    let mut message = MSG::default();
                    PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
                    let module = GetModuleHandleW(null());
                    let keyboard =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                    let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
                    let focus = SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        null_mut(),
                        Some(focus_changed),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    );
                    let timer = SetTimer(null_mut(), 0, 10, None);
                    let ready =
                        !keyboard.is_null() && !mouse.is_null() && !focus.is_null() && timer != 0;
                    let sent = if ready {
                        started.send(Ok(GetCurrentThreadId()))
                    } else {
                        started.send(Err(io::Error::last_os_error()))
                    };
                    if ready && sent.is_ok() {
                        start_tray(&data);
                        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                            if message.message == WM_TIMER && message.wParam == timer {
                                tick(&data);
                            } else {
                                TranslateMessage(&message);
                                DispatchMessageW(&message);
                            }
                        }
                    }
                    crate::tray::destroy();
                    if timer != 0 {
                        KillTimer(null_mut(), timer);
                    }
                    if !focus.is_null() {
                        UnhookWinEvent(focus);
                    }
                    if !mouse.is_null() {
                        UnhookWindowsHookEx(mouse);
                    }
                    if !keyboard.is_null() {
                        UnhookWindowsHookEx(keyboard);
                    }
                }
            })?;
        let id = receive.recv().map_err(io::Error::other)??;
        Ok(Self {
            id,
            join: Some(join),
        })
    }
}

impl Drop for InputWorker {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.join.take() {
            let _ = thread.join();
        }
    }
}

pub fn is_game_executable(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase());
    matches!(
        name.as_deref(),
        Some(
            "pathofexile.exe"
                | "pathofexile_x64.exe"
                | "pathofexilesteam.exe"
                | "pathofexile_x64steam.exe"
                | "pathofexileegs.exe"
                | "pathofexile_x64egs.exe"
                | "pathofexile2.exe"
                | "pathofexile2_x64.exe"
        )
    )
}

fn same_path(actual: &Path, expected: &Path) -> bool {
    let actual = actual.to_string_lossy();
    let expected = expected.to_string_lossy();
    actual
        .trim_start_matches(r"\\?\")
        .eq_ignore_ascii_case(expected.trim_start_matches(r"\\?\"))
}

fn executable_path(pid: u32) -> Option<PathBuf> {
    // Read the program path through the limited query interface.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
    unsafe { CloseHandle(process) };
    (ok != 0).then(|| PathBuf::from(OsString::from_wide(&path[..length as usize])))
}

fn foreground() -> WindowId {
    let mut pid = 0;
    let handle = unsafe { GetForegroundWindow() };
    if !handle.is_null() {
        unsafe { GetWindowThreadProcessId(handle, &mut pid) };
    }
    WindowId {
        handle: handle as usize,
        pid,
    }
}

struct WindowSearch {
    title: Vec<u16>,
    pid: u32,
    found: usize,
}

unsafe extern "system" fn match_window(window: HWND, search: LPARAM) -> i32 {
    // `search` points at the WindowSearch owned by `own_window` for the whole enumeration.
    let search = unsafe { &mut *(search as *mut WindowSearch) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    if pid != search.pid {
        return 1;
    }
    let mut text = [0u16; 96];
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    if len > 0 && text[..len as usize] == search.title[..] {
        search.found = window as usize;
        return 0;
    }
    1
}

/// Finds this app's top-level window by title, visible or hidden.
pub fn own_window(title: &str) -> Option<usize> {
    let mut search = WindowSearch {
        title: title.encode_utf16().collect(),
        pid: unsafe { GetCurrentProcessId() },
        found: 0,
    };
    unsafe {
        EnumWindows(
            Some(match_window),
            &mut search as *mut WindowSearch as LPARAM,
        )
    };
    (search.found != 0).then_some(search.found)
}

/// Takes the window off the taskbar; the notification-area icon brings it back.
pub fn hide_window(window: usize) {
    unsafe { ShowWindow(window as HWND, SW_HIDE) };
}

pub fn show_window(window: usize) {
    // Restores this app's own window and gives it the keyboard.
    unsafe {
        ShowWindow(window as HWND, SW_SHOW);
        ShowWindow(window as HWND, SW_RESTORE);
        SetForegroundWindow(window as HWND);
    }
}

/// When a second copy starts, bring the running window back instead.
pub fn show_running_copy() {
    let title: Vec<u16> = EDITOR_TITLE.encode_utf16().chain([0]).collect();
    let window = unsafe { FindWindowW(null(), title.as_ptr()) };
    if !window.is_null() {
        show_window(window as usize);
    }
}

// Called on the GUI thread. GetWindowTextW can synchronously message our own window.
pub fn focused_own_window(title: &str) -> Option<WindowId> {
    let window = foreground();
    if window.pid != unsafe { GetCurrentProcessId() } || window.handle == 0 {
        return None;
    }
    let mut text = [0u16; 96];
    let len =
        unsafe { GetWindowTextW(window.handle as HWND, text.as_mut_ptr(), text.len() as i32) };
    (len > 0 && String::from_utf16_lossy(&text[..len as usize]) == title).then_some(window)
}

fn start_tray(data: &WorkerData) {
    let commands = data.clone();
    let pause = data.shared.clone();
    let ready = crate::tray::create(
        Rc::new(move |command| match command {
            crate::tray::Command::Open => {
                if let Some(window) = own_window(EDITOR_TITLE) {
                    show_window(window);
                }
                commands.gui.request_repaint();
            }
            crate::tray::Command::Pause => {
                if let Ok(mut state) = commands.shared.lock()
                    && state.session.armed()
                {
                    state.session.pause(Status::Paused);
                }
                commands.gui.request_repaint();
            }
            crate::tray::Command::Quit => {
                if let Some(window) = own_window(EDITOR_TITLE) {
                    // The app closes the same way as with its own close button.
                    unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
                }
            }
        }),
        Rc::new(move || pause.lock().is_ok_and(|state| state.session.armed())),
    );
    if let Ok(mut state) = data.shared.lock() {
        state.tray_ready = ready;
    }
}

fn tick(data: &WorkerData) {
    let Ok(mut state) = data.shared.lock() else {
        return;
    };
    let before = state.session.status;
    let next = state.session.next(foreground(), Instant::now());
    let generation = state.session.generation();
    let changed = state.session.status != before;
    let (armed, status) = (state.session.armed(), state.session.status);
    drop(state);
    crate::tray::sync(armed, status.label());
    if changed {
        data.gui.request_repaint();
    }
    if let Some((slot, button)) = next
        && can_deliver(generation)
    {
        let sent = send(button, generation);
        if let Ok(mut state) = data.shared.lock()
            && state.session.generation() == generation
        {
            if sent {
                state.session.record_sent(slot, Instant::now());
            } else {
                state.session.pause(Status::SendFailed);
            }
            drop(state);
            data.gui.request_repaint();
        }
    }
}

fn can_deliver(generation: u32) -> bool {
    WORKER.with(|worker| {
        worker.borrow().as_ref().is_some_and(|data| {
            data.shared.lock().is_ok_and(|state| {
                state.session.generation() == generation && state.session.in_target(foreground())
            })
        })
    })
}

fn dispatch(button: Button, down: bool, pulse: bool) -> bool {
    WORKER.with(|worker| {
        let borrowed = worker.borrow();
        let Some(data) = borrowed.as_ref() else {
            return false;
        };
        let Ok(mut state) = data.shared.lock() else {
            return false;
        };
        let previous = state.session.status;
        let capturing = state.capture.is_some();
        let blocked = state.handle(button, down, pulse, foreground());
        let changed = previous != state.session.status || capturing != state.capture.is_some();
        drop(state);
        if changed {
            data.gui.request_repaint();
        }
        blocked
    })
}

unsafe extern "system" fn focus_changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    note_focus_change(window as usize);
}

fn note_focus_change(window: usize) {
    WORKER.with(|worker| {
        let borrowed = worker.borrow();
        if let Some(data) = borrowed.as_ref()
            && let Ok(mut state) = data.shared.lock()
        {
            let before = state.session.status;
            state.session.foreground_changed(window);
            let left_editor = state
                .capture
                .is_some_and(|(_, editor)| editor.handle != window);
            if left_editor {
                state.capture = None;
            }
            let changed = before != state.session.status || left_editor;
            drop(state);
            if changed {
                data.gui.request_repaint();
            }
        }
    });
}

/// Input methods such as UniKey resend letters as VK_PACKET with the character in
/// `scanCode`. Map those back to the key that types the character.
fn hook_key(vk: u32, scan: u32) -> Button {
    if vk == u32::from(VK_PACKET)
        && let Ok(unit) = u16::try_from(scan)
    {
        // VkKeyScanW only reads the active keyboard layout.
        let mapped = unsafe { VkKeyScanW(unit) };
        if mapped != -1 {
            return Button::Key((mapped as u16) & 0xFF);
        }
    }
    Button::Key(vk as u16)
}

/// A single typed character as the key that types it on the active layout.
pub fn key_for_text(text: &str) -> Option<Button> {
    let mut units = text.encode_utf16();
    let (Some(unit), None) = (units.next(), units.next()) else {
        return None;
    };
    // VkKeyScanW only reads the active keyboard layout.
    let mapped = unsafe { VkKeyScanW(unit) };
    (mapped != -1).then_some(Button::Key((mapped as u16) & 0xFF))
}

/// The Windows key code for a key press the app window received itself.
pub fn key_for_egui(key: egui::Key) -> Option<Button> {
    use egui::Key as K;
    let letters = [
        K::A,
        K::B,
        K::C,
        K::D,
        K::E,
        K::F,
        K::G,
        K::H,
        K::I,
        K::J,
        K::K,
        K::L,
        K::M,
        K::N,
        K::O,
        K::P,
        K::Q,
        K::R,
        K::S,
        K::T,
        K::U,
        K::V,
        K::W,
        K::X,
        K::Y,
        K::Z,
    ];
    let digits = [
        K::Num0,
        K::Num1,
        K::Num2,
        K::Num3,
        K::Num4,
        K::Num5,
        K::Num6,
        K::Num7,
        K::Num8,
        K::Num9,
    ];
    let functions = [
        K::F1,
        K::F2,
        K::F3,
        K::F4,
        K::F5,
        K::F6,
        K::F7,
        K::F8,
        K::F9,
        K::F10,
        K::F11,
        K::F12,
        K::F13,
        K::F14,
        K::F15,
        K::F16,
        K::F17,
        K::F18,
        K::F19,
        K::F20,
        K::F21,
        K::F22,
        K::F23,
        K::F24,
    ];
    let code = if let Some(index) = letters.iter().position(|k| *k == key) {
        0x41 + index as u16
    } else if let Some(index) = digits.iter().position(|k| *k == key) {
        0x30 + index as u16
    } else if let Some(index) = functions.iter().position(|k| *k == key) {
        0x70 + index as u16
    } else {
        match key {
            K::Space => 0x20,
            K::Tab => 0x09,
            K::Backspace => 0x08,
            K::ArrowLeft => 0x25,
            K::ArrowUp => 0x26,
            K::ArrowRight => 0x27,
            K::ArrowDown => 0x28,
            K::Insert => 0x2D,
            K::Delete => 0x2E,
            K::Home => 0x24,
            K::End => 0x23,
            K::PageUp => 0x21,
            K::PageDown => 0x22,
            _ => return None,
        }
    };
    Some(Button::Key(code))
}

unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // Windows supplies this struct for HC_ACTION.
        let input = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        let down = matches!(message as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if if let Some(generation) = output_generation(input.dwExtraInfo) {
            block_output(down, false, generation, &KEY_RELEASE)
        } else if input.vkCode == u32::from(VK_TAB) && input.flags & LLKHF_ALTDOWN != 0 {
            if down {
                // Stop before Windows switches windows, even if a step is already due.
                note_focus_change(0);
            }
            false
        } else {
            dispatch(hook_key(input.vkCode, input.scanCode), down, false)
        } {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let message = message as u32;
    if code == HC_ACTION as i32 && message != WM_MOUSEMOVE {
        // Windows supplies this struct for HC_ACTION.
        let input = unsafe { &*(data as *const MSLLHOOKSTRUCT) };
        let high = (input.mouseData >> 16) as i16;
        let button = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
            WM_RBUTTONDOWN | WM_RBUTTONUP => 2,
            WM_MBUTTONDOWN | WM_MBUTTONUP => 3,
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                if high == 1 {
                    4
                } else {
                    5
                }
            }
            WM_MOUSEWHEEL => {
                if high > 0 {
                    6
                } else {
                    7
                }
            }
            WM_MOUSEHWHEEL => {
                if high < 0 {
                    8
                } else {
                    9
                }
            }
            _ => 0,
        };
        if button != 0 {
            let down = !matches!(
                message,
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP
            );
            let pulse = button >= 6;
            if if let Some(generation) = output_generation(input.dwExtraInfo) {
                block_output(down, pulse, generation, &MOUSE_RELEASE)
            } else {
                dispatch(Button::Mouse(button), down, pulse)
            } {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, message as usize, data) }
}

fn block_output(
    down: bool,
    pulse: bool,
    generation: u32,
    release: &'static std::thread::LocalKey<RefCell<bool>>,
) -> bool {
    if pulse {
        return !can_deliver(generation);
    }
    if down {
        let allowed = can_deliver(generation);
        release.with(|release| *release.borrow_mut() = allowed);
        return !allowed;
    }
    // A delivered down needs its matching up even during a focus transition.
    release.with(|release| !release.replace(false))
}

fn output_generation(tag: usize) -> Option<u32> {
    (tag & !0xFFFF_FFFF == OUTPUT_PREFIX).then_some(tag as u32)
}

fn send(button: Button, generation: u32) -> bool {
    let tag = OUTPUT_PREFIX | generation as usize;
    match button {
        Button::Key(key) => {
            let scan = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC_EX) };
            let flags = if scan >> 8 == 0xE0 {
                KEYEVENTF_EXTENDEDKEY
            } else {
                0
            };
            let use_scan = scan & 0xFF != 0 && scan >> 8 != 0xE1;
            let (key, scan, flags) = if use_scan {
                (0, (scan & 0xFF) as u16, flags | KEYEVENTF_SCANCODE)
            } else {
                (key, 0, flags)
            };
            let event = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        wScan: scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: tag,
                    },
                },
            };
            send_events(&[event(flags), event(flags | KEYEVENTF_KEYUP)])
        }
        Button::Mouse(button) => {
            let (down, up, data) = match button {
                1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                4 | 5 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, i32::from(button - 3)),
                6 => (MOUSEEVENTF_WHEEL, 0, 120),
                7 => (MOUSEEVENTF_WHEEL, 0, -120),
                8 => (MOUSEEVENTF_HWHEEL, 0, -120),
                9 => (MOUSEEVENTF_HWHEEL, 0, 120),
                _ => return false,
            };
            let event = |flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data as u32,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: tag,
                    },
                },
            };
            if up == 0 {
                send_events(&[event(down)])
            } else {
                send_events(&[event(down), event(up)])
            }
        }
    }
}

fn send_events(events: &[INPUT]) -> bool {
    let accepted = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if accepted == 1 && events.len() == 2 {
        unsafe { SendInput(1, &events[1], size_of::<INPUT>() as i32) };
    }
    accepted as usize == events.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_WINDOW: WindowId = WindowId { handle: 1, pid: 21 };
    const OTHER_WINDOW: WindowId = WindowId { handle: 2, pid: 21 };

    #[test]
    fn editor_clicks_leave_capture_open_for_f9_and_t() {
        for (target, key) in [
            (Capture::Toggle, Button::F9),
            (Capture::Step(0, 0), Button::Key(b'T' as u16)),
            (Capture::Trigger(0), Button::Mouse(4)),
        ] {
            let mut controls = Controls::new(Settings::default());
            if target == Capture::Toggle {
                controls.settings.toggle = Button::Mouse(1);
            }
            controls.capture = Some((target, TEST_WINDOW));

            for mouse in [Button::Mouse(1), Button::Mouse(2), Button::Mouse(3)] {
                assert!(!controls.handle(mouse, true, false, TEST_WINDOW));
                assert!(!controls.handle(mouse, false, false, TEST_WINDOW));
                assert_eq!(controls.capture, Some((target, TEST_WINDOW)));
                assert_eq!(controls.picked, None);
            }

            assert!(controls.handle(key, true, false, TEST_WINDOW));
            assert_eq!(controls.picked, Some((target, key)));
            assert_eq!(controls.capture, None);
        }
    }

    #[test]
    fn letters_typed_through_a_vietnamese_input_method_record_as_their_key() {
        // UniKey and similar tools resend letters as VK_PACKET carrying the character.
        let q = hook_key(u32::from(VK_PACKET), u32::from(b'q'));
        assert_eq!(q, Button::Key(b'Q' as u16));
        let mut controls = Controls::new(Settings::default());
        controls.capture = Some((Capture::Step(0, 0), TEST_WINDOW));
        assert!(controls.handle(q, true, false, TEST_WINDOW));
        assert_eq!(controls.picked, Some((Capture::Step(0, 0), q)));
        assert_eq!(
            hook_key(u32::from(VK_F2), 0x3C),
            Button::Key(VK_F2),
            "ordinary keys keep their code"
        );
    }

    #[test]
    fn txt_trigger_is_scoped_to_the_exact_window_and_enter_cancels_the_rest() {
        let mut controls = Controls::new(Settings::default());
        controls.test = Some(TestScope {
            window: Some(TEST_WINDOW),
            drafts: None,
        });
        controls.session.arm(TEST_WINDOW);
        let trigger = controls.settings.combos[0].trigger;
        assert!(!controls.handle(trigger, true, false, OTHER_WINDOW));
        assert!(!controls.handle(trigger, false, false, OTHER_WINDOW));
        assert!(controls.handle(trigger, true, false, TEST_WINDOW));

        let now = Instant::now();
        assert_eq!(
            controls.session.next(TEST_WINDOW, now),
            Some((0, Button::Key(b'Q' as u16)))
        );
        controls.session.record_sent(0, now);
        assert!(!controls.handle(Button::ENTER, true, false, TEST_WINDOW));
        assert_eq!(controls.session.status, Status::Chat);
        assert_eq!(
            controls
                .session
                .next(TEST_WINDOW, now + std::time::Duration::from_secs(1)),
            None
        );
        let progress = controls.session.progress[0].as_ref().unwrap();
        assert_eq!(progress.sent, 1);
        assert!(progress.canceled);
    }
}
