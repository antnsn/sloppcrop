//! Marks on a screenshot: the model, how they are drawn, and the export.
//! The same drawing code is used on screen and for the exported picture.

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, epaint, pos2, vec2,
};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Arrow,
    Line,
    Rect,
    Fill,
    Ellipse,
    Pen,
    Text,
    Highlight,
    Step,
    Pixelate,
}

/// One mark. All positions and sizes are in picture pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Ann {
    pub kind: Kind,
    pub a: Pos2,
    pub b: Pos2,
    pub pts: Vec<Pos2>,
    pub text: String,
    pub num: u32,
    pub color: Color32,
    /// Thickness of lines, or the height of text.
    pub size: f32,
    /// For text: one of `theme::faces`.
    pub face: usize,
    /// For highlights: darken everything else instead of colouring the area.
    pub dim: bool,
    /// For hiding details: smooth instead of blocks.
    pub blur: bool,
}

impl Ann {
    pub fn new(kind: Kind, at: Pos2, color: Color32, size: f32) -> Self {
        Self { kind, a: at, b: at, pts: vec![], text: String::new(), num: 0, color, size, face: 0, dim: false, blur: false }
    }

    pub fn is_box(&self) -> bool {
        matches!(self.kind, Kind::Rect | Kind::Fill | Kind::Ellipse | Kind::Highlight | Kind::Pixelate)
    }

    pub fn font(&self, scale: f32) -> FontId {
        FontId::new(self.size * scale, crate::theme::family(self.face))
    }

    fn dims(&self) -> bool {
        self.kind == Kind::Highlight && self.dim
    }

    pub fn step_radius(&self) -> f32 {
        self.size * 2.4 + 9.0
    }

    pub fn bounds(&self, ctx: &egui::Context) -> Rect {
        match self.kind {
            Kind::Pen => {
                let mut r = Rect::from_min_max(self.a, self.a);
                self.pts.iter().for_each(|p| r.extend_with(*p));
                r
            }
            Kind::Text => {
                let size = ctx.fonts(|f| f.layout_no_wrap(self.text.clone(), self.font(1.0), self.color).size());
                Rect::from_min_size(self.a, size)
            }
            Kind::Step => Rect::from_center_size(self.a, Vec2::splat(self.step_radius() * 2.0)),
            _ => Rect::from_two_pos(self.a, self.b),
        }
    }

    /// `slack` is how far off (in picture pixels) a click may be.
    pub fn hit(&self, ctx: &egui::Context, p: Pos2, slack: f32) -> bool {
        let reach = self.size / 2.0 + slack;
        match self.kind {
            Kind::Arrow | Kind::Line => seg_dist(p, self.a, self.b) <= reach.max(self.size),
            Kind::Pen => self.pts.windows(2).any(|w| seg_dist(p, w[0], w[1]) <= reach),
            _ => self.bounds(ctx).expand(slack).contains(p),
        }
    }

    pub fn translate(&mut self, d: Vec2) {
        self.a += d;
        self.b += d;
        self.pts.iter_mut().for_each(|p| *p += d);
    }

    /// Points that can be dragged to reshape the mark.
    pub fn handles(&self) -> Vec<Pos2> {
        match self.kind {
            Kind::Arrow | Kind::Line => vec![self.a, self.b],
            _ if self.is_box() => vec![self.a, pos2(self.b.x, self.a.y), self.b, pos2(self.a.x, self.b.y)],
            _ => vec![],
        }
    }

    pub fn move_handle(&mut self, i: usize, p: Pos2) {
        if self.is_box() {
            match i {
                0 => self.a = p,
                1 => (self.b.x, self.a.y) = (p.x, p.y),
                2 => self.b = p,
                _ => (self.a.x, self.b.y) = (p.x, p.y),
            }
        } else if i == 0 {
            self.a = p;
        } else {
            self.b = p;
        }
    }

