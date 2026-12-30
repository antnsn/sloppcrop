//! The windows and what happens between them: start, capture, preview, mark up, copy and save.

mod access;
mod menus;
mod prefs;

use crate::Args;
use crate::demo;
use crate::editor::{Doc, Editor, screen_texture, texture};
use crate::overlay::{Overlay, Pick};
use crate::settings::{MODES, Settings};
use crate::theme::{self, ACCENT, BAR, CANVAS, EDGE, Icon, MUTED, RAISED, TEXT, WARN, icon_button};
use crate::update::{self, Found};
use crate::win::{self, Mode, Monitor, PxRect};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Event, FontId, Frame, Key, Layout, Margin, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui,
    ViewportBuilder, ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use prefs::Tab;

pub const TITLE: &str = "SloppCrop";
const OVERLAY: &str = "SloppCrop – select";
const CARD: &str = "SloppCrop – preview";
/// Older pictures are let go beyond this many.
const KEEP: usize = 12;
const SAVE_FIRST: &str = "Copy or save your marked-up pictures first, then update";
/// Seconds without changes before a picture is copied again.
const EDIT_PAUSE: f64 = 0.25;
const CARD_SIZE: egui::Vec2 = vec2(264.0, 212.0);
/// Screen pixels from the corner, and between two of them.
const CARD_EDGE: i32 = 24;
const CARD_GAP: i32 = 12;

pub enum Msg {
    Shortcut(Mode),
    /// Which shortcuts Windows let us have.
    Shortcuts([bool; 3]),
    Show,
    Preferences,
    Quit,
    Folder(Option<PathBuf>),
    /// A new screenshot went to the clipboard by itself, or couldn't.
    /// `version`: how many changes it had.
    Copied { doc: u64, version: u64, ok: bool },
    Checked { asked: bool, result: Result<Option<Found>, String> },
    Downloaded(Result<PathBuf, String>),
    Saved { doc: u64, result: Result<PathBuf, String> },
    SaveCancelled,
}

enum Phase {
    Idle,
    /// Our windows were just made invisible to captures; give Windows a moment to redraw.
    Waiting { mode: Mode, mon: Monitor, until: Instant },
    Picking(Box<Overlay>),
}

struct Card {
    id: u64,
    /// Frames since it was put in its place.
    frames: u32,
    /// Counted from the corner up.
    slot: usize,
}

impl Card {
    fn new(id: u64) -> Self {
        Self { id, frames: 0, slot: 0 }
    }
}

struct Entry {
    id: u64,
    doc: Doc,
}

