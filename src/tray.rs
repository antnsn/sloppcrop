//! The icon by the clock and the shortcuts that work in any program, on a thread of their own.

use crate::app::Msg;
use crate::settings::{Hotkey, MODES};
use eframe::egui;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SET_KEYS: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const SHOW: u32 = WM_APP + 3;
const NOTE: u32 = WM_APP + 4;
const QUIT: u32 = WM_APP + 5;
const NEWS: u32 = WM_APP + 6;
/// The person clicked the note by the clock.
const NOTE_CLICKED: u32 = WM_USER + 5;
const CLASS: &str = "SloppCropBackground";

struct Shared {
    hwnd: AtomicIsize,
    keys: Mutex<[Option<Hotkey>; 3]>,
    ok: Mutex<[bool; 3]>,
    /// The new version to tell about.
    news: Mutex<String>,
    ctx: egui::Context,
    tx: Sender<Msg>,
    /// Windows announces a restarted taskbar with this message; the icon must be added again.
    taskbar: u32,
}

impl Shared {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Background;

impl Background {
    /// `demo` keeps a check apart from the copy the person is using.
    pub fn start(ctx: egui::Context, tx: Sender<Msg>, keys: [Option<Hotkey>; 3], demo: bool) -> Self {
        let taskbar = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
        let shared = Shared { hwnd: AtomicIsize::new(0), keys: Mutex::new(keys), ok: Mutex::new([false; 3]), news: Mutex::default(), ctx, tx, taskbar };
        if SHARED.set(shared).is_ok() {
            std::thread::spawn(move || unsafe { run(demo) });
        }
        Self
    }

    fn hwnd(&self) -> Option<HWND> {
        let h = SHARED.get()?.hwnd.load(Ordering::Acquire);
        (h != 0).then_some(h as HWND)
    }

    pub fn set_keys(&self, keys: [Option<Hotkey>; 3]) {
        if let Some(s) = SHARED.get() {
            *s.keys.lock().unwrap() = keys;
        }
        if let Some(h) = self.hwnd() {
            unsafe { PostMessageW(h, SET_KEYS, 0, 0) };
        }
    }

    /// A one-time note by the tray icon saying where the app went.
    pub fn point_out(&self) {
        if let Some(h) = self.hwnd() {
            unsafe { PostMessageW(h, NOTE, 0, 0) };
        }
    }

    /// A note by the tray icon about a new version.
    pub fn announce(&self, version: &str) {
        if let (Some(s), Some(h)) = (SHARED.get(), self.hwnd()) {
            *s.news.lock().unwrap() = version.into();
            unsafe { PostMessageW(h, NEWS, 0, 0) };
        }
    }

    pub fn has_tray(&self) -> bool {
        true
    }

