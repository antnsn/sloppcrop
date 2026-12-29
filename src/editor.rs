//! Marking up one screenshot.

use crate::annot::{self, Ann, Kind, View};
use crate::theme::{self, ACCENT, EDGE, Icon, MUTED, SWATCHES, icon_button};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Id, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui,
    Vec2, pos2, vec2,
};
use image::RgbaImage;

/// Line thickness in picture pixels; numbers and blocks grow with it.
pub const SIZES: [f32; 5] = [3.0, 5.0, 8.0, 12.0, 18.0];
/// Text heights in picture pixels that the small and big A step through.
const TEXT_SIZES: [f32; 12] = [12.0, 16.0, 20.0, 24.0, 30.0, 36.0, 48.0, 64.0, 80.0, 100.0, 140.0, 200.0];
const FULL_UV: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

pub struct Doc {
    pub name: String,
    pub img: RgbaImage,
    pub tex: TextureHandle,
    pub anns: Vec<Ann>,
    pub crop: Rect,
    undo: Vec<(Vec<Ann>, Rect)>,
    redo: Vec<(Vec<Ann>, Rect)>,
    /// Marks that were neither copied nor saved yet.
    pub unsaved: bool,
    /// Counts the changes.
    pub version: u64,
    /// The version last sent to the clipboard, or left out of it on purpose.
    pub offered: u64,
}

impl Doc {
    pub fn new(ctx: &egui::Context, name: String, img: RgbaImage) -> Self {
        let tex = texture(ctx, &img);
        let crop = Rect::from_min_size(Pos2::ZERO, vec2(img.width() as f32, img.height() as f32));
        Self { name, img, tex, anns: vec![], crop, undo: vec![], redo: vec![], unsaved: false, version: 0, offered: 0 }
    }

    pub fn full(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(self.img.width() as f32, self.img.height() as f32))
    }

    /// Call before each change.
    pub fn remember(&mut self) {
        self.undo.push((self.anns.clone(), self.crop));
        self.redo.clear();
        self.unsaved = true;
        self.version += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some((a, c)) = self.undo.pop() {
            self.redo.push((std::mem::replace(&mut self.anns, a), std::mem::replace(&mut self.crop, c)));
            self.unsaved = !self.undo.is_empty();
            self.version += 1;
        }
    }

    pub fn redo(&mut self) {
        if let Some((a, c)) = self.redo.pop() {
            self.undo.push((std::mem::replace(&mut self.anns, a), std::mem::replace(&mut self.crop, c)));
            self.unsaved = true;
            self.version += 1;
        }
    }

    pub fn export(&self) -> RgbaImage {
        annot::export(&self.img, &self.anns, self.crop)
    }

    /// Draws the marked-up picture as it will be exported, fitted inside `r`.
    pub fn thumbnail(&self, p: &egui::Painter, r: Rect) -> Rect {
        let scale = (r.width() / self.crop.width()).min(r.height() / self.crop.height()).min(1.0);
        let at = Rect::from_center_size(r.center(), self.crop.size() * scale);
        let view = View { offset: at.min - self.crop.min.to_vec2() * scale, scale };
        let p = p.with_clip_rect(at.intersect(p.clip_rect()));
        p.image(self.tex.id(), view.rect(self.full()), FULL_UV, Color32::WHITE);
        annot::draw_all(&p, self.anns.iter(), view, &self.img);
        at
    }
}

pub fn texture(ctx: &egui::Context, img: &RgbaImage) -> TextureHandle {
    let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let options = egui::TextureOptions {
        magnification: egui::TextureFilter::Nearest,
        minification: egui::TextureFilter::Linear,
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..Default::default()
    };
    ctx.load_texture("screenshot", color, options)
}

/// For a picture of the whole screen, shown at its own size: no smaller copies, which are slow to make.
pub fn screen_texture(ctx: &egui::Context, img: &RgbaImage) -> TextureHandle {
    // Nothing on a screen is see-through, so there is no alpha to work in.
    let color = egui::ColorImage::from_rgba_premultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..Default::default() };
    ctx.load_texture("screen", color, options)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Crop,
    Draw(Kind),
}

