//! Drives the real screens with made-up mouse and keyboard input, without a window.

use crate::Args;
use crate::annot::{Ann, Kind, export};
use crate::app::{App, write_picture};
use eframe::egui::{self, Color32, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use image::{Rgba, RgbaImage};

struct Rig {
    ctx: egui::Context,
    app: App,
    time: f64,
}

impl Rig {
    fn new(demo: &str) -> Self {
        let ctx = egui::Context::default();
        let app = App::build(&ctx, Args { demo: Some(demo.into()), ..Default::default() });
        let mut r = Self { ctx, app, time: 0.0 };
        r.step(vec![]);
        r.step(vec![]);
        r
    }
    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1160.0, 760.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let _ = self.ctx.run(input, |ctx| app.ui(ctx));
    }
    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.step(vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
        ]);
    }
    /// Positions are picture pixels.
    fn drag(&mut self, a: Pos2, b: Pos2) {
        let v = self.app.current().1.view;
        let (a, b) = (v.to_screen(a), v.to_screen(b));
        self.step(vec![Event::PointerMoved(a)]);
        self.button(a, true);
        self.step(vec![Event::PointerMoved(a + (b - a) * 0.5)]);
        self.step(vec![Event::PointerMoved(b)]);
        self.button(b, false);
        self.step(vec![]);
        self.time += 1.0;
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1160.0, 760.0))),
                time: Some(self.time),
                modifiers,
                events: vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }],
                ..Default::default()
            };
            let app = &mut self.app;
            let _ = self.ctx.run(input, |ctx| app.ui(ctx));
        }
        self.step(vec![]);
    }
    fn anns(&mut self) -> Vec<Ann> {
        self.app.current().0.anns.clone()
    }
    fn clear(&mut self) {
        self.app.current().0.anns.clear();
        self.step(vec![]);
    }
}

fn near(a: Pos2, b: Pos2) -> bool {
    a.distance(b) < 2.5
}

#[test]
fn draws_each_kind_and_undoes() {
    let mut r = Rig::new("editor");
    r.clear();
    let tools = [
        (Key::A, Kind::Arrow),
        (Key::L, Kind::Line),
        (Key::R, Kind::Rect),
        (Key::F, Kind::Fill),
        (Key::O, Kind::Ellipse),
        (Key::P, Kind::Pen),
        (Key::H, Kind::Highlight),
        (Key::N, Kind::Step),
        (Key::B, Kind::Pixelate),
    ];
    for (n, (key, kind)) in tools.iter().enumerate() {
        r.key(*key, Modifiers::NONE);
        let (a, b) = (pos2(100.0 + n as f32 * 150.0, 200.0), pos2(200.0 + n as f32 * 150.0, 500.0));
        r.drag(a, b);
        let all = r.anns();
        assert_eq!(all.len(), n + 1, "{kind:?}");
        assert_eq!(all[n].kind, *kind);
        if !matches!(kind, Kind::Pen | Kind::Step) {
            assert!(near(all[n].a, a) && near(all[n].b, b), "{:?}", all[n]);
        }
    }
    for left in (0..tools.len()).rev() {
        r.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(r.anns().len(), left);
    }
    r.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(r.anns().len(), 1);
}

#[test]
fn moves_reshapes_and_deletes() {
    let mut r = Rig::new("editor");
    r.clear();
    r.key(Key::F, Modifiers::NONE);
    r.drag(pos2(300.0, 300.0), pos2(600.0, 500.0));
    r.key(Key::V, Modifiers::NONE);
    r.drag(pos2(450.0, 400.0), pos2(550.0, 450.0));
    let a = r.anns()[0].clone();
    assert!(near(a.a, pos2(400.0, 350.0)) && near(a.b, pos2(700.0, 550.0)), "{a:?}");
    r.drag(pos2(700.0, 550.0), pos2(900.0, 800.0));
    let a = r.anns()[0].clone();
    assert!(near(a.a, pos2(400.0, 350.0)) && near(a.b, pos2(900.0, 800.0)), "{a:?}");
    r.key(Key::Delete, Modifiers::NONE);
    assert!(r.anns().is_empty());
}