    pub fn stop(&self) {
        if let Some(h) = self.hwnd() {
            unsafe { Shell_NotifyIconW(NIM_DELETE, &tray_data(h)) };
        }
    }
}

/// Whether the app is already running; if so it is told what to do (`show`, `area`, `window`, `full`, `quit`).
pub fn already_running(what: &str) -> bool {
    unsafe {
        // Held until this program ends.
        CreateMutexW(std::ptr::null(), 0, wide("Local\\SloppCropRunning").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let h = FindWindowW(wide(CLASS).as_ptr(), std::ptr::null());
        if h.is_null() {
            return false;
        }
        if let Some(i) = ["area", "window", "full"].iter().position(|w| *w == what) {
            PostMessageW(h, WM_HOTKEY, i + 1, 0);
        } else if what == "quit" {
            PostMessageW(h, QUIT, 0, 0);
        } else if what == "show" {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            AllowSetForegroundWindow(pid);
            PostMessageW(h, SHOW, 0, 0);
        }
        true
    }
}

unsafe fn run(demo: bool) {
    unsafe {
        let class = wide(&format!("{CLASS}{}", if demo { "Demo" } else { "" }));
        let inst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(on_message);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let none = std::ptr::null_mut();
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, none, none, inst, std::ptr::null());
        let Some(s) = SHARED.get() else { return };
        if h.is_null() {
            s.send(Msg::Shortcuts([false; 3]));
            return;
        }
        s.hwnd.store(h as isize, Ordering::Release);
        Shell_NotifyIconW(NIM_ADD, &tray_data(h));
        reserve_keys(h, s);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

fn tray_data(h: HWND) -> NOTIFYICONDATAW {
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = h;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = TRAY;
        let side = GetSystemMetrics(SM_CXSMICON);
        // Number 2 is tray.ico, which the build puts in the program file.
        d.hIcon = LoadImageW(GetModuleHandleW(std::ptr::null()), 2 as _, IMAGE_ICON, side, side, LR_SHARED) as HICON;
        put(&mut d.szTip, "SloppCrop");
        d
    }
}

fn put(to: &mut [u16], text: &str) {
    let last = to.len() - 1;
    for (a, b) in to[..last].iter_mut().zip(text.encode_utf16()) {
        *a = b;
    }
}

unsafe fn reserve_keys(h: HWND, s: &Shared) {
    let keys = *s.keys.lock().unwrap();
    for id in 1..=3 {
        unsafe { UnregisterHotKey(h, id) };
    }
    let ok = std::array::from_fn(|i| {
        keys[i].is_some_and(|k| unsafe { RegisterHotKey(h, i as i32 + 1, k.mods | MOD_NOREPEAT, k.key) != 0 })
    });
    *s.ok.lock().unwrap() = ok;
    s.send(Msg::Shortcuts(ok));
}

unsafe fn tray_menu(h: HWND, s: &Shared) {
    unsafe {
        let menu = CreatePopupMenu();
        let add = |id: usize, text: &str| {
            AppendMenuW(menu, if id == 0 { MF_SEPARATOR } else { MF_STRING }, id, wide(text).as_ptr());
        };
        let (keys, ok) = (*s.keys.lock().unwrap(), *s.ok.lock().unwrap());
        for (i, name) in ["Capture area", "Capture window", "Capture full screen"].into_iter().enumerate() {
            match keys[i].filter(|_| ok[i]) {
                Some(k) => add(i + 1, &format!("{name}\t{}", k.text())),
                None => add(i + 1, name),
            }
        }
        add(0, "");
        add(10, "Open SloppCrop");
        add(11, "Preferences…");
        add(0, "");
        add(12, "Quit");
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // Without this the menu stays when the person clicks elsewhere.
        SetForegroundWindow(h);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, h, std::ptr::null());
        PostMessageW(h, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match picked {
            1..=3 => {
                // Let the menu fade away before the screen is captured.
                std::thread::sleep(std::time::Duration::from_millis(200));
                s.send(Msg::Shortcut(MODES[picked as usize - 1]));
            }
            10 => s.send(Msg::Show),
            11 => s.send(Msg::Preferences),
            12 => s.send(Msg::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn on_message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = SHARED.get() else { return unsafe { DefWindowProcW(h, m, w, l) } };
    unsafe {
        match m {
            WM_HOTKEY if (1..=3).contains(&w) => s.send(Msg::Shortcut(MODES[w - 1])),
            SET_KEYS => reserve_keys(h, s),
            SHOW => s.send(Msg::Show),
            QUIT => s.send(Msg::Quit),
            NOTE => {
                let mut d = tray_data(h);
                d.uFlags |= NIF_INFO;
                put(&mut d.szInfoTitle, "SloppCrop is still running");
                put(&mut d.szInfo, "Click this icon to open it. Right-click for the menu.");
                Shell_NotifyIconW(NIM_MODIFY, &d);
            }
            NEWS => {
                let mut d = tray_data(h);
                d.uFlags |= NIF_INFO;
                put(&mut d.szInfoTitle, &format!("SloppCrop {} is out", s.news.lock().unwrap()));
                put(&mut d.szInfo, "Click here to open SloppCrop, then choose Update at the top.");
                Shell_NotifyIconW(NIM_MODIFY, &d);
            }
            TRAY => match l as u32 {
                WM_LBUTTONUP | NOTE_CLICKED => s.send(Msg::Show),
                WM_RBUTTONUP => tray_menu(h, s),
                _ => {}
            },
            _ if m == s.taskbar => {
                Shell_NotifyIconW(NIM_ADD, &tray_data(h));
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    0
}