const TOOLS: [(Tool, Icon, Key, &str); 12] = [
    (Tool::Select, Icon::Select, Key::V, "Select and move (V)"),
    (Tool::Crop, Icon::Crop, Key::C, "Crop (C)"),
    (Tool::Draw(Kind::Arrow), Icon::Arrow, Key::A, "Arrow (A)"),
    (Tool::Draw(Kind::Line), Icon::Line, Key::L, "Line (L)"),
    (Tool::Draw(Kind::Rect), Icon::Rect, Key::R, "Rectangle (R)"),
    (Tool::Draw(Kind::Fill), Icon::Fill, Key::F, "Filled rectangle (F)"),
    (Tool::Draw(Kind::Ellipse), Icon::Ellipse, Key::O, "Ellipse (O)"),
    (Tool::Draw(Kind::Pen), Icon::Pen, Key::P, "Pen (P)"),
    (Tool::Draw(Kind::Text), Icon::Text, Key::T, "Text (T)"),
    (Tool::Draw(Kind::Highlight), Icon::Highlight, Key::H, "Highlighter (H)"),
    (Tool::Draw(Kind::Step), Icon::Step, Key::N, "Numbered steps (N)"),
    (Tool::Draw(Kind::Pixelate), Icon::Pixelate, Key::B, "Hide details with blocks or blur (B)"),
];

enum Drag {
    None,
    New(Ann),
    /// `edit`: a click without a drag opens the text.
    Move { i: usize, last: Pos2, saved: bool, edit: bool },
    /// The text being typed.
    Typing,
    Handle { i: usize, h: usize, saved: bool },
    Crop { grip: Option<usize>, start: Pos2, orig: Rect },
    Pan,
}

struct Typing {
    /// The text being changed, or None for a new one.
    i: Option<usize>,
    at: Pos2,
    text: String,
    color: Color32,
    size: f32,
    face: usize,
    frames: u32,
    /// Where the field is on screen.
    rect: Rect,
}

impl Typing {
    fn as_mark(&self) -> Ann {
        let mut a = Ann::new(Kind::Text, self.at, self.color, self.size);
        a.face = self.face;
        a.text = self.text.clone();
        a
    }

    /// The edge around the field, to drag it by.
    fn on_edge(&self, p: Pos2) -> bool {
        self.rect.expand(14.0).contains(p) && !self.rect.contains(p)
    }
}

/// What new marks look like. Kept between runs.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub color: Color32,
    pub marker: Color32,
    /// One of `SIZES`.
    pub size: usize,
    pub text_size: f32,
    /// One of `theme::faces`.
    pub face: usize,
    pub dim: bool,
    pub blur: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { color: SWATCHES[0].0, marker: SWATCHES[2].0, size: 1, text_size: 36.0, face: 0, dim: true, blur: false }
    }
}

pub struct Editor {
    pub tool: Tool,
    pub style: Style,
    selected: Option<usize>,
    drag: Drag,
    typing: Option<Typing>,
    /// None fits the picture in the window.
    zoom: Option<f32>,
    pan: Vec2,
    crop: Option<Rect>,
    /// The text size is being dragged.
    sizing: bool,
    pub view: View,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tool: Tool::Draw(Kind::Arrow),
            style: Style::default(),
            selected: None,
            drag: Drag::None,
            typing: None,
            zoom: None,
            pan: Vec2::ZERO,
            crop: None,
            sizing: false,
            view: View::IDENTITY,
        }
    }
}

impl Editor {
    /// Finishes anything half done. Call before showing another picture or exporting.
    pub fn settle(&mut self, doc: &mut Doc) {
        self.finish_text(doc);
        self.drag = Drag::None;
        self.selected = None;
        self.crop = None;
        if self.tool == Tool::Crop {
            self.tool = Tool::Select;
        }
    }

    pub fn reset_view(&mut self) {
        self.zoom = None;
        self.pan = Vec2::ZERO;
    }

    fn pick(&mut self, doc: &mut Doc, tool: Tool) {
        self.finish_text(doc);
        self.drag = Drag::None;
        self.selected = None;
        self.tool = tool;
        self.crop = (tool == Tool::Crop).then_some(doc.crop);
        if tool == Tool::Crop {
            self.reset_view();
        }
    }

