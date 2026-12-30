//! Everything that talks to the system: reading the screen, finding windows, shortcuts.
//! The Windows part is here; Mac and Linux have files of their own.

use image::RgbaImage;

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PxRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PxRect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn intersect(&self, o: &PxRect) -> PxRect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        PxRect { x, y, w: (r - x).max(0), h: (b - y).max(0) }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Monitor {
    pub full: PxRect,
    pub work: PxRect,
}

#[derive(Clone, Debug)]
pub struct WinInfo {
    pub rect: PxRect,
    pub title: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Area,
    Window,
    Full,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use eframe::egui;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn px(r: RECT) -> PxRect {
        PxRect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    pub fn monitor_at_cursor() -> Monitor {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut mi);
            Monitor { full: px(mi.rcMonitor), work: px(mi.rcWork) }
        }
    }

    /// Copies part of the screen.
    pub fn grab(r: PxRect) -> Result<RgbaImage, String> {
        if r.w <= 0 || r.h <= 0 {
            return Err("There is no screen to capture".into());
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = r.w;
            bi.bmiHeader.biHeight = -r.h; // top row first
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let mut data = None;
            if !bmp.is_null() && !bits.is_null() {
                let old = SelectObject(mem, bmp);
                if BitBlt(mem, 0, 0, r.w, r.h, screen, r.x, r.y, SRCCOPY | CAPTUREBLT) != 0 {
                    GdiFlush();
                    let raw = std::slice::from_raw_parts(bits as *const u8, r.w as usize * r.h as usize * 4);
                    let mut v = vec![0u8; raw.len()];
                    // Blue-green-red-unused to red-green-blue-opaque, in one pass: big screens have millions of these.
                    for (to, c) in v.chunks_exact_mut(4).zip(raw.chunks_exact(4)) {
                        to.copy_from_slice(&[c[2], c[1], c[0], 255]);
                    }
                    data = Some(v);
                }
                SelectObject(mem, old);
                DeleteObject(bmp);
            }
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            data.and_then(|v| RgbaImage::from_raw(r.w as u32, r.h as u32, v))
                .ok_or_else(|| "Windows didn't let the screen be captured".into())
        }
    }

    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l as *mut Vec<HWND>)).push(h) };
        1
    }

    /// Visible windows, front to back.
    fn visible() -> Vec<HWND> {
        let mut v: Vec<HWND> = vec![];
        unsafe {
            EnumWindows(Some(collect), &mut v as *mut _ as LPARAM);
            v.retain(|h| IsWindowVisible(*h) != 0);
        }
        v
    }

    fn is_ours(h: HWND) -> bool {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            pid == GetCurrentProcessId()
        }
    }

    fn title(h: HWND) -> String {
        let mut buf = [0u16; 256];
        // Not GetWindowText: for our own windows that waits until their thread has time to answer.
        let n = unsafe { InternalGetWindowText(h, buf.as_mut_ptr(), 256) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn ours(name: &str) -> Option<HWND> {
        visible().into_iter().find(|h| is_ours(*h) && title(*h) == name)
    }

    /// Other programs' windows on this monitor, front to back, relative to its corner.
    pub fn windows_on(mon: &Monitor) -> Vec<WinInfo> {
        let mut out = vec![];
        for h in visible() {
            unsafe {
                let mut cloaked = 0u32;
                DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as _, 4);
                let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                if is_ours(h) || cloaked != 0 || IsIconic(h) != 0 || style & WS_EX_TRANSPARENT != 0 {
                    continue;
                }
                let name = title(h);
                let mut class = [0u16; 64];
                let n = GetClassNameW(h, class.as_mut_ptr(), 64);
                let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
                if name.is_empty() && class != "Shell_TrayWnd" || class == "Progman" || class == "WorkerW" {
                    continue;
                }
                let mut r: RECT = std::mem::zeroed();
                // The visible frame, without the shadow around it.
                if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, size_of::<RECT>() as u32) != 0 {
                    GetWindowRect(h, &mut r);
                }
                let mut rect = px(r).intersect(&mon.full);
                rect.x -= mon.full.x;
                rect.y -= mon.full.y;
                if rect.w > 30 && rect.h > 30 {
                    out.push(WinInfo { rect, title: if name.is_empty() { "Taskbar".into() } else { name } });
                }
            }
        }
        out
    }

    /// Keeps this app's own windows out of (or back in) screen captures.
    pub fn hide_from_capture(hide: bool) {
        for h in visible().into_iter().filter(|h| is_ours(*h)) {
            unsafe { SetWindowDisplayAffinity(h, if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
        }
    }

    /// Moves one of our windows to exact screen pixels. True once it is there.
    pub fn place(_: &egui::Context, name: &str, to: PxRect, quiet: bool) -> bool {
        let Some(h) = ours(name) else { return false };
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if px(r) == to {
                return true;
            }
            let after = if quiet { HWND_BOTTOM } else { HWND_TOPMOST };
            SetWindowPos(h, after, to.x, to.y, to.w, to.h, SWP_NOACTIVATE);
        }
        false
    }

    /// Whether any of our windows can be seen, and so could end up in a capture.
    pub fn on_screen() -> bool {
        visible().into_iter().any(|h| {
            let mut cloaked = 0u32;
            unsafe {
                DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as _, 4);
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(h, &mut r);
                is_ours(h) && cloaked == 0 && IsIconic(h) == 0 && r.right > r.left && r.bottom > r.top
            }
        })
    }

    /// The picker reaches this many pixels below the display. A window that covers a display exactly
    /// is taken for a full-screen game by the graphics driver, and the screen can go black for a
    /// moment while it changes over.
    pub const PICKER_EXTRA: i32 = 1;

    /// The picker is created hidden, so it can't be looked up among the visible windows.
    fn picker(name: &str) -> Option<HWND> {
        let mut v: Vec<HWND> = vec![];
        unsafe { EnumWindows(Some(collect), &mut v as *mut _ as LPARAM) };
        v.into_iter().find(|h| is_ours(*h) && title(*h) == name)
    }

    /// Puts the picker over the whole display, unseen until `reveal`: Windows would otherwise show it
    /// empty, and fade it in, before there is anything drawn in it. True once it has the right size.
    pub fn cover(_: &egui::Context, name: &str, to: PxRect, quiet: bool) -> bool {
        let Some(h) = picker(name) else { return false };
        let to = PxRect { h: to.h + PICKER_EXTRA, ..to };
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if IsWindowVisible(h) == 0 {
                cloak(h, true);
            }
            let after = if quiet { HWND_BOTTOM } else { HWND_TOPMOST };
            SetWindowPos(h, after, to.x, to.y, to.w, to.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            px(r) == to
        }
    }

    /// Shows the picker, now that the picture is drawn in it.
    pub fn reveal(name: &str) {
        if let Some(h) = picker(name) {
            cloak(h, false);
        }
    }

    /// Waits until Windows has put what was drawn so far together.
    pub fn frame_done() {
        unsafe { DwmFlush() };
    }

    /// Whether the picker window is kept between captures. Making a window this big takes the
    /// graphics driver a good part of a second, which is too long to wait after a shortcut.
    pub const KEEP_PICKER: bool = true;

    /// Gets the hidden picker ready for the next capture. True once it is.
    pub fn prepare_picker(name: &str, to: PxRect) -> bool {
        let Some(h) = picker(name) else { return false };
        let to = PxRect { h: to.h + PICKER_EXTRA, ..to };
        unsafe {
            let on = 1i32;
            DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED as u32, &on as *const _ as _, 4);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if px(r) != to {
                SetWindowPos(h, std::ptr::null_mut(), to.x, to.y, to.w, to.h, SWP_NOACTIVATE | SWP_NOZORDER);
            }
            px(r) == to
        }
    }

    /// Takes the picker away again. Hiding it gives the keyboard back to the program behind it.
    pub fn put_away_picker(name: &str) {
        if let Some(h) = picker(name) {
            cloak(h, true);
            unsafe { ShowWindow(h, SW_HIDE) };
        }
    }

    pub const HIDE_FIRST: bool = false;

    pub fn own_shortcuts() -> bool {
        true
    }

    /// Only Macs ask the person first.
    pub fn may_capture() -> bool {
        true
    }
    pub fn ask_to_capture() {}
    pub fn open_capture_settings() {}
    pub fn start_again() {}

    pub fn system_window_picker() -> Option<Result<RgbaImage, String>> {
        None
    }

    pub fn window_size(_: &egui::Context, name: &str) -> Option<(i32, i32)> {
        ours(name).map(|h| unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            (r.right - r.left, r.bottom - r.top)
        })
    }

    pub fn round_corners(name: &str) {
        if let Some(h) = ours(name) {
            let pref = DWMWCP_ROUND;
            unsafe { DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const _ as _, 4) };
        }
    }

    /// Minimizes one of our windows without taking focus. True if it already was.
    pub fn minimize(_: &egui::Context, name: &str) -> bool {
        let Some(h) = ours(name) else { return false };
        unsafe {
            let was = IsIconic(h) != 0;
            if !was {
                ShowWindow(h, SW_SHOWMINNOACTIVE);
            }
            was
        }
    }

    pub fn focus(name: &str) {
        if let Some(h) = ours(name) {
            unsafe { SetForegroundWindow(h) };
        }
    }

    pub fn is_minimized(_: &egui::Context, name: &str) -> bool {
        ours(name).is_some_and(|h| unsafe { IsIconic(h) != 0 })
    }

    fn cloak(h: HWND, on: bool) {
        let on = on as i32;
        unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, &on as *const _ as _, 4) };
    }

    /// Takes a window off the screen and the taskbar. It stays minimized and invisible rather than
    /// truly hidden, because Windows stops redrawing hidden windows and shortcuts would go unnoticed.
    pub fn hide_in_tray(_: &egui::Context, name: &str) -> bool {
        let Some(h) = ours(name) else { return false };
        unsafe {
            if IsIconic(h) == 0 {
                ShowWindow(h, SW_MINIMIZE); // Gives focus to the next program.
            }
            cloak(h, true);
            // The taskbar only notices the new style when the window goes away and returns.
            ShowWindow(h, SW_HIDE);
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style & !(WS_EX_APPWINDOW as isize) | WS_EX_TOOLWINDOW as isize);
            ShowWindow(h, SW_SHOWMINNOACTIVE);
        }
        true
    }

    /// Brings a window back from the tray, the taskbar or behind others.
    pub fn show_window(_: &egui::Context, name: &str, activate: bool) {
        let Some(h) = ours(name) else { return };
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if style & WS_EX_TOOLWINDOW as isize != 0 {
                ShowWindow(h, SW_HIDE);
                SetWindowLongPtrW(h, GWL_EXSTYLE, style & !(WS_EX_TOOLWINDOW as isize) | WS_EX_APPWINDOW as isize);
                ShowWindow(h, SW_SHOWMINNOACTIVE);
                cloak(h, false);
            }
            if IsIconic(h) != 0 {
                ShowWindow(h, if activate { SW_RESTORE } else { SW_SHOWNOACTIVATE });
            }
            if activate {
                SetForegroundWindow(h);
            }
        }
    }

    fn key_down(key: u32) -> bool {
        // Held now, or tapped since the last look.
        unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8001 != 0 }
    }

    /// The keys held right now, as Windows key numbers.
    pub fn keys_held(_: &egui::Context) -> Vec<u32> {
        [0x1B, 0x10, 0x11, 0x12, 0x5B, 0x5C].into_iter().chain(crate::settings::keys()).filter(|k| key_down(*k)).collect()
    }

    pub fn forget_key_presses() {
        for key in 1..255 {
            unsafe { GetAsyncKeyState(key) };
        }
    }

    /// What a key types on this keyboard.
    pub fn key_letter(key: u32) -> Option<char> {
        let c = unsafe { MapVirtualKeyW(key, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
        char::from_u32(c).filter(|c| !c.is_control())
    }

    pub use crate::tray::{Background, already_running};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub const USER: HKEY = HKEY_CURRENT_USER;
    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_NAME: &str = "SloppCrop";

    /// What Windows runs at sign-in: this program, minimized.
    fn run_command() -> Option<String> {
        Some(format!("\"{}\" --minimized", std::env::current_exe().ok()?.display()))
    }

    /// Whether Windows starts this very program at sign-in. `root` is `USER`, or a private one in tests.
    pub fn starts_with_windows(root: HKEY) -> bool {
        let mut buf = [0u16; 1024];
        let mut len = size_of_val(&buf) as u32;
        let (key, name) = (wide(RUN), wide(RUN_NAME));
        let got = unsafe {
            RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut len)
        };
        let text = String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]);
        got == 0 && Some(text.trim_end_matches('\0')) == run_command().as_deref()
    }

    pub fn set_start_with_windows(root: HKEY, on: bool) -> bool {
        let (key, name) = (wide(RUN), wide(RUN_NAME));
        let Some(command) = run_command() else { return false };
        let command = wide(&command);
        unsafe {
            if on {
                let bytes = size_of_val(command.as_slice()) as u32;
                RegSetKeyValueW(root, key.as_ptr(), name.as_ptr(), REG_SZ, command.as_ptr() as _, bytes) == 0
            } else {
                matches!(RegDeleteKeyValueW(root, key.as_ptr(), name.as_ptr()), 0 | ERROR_FILE_NOT_FOUND)
            }
        }
    }

    pub fn timestamp() -> String {
        unsafe {
            let mut t: SYSTEMTIME = std::mem::zeroed();
            GetLocalTime(&mut t);
            format!(
                "{:04}-{:02}-{:02} at {:02}.{:02}.{:02}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
            )
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod imp;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;

pub use imp::*;
