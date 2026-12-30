//! The full-screen step where the person picks an area or a window on a frozen picture of the screen.

use crate::theme::{ACCENT, pill};
use crate::win::{Mode, Monitor, PICKER_EXTRA, PxRect, WinInfo};
use eframe::egui::{
    self, Color32, CursorIcon, Key, Painter, PointerButton, Pos2, Rect, Stroke, StrokeKind, TextureHandle, Vec2, pos2, vec2,
};
use image::RgbaImage;

pub struct Overlay {
    pub mode: Mode,
    pub img: RgbaImage,
    pub tex: TextureHandle,
    pub mon: Monitor,
    pub wins: Vec<WinInfo>,
    pub start: Option<Pos2>,
    pub placed: bool,
    /// Frames still to draw before the person gets to see it.
    pub unseen: u8,
    /// Stands in for the pointer when showing a demo.
    pub demo_pos: Option<Pos2>,
}

pub enum Pick {
    Cancel,
    Take(PxRect),
}

const AREA_HINT: &str = "Drag over the area you want   ·   Esc to cancel";
const FULL_UV: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1.0, y: 1.0 } };

impl Overlay {
    fn size(&self) -> Vec2 {
        vec2(self.img.width() as f32, self.img.height() as f32)
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> Option<Pick> {
        let mut screen = ctx.screen_rect();
        if self.demo_pos.is_none() {
            screen.max.y -= PICKER_EXTRA as f32 / ctx.pixels_per_point();
        }
        // Picture pixels per screen point.
        let k = self.size() / screen.size();
        let p = Painter::new(ctx.clone(), egui::LayerId::background(), screen);
        p.image(self.tex.id(), screen, FULL_UV, Color32::WHITE);
        ctx.set_cursor_icon(CursorIcon::Crosshair);

        let (cancel, pos, pressed, released, down) = ctx.input(|i| {
            (
                i.key_pressed(Key::Escape) || i.pointer.button_pressed(PointerButton::Secondary),
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.primary_down(),
            )
        });
        let pos = pos.or(self.demo_pos);
        if cancel || ctx.input(|i| i.viewport().close_requested()) {
            return Some(Pick::Cancel);
        }
        let shade = Color32::from_black_alpha(115);
        let hint = pos2(screen.center().x, screen.min.y + 44.0);

        if self.mode == Mode::Window {
            let hit = pos.and_then(|q| {
                let q = q - screen.min;
                let (x, y) = ((q.x * k.x) as i32, (q.y * k.y) as i32);
                self.wins.iter().find(|w| w.rect.contains(x, y))
            });
            match hit {
                Some(w) => {
                    let r = to_points(w.rect, screen, k);
                    shade_around(&p, screen, r, shade);
                    p.rect_filled(r, 0, ACCENT.gamma_multiply(0.18));
                    p.rect_stroke(r, 0, Stroke::new(3.0, ACCENT), StrokeKind::Inside);
                    let name: String = w.title.chars().take(60).collect();
                    pill(&p, r.center(), &name, 15.0);
                    if pressed {
                        return Some(Pick::Take(w.rect));
                    }
                }
                None => {
                    p.rect_filled(screen, 0, shade);
                }
            }
            pill(&p, hint, "Click a window to capture it   ·   Esc to cancel", 14.0);
            return None;
        }

        if pressed {
            self.start = pos;
        }
        let Some(pos) = pos.map(|q| q.clamp(screen.min, screen.max)) else {
            p.rect_filled(screen, 0, shade);
            pill(&p, hint, AREA_HINT, 14.0);
            return None;
        };
        if let Some(start) = self.start {
            let px = to_pixels(Rect::from_two_pos(start, pos), screen, k, self.size());
            let r = to_points(px, screen, k);
            shade_around(&p, screen, r, shade);
            p.rect_stroke(r, 0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Outside);
            let below = r.max.y + 18.0 < screen.max.y - 14.0;
            let label = pos2(r.center().x, if below { r.max.y + 18.0 } else { r.max.y - 18.0 });
            pill(&p, label, &format!("{} × {}", px.w, px.h), 13.0);
            if released || (!down && self.demo_pos.is_none()) {
                self.start = None;
                if px.w >= 4 && px.h >= 4 {
                    return Some(Pick::Take(px));
                }
            }
        } else {
            p.rect_filled(screen, 0, shade);
            let thin = Stroke::new(1.0, Color32::from_white_alpha(150));
            p.hline(screen.x_range(), pos.y, thin);
            p.vline(pos.x, screen.y_range(), thin);
            pill(&p, hint, AREA_HINT, 14.0);
        }
        self.loupe(&p, screen, pos, k);
        None
    }

    /// A magnified look at the pixels under the pointer.
    fn loupe(&self, p: &Painter, screen: Rect, pos: Pos2, k: Vec2) {
        const SIDE: f32 = 112.0;
        const PIXELS: f32 = 15.0;
        let mut c = pos + vec2(82.0, 82.0);
        if c.x + SIDE > screen.max.x {
            c.x = pos.x - 82.0;
        }
        if c.y + SIDE > screen.max.y {
            c.y = pos.y - 82.0;
        }
        let r = Rect::from_center_size(c, Vec2::splat(SIDE));
        let at = (pos - screen.min) * k;
        let mid = pos2(at.x.floor() + 0.5, at.y.floor() + 0.5);
        let uv = Rect::from_min_max(
            ((mid - Vec2::splat(PIXELS / 2.0)).to_vec2() / self.size()).to_pos2(),
            ((mid + Vec2::splat(PIXELS / 2.0)).to_vec2() / self.size()).to_pos2(),
        );
        p.image(self.tex.id(), r, uv, Color32::WHITE);
        p.rect_stroke(Rect::from_center_size(c, Vec2::splat(SIDE / PIXELS)), 0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
        p.rect_stroke(r, 0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
    }
}

fn shade_around(p: &Painter, s: Rect, r: Rect, c: Color32) {
    for part in [
        Rect::from_min_max(s.min, pos2(s.max.x, r.min.y)),
        Rect::from_min_max(pos2(s.min.x, r.max.y), s.max),
        Rect::from_min_max(pos2(s.min.x, r.min.y), pos2(r.min.x, r.max.y)),
        Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(s.max.x, r.max.y)),
    ] {
        if part.is_positive() {
            p.rect_filled(part, 0, c);
        }
    }
}

fn to_points(r: PxRect, screen: Rect, k: Vec2) -> Rect {
    Rect::from_min_size(screen.min + vec2(r.x as f32, r.y as f32) / k, vec2(r.w as f32, r.h as f32) / k)
}

fn to_pixels(r: Rect, screen: Rect, k: Vec2, max: Vec2) -> PxRect {
    let a = ((r.min - screen.min) * k).round().clamp(Vec2::ZERO, max);
    let b = ((r.max - screen.min) * k).round().clamp(Vec2::ZERO, max);
    PxRect { x: a.x as i32, y: a.y as i32, w: (b.x - a.x) as i32, h: (b.y - a.y) as i32 }
}