    fn finish_text(&mut self, doc: &mut Doc) {
        let Some(t) = self.typing.take() else { return };
        let empty = t.text.trim().is_empty();
        match t.i {
            Some(i) if i < doc.anns.len() => {
                if doc.anns[i].text != t.text || doc.anns[i].a != t.at {
                    doc.remember();
                    if empty {
                        doc.anns.remove(i);
                        self.selected = None;
                    } else {
                        doc.anns[i] = t.as_mark();
                    }
                }
            }
            None if !empty => {
                doc.remember();
                doc.anns.push(t.as_mark());
                self.selected = Some(doc.anns.len() - 1);
            }
            _ => {}
        }
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub fn has_selection(&self) -> bool {
        self.selected.is_some()
    }

    pub fn real_size(&mut self, ppp: f32) {
        self.zoom = Some(1.0 / ppp);
        self.pan = Vec2::ZERO;
    }

    pub fn delete(&mut self, doc: &mut Doc) {
        if let Some(i) = self.selected.take().filter(|i| *i < doc.anns.len()) {
            doc.remember();
            doc.anns.remove(i);
        }
    }

    pub fn undo(&mut self, doc: &mut Doc, redo: bool) {
        self.finish_text(doc);
        self.selected = None;
        self.drag = Drag::None;
        if redo { doc.redo() } else { doc.undo() }
        if self.tool == Tool::Crop {
            self.crop = Some(doc.crop);
        }
    }

    fn apply_crop(&mut self, doc: &mut Doc) {
        if let Some(c) = self.crop.take() {
            if c != doc.crop {
                doc.remember();
                doc.crop = c;
            }
        }
        self.tool = Tool::Select;
        self.reset_view();
    }

    pub fn keys(&mut self, ctx: &egui::Context, doc: &mut Doc) {
        if ctx.wants_keyboard_input() || self.typing.is_some() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || hit(Modifiers::COMMAND, Key::Y) {
            self.undo(doc, true);
        } else if hit(Modifiers::COMMAND, Key::Z) {
            self.undo(doc, false);
        } else if hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace) {
            self.delete(doc);
        } else if hit(Modifiers::NONE, Key::Enter) && self.tool == Tool::Crop {
            self.apply_crop(doc);
        } else if hit(Modifiers::NONE, Key::Escape) {
            self.settle(doc);
        } else if ctx.input(|i| i.modifiers.is_none()) {
            if let Some(t) = TOOLS.iter().find(|t| ctx.input(|i| i.key_pressed(t.2))) {
                self.pick(doc, t.0);
            }
        }
    }

    pub fn tools(&mut self, ui: &mut Ui, doc: &mut Doc) {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (tool, icon, _, tip) in TOOLS {
            if icon_button(ui, icon, self.tool == tool, true, tip).clicked() {
                self.pick(doc, tool);
            }
        }
    }

    /// What a new mark looks like.
    fn fresh(&self, kind: Kind, at: Pos2) -> Ann {
        let mut a = Ann::new(kind, at, self.style.color, SIZES[self.style.size]);
        match kind {
            Kind::Highlight => (a.color, a.dim) = (self.style.marker, self.style.dim),
            Kind::Text => (a.size, a.face) = (self.style.text_size, self.style.face),
            Kind::Pixelate => a.blur = self.style.blur,
            _ => {}
        }
        a
    }

    /// The mark the options are about: the one typed or selected, or else the next one.
    fn styled(&self, doc: &Doc) -> Ann {
        if let Some(t) = &self.typing {
            return t.as_mark();
        }
        match (self.selected.and_then(|i| doc.anns.get(i)), self.tool) {
            (Some(a), _) => a.clone(),
            (None, Tool::Draw(kind)) => self.fresh(kind, Pos2::ZERO),
            _ => self.fresh(Kind::Arrow, Pos2::ZERO),
        }
    }

    pub fn set_text_size(&mut self, doc: &mut Doc, size: f32) {
        self.style.text_size = size.clamp(8.0, 300.0).round();
        let size = self.style.text_size;
        self.restyle(doc, |a| a.size = size);
    }

    pub fn set_face(&mut self, doc: &mut Doc, face: usize) {
        self.style.face = face;
        self.restyle(doc, |a| a.face = face);
    }

