use crate::combo::{Button, Combo, Game, SLOTS, Session, Status, WindowId};
use crate::settings::Settings;
use eframe::egui;
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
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
    /// What the hooks did with recent presses during a TXT test, newest last.
    pub log: VecDeque<String>,
    log_version: u64,
    /// Keys this app just sent, so raw input does not mistake them for presses.
    sent: VecDeque<(Button, Instant)>,
    refusal: &'static str,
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
            log: VecDeque::new(),
            log_version: 0,
            sent: VecDeque::new(),
            refusal: "",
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
            self.refusal = "no combo is ready";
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
        self.refusal = if self.test.is_some() {
            "press it inside the TXT window"
        } else {
            "the active window is not the selected game"
        };
        false
    }

    fn recently_sent(&mut self, button: Button) -> bool {
        while self
            .sent
            .front()
            .is_some_and(|(_, at)| at.elapsed().as_millis() > 300)
        {
            self.sent.pop_front();
        }
        self.sent.iter().any(|(key, _)| *key == button)
    }

    fn note(&mut self, text: String) {
        if self.test.is_some() {
            self.log_version += 1;
            self.log.push_back(text);
            while self.log.len() > 6 {
                self.log.pop_front();
            }
        }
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

        let label = button.label();
        if button == Button::ENTER {
            if self.session.armed() {
                self.session.pause(Status::Chat);
                self.note("Enter: paused for chat".into());
            }
            return false;
        }
        if button == self.settings.toggle {
            if !(pulse || self.held.insert(button)) {
                return false;
            }
            if self.toggle() {
                let state = if self.session.armed() {
                    "armed"
                } else {
                    "paused"
                };
                self.note(format!("{label}: {state}"));
                return self.consume(button, pulse);
            }
            self.note(format!("{label}: not armed, {}", self.refusal));
            return false;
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
        let Some((slot, combo)) = started else {
            if !matches!(button, Button::Mouse(1..=3)) {
                self.note(format!("{label}: not a start button"));
            }
            return false;
        };
        if !(pulse || self.held.insert(button)) {
            return false;
        }
        if !self.session.in_target(active) {
            self.note(format!("{label}: ignored, not armed in this window"));
            return false;
        }
        self.session.trigger(slot, &combo, Instant::now());
        self.note(format!("{label}: Combo {} started", slot + 1));
        // The start button keeps its own action in the game, e.g. R drinks a flask first.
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
    static LOG_SEEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static KEYBOARD_HOOK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static REHOOK_TICKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The last key the keyboard hook handled, so raw input does not handle it twice.
    static HOOK_SAW: std::cell::Cell<Option<(Button, bool, Instant)>> =
        const { std::cell::Cell::new(None) };
    static RAW_WINDOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Two threads: one that only listens to the keyboard and mouse, so Windows never
/// drops its hooks for answering slowly, and one that sends steps and updates the tray.
pub struct InputWorker {
    threads: Vec<(u32, JoinHandle<()>)>,
}

type Teardown = Box<dyn FnOnce()>;

fn spawn_loop(
    name: &str,
    data: WorkerData,
    setup: fn() -> io::Result<Teardown>,
    on_timer: Option<fn(&WorkerData)>,
) -> io::Result<(u32, JoinHandle<()>)> {
    let (started, receive) = mpsc::sync_channel(0);
    let join = thread::Builder::new().name(name.into()).spawn(move || {
        WORKER.with(|worker| *worker.borrow_mut() = Some(data.clone()));
        // Each thread owns its message queue, hooks, timer and windows.
        unsafe {
            let mut message = MSG::default();
            PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
            let teardown = match setup() {
                Ok(teardown) => teardown,
                Err(error) => {
                    let _ = started.send(Err(error));
                    return;
                }
            };
            let timer = if on_timer.is_some() {
                SetTimer(null_mut(), 0, 10, None)
            } else {
                0
            };
            if on_timer.is_some() && timer == 0 {
                let _ = started.send(Err(io::Error::last_os_error()));
                teardown();
                return;
            }
            if started.send(Ok(GetCurrentThreadId())).is_ok() {
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    if let Some(on_timer) = on_timer
                        && message.message == WM_TIMER
                        && message.wParam == timer
                    {
                        on_timer(&data);
                    } else {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
            if timer != 0 {
                KillTimer(null_mut(), timer);
            }
            teardown();
        }
    })?;
    let id = receive.recv().map_err(io::Error::other)??;
    Ok((id, join))
}

fn install_hooks() -> io::Result<Teardown> {
    // The hooks are removed by the returned closure on this same thread.
    unsafe {
        let module = GetModuleHandleW(null());
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
        KEYBOARD_HOOK.set(keyboard as usize);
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
        let error = io::Error::last_os_error();
        listen_raw_keyboard(module);
        let teardown = move || {
            let raw = RAW_WINDOW.replace(0) as HWND;
            if !raw.is_null() {
                DestroyWindow(raw);
            }
            if !focus.is_null() {
                UnhookWinEvent(focus);
            }
            if !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
            }
            let keyboard = KEYBOARD_HOOK.replace(0) as HHOOK;
            if !keyboard.is_null() {
                UnhookWindowsHookEx(keyboard);
            }
        };
        if keyboard.is_null() || mouse.is_null() || focus.is_null() {
            teardown();
            return Err(error);
        }
        Ok(Box::new(teardown))
    }
}

/// A second way to hear the keyboard. On some PCs the low-level keyboard hook never
/// receives keys (other software in the hook chain), while raw input still does.
/// Raw input cannot hold a key back, so the arm/pause key also reaches the game when
/// heard only here.
fn listen_raw_keyboard(module: windows_sys::Win32::Foundation::HMODULE) {
    use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
    let class: Vec<u16> = "PoEComboRawInput".encode_utf16().chain([0]).collect();
    // The window lives on the hook thread and is destroyed with the hooks.
    unsafe {
        let description = WNDCLASSW {
            lpfnWndProc: Some(raw_input_proc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&description);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            module,
            null(),
        );
        if window.is_null() {
            return;
        }
        RAW_WINDOW.set(window as usize);
        let device = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        };
        RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }
}

unsafe extern "system" fn raw_input_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEKEYBOARD,
    };
    if message == WM_INPUT {
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // Windows fills `raw` for the handle it just delivered.
        let read = unsafe {
            GetRawInputData(
                lparam as HRAWINPUT,
                RID_INPUT,
                (&raw mut raw).cast(),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if read != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD {
            // The union holds keyboard data for RIM_TYPEKEYBOARD.
            let keyboard = unsafe { raw.data.keyboard };
            if keyboard.VKey != 0xFF {
                let down = keyboard.Flags & 1 == 0;
                let button = hook_key(u32::from(keyboard.VKey), u32::from(keyboard.MakeCode));
                let seen = HOOK_SAW.get().is_some_and(|(key, pressed, at)| {
                    key == button && pressed == down && at.elapsed().as_millis() < 250
                });
                if !seen {
                    raw_dispatch(button, down);
                }
            }
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Handles a key heard only through raw input. It cannot be held back from the game.
fn raw_dispatch(button: Button, down: bool) {
    WORKER.with(|worker| {
        let borrowed = worker.borrow();
        let Some(data) = borrowed.as_ref() else {
            return;
        };
        let Ok(mut state) = data.shared.lock() else {
            return;
        };
        if state.recently_sent(button) {
            return;
        }
        let previous = state.session.status;
        let capturing = state.capture.is_some();
        // A raw key never reaches the capture dialog through here: the dialog reads its own keys.
        if !capturing {
            state.handle(button, down, false, foreground());
        }
        let changed = previous != state.session.status;
        drop(state);
        if changed {
            data.gui.request_repaint();
        }
    });
}

/// Input methods such as UniKey reinstall their keyboard hook to stay first and may
/// not pass keys on. Reinstalling ours every second keeps it ahead of them.
fn refresh_keyboard_hook(_: &WorkerData) {
    let ticks = REHOOK_TICKS.get() + 1;
    REHOOK_TICKS.set(ticks % 100);
    if ticks < 100 {
        return;
    }
    // Both hooks belong to this thread; the old one is removed only once the new one is in.
    unsafe {
        let fresh = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_hook),
            GetModuleHandleW(null()),
            0,
        );
        if !fresh.is_null() {
            let old = KEYBOARD_HOOK.replace(fresh as usize) as HHOOK;
            if !old.is_null() {
                UnhookWindowsHookEx(old);
            }
        }
    }
}

fn install_runner() -> io::Result<Teardown> {
    WORKER.with(|worker| {
        if let Some(data) = worker.borrow().as_ref() {
            start_tray(data);
        }
    });
    Ok(Box::new(crate::tray::destroy))
}

impl InputWorker {
    pub fn start(shared: Shared, gui: egui::Context) -> io::Result<Self> {
        let data = WorkerData { shared, gui };
        let hooks = spawn_loop(
            "poe-hooks",
            data.clone(),
            install_hooks,
            Some(refresh_keyboard_hook),
        )?;
        let mut worker = Self {
            threads: vec![hooks],
        };
        worker
            .threads
            .push(spawn_loop("poe-runner", data, install_runner, Some(tick))?);
        Ok(worker)
    }
}

impl Drop for InputWorker {
    fn drop(&mut self) {
        for (id, join) in self.threads.drain(..) {
            unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
            let _ = join.join();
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
    let log = (state.log_version != LOG_SEEN.get()).then(|| {
        LOG_SEEN.set(state.log_version);
        state.log.iter().cloned().collect::<Vec<_>>().join("\n")
    });
    drop(state);
    if let Some(log) = log {
        // The TXT window shows these lines; the file lets a tester send them on.
        if let Ok(path) = crate::settings::settings_file() {
            let _ = std::fs::write(path.with_file_name("input-log.txt"), log);
        }
        data.gui.request_repaint();
    }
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
                state.sent.push_back((button, Instant::now()));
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
            K::Backtick => 0xC0,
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
            let button = hook_key(input.vkCode, input.scanCode);
            HOOK_SAW.set(Some((button, down, Instant::now())));
            dispatch(button, down, false)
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
        // Starting a combo never holds the start button back from the window.
        assert!(!controls.handle(trigger, true, false, TEST_WINDOW));
        assert_eq!(controls.session.status, Status::Running);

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