#[test]
fn types_text() {
    let mut r = Rig::new("editor");
    r.clear();
    r.key(Key::T, Modifiers::NONE);
    r.drag(pos2(400.0, 400.0), pos2(400.0, 400.0));
    r.step(vec![]);
    r.step(vec![Event::Text("Fair".into())]);
    // Letters are text here, not tool shortcuts.
    r.key(Key::R, Modifiers::NONE);
    r.drag(pos2(1000.0, 900.0), pos2(1000.0, 900.0));
    let all = r.anns();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].kind, all[0].text.as_str()), (Kind::Text, "Fair"));
}

#[test]
fn crops_and_undoes_the_crop() {
    let mut r = Rig::new("editor");
    r.key(Key::C, Modifiers::NONE);
    r.drag(pos2(200.0, 100.0), pos2(1000.0, 600.0));
    r.key(Key::Enter, Modifiers::NONE);
    let out = r.app.current().0.export();
    assert!(out.width().abs_diff(800) <= 4 && out.height().abs_diff(500) <= 4, "{:?}", out.dimensions());
    // Marks land where they are drawn after a crop too.
    r.key(Key::R, Modifiers::NONE);
    r.drag(pos2(400.0, 300.0), pos2(500.0, 400.0));
    assert!(near(r.anns().last().unwrap().a, pos2(400.0, 300.0)));
    r.key(Key::Z, Modifiers::COMMAND);
    r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(r.app.current().0.export().dimensions(), (1600, 1000));
}

#[test]
fn picks_an_area_and_a_window() {
    let mut r = Rig::new("area");
    // Let go of the ready-made selection first, then drag a new one.
    r.button(pos2(116.0, 76.0), true);
    r.step(vec![Event::PointerMoved(pos2(400.0, 300.0))]);
    r.button(pos2(696.0, 456.0), false);
    r.step(vec![]);
    assert_eq!(r.app.count(), 1);
    assert_eq!(r.app.current().0.export().dimensions(), (800, 500));
    assert_eq!(r.app.would_copy, [(1, (800, 500))], "copied by itself, before any marks");

    let mut r = Rig::new("window");
    r.button(pos2(580.0, 270.0), true);
    r.step(vec![]);
    assert_eq!(r.app.count(), 1);
    assert_eq!(r.app.current().0.export().dimensions(), (1504, 190));
}

#[test]
fn escape_cancels_picking() {
    let mut r = Rig::new("area");
    r.key(Key::Escape, Modifiers::NONE);
    assert_eq!(r.app.count(), 0);
}

#[test]
fn export_paints_exact_colours() {
    let base = RgbaImage::from_fn(200, 120, |x, _| if x % 2 == 0 { Rgba([0, 0, 0, 255]) } else { Rgba([200, 100, 50, 255]) });
    let full = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 120.0));
    let mut fill = Ann::new(Kind::Fill, pos2(20.0, 20.0), Color32::from_rgb(10, 200, 30), 5.0);
    fill.b = pos2(80.0, 80.0);
    let mut mark = Ann::new(Kind::Highlight, pos2(100.0, 20.0), Color32::from_rgb(255, 212, 0), 5.0);
    mark.b = pos2(180.0, 100.0);
    let out = export(&base, &[fill, mark], full);
    assert_eq!(out.get_pixel(50, 50).0, [10, 200, 30, 255]);
    assert_eq!(out.get_pixel(5, 5), base.get_pixel(5, 5));
    // A see-through mark is even all over: no seam where its triangles meet.
    for y in 25..95 {
        for x in (106..174).step_by(2) {
            assert_eq!(out.get_pixel(x, y), out.get_pixel(106, 25), "{x},{y}");
        }
    }
    // Nothing of the hidden pixels is left between the blocks.
    let mut hide = Ann::new(Kind::Pixelate, pos2(0.0, 0.0), Color32::RED, 5.0);
    hide.b = pos2(200.0, 120.0);
    let out = export(&base, &[hide], full);
    assert!(out.pixels().all(|p| p.0[0] > 60 && p.0[0] < 140));
}