    pub fn set_dim(&mut self, doc: &mut Doc, dim: bool) {
        self.style.dim = dim;
        self.restyle(doc, |a| a.dim = dim);
    }

    pub fn set_blur(&mut self, doc: &mut Doc, blur: bool) {
        self.style.blur = blur;
        self.restyle(doc, |a| a.blur = blur);
    }

    fn text_options(&mut self, ui: &mut Ui, doc: &mut Doc, now: &Ann) {
        let faces = theme::faces();
        let show = |i: usize| egui::RichText::new(faces[i]).font(FontId::new(15.0, theme::family(i)));
        let mut face = now.face.min(faces.len() - 1);
        let list = egui::ComboBox::from_id_salt("font").width(150.0).height(400.0).selected_text(show(face));
        list.show_ui(ui, |ui| (0..faces.len()).for_each(|i| { ui.selectable_value(&mut face, i, show(i)); })).response.on_hover_text("Font");
        if face != now.face {
            self.set_face(doc, face);
        }
        ui.add_space(6.0);
        let letter = |px: f32| egui::Button::new(egui::RichText::new("A").size(px)).min_size(vec2(30.0, 30.0));
        if ui.add(letter(11.0)).on_hover_text("Smaller text").clicked() {
            let next = TEXT_SIZES.into_iter().rev().find(|s| *s < now.size).unwrap_or(now.size);
            self.set_text_size(doc, next);
        }
        let mut size = now.size;
        let number = egui::DragValue::new(&mut size).range(8.0..=300.0).speed(0.5).fixed_decimals(0).suffix(" px").update_while_editing(false);
        let resp = ui.add_sized([62.0, 30.0], number).on_hover_text("Text size. Drag, or click and type a number");
        if size.round() != now.size {
            // One step to undo for a whole drag.
            let first = !self.sizing;
            self.sizing = resp.dragged();
            if first {
                self.set_text_size(doc, size);
            } else {
                self.style.text_size = size.round();
                match (&mut self.typing, self.selected) {
                    (Some(t), _) => t.size = size.round(),
                    (None, Some(i)) => doc.anns[i].size = size.round(),
                    _ => {}
                }
            }
        }
        if !resp.dragged() {
            self.sizing = false;
        }
        if ui.add(letter(18.0)).on_hover_text("Bigger text").clicked() {
            let next = TEXT_SIZES.into_iter().find(|s| *s > now.size).unwrap_or(now.size);
            self.set_text_size(doc, next);
        }
    }

