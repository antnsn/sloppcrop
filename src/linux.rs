//! Linux: the screen, windows, shortcuts and tray icon.
//! On X11 everything goes through the X server. Wayland only lets the desktop itself take pictures
//! and hand out shortcuts, so there the desktop is asked for each picture.

use super::*;
pub use crate::unix::*;

use crate::app::Msg;
use crate::settings::{self, Hotkey, MODES};
use eframe::egui;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

/// How far the picker reaches below the display, in pixels.
pub const PICKER_EXTRA: i32 = 0;

/// X has no way to leave a window out of a picture, so ours is hidden first.
/// Our windows are always taken away first here, see `HIDE_FIRST`.
pub fn on_screen() -> bool {
    true
}

pub fn reveal(_: &str) {}

pub fn frame_done() {}

pub const KEEP_PICKER: bool = false;

pub fn prepare_picker(_: &str, _: PxRect) -> bool {
    true
}

pub fn put_away_picker(_: &str) {}

pub const HIDE_FIRST: bool = true;

type X = (RustConnection, u32);

fn connect() -> Option<X> {
    let (c, n) = x11rb::connect(None).ok()?;
    let root = c.setup().roots.get(n)?.root;
    Some((c, root))
}

fn x() -> Option<&'static X> {
    static CONN: OnceLock<Option<X>> = OnceLock::new();
    CONN.get_or_init(connect).as_ref()
}

fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// Whether the app can reserve shortcuts itself.
pub fn own_shortcuts() -> bool {
    !wayland()
}

/// Only Macs ask the person first.
pub fn may_capture() -> bool {
    true
}
pub fn ask_to_capture() {}
pub fn open_capture_settings() {}
pub fn start_again() {}

/// The desktop's own window picker, where there is no other way to find windows.
pub fn system_window_picker() -> Option<Result<RgbaImage, String>> {
    wayland().then(|| ask_desktop(true))
}

fn numbers(c: &RustConnection, w: Window, name: &str) -> Vec<u32> {
    let read = || {
        let atom = c.intern_atom(true, name.as_bytes()).ok()?.reply().ok()?.atom;
        let p = c.get_property(false, w, atom, AtomEnum::ANY, 0, 4096).ok()?.reply().ok()?;
        Some(p.value32()?.collect())
    };
    read().unwrap_or_default()
}

pub fn monitor_at_cursor() -> Monitor {
    let find = || {
        let (c, root) = x()?;
        let p = c.query_pointer(*root).ok()?.reply().ok()?;
        let all = c.randr_get_monitors(*root, true).ok()?.reply().ok()?.monitors;
        let rects: Vec<PxRect> = all.iter().map(|m| PxRect { x: m.x.into(), y: m.y.into(), w: m.width.into(), h: m.height.into() }).collect();
        let full = *rects.iter().find(|r| r.contains(p.root_x.into(), p.root_y.into())).or(rects.first())?;
        let work = match numbers(c, *root, "_NET_WORKAREA")[..] {
            [x, y, w, h, ..] => full.intersect(&PxRect { x: x as i32, y: y as i32, w: w as i32, h: h as i32 }),
            _ => full,
        };
        Some(Monitor { full, work: if work.w > 0 && work.h > 0 { work } else { full } })
    };
    find().unwrap_or_default()
}

pub fn grab(r: PxRect) -> Result<RgbaImage, String> {
    if wayland() {
        let all = ask_desktop(false)?;
        // The desktop hands over every display in one picture.
        let size = x().and_then(|(c, root)| c.get_geometry(*root).ok()?.reply().ok());
        let Some(g) = size.filter(|g| r.w > 0 && g.width > 0) else { return Ok(all) };
        let (kx, ky) = (all.width() as f32 / g.width as f32, all.height() as f32 / g.height as f32);
        let cut = [r.x as f32 * kx, r.y as f32 * ky, r.w as f32 * kx, r.h as f32 * ky].map(|v| v.round().max(0.0) as u32);
        return Ok(image::imageops::crop_imm(&all, cut[0], cut[1], cut[2], cut[3]).to_image());
    }
    let (c, root) = x().ok_or("There is no screen to capture")?;
    let img = c
        .get_image(ImageFormat::Z_PIXMAP, *root, r.x as i16, r.y as i16, r.w as u16, r.h as u16, !0)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|_| "The screen couldn't be captured".to_owned())?;
    let mut data = img.data;
    if data.len() != r.w as usize * r.h as usize * 4 {
        return Err("This display uses a colour format that isn't supported".into());
    }
    data.chunks_exact_mut(4).for_each(|p| {
        p.swap(0, 2);
        p[3] = 255;
    });
    RgbaImage::from_raw(r.w as u32, r.h as u32, data).ok_or_else(|| "The screen couldn't be captured".into())
}