#[test]
fn saves_png_and_jpeg() {
    let dir = std::env::temp_dir().join(format!("sloppcrop-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = crate::demo::picture();
    for (name, saved) in [("a.png", "a.png"), ("b.jpg", "b.jpg"), ("c", "c.png"), ("d v1.2", "d v1.2.png")] {
        let path = write_picture(&img, dir.join(name)).unwrap();
        assert_eq!(path, dir.join(saved));
        assert_eq!(image::open(&path).unwrap().to_rgba8().dimensions(), (1600, 1000));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// In a clipboard of its own, so the person's clipboard stays as it is.
#[cfg(windows)]
#[test]
fn copies_the_picture() {
    use windows_sys::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};
    unsafe {
        let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
        assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
    }
    let img = crate::demo::picture();
    crate::app::put_on_clipboard(img.clone()).unwrap();
    let back = arboard::Clipboard::new().unwrap().get_image().unwrap();
    assert_eq!((back.width, back.height), (1600, 1000));
    assert!(back.bytes.as_ref() == img.as_raw().as_slice());
    // By itself after a capture, where the newest of several wins.
    let (tx, rx) = std::sync::mpsc::channel();
    let small = RgbaImage::from_pixel(30, 20, Rgba([9, 8, 7, 255]));
    crate::app::copy_in_background({ let img = img.clone(); move || img }, 1, 0, tx.clone(), egui::Context::default());
    crate::app::copy_in_background(move || small, 2, 0, tx, egui::Context::default());
    let done: Vec<_> = rx.iter().map(|m| matches!(m, crate::app::Msg::Copied { ok: true, .. })).collect();
    assert!(!done.is_empty() && done.iter().all(|ok| *ok));
    let back = arboard::Clipboard::new().unwrap().get_image().unwrap();
    assert_eq!((back.width, back.height), (30, 20));
}

/// Run by hand after changing `packaging/icon-256.png` or `packaging/tray-256.png`: `cargo test write_icon -- --ignored`.
#[test]
#[ignore]
fn write_icon() {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let write = |file: &str, sides: &[u32], draw: fn(u32) -> RgbaImage| {
        let frames: Vec<IcoFrame> = sides
            .iter()
            .map(|s| IcoFrame::as_png(draw(*s).as_raw(), *s, *s, image::ExtendedColorType::Rgba8).unwrap())
            .collect();
        IcoEncoder::new(std::fs::File::create(file).unwrap()).encode_images(&frames).unwrap();
    };
    write("icon.ico", &[16, 20, 24, 32, 40, 48, 64, 128, 256], crate::demo::draw_icon);
    write("tray.ico", &[16, 20, 24, 28, 32, 40, 48, 64], crate::demo::draw_tray_icon);
}

/// In a settings store of its own, so the person's Windows settings stay as they are.
#[cfg(windows)]
#[test]
fn starts_with_windows_when_asked() {
    use crate::win::{set_start_with_windows, starts_with_windows};
    use windows_sys::Win32::System::Registry::{KEY_ALL_ACCESS, RegCloseKey, RegLoadAppKeyW};
    let dir = std::env::temp_dir().join(format!("sloppcrop-store-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file: Vec<u16> = dir.join("store").to_string_lossy().encode_utf16().chain([0]).collect();
    let mut root = std::ptr::null_mut();
    assert_eq!(unsafe { RegLoadAppKeyW(file.as_ptr(), &mut root, KEY_ALL_ACCESS, 0, 0) }, 0);
    assert!(!starts_with_windows(root));
    assert!(set_start_with_windows(root, true) && starts_with_windows(root));
    assert!(set_start_with_windows(root, false) && !starts_with_windows(root));
    assert!(set_start_with_windows(root, false), "turning it off twice is fine");
    unsafe { RegCloseKey(root) };
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chooses_shortcuts() {
    use crate::settings::{ALT, CTRL, Heard, Hotkey, SHIFT, default_keys, listen};
    let mut r = Rig::new("shortcuts");
    let key = Hotkey { mods: CTRL | SHIFT, key: 0x41 };
    // Ctrl, Shift and A held down.
    assert_eq!(r.app.choose(0, &[0x11, 0x10, 0x41]).keys[0], Some(key));
    assert_eq!(key.text(), "Ctrl+Shift+A");
    // The same keys for another capture move there.
    let keys = r.app.choose(2, &[0x11, 0x10, 0x41]).keys;
    assert_eq!((keys[0], keys[2]), (None, Some(key)));
    // Esc and a bare letter change nothing; Print Screen is fine alone.
    assert_eq!(r.app.choose(1, &[0x1B]).keys[1], default_keys()[1]);
    assert_eq!(listen(|k| k == 0x41), Heard::Unsafe);
    assert_eq!(listen(|k| k == 0x12), Heard::Nothing);
    assert_eq!(listen(|k| k == 0x2C), Heard::Keys(Hotkey { mods: 0, key: 0x2C }));
    assert_eq!(default_keys()[0].unwrap(), Hotkey { mods: ALT | SHIFT, key: 0x34 });
    let alt = if cfg!(target_os = "macos") { "Option" } else { "Alt" };
    assert_eq!(default_keys()[0].unwrap().text(), format!("{alt}+Shift+4"));
    r.step(vec![]);
}

#[test]
fn keeps_preferences() {
    use crate::settings::{Hotkey, Settings};
    let dir = std::env::temp_dir().join(format!("sloppcrop-prefs-{}", std::process::id()));
    let file = dir.join("in").join("settings.txt");
    assert_eq!(Settings::load(&file), Settings::default());
    let mut s = Settings { close_to_tray: true, ask_where: false, jpeg: true, folder: dir.join("Bilder æøå = 1"), ..Default::default() };
    s.style = crate::editor::Style { color: crate::theme::SWATCHES[4].0, marker: crate::theme::SWATCHES[3].0, size: 3, text_size: 71.0, face: crate::theme::faces().len() - 1, dim: false, blur: true };
    s.keys = [Some(Hotkey { mods: 0, key: 0x2C }), None, s.keys[2]];
    s.save(&file).unwrap();
    s.save(&file).unwrap();
    assert_eq!(Settings::load(&file), s);
    std::fs::write(&file, "copy_at_once=no").unwrap();
    assert!(Settings::load(&file).copy_at_once, "the old standard choice doesn't count");
    std::fs::write(&file, "copy_new=no").unwrap();
    assert!(!Settings::load(&file).copy_at_once);
    std::fs::write(&file, "key_area=99 1\nkey_full=0 65\ncolor=Plaid\nthickness=99\ntext_size=NaN\nfont=Wingdongs\njpeg=maybe\nnonsense").unwrap();
    assert_eq!(Settings::load(&file), Settings::default());
    let a = crate::app::free_name(&dir, "x", "png");
    std::fs::write(&a, "").unwrap();
    assert_eq!(crate::app::free_name(&dir, "x", "png"), dir.join("x (2).png"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn starts_at_sign_in_when_asked() {
    use crate::win::{set_start_with_windows, starts_with_windows};
    let dir = std::env::temp_dir().join(format!("sloppcrop-home-{}", std::process::id()));
    let root = Some(dir.as_path());
    assert!(!starts_with_windows(root));
    assert!(set_start_with_windows(root, true) && starts_with_windows(root));
    assert!(set_start_with_windows(root, false) && !starts_with_windows(root));
    assert!(set_start_with_windows(root, false), "turning it off twice is fine");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn knows_a_newer_version() {
    use crate::update::{read, take};
    let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // of "abc"
    let answer = |tag: &str, file: &str| format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"x"}},{{"name":"{file}","digest":"sha256:{sum}"}}]}}"#);
    let new = read(&answer("v0.10.0", "SloppCrop-0.10.0-windows-setup.exe"), "0.9.9").unwrap().unwrap();
    assert_eq!((new.version.as_str(), new.sum.as_deref()), ("0.10.0", Some(sum)));
    assert!(new.page().ends_with("/antnsn/sloppcrop/releases/tag/v0.10.0"));
    assert_eq!(read(&answer("v1.2.3", "other.exe"), "1.2.2").unwrap().unwrap().sum, None);
    for same_or_older in ["v1.2.3", "v1.2.2", "v0.9.9"] {
        assert_eq!(read(&answer(same_or_older, "x"), "1.2.3").unwrap(), None);
    }
    for odd in ["v1.2", "1.2.4", "v1.2.4/../../evil", "v1.2.+4", "vnext"] {
        assert!(read(&answer(odd, "x"), "1.2.3").is_err(), "{odd}");
    }
    assert!(read("<html>", "1.2.3").is_err());
    assert_eq!(take(&b"abc"[..], sum).unwrap(), b"abc");
    assert!(take(&b"abd"[..], sum).is_err());
}

#[test]
fn moves_and_restyles_text() {
    let mut r = Rig::new("editor");
    r.clear();
    r.key(Key::T, Modifiers::NONE);
    r.drag(pos2(400.0, 400.0), pos2(400.0, 400.0));
    r.step(vec![Event::Text("Movable".into())]);
    // By its edge, while it is being typed.
    let v = r.app.current().1.view;
    let edge = v.to_screen(pos2(400.0, 400.0)) - vec2(8.0, 0.0);
    let go = |r: &mut Rig, from: Pos2, by: egui::Vec2| {
        r.step(vec![Event::PointerMoved(from)]);
        r.button(from, true);
        r.step(vec![Event::PointerMoved(from + by)]);
        r.button(from + by, false);
        r.step(vec![]);
    };
    go(&mut r, edge, vec2(50.0, 30.0));
    r.key(Key::Escape, Modifiers::NONE);
    let a = r.anns()[0].clone();
    assert!((a.a.x - 400.0 - 50.0 / v.scale).abs() < 3.0, "{a:?}");
    // Afterwards, still with the text tool.
    let inside = a.a + vec2(20.0, 20.0);
    r.time += 1.0;
    r.drag(inside, inside + vec2(200.0, 100.0));
    let b = r.anns()[0].clone();
    assert_eq!(r.anns().len(), 1);
    assert!(near(b.a, a.a + vec2(200.0, 100.0)), "{a:?} {b:?}");
    // Font and size change the selected text, and the picture that comes out.
    let before = r.app.current().0.export();
    let last = crate::theme::faces().len() - 1;
    r.app.restyle_text(last, 90.0);
    let c = r.anns()[0].clone();
    assert_eq!((c.face, c.size, c.text.as_str()), (last, 90.0, "Movable"));
    assert!(before != r.app.current().0.export());
    // A click opens it for changes.
    r.drag(inside + vec2(200.0, 100.0), inside + vec2(200.0, 100.0));
    r.step(vec![Event::Text("!".into())]);
    r.key(Key::Escape, Modifiers::NONE);
    assert_eq!(r.anns()[0].text.len(), 8);
    assert_eq!(r.anns()[0].face, last);
}

#[test]
fn highlights_by_dimming_the_rest() {
    let base = RgbaImage::from_pixel(100, 60, Rgba([200, 200, 200, 255]));
    let full = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 60.0));
    let lit = |x0: f32, x1: f32| {
        let mut a = Ann::new(Kind::Highlight, pos2(x0, 10.0), Color32::YELLOW, 5.0);
        a.b = pos2(x1, 50.0);
        a.dim = true;
        a
    };
    let mut over = Ann::new(Kind::Fill, pos2(80.0, 20.0), Color32::from_rgb(10, 200, 30), 5.0);
    over.b = pos2(95.0, 40.0);
    // Two that overlap, and a mark outside them.
    let out = export(&base, &[over, lit(10.0, 40.0), lit(30.0, 60.0)], full);
    let at = |x, y| out.get_pixel(x, y).0;
    for x in [12, 35, 58] {
        assert_eq!(at(x, 30), [200, 200, 200, 255], "bright at {x}");
    }
    let dark = at(5, 5);
    assert!(dark[0] < 100 && dark[3] == 255);
    for (x, y) in [(70, 30), (35, 5), (35, 55), (99, 59)] {
        assert_eq!(at(x, y), dark, "evenly dark at {x},{y}");
    }
    assert_eq!(at(88, 30), [10, 200, 30, 255], "marks are not dimmed");
}

#[test]
fn blurs_without_edges() {
    // Fine stripes, and a red half that must bleed softly into the green one.
    let base = RgbaImage::from_fn(200, 120, |x, y| {
        let on = if (x / 2 + y / 2) % 2 == 0 { 255 } else { 0 };
        if x < 100 { Rgba([on, 0, 0, 255]) } else { Rgba([0, on, 0, 255]) }
    });
    let mut a = Ann::new(Kind::Pixelate, pos2(20.0, 20.0), Color32::RED, 8.0);
    a.b = pos2(180.0, 100.0);
    a.blur = true;
    let out = export(&base, &[a], Rect::from_min_size(Pos2::ZERO, vec2(200.0, 120.0)));
    for (x, y) in [(10, 10), (190, 60), (100, 110), (19, 19), (180, 100)] {
        assert_eq!(out.get_pixel(x, y), base.get_pixel(x, y), "untouched outside, {x},{y}");
    }
    for y in 20..100 {
        for x in 21..180 {
            let (p, q) = (out.get_pixel(x - 1, y).0, out.get_pixel(x, y).0);
            assert!((0..3).all(|c| p[c].abs_diff(q[c]) <= 12), "a hard edge at {x},{y}: {p:?} {q:?}");
        }
    }
    let (l, r) = (out.get_pixel(30, 60).0, out.get_pixel(170, 60).0);
    assert!(l[0] > 90 && l[1] < 10 && r[1] > 90 && r[0] < 10, "{l:?} {r:?}");
}

#[test]
fn stacks_previews() {
    let mut r = Rig::new("cards");
    assert_eq!(r.app.previews(), [1, 2, 3]);
    // The close button of the one in a slot, counted from the bottom.
    let close = |slot: f32| pos2(259.0, 760.0 - 20.0 - 212.0 - slot * 222.0 + 25.0);
    let click = |r: &mut Rig, at: Pos2| {
        r.step(vec![Event::PointerMoved(at)]);
        r.button(at, true);
        r.button(at, false);
        r.step(vec![]);
        r.time += 1.0;
    };
    click(&mut r, close(1.0));
    assert_eq!(r.app.previews(), [1, 3], "the middle one is gone");
    // The oldest has moved down into its place.
    click(&mut r, close(1.0));
    assert_eq!(r.app.previews(), [3]);
    click(&mut r, close(0.0));
    assert!(r.app.previews().is_empty());
    assert_eq!(r.app.count(), 3, "the pictures themselves are kept");
}

#[test]
fn copies_again_after_changes() {
    let mut r = Rig::new("editor");
    let wait = |r: &mut Rig| (0..10).for_each(|_| r.step(vec![]));
    wait(&mut r);
    assert!(r.app.would_copy.is_empty(), "nothing changed yet");
    r.key(Key::A, Modifiers::NONE);
    r.drag(pos2(200.0, 200.0), pos2(500.0, 400.0));
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 1, "once for one arrow");
    // Not in the middle of a drag, however long it takes.
    let v = r.app.current().1.view;
    r.button(v.to_screen(pos2(300.0, 600.0)), true);
    r.step(vec![Event::PointerMoved(v.to_screen(pos2(600.0, 700.0)))]);
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 1);
    r.button(v.to_screen(pos2(600.0, 700.0)), false);
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 2);
    // Nor while typing, but when it is done.
    r.key(Key::T, Modifiers::NONE);
    r.drag(pos2(300.0, 850.0), pos2(300.0, 850.0));
    r.step(vec![Event::Text("Hi".into())]);
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 2);
    r.key(Key::Escape, Modifiers::NONE);
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 3);
    r.key(Key::Z, Modifiers::COMMAND);
    wait(&mut r);
    assert_eq!(r.app.would_copy.len(), 4, "taking it back is a change too");
    // A crop changes what is copied.
    r.key(Key::C, Modifiers::NONE);
    r.drag(pos2(200.0, 100.0), pos2(1000.0, 600.0));
    r.key(Key::Enter, Modifiers::NONE);
    wait(&mut r);
    let (_, (w, h)) = r.app.would_copy[4];
    assert!(w.abs_diff(800) <= 4 && h.abs_diff(500) <= 4);
}