    /// Too small to be meant: a click without a drag.
    pub fn is_empty(&self) -> bool {
        match self.kind {
            Kind::Text => self.text.trim().is_empty(),
            Kind::Step => false,
            Kind::Pen => self.pts.len() < 2,
            Kind::Arrow | Kind::Line => self.a.distance(self.b) < 4.0,
            _ => (self.a.x - self.b.x).abs() < 3.0 || (self.a.y - self.b.y).abs() < 3.0,
        }
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// Where the picture sits: screen = offset + picture * scale.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub offset: Pos2,
    pub scale: f32,
}

impl View {
    pub const IDENTITY: View = View { offset: Pos2::ZERO, scale: 1.0 };
    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        self.offset + p.to_vec2() * self.scale
    }
    pub fn to_image(&self, p: Pos2) -> Pos2 {
        ((p - self.offset) / self.scale).to_pos2()
    }
    pub fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(r.min), self.to_screen(r.max))
    }
}

pub fn ink_on(c: Color32) -> Color32 {
    let lum = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if lum > 160.0 { Color32::from_rgb(25, 25, 28) } else { Color32::WHITE }
}

/// The topmost mark at a spot. A dimming highlight comes last, or nothing inside it could be reached.
pub fn topmost(ctx: &egui::Context, anns: &[Ann], p: Pos2, slack: f32) -> Option<usize> {
    let find = |dims: bool| anns.iter().rposition(|a| a.dims() == dims && a.hit(ctx, p, slack));
    find(false).or_else(|| find(true))
}

/// All marks on a picture. Dimming lies on the picture itself, under arrows and text, and is shared:
/// two highlights leave two bright areas instead of darkening each other.
pub fn draw_all<'a>(p: &Painter, anns: impl Iterator<Item = &'a Ann> + Clone, v: View, base: &RgbaImage) {
    let full = Rect::from_min_size(Pos2::ZERO, vec2(base.width() as f32, base.height() as f32));
    let bright: Vec<Rect> = anns.clone().filter(|a| a.dims()).map(|a| Rect::from_two_pos(a.a, a.b).intersect(full)).filter(|r| r.is_positive()).collect();
    if bright.is_empty() {
        anns.filter(|a| !a.dims()).for_each(|a| draw(p, a, v, base));
        return;
    }
    // Blocks stand in for the picture, so they are dimmed with it.
    anns.clone().filter(|a| a.kind == Kind::Pixelate).for_each(|a| draw(p, a, v, base));
    dim_around(p, full, &bright, v);
    anns.filter(|a| !a.dims() && a.kind != Kind::Pixelate).for_each(|a| draw(p, a, v, base));
}