fn ask_desktop(pick: bool) -> Result<RgbaImage, String> {
    use ashpd::desktop::screenshot::Screenshot;
    let path = pollster::block_on(async {
        let r = Screenshot::request().interactive(pick).modal(false).send().await?.response()?;
        Ok::<_, ashpd::Error>(r.uri().to_file_path())
    })
    .map_err(|_| "The desktop didn't allow a screenshot".to_owned())?
    .map_err(|_| "The desktop's picture couldn't be read".to_owned())?;
    let img = image::open(&path).map(|i| i.to_rgba8()).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(path); // It was made for this app only.
    img
}

/// Other programs' windows on this monitor, front to back, relative to its corner.
pub fn windows_on(mon: &Monitor) -> Vec<WinInfo> {
    let Some((c, root)) = x() else { return vec![] };
    let hidden = c.intern_atom(true, b"_NET_WM_STATE_HIDDEN").ok().and_then(|a| a.reply().ok()).map_or(0, |a| a.atom);
    let mut all = numbers(c, *root, "_NET_CLIENT_LIST_STACKING");
    all.reverse();
    let look = |w: u32| {
        if numbers(c, w, "_NET_WM_PID").first() == Some(&std::process::id()) || numbers(c, w, "_NET_WM_STATE").contains(&hidden) {
            return None;
        }
        let g = c.get_geometry(w).ok()?.reply().ok()?;
        let at = c.translate_coordinates(w, *root, 0, 0).ok()?.reply().ok()?;
        let mut r = PxRect { x: at.dst_x.into(), y: at.dst_y.into(), w: g.width.into(), h: g.height.into() };
        if let [left, right, top, bottom] = numbers(c, w, "_NET_FRAME_EXTENTS")[..] {
            r = PxRect { x: r.x - left as i32, y: r.y - top as i32, w: r.w + (left + right) as i32, h: r.h + (top + bottom) as i32 };
        }
        let mut rect = r.intersect(&mon.full);
        rect.x -= mon.full.x;
        rect.y -= mon.full.y;
        let name = c.intern_atom(true, b"_NET_WM_NAME").ok()?.reply().ok()?.atom;
        let title = c.get_property(false, w, name, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?.value;
        (rect.w > 30 && rect.h > 30).then(|| WinInfo { rect, title: String::from_utf8_lossy(&title).into_owned() })
    };
    all.into_iter().filter_map(look).collect()
}

pub fn hide_from_capture(_: bool) {}

/// The full-screen picker is already asked to be full screen when it opens.
pub fn cover(_: &egui::Context, _: &str, _: PxRect, _: bool) -> bool {
    true
}

struct Tray {
    ctx: egui::Context,
    tx: Sender<Msg>,
}

impl Tray {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "sloppcrop".into()
    }
    fn title(&self) -> String {
        "SloppCrop".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [24, 48]
            .map(|side| {
                let mut data = crate::demo::draw_tray_icon(side).into_raw();
                data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1)); // Alpha comes first here.
                ksni::Icon { width: side as i32, height: side as i32, data }
            })
            .into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.send(Msg::Show);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let item = |label: &str, make: fn() -> Msg| {
            StandardItem { label: label.into(), activate: Box::new(move |t: &mut Self| t.send(make())), ..Default::default() }.into()
        };
        vec![
            item("Capture area", || Msg::Shortcut(Mode::Area)),
            item("Capture window", || Msg::Shortcut(Mode::Window)),
            item("Capture full screen", || Msg::Shortcut(Mode::Full)),
            ksni::MenuItem::Separator,
            item("Open SloppCrop", || Msg::Show),
            item("Preferences…", || Msg::Preferences),
            ksni::MenuItem::Separator,
            item("Quit", || Msg::Quit),
        ]
    }
}

pub struct Background {
    keys: Sender<[Option<Hotkey>; 3]>,
    tray: Option<ksni::blocking::Handle<Tray>>,
}