    pub fn options(&mut self, ui: &mut Ui, doc: &mut Doc) {
        // The same for every tool, so nothing jumps when switching.
        ui.set_min_height(34.0);
        if self.tool == Tool::Crop {
            let c = self.crop.unwrap_or(doc.crop);
            ui.label(egui::RichText::new(format!("Drag the corners, or drag a new area.   {} × {}", c.width(), c.height())).color(MUTED));
            ui.add_space(8.0);
            if theme::accent_button(ui, "Apply crop").clicked() {
                self.apply_crop(doc);
            }
            if ui.button("Whole picture").clicked() {
                self.crop = Some(doc.full());
            }
            if ui.button("Cancel").clicked() {
                self.settle(doc);
            }
            return;
        }
        let now = self.styled(doc);
        let (color, size) = (now.color, now.size);
        let ways = match now.kind {
            Kind::Highlight => Some((now.dim, [(true, "Dim the rest", "Darken everything around the area"), (false, "Marker", "Colour the area like a highlighter pen")])),
            Kind::Pixelate => {
                let tip = "For secrets, a filled rectangle is safer";
                Some((now.blur, [(false, "Blocks", tip), (true, "Blur", tip)]))
            }
            _ => None,
        };
        if let Some((is, ways)) = ways {
            for (way, name, tip) in ways {
                let on = is == way;
                let button = egui::Button::new(egui::RichText::new(name).color(Color32::WHITE)).fill(if on { ACCENT } else { theme::RAISED });
                if ui.add(button).on_hover_text(tip).clicked() && !on {
                    if now.kind == Kind::Highlight { self.set_dim(doc, way) } else { self.set_blur(doc, way) }
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
        }
        let colours = if now.kind == Kind::Pixelate || now.kind == Kind::Highlight && now.dim { &[][..] } else { &SWATCHES[..] };
        for &(c, name) in colours {
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 30.0), Sense::click());
            let on = c == color;
            ui.painter().circle(r.center(), if on || resp.hovered() { 9.0 } else { 8.0 }, c, Stroke::new(1.0, EDGE));
            if on {
                ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0, Color32::WHITE));
            }
            if resp.on_hover_text(name).clicked() {
                let marker = match self.selected {
                    Some(i) => doc.anns[i].kind == Kind::Highlight,
                    None => self.tool == Tool::Draw(Kind::Highlight),
                };
                *(if marker { &mut self.style.marker } else { &mut self.style.color }) = c;
                self.restyle(doc, |a| a.color = c);
            }
        }
        if !colours.is_empty() {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
        }
        if now.kind == Kind::Text {
            ui.scope(|ui| {
                ui.spacing_mut().button_padding = vec2(8.0, 3.0);
                ui.spacing_mut().interact_size.y = 30.0;
                self.text_options(ui, doc, &now);
            });
        }
        // Text has its own sizes, and a highlight has no lines.
        let widths = if matches!(now.kind, Kind::Text | Kind::Highlight) { 0 } else { SIZES.len() };
        for (n, s) in SIZES.into_iter().enumerate().take(widths) {
            let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
            let on = s == size;
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 7, if on { ACCENT } else { theme::RAISED });
            }
            ui.painter().circle_filled(r.center(), 2.0 + n as f32 * 1.8, Color32::WHITE);
            if resp.on_hover_text(["Thinnest", "Thin", "Medium", "Thick", "Thickest"][n]).clicked() {
                self.style.size = n;
                self.restyle(doc, |a| a.size = s);
            }
        }
        if now.kind != Kind::Highlight {
            ui.add_space(4.0);
            ui.separator();
        }
        if icon_button(ui, Icon::Undo, false, !doc.undo.is_empty(), "Undo (Ctrl+Z)").clicked() {
            self.undo(doc, false);
        }
        if icon_button(ui, Icon::Redo, false, !doc.redo.is_empty(), "Redo (Ctrl+Y)").clicked() {
            self.undo(doc, true);
        }
        if icon_button(ui, Icon::Trash, false, self.selected.is_some(), "Delete the selected mark (Del)").clicked() {
            self.delete(doc);
        }
    }

    pub fn zoom_controls(&mut self, ui: &mut Ui) {
        let ppp = ui.ctx().pixels_per_point();
        if ui.button("Fit").on_hover_text("Fit the picture in the window").clicked() {
            self.reset_view();
        }
        if ui.button("100%").on_hover_text("Real size").clicked() {
            self.real_size(ppp);
        }
        ui.label(egui::RichText::new(format!("{:.0}%", self.view.scale * ppp * 100.0)).color(MUTED));
    }

    fn restyle(&mut self, doc: &mut Doc, f: impl Fn(&mut Ann)) {
        if let Some(t) = &mut self.typing {
            let mut a = t.as_mark();
            f(&mut a);
            (t.color, t.size, t.face) = (a.color, a.size, a.face);
            t.frames = 0;
            if t.i.is_none() {
                return;
            }
        }
        if let Some(i) = self.selected.filter(|i| *i < doc.anns.len()) {
            doc.remember();
            f(&mut doc.anns[i]);
        }
    }

    pub fn canvas(&mut self, ui: &mut Ui, doc: &mut Doc) {
        let area = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(area, Sense::click_and_drag());
        let shown = if self.tool == Tool::Crop { doc.full() } else { doc.crop };
        self.layout(ui, &resp, area, shown);
        let view = self.view;
        let on_screen = view.rect(shown);

        let clip = ui.painter().with_clip_rect(area);
        clip.rect_filled(on_screen.expand(1.0), 0, Color32::BLACK);
        let p = clip.with_clip_rect(on_screen.intersect(area));
        p.image(doc.tex.id(), view.rect(doc.full()), FULL_UV, Color32::WHITE);

        self.pointer(ui, &resp, doc, shown);

        let edited = self.typing.as_ref().and_then(|t| t.i);
        let new = if let Drag::New(a) = &self.drag { Some(a) } else { None };
        let marks = doc.anns.iter().enumerate().filter(|(i, _)| Some(*i) != edited).map(|(_, a)| a);
        annot::draw_all(&p, marks.chain(new), view, &doc.img);
        if let Some(i) = self.selected.filter(|i| Some(*i) != edited && *i < doc.anns.len()) {
            self.outline(ui.ctx(), &clip, &doc.anns[i]);
        }
        if let Some(c) = self.crop {
            let r = view.rect(c);
            let dark = Color32::from_black_alpha(150);
            for part in [
                Rect::from_min_max(on_screen.min, pos2(on_screen.max.x, r.min.y)),
                Rect::from_min_max(pos2(on_screen.min.x, r.max.y), on_screen.max),
                Rect::from_min_max(pos2(on_screen.min.x, r.min.y), pos2(r.min.x, r.max.y)),
                Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(on_screen.max.x, r.max.y)),
            ] {
                if part.is_positive() {
                    p.rect_filled(part, 0, dark);
                }
            }
            clip.rect_stroke(r, 0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Middle);
            for g in grips(c) {
                knob(&clip, view.to_screen(g));
            }
        }
        self.text_field(ui, doc);
    }

    fn outline(&self, ctx: &egui::Context, p: &egui::Painter, a: &Ann) {
        let handles = a.handles();
        if handles.len() != 2 {
            let pad = if a.is_box() { 0.0 } else { 6.0 };
            p.rect_stroke(self.view.rect(a.bounds(ctx)).expand(pad), 2, Stroke::new(1.0, ACCENT), StrokeKind::Outside);
        }
        handles.iter().for_each(|h| knob(p, self.view.to_screen(*h)));
    }

    /// Works out where the picture sits, with zooming and scrolling.
    fn layout(&mut self, ui: &Ui, resp: &egui::Response, area: Rect, shown: Rect) {
        let ppp = ui.ctx().pixels_per_point();
        let room = area.shrink(24.0).size().max(Vec2::splat(20.0));
        let fit = (room.x / shown.width()).min(room.y / shown.height()).min(1.0 / ppp);
        if resp.contains_pointer() {
            let (zoom, scroll, at) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.latest_pos()));
            if zoom != 1.0 {
                let old = self.zoom.unwrap_or(fit);
                let new = (old * zoom).clamp(fit.min(0.05), 16.0 / ppp);
                // Keep the spot under the pointer where it is.
                let from = at.unwrap_or(area.center()) - area.center();
                self.pan = from - (from - self.pan) * (new / old);
                self.zoom = Some(new);
            } else if self.zoom.is_some() {
                self.pan += scroll;
            }
        }
        let scale = self.zoom.unwrap_or(fit);
        let size = shown.size() * scale;
        let limit = ((size - room) / 2.0).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-limit, limit);
        let min = area.center() + self.pan - size / 2.0;
        let snap = |v: f32| (v * ppp).round() / ppp;
        let min = pos2(snap(min.x), snap(min.y));
        self.view = View { offset: min - shown.min.to_vec2() * scale, scale };
    }

    fn pointer(&mut self, ui: &Ui, resp: &egui::Response, doc: &mut Doc, shown: Rect) {
        let ctx = ui.ctx().clone();
        let (pos, pressed, down, middle, delta, shift, space) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.button_down(PointerButton::Middle),
                i.pointer.delta(),
                i.modifiers.shift,
                i.key_down(Key::Space),
            )
        });
        let Some(pos) = pos else { return };
        let raw = self.view.to_image(pos);
        let at = raw.clamp(shown.min, shown.max);
        let slack = 7.0 / self.view.scale;

        if middle && resp.contains_pointer() {
            self.pan += delta;
            ctx.request_repaint();
        }
        if pressed && resp.contains_pointer() {
            if let Some(t) = &self.typing {
                if t.on_edge(pos) {
                    self.drag = Drag::Typing;
                    return;
                }
                self.finish_text(doc);
                self.selected = None;
                return;
            }
            self.press(&ctx, doc, raw, at, slack, space);
        }
        if resp.contains_pointer() && matches!(self.drag, Drag::None) {
            let over = self.selected.is_some_and(|i| handle_at(&doc.anns[i], raw, slack).is_some());
            ctx.set_cursor_icon(match self.tool {
                _ if space => CursorIcon::Grab,
                _ if self.typing.as_ref().is_some_and(|t| t.on_edge(pos)) => CursorIcon::Move,
                Tool::Draw(Kind::Text) if doc.anns.iter().any(|a| a.kind == Kind::Text && a.hit(&ctx, raw, slack)) => CursorIcon::Move,
                Tool::Crop | Tool::Draw(_) if !over => {
                    if self.tool == Tool::Draw(Kind::Text) { CursorIcon::Text } else { CursorIcon::Crosshair }
                }
                _ if over => CursorIcon::PointingHand,
                _ if doc.anns.iter().any(|a| a.hit(&ctx, raw, slack)) => CursorIcon::Move,
                _ => CursorIcon::Default,
            });
        }
        if down {
            self.dragging(doc, raw, at, shift, delta);
        } else {
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::New(a) if !a.is_empty() => {
                    doc.remember();
                    doc.anns.push(a);
                    self.selected = Some(doc.anns.len() - 1);
                }
                Drag::Move { i, saved: false, edit: true, .. } => self.edit_text(doc, i),
                Drag::Typing => {
                    // Back to typing.
                    if let Some(t) = &mut self.typing {
                        t.frames = 0;
                    }
                }
                Drag::Crop { orig, .. } => {
                    // A stray click is not a new crop.
                    if self.crop.is_some_and(|c| c.width() < 4.0 || c.height() < 4.0) {
                        self.crop = Some(orig);
                    }
                }
                _ => {}
            }
        }
        if self.tool == Tool::Select && resp.double_clicked() {
            if let Some(i) = self.selected.filter(|i| doc.anns[*i].kind == Kind::Text) {
                self.edit_text(doc, i);
            }
        }
    }

    fn edit_text(&mut self, doc: &Doc, i: usize) {
        let a = &doc.anns[i];
        self.drag = Drag::None;
        self.selected = Some(i);
        self.typing = Some(Typing { i: Some(i), at: a.a, text: a.text.clone(), color: a.color, size: a.size, face: a.face, frames: 0, rect: Rect::NOTHING });
    }

    fn press(&mut self, ctx: &egui::Context, doc: &mut Doc, raw: Pos2, at: Pos2, slack: f32, space: bool) {
        if space {
            self.drag = Drag::Pan;
            return;
        }
        if self.tool == Tool::Crop {
            let c = self.crop.unwrap_or(doc.crop);
            let grip = grips(c).iter().position(|g| g.distance(raw) < slack * 1.6);
            // Inside the area moves it, unless it still covers everything.
            let inside = c.contains(raw) && c != doc.full();
            self.drag = Drag::Crop { grip: grip.or(inside.then_some(4)), start: at, orig: c };
            return;
        }
        if let Some((i, h)) = self.selected.and_then(|i| handle_at(&doc.anns[i], raw, slack).map(|h| (i, h))) {
            self.drag = Drag::Handle { i, h, saved: false };
            return;
        }
        let hit = annot::topmost(ctx, &doc.anns, raw, slack);
        match self.tool {
            Tool::Select | Tool::Crop => {
                self.selected = hit;
                if let Some(i) = hit {
                    self.drag = Drag::Move { i, last: raw, saved: false, edit: false };
                }
            }
            Tool::Draw(Kind::Text) => {
                // Drag a text to move it, click it to change it.
                if let Some(i) = hit.filter(|i| doc.anns[*i].kind == Kind::Text) {
                    self.selected = Some(i);
                    self.drag = Drag::Move { i, last: raw, saved: false, edit: true };
                    return;
                }
                self.selected = None;
                let (color, size, face) = (self.style.color, self.style.text_size, self.style.face);
                let at = at - vec2(0.0, size * 0.6);
                self.typing = Some(Typing { i: None, at, text: String::new(), color, size, face, frames: 0, rect: Rect::NOTHING });
            }
            Tool::Draw(kind) => {
                self.selected = None;
                let mut a = self.fresh(kind, at);
                if kind == Kind::Step {
                    a.num = doc.anns.iter().map(|a| a.num).max().unwrap_or(0) + 1;
                }
                if kind == Kind::Pen {
                    a.pts.push(at);
                }
                self.drag = Drag::New(a);
            }
        }
    }

    fn dragging(&mut self, doc: &mut Doc, raw: Pos2, at: Pos2, shift: bool, delta: Vec2) {
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan => self.pan += delta,
            Drag::Typing => {
                if let Some(t) = &mut self.typing {
                    t.at += delta / self.view.scale;
                }
            }
            Drag::New(a) => match a.kind {
                Kind::Step => a.a = at,
                Kind::Pen => {
                    if a.pts.last().is_none_or(|l| l.distance(at) > 1.5) {
                        a.pts.push(at);
                    }
                }
                _ => a.b = if shift { constrain(a.kind, a.a, at) } else { at },
            },
            Drag::Move { i, last, saved, .. } => {
                // A click with a shaky hand is not a move.
                if raw != *last && (*saved || raw.distance(*last) * self.view.scale > 3.0) {
                    if !*saved {
                        doc.remember();
                        *saved = true;
                    }
                    doc.anns[*i].translate(raw - *last);
                    *last = raw;
                }
            }
            Drag::Handle { i, h, saved } => {
                if delta != Vec2::ZERO || *saved {
                    if !*saved {
                        doc.remember();
                        *saved = true;
                    }
                    doc.anns[*i].move_handle(*h, at);
                }
            }
            Drag::Crop { grip, start, orig } => {
                let full = doc.full();
                let mut c = *orig;
                match grip {
                    Some(4) => {
                        let d = (at - *start).clamp(full.min - orig.min, full.max - orig.max);
                        c = orig.translate(d);
                    }
                    Some(g) => {
                        // The opposite corner stays put.
                        c = Rect::from_two_pos(grips(*orig)[(*g + 2) % 4], at);
                    }
                    None if start.distance(at) > 3.0 => c = Rect::from_two_pos(*start, at),
                    None => {}
                }
                self.crop = Some(Rect::from_min_max(c.min.round(), c.max.round()).intersect(full));
            }
        }
    }

    fn text_field(&mut self, ui: &Ui, doc: &mut Doc) {
        let Some(t) = &mut self.typing else { return };
        let font = t.as_mark().font(self.view.scale);
        let pos = self.view.to_screen(t.at);
        let mut done = false;
        egui::Area::new(Id::new("typing")).fixed_pos(pos).constrain(false).order(egui::Order::Middle).show(ui.ctx(), |ui| {
            let width = ui
                .painter()
                .layout_no_wrap(t.text.clone(), font.clone(), t.color)
                .size()
                .x
                .max(font.size * 1.5)
                + font.size;
            let r = ui.add(
                egui::TextEdit::multiline(&mut t.text)
                    .id(Id::new("typing-field"))
                    .font(font.clone())
                    .text_color(t.color)
                    .margin(egui::Margin::ZERO)
                    .desired_rows(1)
                    .desired_width(width)
                    .frame(false),
            );
            t.rect = r.rect;
            ui.painter().rect_stroke(r.rect.expand(3.0), 3, Stroke::new(1.0, ACCENT), StrokeKind::Outside);
            if t.frames < 2 {
                r.request_focus();
                ui.ctx().request_repaint();
            }
            t.frames += 1;
            done = ui.input(|i| i.key_pressed(Key::Escape) || (i.modifiers.command && i.key_pressed(Key::Enter)));
        });
        if done {
            self.finish_text(doc);
        }
    }
}

fn knob(p: &egui::Painter, at: Pos2) {
    p.circle(at, 5.5, Color32::WHITE, Stroke::new(2.0, ACCENT));
}

fn grips(r: Rect) -> [Pos2; 4] {
    [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
}

fn handle_at(a: &Ann, p: Pos2, slack: f32) -> Option<usize> {
    a.handles().iter().position(|h| h.distance(p) < slack * 1.4)
}

/// Shift: straight or 45° lines, squares and circles.
fn constrain(kind: Kind, a: Pos2, b: Pos2) -> Pos2 {
    let d = b - a;
    if matches!(kind, Kind::Arrow | Kind::Line) {
        let step = std::f32::consts::FRAC_PI_4;
        return a + Vec2::angled((d.angle() / step).round() * step) * d.length();
    }
    let side = d.x.abs().max(d.y.abs());
    a + vec2(side * d.x.signum(), side * d.y.signum())
}