#[test]
fn closes_pictures_from_the_row() {
    let mut r = Rig::new("editor");
    let at = |n: f32| pos2(12.0 + n * 112.0 + 90.0, 760.0 - 8.0 - 66.0 + 14.0);
    let click = |r: &mut Rig, at: Pos2| {
        r.step(vec![Event::PointerMoved(at)]);
        r.step(vec![]);
        r.button(at, true);
        r.button(at, false);
        r.step(vec![]);
        r.time += 1.0;
    };
    let back = |r: &mut Rig| r.key(Key::T, Modifiers::COMMAND | Modifiers::SHIFT);
    let marks = r.anns().len();
    assert!(marks > 0 && r.app.count() == 2);
    // Another one than the one being edited: that one stays open.
    click(&mut r, at(0.0));
    assert_eq!((r.app.count(), r.anns().len()), (1, marks));
    back(&mut r);
    assert_eq!((r.app.count(), r.anns().len()), (2, 0), "back in its place and open");
    // The one being edited: its neighbour takes over, and the marks survive.
    click(&mut r, at(1.0) - vec2(50.0, -30.0));
    assert_eq!((r.app.count(), r.anns().len()), (2, marks), "a click beside the cross only opens");
    click(&mut r, at(1.0));
    assert_eq!((r.app.count(), r.anns().len()), (1, 0));
    // Down to none, which is the start screen.
    click(&mut r, at(0.0));
    assert_eq!(r.app.count(), 0);
    back(&mut r);
    assert_eq!(r.app.count(), 1);
    back(&mut r);
    assert_eq!(r.app.count(), 1, "only the last one is kept");
}