impl Background {
    pub fn start(ctx: egui::Context, tx: Sender<Msg>, keys: [Option<Hotkey>; 3], demo: bool) -> Self {
        use ksni::blocking::TrayMethods;
        if !demo {
            listen_for_copies(ctx.clone(), tx.clone());
        }
        // Some desktops have no tray; then the app stays an ordinary window.
        let tray = Tray { ctx: ctx.clone(), tx: tx.clone() }.spawn().ok();
        let (send, get) = channel();
        let _ = send.send(keys);
        std::thread::spawn(move || shortcuts(ctx, tx, get));
        Self { keys: send, tray }
    }

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn set_keys(&self, keys: [Option<Hotkey>; 3]) {
        let _ = self.keys.send(keys);
    }

    pub fn point_out(&self) {}

    pub fn announce(&self, _: &str) {}

    pub fn stop(&self) {
        if let Some(t) = &self.tray {
            t.shutdown();
        }
    }
}

/// Reserves the shortcuts with the X server and waits for them.
fn shortcuts(ctx: egui::Context, tx: Sender<Msg>, wanted: Receiver<[Option<Hotkey>; 3]>) {
    let send = |m| {
        let _ = tx.send(m);
        ctx.request_repaint();
    };
    let conn = own_shortcuts().then(connect).flatten();
    let Some((c, root)) = conn else {
        while wanted.recv().is_ok() {
            send(Msg::Shortcuts([false; 3]));
        }
        return;
    };
    // Caps Lock and Num Lock count as modifiers, so each shortcut is reserved with and without them.
    let locks = [ModMask::from(0u16), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2].map(u16::from);
    let mut held: Vec<(usize, u8, u16)> = vec![];
    loop {
        match wanted.try_recv() {
            Ok(keys) => {
                for (_, code, mods) in held.drain(..) {
                    locks.iter().for_each(|l| {
                        let _ = c.ungrab_key(code, root, ModMask::from(mods | l));
                    });
                }
                let mut ok = [false; 3];
                for (i, k) in keys.iter().enumerate() {
                    let Some((code, mods)) = k.and_then(|k| Some((key_code(&c, k.key)?, x_mods(k.mods)))) else { continue };
                    ok[i] = locks.iter().all(|l| {
                        let ask = c.grab_key(false, root, ModMask::from(mods | l), code, GrabMode::ASYNC, GrabMode::ASYNC);
                        ask.is_ok_and(|a| a.check().is_ok())
                    });
                    held.push((i, code, mods));
                }
                send(Msg::Shortcuts(ok));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            Err(_) => {}
        }
        let _ = c.flush();
        while let Ok(Some(e)) = c.poll_for_event() {
            if let Event::KeyPress(k) = e {
                let mods = u16::from(k.state) & 0b1101 | u16::from(k.state) & u16::from(ModMask::M4);
                if let Some(h) = held.iter().find(|h| h.1 == k.detail && h.2 == mods) {
                    send(Msg::Shortcut(MODES[h.0]));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn x_mods(mods: u32) -> u16 {
    let one = |m| match m {
        settings::CTRL => ModMask::CONTROL,
        settings::ALT => ModMask::M1,
        settings::SHIFT => ModMask::SHIFT,
        _ => ModMask::M4,
    };
    modifiers(mods).fold(0, |all, m| all | u16::from(one(m)))
}

/// The key on this keyboard that types what a Windows key number stands for.
fn key_code(c: &RustConnection, key: u32) -> Option<u8> {
    let sym = match key {
        0x41..=0x5A => key + 0x20,
        0x20 | 0x30..=0x39 => key,
        0x13 => 0xFF13,
        0x91 => 0xFF14,
        0x21 => 0xFF55,
        0x22 => 0xFF56,
        0x23 => 0xFF57,
        0x24 => 0xFF50,
        0x25..=0x28 => 0xFF51 + key - 0x25,
        0x2C => 0xFF61,
        0x2D => 0xFF63,
        0x2E => 0xFFFF,
        0x60..=0x69 => 0xFFB0 + key - 0x60,
        0x6A..=0x6F => 0xFFAA + key - 0x6A,
        0x70..=0x87 => 0xFFBE + key - 0x70,
        _ => key_letter(key)? as u32,
    };
    let (min, max) = (c.setup().min_keycode, c.setup().max_keycode);
    let map = c.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    let at = map.keysyms.chunks(per).position(|k| k.iter().take(2).any(|s| *s == sym))?;
    Some(min + at as u8)
}