fn dim_around(p: &Painter, full: Rect, bright: &[Rect], v: View) {
    let cuts = |f: fn(&Rect) -> [f32; 2]| {
        let mut all: Vec<f32> = bright.iter().chain([&full]).flat_map(f).collect();
        all.sort_by(f32::total_cmp);
        all.dedup();
        all
    };
    let (xs, ys) = (cuts(|r| [r.min.x, r.max.x]), cuts(|r| [r.min.y, r.max.y]));
    let mut mesh = Mesh::default();
    for y in ys.windows(2) {
        for x in xs.windows(2) {
            let cell = Rect::from_min_max(pos2(x[0], y[0]), pos2(x[1], y[1]));
            if !bright.iter().any(|b| b.contains(cell.center())) {
                mesh.add_colored_rect(v.rect(cell), Color32::from_black_alpha(150));
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

fn draw(p: &Painter, ann: &Ann, v: View, base: &RgbaImage) {
    let (a, b, w) = (v.to_screen(ann.a), v.to_screen(ann.b), ann.size * v.scale);
    let stroke = Stroke::new(w, ann.color);
    let rect = Rect::from_two_pos(a, b);
    match ann.kind {
        Kind::Line => {
            p.line_segment([a, b], stroke);
            p.circle_filled(a, w / 2.0, ann.color);
            p.circle_filled(b, w / 2.0, ann.color);
        }
        Kind::Arrow => {
            let len = a.distance(b);
            if len < 0.5 {
                return;
            }
            let dir = (b - a) / len;
            let side = vec2(-dir.y, dir.x);
            let head = (w * 4.2).min(len * 0.6);
            let neck = b - dir * head * 0.85;
            // A shaft that widens towards the head.
            let (thin, wide) = (w * 0.28, w * 0.62);
            p.circle_filled(a, thin, ann.color);
            p.add(Shape::convex_polygon(
                vec![a - side * thin, neck - side * wide, neck + side * wide, a + side * thin],
                ann.color,
                Stroke::NONE,
            ));
            let base = b - dir * head;
            p.add(Shape::convex_polygon(
                vec![b, base + side * head * 0.52, base - side * head * 0.52],
                ann.color,
                Stroke::NONE,
            ));
        }
        Kind::Rect => {
            p.rect_stroke(rect, radius(w * 0.8), stroke, StrokeKind::Middle);
        }
        Kind::Fill => {
            p.rect_filled(rect, radius(2.0 * v.scale), ann.color);
        }
        Kind::Ellipse => {
            p.add(epaint::EllipseShape::stroke(rect.center(), rect.size() / 2.0, stroke));
        }
        Kind::Highlight => {
            p.rect_filled(rect, radius(2.0 * v.scale), ann.color.gamma_multiply(0.42));
        }
        Kind::Pen => {
            let pts: Vec<Pos2> = ann.pts.iter().map(|q| v.to_screen(*q)).collect();
            // A dot on each point rounds the joints and the ends.
            pts.iter().for_each(|q| {
                p.circle_filled(*q, w / 2.0, ann.color);
            });
            p.add(Shape::line(pts, stroke));
        }
        Kind::Text => {
            let galley = p.layout_no_wrap(ann.text.clone(), ann.font(v.scale), ann.color);
            p.galley(a, galley, ann.color);
        }
        Kind::Step => {
            let r = ann.step_radius() * v.scale;
            p.circle_filled(a, r, ann.color);
            let ink = ink_on(ann.color);
            let galley = p.layout_no_wrap(ann.num.to_string(), FontId::proportional(r * 1.25), ink);
            p.galley(a - galley.size() / 2.0, galley, ink);
        }
        Kind::Pixelate if ann.blur => blur(p, ann, v, base),
        Kind::Pixelate => pixelate(p, ann, v, base),
    }
}

fn radius(r: f32) -> CornerRadius {
    CornerRadius::same(r.clamp(0.0, 200.0) as u8)
}

/// Covers an area with coarse blocks, each the average colour of what it hides.
fn pixelate(p: &Painter, ann: &Ann, v: View, base: &RgbaImage) {
    let full = Rect::from_min_size(Pos2::ZERO, vec2(base.width() as f32, base.height() as f32));
    let area = Rect::from_two_pos(ann.a, ann.b).intersect(full);
    if !area.is_positive() {
        return;
    }
    let block = (ann.size * 1.6 + 6.0).round().max((area.area() / 40_000.0).sqrt().ceil());
    let mut mesh = Mesh::default();
    let mut y = (area.min.y / block).floor() * block;
    while y < area.max.y {
        let mut x = (area.min.x / block).floor() * block;
        while x < area.max.x {
            let cell = Rect::from_min_size(pos2(x, y), Vec2::splat(block));
            mesh.add_colored_rect(v.rect(cell.intersect(area)), average(base, cell.intersect(full)));
            x += block;
        }
        y += block;
    }
    p.add(Shape::mesh(mesh));
}

/// Covers an area with a soft version of what it hides: colours averaged around the points of a grid,
/// evened out with their neighbours, and blended from point to point.
fn blur(p: &Painter, ann: &Ann, v: View, base: &RgbaImage) {
    let full = Rect::from_min_size(Pos2::ZERO, vec2(base.width() as f32, base.height() as f32));
    let area = Rect::from_two_pos(ann.a, ann.b).intersect(full);
    if !area.is_positive() {
        return;
    }
    let want = (ann.size + 4.0).max((area.area() / 40_000.0).sqrt());
    let (nx, ny) = ((area.width() / want).ceil().max(1.0) as usize, (area.height() / want).ceil().max(1.0) as usize);
    let step = vec2(area.width() / nx as f32, area.height() / ny as f32);
    let (cols, rows) = (nx + 1, ny + 1);
    let at = |i: usize| area.min + vec2((i % cols) as f32 * step.x, (i / cols) as f32 * step.y);
    let mut soft: Vec<[f32; 3]> = (0..cols * rows)
        .map(|i| {
            let c = average(base, Rect::from_center_size(at(i), step.max(Vec2::splat(2.0))).intersect(full));
            [c.r(), c.g(), c.b()].map(f32::from)
        })
        .collect();
    for across in [true, false, true, false] {
        let old = soft.clone();
        for (i, c) in soft.iter_mut().enumerate() {
            let (x, y) = ((i % cols) as i32, (i / cols) as i32);
            let near = |d: i32| if across { (y * cols as i32 + (x + d).clamp(0, nx as i32)) as usize } else { ((y + d).clamp(0, ny as i32) * cols as i32 + x) as usize };
            *c = std::array::from_fn(|k| [(-2, 1.0), (-1, 4.0), (0, 6.0), (1, 4.0), (2, 1.0)].iter().map(|(d, w)| old[near(*d)][k] * w).sum::<f32>() / 16.0);
        }
    }
    let mut mesh = Mesh::default();
    for (i, c) in soft.iter().enumerate() {
        let [r, g, b] = c.map(|c| c.round() as u8);
        mesh.colored_vertex(v.to_screen(at(i)), Color32::from_rgb(r, g, b));
    }
    for i in (0..cols * ny).filter(|i| i % cols < nx) {
        let [a, b, c, d] = [i, i + 1, i + cols, i + cols + 1].map(|i| i as u32);
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(c, b, d);
    }
    p.add(Shape::mesh(mesh));
}

fn average(img: &RgbaImage, r: Rect) -> Color32 {
    let (mut sum, mut n) = ([0u32; 3], 0u32);
    for y in r.min.y as u32..(r.max.y as u32).min(img.height()) {
        for x in r.min.x as u32..(r.max.x as u32).min(img.width()) {
            let c = img.get_pixel(x, y).0;
            (0..3).for_each(|i| sum[i] += c[i] as u32);
            n += 1;
        }
    }
    let n = n.max(1);
    Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
}

/// The finished picture: the screenshot with its marks, cut to `crop`.
pub fn export(base: &RgbaImage, anns: &[Ann], crop: Rect) -> RgbaImage {
    let mut out = base.clone();
    if !anns.is_empty() {
        paint_onto(&mut out, |p| draw_all(p, anns.iter(), View::IDENTITY, base));
    }
    let (x, y) = (crop.min.x.round() as u32, crop.min.y.round() as u32);
    let (w, h) = (crop.width().round() as u32, crop.height().round() as u32);
    if (x, y, w, h) == (0, 0, out.width(), out.height()) {
        return out;
    }
    image::imageops::crop_imm(&out, x, y, w.max(1), h.max(1)).to_image()
}

/// Runs egui drawing without a window and rasterises it onto a picture.
pub fn paint_onto(out: &mut RgbaImage, draw: impl Fn(&Painter)) {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::fonts());
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(out.width() as f32, out.height() as f32));
    let input = egui::RawInput { screen_rect: Some(screen), max_texture_side: Some(8192), ..Default::default() };
    let full = ctx.run(input, |ctx| {
        draw(&Painter::new(ctx.clone(), egui::LayerId::background(), screen));
    });
    // The first change to the font picture is always the whole of it; later ones patch it.
    let mut atlas = egui::ColorImage::filled([1, 1], Color32::WHITE);
    for (id, delta) in &full.textures_delta.set {
        if *id != egui::TextureId::default() {
            continue;
        }
        let egui::ImageData::Color(img) = &delta.image;
        match delta.pos {
            None => atlas = (**img).clone(),
            Some([px, py]) => {
                for y in 0..img.size[1] {
                    let to = (py + y) * atlas.size[0] + px;
                    atlas.pixels[to..to + img.size[0]]
                        .copy_from_slice(&img.pixels[y * img.size[0]..(y + 1) * img.size[0]]);
                }
            }
        }
    }
    for prim in ctx.tessellate(full.shapes, 1.0) {
        if let epaint::Primitive::Mesh(mesh) = prim.primitive {
            for t in mesh.indices.chunks_exact(3) {
                triangle(out, &atlas, [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]));
            }
        }
    }
}

fn sample(atlas: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = atlas.size;
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |x: f32, y: f32| {
        let (x, y) = (x.clamp(0.0, w as f32 - 1.0) as usize, y.clamp(0.0, h as f32 - 1.0) as usize);
        atlas.pixels[y * w + x].to_array().map(|c| c as f32 / 255.0)
    };
    let (p, q, r, s) = (at(x.floor(), y.floor()), at(x.floor() + 1.0, y.floor()), at(x.floor(), y.floor() + 1.0), at(x.floor() + 1.0, y.floor() + 1.0));
    [0, 1, 2, 3].map(|i| (p[i] * (1.0 - fx) + q[i] * fx) * (1.0 - fy) + (r[i] * (1.0 - fx) + s[i] * fx) * fy)
}

fn triangle(out: &mut RgbaImage, atlas: &egui::ColorImage, mut v: [epaint::Vertex; 3]) {
    let edge = |a: Pos2, b: Pos2, x: f64, y: f64| {
        (b.x as f64 - a.x as f64) * (y - a.y as f64) - (b.y as f64 - a.y as f64) * (x - a.x as f64)
    };
    let mut area = edge(v[0].pos, v[1].pos, v[2].pos.x as f64, v[2].pos.y as f64);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    if area < 0.0 {
        v.swap(1, 2);
        area = -area;
    }
    // A pixel on a shared edge belongs to exactly one triangle.
    let owns = |a: Pos2, b: Pos2| (a.y == b.y && b.x > a.x) || b.y < a.y;
    let own = [owns(v[1].pos, v[2].pos), owns(v[2].pos, v[0].pos), owns(v[0].pos, v[1].pos)];
    let min = |f: fn(&epaint::Vertex) -> f32| v.iter().map(f).fold(f32::MAX, f32::min);
    let max = |f: fn(&epaint::Vertex) -> f32| v.iter().map(f).fold(f32::MIN, f32::max);
    let (x0, x1) = (min(|v| v.pos.x).floor().max(0.0) as u32, (max(|v| v.pos.x).ceil().max(0.0) as u32).min(out.width()));
    let (y0, y1) = (min(|v| v.pos.y).floor().max(0.0) as u32, (max(|v| v.pos.y).ceil().max(0.0) as u32).min(out.height()));
    let cols = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let w = [edge(v[1].pos, v[2].pos, px, py), edge(v[2].pos, v[0].pos, px, py), edge(v[0].pos, v[1].pos, px, py)];
            if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !own[i])) {
                continue;
            }
            let k = w.map(|w| (w / area) as f32);
            let mix = |f: &dyn Fn(usize) -> f32| k[0] * f(0) + k[1] * f(1) + k[2] * f(2);
            let tex = sample(atlas, mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
            let src: [f32; 4] = std::array::from_fn(|c| mix(&|i| cols[i][c]) * tex[c]);
            let Rgba(dst) = out.get_pixel_mut(x, y);
            for c in 0..4 {
                dst[c] = ((src[c] + dst[c] as f32 / 255.0 * (1.0 - src[3])) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}