pub struct App {
    entries: Vec<Entry>,
    current: usize,
    /// The picture closed last and where it was, in case that was a slip.
    closed: Option<(usize, Entry)>,
    next_id: u64,
    editor: Editor,
    phase: Phase,
    /// The capture came from a shortcut, so the person is busy in another program.
    from_shortcut: bool,
    /// The small previews in the corner, oldest first.
    cards: Vec<Card>,
    /// Where they are: the display of the last capture.
    cards_on: PxRect,
    /// How tall one is, in screen pixels.
    card_height: i32,
    /// The newest screenshot that was copied by itself.
    copied: Option<u64>,
    /// When the changes made last count as finished.
    edit_done: f64,
    #[cfg(test)]
    pub would_copy: Vec<(u64, (u32, u32))>,
    settings: Settings,
    /// Which shortcuts Windows let us have.
    keys_ok: [bool; 3],
    background: Option<win::Background>,
    in_tray: bool,
    prefs: Option<Tab>,
    /// The shortcut being chosen in Preferences.
    recording: Option<usize>,
    record_note: &'static str,
    help: bool,
    toast: Option<(String, Instant)>,
    saving: bool,
    confirm_close: bool,
    access: access::Access,
    closing: bool,
    autostart: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    args: Args,
    frame: u32,
    started: Instant,
    ctx: egui::Context,
    /// Our window was taken off the screen for a capture and should come back.
    put_back: bool,
    /// Where the picker window waits, hidden, for the next capture.
    picker_at: Option<PxRect>,
    picker_ready: bool,
    /// A newer version, once one is found.
    found: Option<Found>,
    downloading: bool,
    look_for_updates: Arc<AtomicBool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        let mut app = Self::build(&cc.egui_ctx, args);
        if (app.args.shot.is_none() && app.args.demo.is_none()) || app.live() {
            let demo = app.live();
            if let Some(mode) = app.args.capture.take() {
                app.begin(mode, true);
            }
            app.background = Some(win::Background::start(cc.egui_ctx.clone(), app.tx.clone(), app.settings.keys, demo));
            if !demo {
                app.look_for_updates.store(app.settings.look_for_updates, Ordering::Relaxed);
                update::watch(app.look_for_updates.clone(), app.tx.clone(), cc.egui_ctx.clone());
            }
        }
        app
    }

    /// Without shortcuts, so tests can use it too.
    pub fn build(ctx: &egui::Context, args: Args) -> Self {
        theme::apply(ctx);
        let (tx, rx) = channel();
        let mut app = Self {
            entries: vec![],
            current: 0,
            closed: None,
            next_id: 1,
            editor: Editor::default(),
            phase: Phase::Idle,
            from_shortcut: false,
            cards: vec![],
            cards_on: PxRect::default(),
            card_height: 0,
            copied: None,
            edit_done: 0.0,
            #[cfg(test)]
            would_copy: vec![],
            settings: args.settings.as_deref().map(Settings::load).unwrap_or_default(),
            keys_ok: [true; 3],
            background: None,
            in_tray: false,
            prefs: None,
            recording: None,
            record_note: "",
            help: false,
            toast: None,
            saving: false,
            confirm_close: false,
            access: access::Access::Quiet,
            closing: false,
            autostart: win::starts_with_windows(win::USER),
            tx,
            rx,
            args,
            frame: 0,
            started: Instant::now(),
            ctx: ctx.clone(),
            put_back: false,
            picker_at: None,
            picker_ready: false,
            found: None,
            downloading: false,
            look_for_updates: Arc::default(),
        };
        app.editor.style = app.settings.style.clone();
        app.start_demo(ctx);
        // Right away, and not first when a screenshot is needed.
        app.may_capture();
        app
    }

    fn start_demo(&mut self, ctx: &egui::Context) {
        let Some(name) = self.args.demo.clone() else { return };
        match name.as_str() {
            "area" | "window" => {
                let img = demo::picture();
                let mode = if name == "area" { Mode::Area } else { Mode::Window };
                let rect = PxRect { x: 48, y: 270, w: 1504, h: 190 };
                self.phase = Phase::Picking(Box::new(Overlay {
                    mode,
                    tex: texture(ctx, &img),
                    img,
                    mon: Monitor::default(),
                    wins: vec![win::WinInfo { rect, title: "Tomatoes".into() }],
                    start: (mode == Mode::Area).then_some(pos2(300.0, 200.0)),
                    placed: true,
                    demo_pos: Some(pos2(820.0, 420.0)),
                    unseen: 0,
                }));
            }
            "live" => {}
            "help" => self.help = true,
            "access" => self.access = access::Access::Explain,
            "asked" => self.access = access::Access::Asked,
            "preferences" => self.prefs = Some(Tab::General),
            "saving" => self.prefs = Some(Tab::Saving),
            "shortcuts" => {
                self.prefs = Some(Tab::Shortcuts);
                self.keys_ok[0] = false;
            }
            "taken" => self.keys_ok[0] = false,
            _ => {
                self.add(ctx, demo::picture());
                self.add(ctx, demo::picture());
                self.entries[self.current].doc.anns = demo::marks();
                if name == "dim" || name == "blur" {
                    let anns = &mut self.entries[self.current].doc.anns;
                    anns[0].blur = true;
                    anns[1].dim = true;
                    anns[1].b = pos2(700.0, 450.0);
                    anns.iter_mut().for_each(|a| a.face = 5);
                    use crate::annot::Kind;
                    self.editor.tool = crate::editor::Tool::Draw(if name == "dim" { Kind::Text } else { Kind::Pixelate });
                }
                if name == "card" {
                    self.cards.push(Card::new(self.entries[self.current].id));
                } else if name == "cards" {
                    self.add(ctx, demo::picture());
                    self.cards = self.entries.iter().map(|e| Card::new(e.id)).collect();
                }
            }
        }
    }

    /// Checks must not get in the way of what the person is doing.
    fn quiet(&self) -> bool {
        self.args.shot.is_some()
    }

    /// The real capture steps, kept behind other windows: waits for a shortcut, then runs for a while.
    fn live(&self) -> bool {
        self.args.demo.as_deref() == Some("live")
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn begin(&mut self, mode: Mode, from_shortcut: bool) {
        if !matches!(self.phase, Phase::Idle) {
            return;
        }
        if !self.may_capture() {
            self.close_prefs();
            self.help = false;
            self.show();
            return;
        }
        if let Some(e) = self.entries.get_mut(self.current) {
            self.editor.settle(&mut e.doc);
        }
        self.from_shortcut = from_shortcut;
        if win::HIDE_FIRST {
            // The previews go too, and come back afterwards: see `show_cards`.
            if !self.in_tray {
                win::hide_in_tray(&self.ctx, TITLE);
                self.put_back = true;
            }
        }
        let wait = if win::HIDE_FIRST {
            350
        } else if !cfg!(windows) {
            140
        } else if win::on_screen() {
            50
        } else {
            0
        };
        win::hide_from_capture(true);
        self.phase = Phase::Waiting { mode, mon: win::monitor_at_cursor(), until: Instant::now() + Duration::from_millis(wait) };
    }

    fn add(&mut self, ctx: &egui::Context, img: RgbaImage) -> u64 {
        if let Some(e) = self.entries.get_mut(self.current) {
            self.editor.settle(&mut e.doc);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.push(Entry { id, doc: Doc::new(ctx, format!("Screenshot {}", win::timestamp()), img) });
        if self.entries.len() > KEEP {
            // Prefer to let go of a picture without unsaved marks.
            let last = self.entries.len() - 1;
            let i = self.entries[..last].iter().position(|e| !e.doc.unsaved).unwrap_or(0);
            self.entries.remove(i);
        }
        self.current = self.entries.len() - 1;
        self.editor.reset_view();
        id
    }

    fn captured(&mut self, ctx: &egui::Context, img: RgbaImage) {
        let copy = (self.settings.copy_at_once && !self.quiet()).then(|| img.clone());
        let id = self.add(ctx, img);
        if let Some(img) = copy {
            // Tests must leave the real clipboard alone; they only look at what would be copied.
            #[cfg(test)]
            self.would_copy.push((id, img.dimensions()));
            #[cfg(not(test))]
            copy_in_background(move || img, id, 0, self.tx.clone(), ctx.clone());
        }
        if self.from_shortcut && !self.settings.open_editor {
            self.cards_on = win::monitor_at_cursor().work;
            self.cards.push(Card::new(id));
            // The others move up, perhaps to another display.
            self.cards.iter_mut().for_each(|c| c.frames = c.frames.min(1));
        } else {
            self.show();
        }
    }

    /// Puts our window back after a capture that had to hide it.
    fn restore(&mut self) {
        if std::mem::take(&mut self.put_back) {
            win::show_window(&self.ctx, TITLE, false);
        }
    }

    /// Between captures: the picker window, hidden and empty but the right size.
    fn keep_picker(&mut self, ctx: &egui::Context) {
        let at = *self.picker_at.get_or_insert_with(|| win::monitor_at_cursor().full);
        let ready = &mut self.picker_ready;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("overlay"), picker_window(self.args.shot.is_some()), |ctx, _| {
            if !*ready {
                *ready = win::prepare_picker(OVERLAY, at);
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
    }

    fn step_capture(&mut self, ctx: &egui::Context) {
        if let Phase::Waiting { mode, mon, until } = self.phase {
            let left = until.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                ctx.request_repaint_after(left);
                return;
            }
            if mode == Mode::Window {
                if let Some(picked) = win::system_window_picker() {
                    self.phase = Phase::Idle;
                    self.restore();
                    match picked {
                        Ok(img) => self.captured(ctx, img),
                        Err(e) => self.say(e),
                    }
                    return;
                }
            }
            let shot = win::grab(mon.full);
            let wins = if mode == Mode::Window { win::windows_on(&mon) } else { vec![] };
            win::hide_from_capture(false);
            self.phase = Phase::Idle;
            match shot {
                Err(e) => {
                    self.restore();
                    self.say(e);
                }
                Ok(img) if mode == Mode::Full => {
                    self.restore();
                    self.captured(ctx, img);
                }
                Ok(img) => {
                    let tex = screen_texture(ctx, &img);
                    self.phase = Phase::Picking(Box::new(Overlay { mode, img, tex, mon, wins, start: None, placed: false, unseen: if win::KEEP_PICKER { 3 } else { 1 }, demo_pos: None }));
                }
            }
        }
        let quiet = self.quiet();
        let demo = matches!(self.args.demo.as_deref(), Some("area" | "window"));
        let Phase::Picking(ov) = &mut self.phase else { return };
        let pick = if demo {
            ov.ui(ctx)
        } else {
            let full = ov.mon.full;
            let ppp = ctx.pixels_per_point();
            let mut b = picker_window(quiet);
            if cfg!(target_os = "linux") {
                b = b.with_fullscreen(true);
            }
            // On Windows `cover` does this, in exact pixels; asking for almost the same size here would be slow.
            if !cfg!(windows) && !ov.placed {
                b = b
                    .with_position(pos2(full.x as f32, full.y as f32) / ppp)
                    .with_inner_size(vec2(full.w as f32, full.h as f32) / ppp);
            }
            self.picker_at = Some(full);
            let res = ctx.show_viewport_immediate(ViewportId::from_hash_of("overlay"), b, |ctx, _| {
                if !ov.placed {
                    ov.placed = win::cover(ctx, OVERLAY, full, quiet);
                    ctx.request_repaint();
                }
                ov.ui(ctx)
            });
            // Unseen at first: a frame can take a moment to get from the graphics card to the window,
            // and showing it before that would flash black.
            if ov.placed && ov.unseen > 0 {
                ov.unseen -= 1;
                win::frame_done();
                if ov.unseen == 0 {
                    win::reveal(OVERLAY);
                    if !quiet {
                        win::focus(OVERLAY);
                    }
                }
                ctx.request_repaint();
            }
            res
        };
        match pick {
            None => {}
            Some(Pick::Cancel) => {
                win::put_away_picker(OVERLAY);
                self.phase = Phase::Idle;
                self.restore();
                if !self.from_shortcut && !quiet {
                    self.show();
                }
            }
            Some(Pick::Take(r)) => {
                win::put_away_picker(OVERLAY);
                let cut = image::imageops::crop_imm(&ov.img, r.x as u32, r.y as u32, r.w as u32, r.h as u32).to_image();
                self.phase = Phase::Idle;
                self.restore();
                self.captured(ctx, cut);
            }
        }
    }

    /// Puts a changed picture on the clipboard once the person is done with a stroke or a text,
    /// or turns to another program, so what gets pasted is never the version before it.
    fn copy_edited(&mut self, ctx: &egui::Context) {
        let (now, busy, away) = ctx.input(|i| (i.time, i.pointer.any_down(), !i.focused));
        let on = self.settings.copy_at_once && !self.quiet();
        for i in 0..self.entries.len() {
            let id = self.entries[i].id;
            let doc = &mut self.entries[i].doc;
            if !on {
                doc.offered = doc.version;
            }
            if doc.offered == doc.version {
                continue;
            }
            let current = i == self.current;
            if current && (busy || self.editor.is_typing()) && !away {
                self.edit_done = now + EDIT_PAUSE;
                continue;
            }
            // Just changed, by a click or a key.
            if self.edit_done < now - 1.0 {
                self.edit_done = now + EDIT_PAUSE;
            }
            if current && now < self.edit_done && !away {
                ctx.request_repaint_after(Duration::from_secs_f64(self.edit_done - now));
                continue;
            }
            self.edit_done = 0.0;
            doc.offered = doc.version;
            #[cfg(test)]
            self.would_copy.push((id, doc.export().dimensions()));
            #[cfg(not(test))]
            {
                let (img, anns, crop, version) = (doc.img.clone(), doc.anns.clone(), doc.crop, doc.version);
                let make = move || crate::annot::export(&img, &anns, crop);
                copy_in_background(make, id, version, self.tx.clone(), ctx.clone());
            }
        }
    }

    fn copy(&mut self, id: u64) -> bool {
        let Some(e) = self.entries.iter_mut().find(|e| e.id == id) else { return false };
        let img = e.doc.export();
        match put_on_clipboard(img) {
            Ok(()) => {
                e.doc.unsaved = false;
                e.doc.offered = e.doc.version;
                self.copied = Some(id);
                self.say(theme::keys("Copied. Paste it anywhere with Ctrl+V"));
                true
            }
            Err(_) => {
                self.say("Another program is using the clipboard. Try again");
                false
            }
        }
    }

    /// Runs on its own thread so the windows keep drawing meanwhile.
    fn save(&mut self, ctx: &egui::Context, id: u64, ask: bool) {
        let Some(e) = self.entries.iter().find(|e| e.id == id) else { return };
        if self.saving {
            return;
        }
        self.saving = true;
        let (img, name, tx, ctx) = (e.doc.export(), e.doc.name.clone(), self.tx.clone(), ctx.clone());
        let (folder, ext) = (self.settings.folder.clone(), if self.settings.jpeg { "jpg" } else { "png" });
        if !ask {
            std::thread::spawn(move || {
                let result = std::fs::create_dir_all(&folder)
                    .map_err(|e| e.to_string())
                    .and_then(|()| write_picture(&img, free_name(&folder, &name, ext)));
                let _ = tx.send(Msg::Saved { doc: id, result });
                ctx.request_repaint();
            });
            return;
        }
        let mut dialog = rfd::AsyncFileDialog::new().set_title("Save screenshot").set_file_name(format!("{name}.{ext}"));
        let mut kinds = [("PNG picture", &["png"][..]), ("JPEG picture", &["jpg", "jpeg"][..])];
        if ext == "jpg" {
            kinds.reverse();
        }
        for (label, exts) in kinds {
            dialog = dialog.add_filter(label, exts);
        }
        if folder.is_dir() {
            dialog = dialog.set_directory(&folder);
        }
        // Opened here because a Mac wants dialogs on the main thread; waited for elsewhere.
        let answer = dialog.save_file();
        std::thread::spawn(move || {
            let msg = match pollster::block_on(answer) {
                None => Msg::SaveCancelled,
                Some(file) => Msg::Saved { doc: id, result: write_picture(&img, file.path().to_path_buf()) },
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    /// Out of sight, still listening for shortcuts.
    fn to_tray(&mut self) {
        let Some(b) = &self.background else { return };
        if !b.has_tray() {
            // Nothing could bring it back, so only step aside.
            win::minimize(&self.ctx, TITLE);
            return;
        }
        if self.in_tray || !win::hide_in_tray(&self.ctx, TITLE) {
            return;
        }
        self.in_tray = true;
        if !self.settings.told_about_tray && !self.quiet() {
            b.point_out();
            self.settings.told_about_tray = true;
            self.keep_settings();
        }
    }

    fn show(&mut self) {
        self.in_tray = false;
        win::show_window(&self.ctx, TITLE, !self.quiet());
    }

    fn unsaved(&self) -> usize {
        self.entries.iter().filter(|e| e.doc.unsaved).count()
    }

    fn quit(&mut self, ctx: &egui::Context) {
        if self.unsaved() > 0 {
            self.show();
            self.close_prefs();
            self.help = false;
            self.confirm_close = true;
        } else {
            self.closing = true;
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
    }

    fn checked(&mut self, asked: bool, result: Result<Option<Found>, String>) {
        match result {
            Ok(Some(found)) => {
                let news = self.found.as_ref() != Some(&found);
                if news && !asked && self.in_tray {
                    if let Some(b) = &self.background {
                        b.announce(&found.version);
                    }
                }
                self.found = Some(found);
            }
            Ok(None) if asked => self.say(format!("You have the newest version, {}", update::THIS)),
            Err(e) if asked => self.say(format!("Couldn't look for updates: {e}")),
            // Offline, most likely. There will be another day.
            _ => {}
        }
    }

    /// The person wants the new version.
    fn update(&mut self, ctx: &egui::Context) {
        let Some(found) = self.found.clone() else { return };
        if !found.can_install() {
            ctx.open_url(egui::OpenUrl::new_tab(found.page()));
        } else if self.unsaved() > 0 {
            self.say(SAVE_FIRST);
        } else if !self.downloading {
            self.downloading = true;
            update::download(found, self.tx.clone(), ctx.clone());
        }
    }

    fn messages(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Checked { asked, result } => self.checked(asked, result),
                Msg::Downloaded(result) => {
                    self.downloading = false;
                    match result {
                        Ok(_) if self.unsaved() > 0 => self.say(SAVE_FIRST),
                        Ok(setup) => match update::install(&setup) {
                            Ok(()) => self.quit(ctx),
                            Err(e) => self.say(format!("Couldn't start the update: {e}")),
                        },
                        Err(e) => self.say(format!("Couldn't get the update: {e}")),
                    }
                }
                Msg::Copied { doc, version, ok: true } => {
                    self.copied = Some(doc);
                    if let Some(e) = self.entries.iter_mut().find(|e| e.id == doc && e.doc.version == version) {
                        e.doc.unsaved = false;
                    }
                    // Not after every stroke: then the Copy button tells.
                    if version > 0 {
                        continue;
                    }
                    self.say(theme::keys("Copied. Paste it anywhere with Ctrl+V"));
                }
                Msg::Copied { ok: false, .. } => self.say("Another program is using the clipboard. Press Copy to try again"),
                // While one is being chosen they are all let go on purpose.
                Msg::Shortcuts(ok) => {
                    if self.recording.is_none() {
                        self.keys_ok = ok;
                    }
                }
                Msg::Show => self.show(),
                Msg::Preferences => {
                    self.show();
                    self.open_prefs(Tab::General);
                }
                Msg::Quit => self.quit(ctx),
                Msg::Folder(picked) => {
                    self.saving = false;
                    if let Some(folder) = picked {
                        self.settings.folder = folder;
                        self.keep_settings();
                    }
                }
                Msg::Shortcut(mode) => self.begin(mode, true),
                Msg::SaveCancelled => self.saving = false,
                Msg::Saved { doc, result } => {
                    self.saving = false;
                    match result {
                        Ok(path) => {
                            if let Some(e) = self.entries.iter_mut().find(|e| e.id == doc) {
                                e.doc.unsaved = false;
                            }
                            self.cards.retain(|c| c.id != doc);
                            self.say(format!("Saved to {}", path.display()));
                        }
                        Err(e) => self.say(format!("Couldn't save the picture: {e}")),
                    }
                }
            }
        }
    }

    /// The small floating preview after a shortcut capture.
    /// The previews, stacked from the corner up with the newest at the bottom.
    fn show_cards(&mut self, ctx: &egui::Context) {
        if win::HIDE_FIRST && !matches!(self.phase, Phase::Idle) {
            self.cards.iter_mut().for_each(|c| c.frames = 0);
            return;
        }
        let entries = &self.entries;
        self.cards.retain(|c| entries.iter().any(|e| e.id == c.id));
        // As many as there is room for; the rest are still in the main window.
        if self.card_height > 0 {
            let room = ((self.cards_on.h - 2 * CARD_EDGE + CARD_GAP) / (self.card_height + CARD_GAP)).max(1) as usize;
            let over = self.cards.len().saturating_sub(room);
            self.cards.drain(..over);
        }
        let mut acts = vec![];
        for i in 0..self.cards.len() {
            let slot = self.cards.len() - 1 - i;
            let card = &mut self.cards[i];
            if card.slot != slot {
                card.slot = slot;
                card.frames = card.frames.min(1);
            }
            if let Some(act) = self.show_card(ctx, i) {
                acts.push((self.cards[i].id, act));
            }
        }
        for (id, act) in acts {
            match act {
                CardAct::Close => self.cards.retain(|c| c.id != id),
                CardAct::CloseAll => self.cards.clear(),
                CardAct::Copy => {
                    if self.copy(id) {
                        self.cards.retain(|c| c.id != id);
                    }
                }
                CardAct::Save => self.save(ctx, id, self.settings.ask_where),
                CardAct::Edit => {
                    self.cards.retain(|c| c.id != id);
                    self.open(id);
                    self.show();
                }
            }
        }
    }

    fn show_card(&mut self, ctx: &egui::Context, i: usize) -> Option<CardAct> {
        let Card { id, frames, slot } = self.cards[i];
        let doc = &self.entries.iter().find(|e| e.id == id)?.doc;
        self.cards[i].frames = frames.saturating_add(1);
        let (copied, several) = (self.copied == Some(id), self.cards.len() > 1);
        if self.args.demo.as_deref().is_some_and(|d| d.starts_with("card")) {
            let up = CARD_SIZE.y * (slot + 1) as f32 + 10.0 * slot as f32;
            let area = egui::Area::new(egui::Id::new(("card", id))).fixed_pos(pos2(20.0, ctx.screen_rect().max.y - up - 20.0));
            return area.show(ctx, |ui| {
                ui.set_min_size(CARD_SIZE);
                card_ui(ui, doc, copied, several)
            }).inner;
        }
        let quiet = self.quiet();
        // Each has a name of its own, which is how it is found again to be moved.
        let name = format!("{CARD} {id}");
        let mut b = ViewportBuilder::default()
            .with_title(&name)
            .with_inner_size(CARD_SIZE)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(if quiet { WindowLevel::AlwaysOnBottom } else { WindowLevel::AlwaysOnTop });
        if frames == 0 {
            b = b.with_position(pos2(24.0, 24.0));
        }
        let (on, height) = (self.cards_on, &mut self.card_height);
        ctx.show_viewport_immediate(ViewportId::from_hash_of(("card", id)), b, |ctx, _| {
            if frames < 6 {
                if let Some((w, h)) = win::window_size(ctx, &name) {
                    *height = h;
                    let up = h * (slot as i32 + 1) + CARD_GAP * slot as i32 + CARD_EDGE;
                    win::place(ctx, &name, PxRect { x: on.x + CARD_EDGE, y: on.y + on.h - up, w, h }, quiet);
                    win::round_corners(&name);
                }
                ctx.request_repaint();
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                return Some(CardAct::Close);
            }
            egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| card_ui(ui, doc, copied, several)).inner
        })
    }

    fn open(&mut self, id: u64) {
        let Some(i) = self.entries.iter().position(|e| e.id == id) else { return };
        if i != self.current {
            if let Some(e) = self.entries.get_mut(self.current) {
                self.editor.settle(&mut e.doc);
            }
            self.current = i;
            self.editor.reset_view();
        }
    }

    /// Takes a picture out of the row. It can be brought back until the next one is closed.
    fn close_picture(&mut self, id: u64) {
        let Some(i) = self.entries.iter().position(|e| e.id == id) else { return };
        if i == self.current {
            self.editor.settle(&mut self.entries[i].doc);
            self.editor.reset_view();
        }
        self.closed = Some((i, self.entries.remove(i)));
        if i < self.current || self.current == self.entries.len() {
            self.current = self.current.saturating_sub(1);
        }
        self.say(theme::keys("Closed. Ctrl+Shift+T brings it back"));
    }

    fn reopen(&mut self) {
        let Some((i, e)) = self.closed.take() else { return };
        if let Some(e) = self.entries.get_mut(self.current) {
            self.editor.settle(&mut e.doc);
        }
        self.current = i.min(self.entries.len());
        self.entries.insert(self.current, e);
        self.editor.reset_view();
        self.toast = None;
    }

    fn welcome(&mut self, ctx: &egui::Context) {
        let (mut go, mut prefs) = (None, None);
        egui::CentralPanel::default().frame(Frame::NONE.fill(CANVAS)).show(ctx, |ui| {
            let mid = ui.max_rect().center();
            let p = ui.painter().clone();
            let text = |y: f32, s: f32, t: &str, c| p.text(pos2(mid.x, y), egui::Align2::CENTER_CENTER, t, FontId::proportional(s), c);
            text(mid.y - 172.0, 30.0, "Take a screenshot", TEXT);
            text(mid.y - 134.0, 15.0, "Then mark it up, copy it or save it.", MUTED);
            let cards = [
                (Mode::Area, Icon::Area, "Area", "Drag over any part of the screen"),
                (Mode::Window, Icon::Window, "Window", "Click the window you want"),
                (Mode::Full, Icon::Screen, "Full screen", "Everything on this display"),
            ];
            let size = vec2(244.0, 196.0);
            for (n, (mode, ic, name, about)) in cards.into_iter().enumerate() {
                let c = pos2(mid.x + (n as f32 - 1.0) * (size.x + 18.0), mid.y + 18.0);
                let r = Rect::from_center_size(c, size);
                let resp = ui.interact(r, ui.id().with(name), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                let hot = resp.hovered() || resp.has_focus();
                p.rect(r, 14, if hot { RAISED } else { BAR }, Stroke::new(1.5, if hot { ACCENT } else { EDGE }), StrokeKind::Inside);
                let badge = Rect::from_center_size(c - vec2(0.0, 46.0), vec2(60.0, 60.0));
                p.rect_filled(badge, 16, ACCENT);
                theme::icon(&p, badge.shrink(14.0), ic, Color32::WHITE);
                let line = |y: f32, s: f32, t: &str, col| p.text(c + vec2(0.0, y), egui::Align2::CENTER_CENTER, t, FontId::proportional(s), col);
                line(10.0, 18.0, name, TEXT);
                line(36.0, 13.0, about, MUTED);
                let keys = Rect::from_center_size(c + vec2(0.0, 70.0), vec2(size.x - 24.0, 28.0));
                let change = ui.interact(keys, ui.id().with((name, "keys")), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let blue = Color32::from_rgb(132, 172, 255);
                let (text, color) = match (self.settings.keys[n], self.keys_ok[n]) {
                    (Some(k), true) => (k.text(), blue),
                    (Some(_), false) if !win::own_shortcuts() => ("Set up a shortcut".into(), blue),
                    (Some(k), false) => (format!("{} is taken. Change it", k.text()), WARN),
                    (None, _) => ("Choose a shortcut".into(), blue),
                };
                p.text(keys.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(13.0), if change.hovered() { TEXT } else { color });
                if change.on_hover_text("Change the shortcut").clicked() {
                    prefs = Some(Tab::Shortcuts);
                }
                if resp.clicked() {
                    go = Some(mode);
                }
            }
            text(mid.y + 152.0, 13.0, if cfg!(target_os = "macos") { "The shortcuts work in any program, also when this window is hidden." } else { "The shortcuts work in any program, also when this window is hidden in the tray." }, MUTED);
            let spot = Rect::from_center_size(pos2(mid.x, mid.y + 196.0), vec2(130.0, 34.0));
            if ui.put(spot, egui::Button::new("Preferences…")).clicked() {
                prefs = Some(Tab::General);
            }
        });
        if let Some(tab) = prefs {
            self.open_prefs(tab);
        }
        if let Some(m) = go {
            self.begin(m, false);
        }
    }

    fn editing(&mut self, ctx: &egui::Context) {
        let id = self.entries[self.current].id;
        let (mut go, mut copy, mut save) = (None, false, false);
        let doc = &self.entries[self.current].doc;
        let copied = self.copied == Some(id) && doc.offered == doc.version;
        let typing = ctx.wants_keyboard_input();
        let busy = self.prefs.is_some() || self.help || self.confirm_close || self.access != access::Access::Quiet;
        ctx.input_mut(|i| {
            if !typing && !busy {
                copy = i.events.iter().any(|e| matches!(e, Event::Copy));
            }
            save = !busy && i.consume_key(Modifiers::COMMAND, Key::S);
        });
        if !busy {
            self.editor.keys(ctx, &mut self.entries[self.current].doc);
        }

        let bar = Frame::NONE.fill(BAR).inner_margin(Margin::symmetric(12, 7));
        egui::TopBottomPanel::top("tools").frame(bar).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (mode, ic, tip) in [
                    (Mode::Area, Icon::Area, "Capture an area"),
                    (Mode::Window, Icon::Window, "Capture a window"),
                    (Mode::Full, Icon::Screen, "Capture the full screen"),
                ] {
                    let i = MODES.iter().position(|m| *m == mode).unwrap_or(0);
                    let keys = self.key_text(i).unwrap_or_default();
                    let tip = if keys.is_empty() { tip.to_owned() } else { format!("{tip} ({keys})") };
                    if icon_button(ui, ic, false, true, &tip).clicked() {
                        go = Some(mode);
                    }
                }
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
                self.editor.tools(ui, &mut self.entries[self.current].doc);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    save |= theme::accent_button(ui, if self.settings.ask_where { "Save…" } else { "Save" }).on_hover_text(theme::keys("Save as a file (Ctrl+S)")).clicked();
                    copy |= ui.button(if copied { "Copied" } else { "Copy" }).on_hover_text(theme::keys("Copy the picture (Ctrl+C)")).clicked();
                    if icon_button(ui, Icon::Settings, false, true, "Preferences (Ctrl+,)").clicked() {
                        self.open_prefs(Tab::General);
                    }
                });
            });
        });
        let bar = Frame::NONE.fill(BAR).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 7 });
        egui::TopBottomPanel::top("options").frame(bar).show(ctx, |ui| {
            ui.horizontal(|ui| {
                self.editor.options(ui, &mut self.entries[self.current].doc);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.editor.zoom_controls(ui));
            });
        });
        let bar = Frame::NONE.fill(BAR).inner_margin(Margin::symmetric(12, 8));
        let close = egui::TopBottomPanel::bottom("recent").frame(bar).show(ctx, |ui| self.recent(ui)).inner;
        egui::CentralPanel::default().frame(Frame::NONE.fill(CANVAS)).show(ctx, |ui| {
            let i = self.current;
            self.editor.canvas(ui, &mut self.entries[i].doc);
        });
        if copy || save {
            if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
                self.editor.settle(&mut e.doc);
            }
            if copy {
                self.copy(id);
            }
            if save {
                self.save(ctx, id, self.settings.ask_where);
            }
        }
        if let Some(id) = close {
            self.close_picture(id);
        }
        if let Some(m) = go {
            self.begin(m, false);
        }
    }

    /// Pictures taken since the app was opened. Returns the one to close.
    fn recent(&mut self, ui: &mut Ui) -> Option<u64> {
        let (mut open, mut shut) = (None, None);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, e) in self.entries.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(104.0, 66.0), Sense::click());
                    ui.painter().rect_filled(r, 6, CANVAS);
                    e.doc.thumbnail(ui.painter(), r.shrink(4.0));
                    let on = i == self.current;
                    let edge = if on { ACCENT } else if resp.hovered() { MUTED } else { EDGE };
                    ui.painter().rect_stroke(r, 6, Stroke::new(if on { 2.0 } else { 1.0 }, edge), StrokeKind::Inside);
                    let resp = resp.on_hover_text(&e.doc.name);
                    if resp.clicked() {
                        open = Some(e.id);
                    }
                    if resp.middle_clicked() {
                        shut = Some(e.id);
                    }
                    if ui.rect_contains_pointer(r) {
                        let x = Rect::from_center_size(r.right_top() + vec2(-14.0, 14.0), vec2(20.0, 20.0));
                        let close = ui.interact(x, ui.id().with(("close", e.id)), Sense::click());
                        ui.painter().circle_filled(x.center(), 10.0, if close.hovered() { EDGE } else { Color32::from_black_alpha(190) });
                        theme::icon(ui.painter(), x.shrink(3.5), Icon::Close, Color32::WHITE);
                        if close.on_hover_text("Close the picture").clicked() {
                            shut = Some(e.id);
                        }
                    }
                }
            });
        });
        if let Some(id) = open {
            self.open(id);
        }
        shut
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some((text, since)) = &self.toast else { return };
        if since.elapsed() > Duration::from_millis(3200) {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(300));
        let s = ctx.screen_rect();
        let up = if !self.entries.is_empty() { 118.0 } else { 40.0 };
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "toast".into()));
        theme::pill(&p, pos2(s.center().x, s.max.y - up), text, 14.0);
    }

    fn closing(&mut self, ctx: &egui::Context) {
        let unsaved = self.unsaved();
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing && !self.quiet() {
            if self.settings.close_to_tray && self.background.as_ref().is_some_and(|b| b.has_tray()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.to_tray();
            } else if unsaved > 0 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.close_prefs();
                self.help = false;
                self.confirm_close = true;
            }
        }
        if !self.confirm_close {
            return;
        }
        let r = egui::Modal::new("close".into()).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(egui::RichText::new("Close without saving?").size(18.0));
            ui.add_space(6.0);
            let what = if unsaved == 1 { "A picture has marks".to_owned() } else { format!("{unsaved} pictures have marks") };
            ui.label(egui::RichText::new(format!("{what} you haven't copied or saved.")).color(MUTED));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if theme::accent_button(ui, "Keep working").clicked() {
                    self.confirm_close = false;
                }
                if ui.button("Close").clicked() {
                    self.closing = true;
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
        if r.should_close() {
            self.confirm_close = false;
        }
    }

    /// `--screenshot`: draw about 120 frames, save the picture, leave.
    fn self_portrait(&mut self, ctx: &egui::Context) {
        let Some(path) = self.args.shot.clone() else { return };
        if self.live() && (self.entries.is_empty() || !self.cards.is_empty()) {
            return;
        }
        ctx.request_repaint();
        let picture = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = picture {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let ok = image::save_buffer(&path, &rgba, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8).is_ok();
            if let Some(b) = &self.background {
                b.stop();
            }
            std::process::exit(if ok { 0 } else { 1 });
        }
        // A minimized window has no picture to take.
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        if self.frame >= 120 && self.frame % 60 == 0 && !minimized {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Screenshot(egui::UserData::default()));
        }
        if self.started.elapsed() > Duration::from_secs(40) {
            std::process::exit(2);
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        // The window is only shown after the first frame, so ask until it has really happened.
        if self.args.minimized {
            self.args.minimized = !win::minimize(ctx, TITLE) && self.frame < 120;
            ctx.request_repaint();
        }
        if self.settings.minimize_to_tray && !self.in_tray && self.background.as_ref().is_some_and(|b| b.has_tray()) && win::is_minimized(ctx, TITLE) {
            self.to_tray();
        }
        self.messages(ctx);
        self.step_capture(ctx);
        // Every time, also while waiting to capture: a window left out once is thrown away.
        if win::KEEP_PICKER && self.background.is_some() && !matches!(self.phase, Phase::Picking(_)) {
            self.keep_picker(ctx);
        }
        let demo_pick = matches!(self.phase, Phase::Picking(_)) && matches!(self.args.demo.as_deref(), Some("area" | "window"));
        if !demo_pick {
            let hit = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
            if self.recording.is_none() && !self.confirm_close {
                if hit(Key::Comma, Modifiers::COMMAND) {
                    self.open_prefs(Tab::General);
                } else if self.closed.is_some() && hit(Key::T, Modifiers::COMMAND | Modifiers::SHIFT) {
                    self.reopen();
                } else if hit(Key::Q, Modifiers::COMMAND) {
                    self.quit(ctx);
                } else if hit(Key::F1, Modifiers::NONE) {
                    self.close_prefs();
                    self.help = true;
                }
            }
            self.menu_bar(ctx);
            if self.entries.is_empty() { self.welcome(ctx) } else { self.editing(ctx) }
            self.copy_edited(ctx);
            if self.editor.style != self.settings.style && !ctx.input(|i| i.pointer.any_down()) {
                self.settings.style = self.editor.style.clone();
                self.keep_settings();
            }
            self.prefs_window(ctx);
            self.help_window(ctx);
            self.access_window(ctx);
            self.show_cards(ctx);
            self.show_toast(ctx);
            self.closing(ctx);
        }
        self.self_portrait(ctx);
    }

    #[cfg(test)]
    pub fn choose(&mut self, i: usize, down: &[u32]) -> &Settings {
        self.start_recording(i);
        self.heard(i, crate::settings::listen(|k| down.contains(&k)));
        &self.settings
    }

    #[cfg(test)]
    pub fn restyle_text(&mut self, face: usize, size: f32) {
        let doc = &mut self.entries[self.current].doc;
        self.editor.set_face(doc, face);
        self.editor.set_text_size(doc, size);
    }

    #[cfg(test)]
    pub fn current(&mut self) -> (&mut Doc, &Editor) {
        (&mut self.entries[self.current].doc, &self.editor)
    }

    #[cfg(test)]
    pub fn previews(&self) -> Vec<u64> {
        self.cards.iter().map(|c| c.id).collect()
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

fn picker_window(quiet: bool) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(OVERLAY)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(!quiet)
        .with_visible(!win::KEEP_PICKER) // Where it is kept, `cover` and `reveal` show it.
        .with_window_level(if quiet { WindowLevel::AlwaysOnBottom } else { WindowLevel::AlwaysOnTop })
}

enum CardAct {
    Copy,
    Save,
    Edit,
    Close,
    CloseAll,
}

fn card_ui(ui: &mut Ui, doc: &Doc, copied: bool, several: bool) -> Option<CardAct> {
    let r = Rect::from_min_size(ui.max_rect().min, CARD_SIZE);
    let p = ui.painter().clone();
    p.rect(r, 10, BAR, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let pic = Rect::from_min_max(r.min + vec2(10.0, 10.0), pos2(r.max.x - 10.0, r.max.y - 52.0));
    let mut act = None;
    let open = ui.interact(pic, ui.id().with("picture"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    p.rect_filled(pic, CornerRadius::same(6), CANVAS);
    doc.thumbnail(&p, pic);
    if open.on_hover_text("Mark it up").clicked() {
        act = Some(CardAct::Edit);
    }
    let x = Rect::from_center_size(pic.right_top() + vec2(-15.0, 15.0), vec2(24.0, 24.0));
    let close = ui.interact(x, ui.id().with("close"), Sense::click());
    p.circle_filled(x.center(), 12.0, if close.hovered() { EDGE } else { Color32::from_black_alpha(190) });
    theme::icon(&p, x.shrink(4.0), Icon::Close, Color32::WHITE);
    let tip = if several { "Close the preview. Hold Shift to close them all" } else { "Close the preview" };
    if close.on_hover_text(tip).clicked() {
        act = Some(if ui.input(|i| i.modifiers.shift) { CardAct::CloseAll } else { CardAct::Close });
    }
    let row = Rect::from_min_max(pos2(r.min.x + 10.0, r.max.y - 43.0), r.max - vec2(10.0, 10.0));
    let w = (row.width() - 12.0) / 3.0;
    ui.spacing_mut().button_padding.x = 4.0;
    for (i, (name, what)) in [(if copied { "Copied" } else { "Copy" }, CardAct::Copy), ("Save…", CardAct::Save), ("Mark up", CardAct::Edit)].into_iter().enumerate() {
        let b = Rect::from_min_size(row.min + vec2(i as f32 * (w + 6.0), 0.0), vec2(w, row.height()));
        let button = egui::Button::new(egui::RichText::new(name).size(13.0)).fill(if i == 0 { ACCENT } else { RAISED });
        if ui.put(b, button).clicked() {
            act = Some(what);
        }
    }
    act
}

/// Counts copies, so one that was overtaken by a newer one is dropped.
static COPIES: AtomicU64 = AtomicU64::new(0);

/// Big pictures take a while to pack for the clipboard; the windows keep drawing meanwhile.
pub fn copy_in_background(make: impl FnOnce() -> RgbaImage + Send + 'static, doc: u64, version: u64, tx: Sender<Msg>, ctx: egui::Context) {
    let turn = COPIES.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let img = make();
        let mut ok = false;
        // Other programs hold the clipboard for a moment now and then.
        for _ in 0..5 {
            match clipboard_turn(&img, turn) {
                Ok(true) => ok = true,
                Ok(false) => return,
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
            }
            break;
        }
        let _ = tx.send(Msg::Copied { doc, version, ok });
        ctx.request_repaint();
    });
}

pub fn put_on_clipboard(img: RgbaImage) -> Result<(), arboard::Error> {
    let turn = COPIES.fetch_add(1, Ordering::SeqCst) + 1;
    clipboard_turn(&img, turn).map(|_| ())
}

/// False if a newer copy has been asked for since.
fn clipboard_turn(img: &RgbaImage, turn: u64) -> Result<bool, arboard::Error> {
    // On Linux the program that copied has to stay around to hand the picture out.
    static KEEP: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    let (width, height) = (img.width() as usize, img.height() as usize);
    let mut keep = KEEP.lock().unwrap();
    if COPIES.load(Ordering::SeqCst) != turn {
        return Ok(false);
    }
    let clipboard = match &mut *keep {
        Some(c) => c,
        none => none.insert(arboard::Clipboard::new()?),
    };
    clipboard.set_image(arboard::ImageData { width, height, bytes: img.as_raw().as_slice().into() })?;
    Ok(true)
}

/// A file name that isn't taken yet.
pub fn free_name(folder: &std::path::Path, name: &str, ext: &str) -> PathBuf {
    let mut path = folder.join(format!("{name}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("{name} ({n}).{ext}"));
        n += 1;
    }
    path
}

pub fn write_picture(img: &RgbaImage, mut path: PathBuf) -> Result<PathBuf, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let done = match ext.as_str() {
        "jpg" | "jpeg" => {
            let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            std::fs::File::create(&path).map_err(|e| e.to_string()).and_then(|f| {
                let mut out = std::io::BufWriter::new(f);
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode_image(&rgb).map_err(|e| e.to_string())
            })
        }
        other => {
            if other != "png" {
                path.as_mut_os_string().push(".png");
            }
            img.save_with_format(&path, image::ImageFormat::Png).map_err(|e| e.to_string())
        }
    };
    done.map(|()| path)
}

impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some(b) = &self.background {
            b.stop();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.ui(ctx);
    }
}
