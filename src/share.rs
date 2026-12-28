//! A picture with a result before and after, for sending to friends or showing in a video.
//!
//! egui lays it out and a small renderer turns its triangles into pixels, so the picture has the same size and sharpness
//! on every screen. It holds only what is visible on it: no user name, computer name or date.
use crate::ui::{bf, hf, paint_logo, setup, GREEN, MUTED, ORANGE, PURPLE, TEAL, TEXT};
use eframe::egui::{self, epaint, pos2, vec2, Align2, Color32, ColorImage, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::collections::HashMap;

pub const SIZE: [usize; 2] = [1600, 900];
const SITE: &str = "nexus-optimizer.github.io/NEXUS-OPTIMIZER";

/// One measured value before and after.
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub unit: &'static str,
    pub before: f32,
    pub after: f32,
    pub more_is_better: bool,
    /// Smaller differences say nothing; in percent, or in the unit when `absolute`.
    pub noise: f32,
    /// The difference in the unit itself: a percentage of a temperature means nothing.
    pub absolute: bool,
    /// The value of a full bar; `None` is the greater of the two.
    pub full: Option<f32>,
}
pub struct Picture { pub title: String, pub tag: String, pub about: String, pub rows: Vec<Row>, /** "before" in the user's language. */ pub earlier: String, pub note: String, /** Decimals with a comma. */ pub comma: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Verdict { Better, Worse, Same }
impl Row {
    fn change(&self) -> f32 { if self.absolute { self.after - self.before } else if self.before > 0.0 { (self.after / self.before - 1.0) * 100.0 } else { 0.0 } }
    fn verdict(&self) -> Verdict { let c = self.change(); if c.abs() < self.noise { Verdict::Same } else if (c > 0.0) == self.more_is_better { Verdict::Better } else { Verdict::Worse } }
    /// Without the sign: the arrow shows it.
    fn difference(&self, comma: bool) -> String {
        let c = self.change().abs();
        let t = if self.absolute || c >= 9.95 { format!("{c:.0}") } else { format!("{c:.1}") };
        format!("{}{}", if comma { t.replace('.', ",") } else { t }, if self.absolute { self.unit } else { "%" })
    }
}

fn font(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
fn bold(size: f32) -> FontId { FontId::new(size, bf()) }
fn heavy(size: f32) -> FontId { FontId::new(size, hf()) }
/// A see-through white, `a` steps brighter than what is under it.
fn veil(a: u8) -> Color32 { Color32::from_rgba_premultiplied(a, a, a, a) }
fn faded(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a) }

/// The largest size up to `size` at which the text fits.
fn fitting(p: &Painter, text: &str, family: fn(f32) -> FontId, size: f32, width: f32) -> FontId {
    let w = p.layout_no_wrap(text.into(), family(size), TEXT).size().x;
    family(if w > width { size * width / w } else { size })
}
fn glow(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for i in 0..=48 { let a = i as f32 / 48.0 * std::f32::consts::TAU; m.colored_vertex(c + r * vec2(a.cos(), a.sin()), Color32::TRANSPARENT); }
    for i in 1..=48 { m.add_triangle(0, i, i + 1); }
    p.add(Shape::mesh(m));
}

fn paint(p: &Painter, pic: &Picture) {
    let [w, h] = SIZE.map(|v| v as f32);
    let (left, right) = (80.0, w - 80.0);
    let mut back = Mesh::default();
    for (at, c) in [(pos2(0.0, 0.0), 14), (pos2(w, 0.0), 14), (pos2(0.0, h), 8), (pos2(w, h), 8)] { back.colored_vertex(at, Color32::from_rgb(c, c, c + 10)); }
    back.add_triangle(0, 1, 2);
    back.add_triangle(1, 3, 2);
    p.add(Shape::mesh(back));
    glow(p, pos2(120.0, 40.0), 760.0, faded(TEAL, 0.17));
    glow(p, pos2(w - 60.0, h - 40.0), 860.0, faded(PURPLE, 0.20));

    paint_logo(p, pos2(left + 32.0, 104.0), 32.0, 0.0);
    p.text(pos2(left + 84.0, 104.0), Align2::LEFT_CENTER, "NEXUS OPTIMIZER", bold(32.0), TEXT);
    if !pic.tag.is_empty() {
        let t = p.layout_no_wrap(pic.tag.clone(), bold(26.0), TEXT);
        let r = Rect::from_min_max(pos2(right - t.size().x - 48.0, 76.0), pos2(right, 132.0));
        p.rect(r, 28.0, veil(26), Stroke::new(1.5_f32, veil(56)), StrokeKind::Inside);
        p.galley(r.center() - t.size() / 2.0, t, TEXT);
    }
    p.text(pos2(left, 236.0), Align2::LEFT_CENTER, &pic.title, fitting(p, &pic.title, heavy, 76.0, right - left), TEXT);
    p.text(pos2(left, 306.0), Align2::LEFT_CENTER, &pic.about, fitting(p, &pic.about, font, 30.0, right - left), MUTED);

    let gap = 28.0;
    let width = (right - left - gap * (pic.rows.len() as f32 - 1.0)) / pic.rows.len().max(1) as f32;
    for (i, r) in pic.rows.iter().enumerate() {
        let x = left + i as f32 * (width + gap);
        tile(p, Rect::from_min_size(pos2(x, 372.0), vec2(width, 358.0)), r, pic);
    }
    p.text(pos2(left, 806.0), Align2::LEFT_CENTER, &pic.note, fitting(p, &pic.note, font, 25.0, 830.0), MUTED);
    p.text(pos2(right, 806.0), Align2::RIGHT_CENTER, SITE, bold(25.0), TEXT);
}

fn tile(p: &Painter, r: Rect, row: &Row, pic: &Picture) {
    p.rect(r, 30.0, veil(20), Stroke::new(1.5_f32, veil(40)), StrokeKind::Inside);
    let (x, end) = (r.left() + 36.0, r.right() - 36.0);
    p.text(pos2(x, r.top() + 48.0), Align2::LEFT_CENTER, &row.label, fitting(p, &row.label, font, 29.0, end - x), MUTED);
    let value = format!("{:.0}", row.after);
    let v = p.text(pos2(x - 3.0, r.top() + 134.0), Align2::LEFT_CENTER, &value, heavy(104.0), TEXT);
    p.text(pos2(v.right() + 10.0, v.bottom() - 27.0), Align2::LEFT_BOTTOM, row.unit, bold(38.0), MUTED);

    // the difference: an arrow and a number, so it doesn't depend on the colour alone
    let verdict = row.verdict();
    let color = match verdict { Verdict::Better => GREEN, Verdict::Worse => ORANGE, Verdict::Same => MUTED };
    let y = r.top() + 226.0;
    let mut at = x;
    if verdict == Verdict::Same { p.text(pos2(at, y), Align2::LEFT_CENTER, "≈", bold(32.0), color); at += 32.0; }
    else {
        let up = if row.change() > 0.0 { -1.0 } else { 1.0 };
        p.add(Shape::convex_polygon(vec![pos2(at, y - 9.0 * up), pos2(at + 24.0, y - 9.0 * up), pos2(at + 12.0, y + 11.0 * up)], color, Stroke::NONE));
        at += 36.0;
        at = p.text(pos2(at, y), Align2::LEFT_CENTER, row.difference(pic.comma), bold(32.0), TEXT).right() + 18.0;
    }
    let earlier = format!("{} {:.0} {}", pic.earlier, row.before, row.unit);
    p.text(pos2(at, y + 2.0), Align2::LEFT_CENTER, &earlier, fitting(p, &earlier, font, 27.0, end - at), MUTED);

    let full = row.full.unwrap_or(row.before.max(row.after)).max(0.001);
    for (n, (v, c)) in [(row.before, Color32::from_rgb(134, 137, 152)), (row.after, color)].into_iter().enumerate() {
        let y = r.top() + 274.0 + n as f32 * 24.0;
        let line = |to: f32| Rect::from_min_max(pos2(x, y), pos2(to, y + 14.0));
        p.rect_filled(line(end), 7.0, veil(16));
        p.rect_filled(line(x + ((end - x) * (v / full).clamp(0.0, 1.0)).max(14.0)), 7.0, c);
    }
}

pub fn draw(pic: &Picture) -> ColorImage {
    let ctx = egui::Context::default();
    setup(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0] as f32, SIZE[1] as f32));
    let frame = |draw: bool| ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| if draw { paint(&ctx.layer_painter(egui::LayerId::background()), pic); });
    // fonts are ready after the first frame; what it has already put into the texture is needed too
    let (first, out) = (frame(false), frame(true));
    let mut images = HashMap::new();
    for (id, d) in first.textures_delta.set.into_iter().chain(out.textures_delta.set) { put(&mut images, id, d); }
    let mut pixels = vec![Color32::BLACK; SIZE[0] * SIZE[1]];
    for part in ctx.tessellate(out.shapes, 1.0) {
        if let epaint::Primitive::Mesh(m) = part.primitive { if let Some(t) = images.get(&m.texture_id) { fill(&mut pixels, part.clip_rect, &m, t); } }
    }
    ColorImage { size: SIZE, pixels }
}

fn put(images: &mut HashMap<egui::TextureId, ColorImage>, id: egui::TextureId, d: epaint::ImageDelta) {
    let new = match &d.image { epaint::ImageData::Color(c) => (**c).clone(), epaint::ImageData::Font(f) => ColorImage { size: f.size, pixels: f.srgba_pixels(None).collect() } };
    let Some([x, y]) = d.pos else { images.insert(id, new); return };
    let Some(old) = images.get_mut(&id) else { return };
    for row in 0..new.size[1] { let to = (y + row) * old.size[0] + x; old.pixels[to..to + new.size[0]].copy_from_slice(&new.pixels[row * new.size[0]..(row + 1) * new.size[0]]); }
}

/// Paints the triangles over what is already there.
fn fill(pixels: &mut [Color32], clip: Rect, m: &Mesh, t: &ColorImage) {
    let floats = |c: Color32| c.to_array().map(|v| v as f32);
    let texel = |x: i32, y: i32| floats(t.pixels[y.clamp(0, t.size[1] as i32 - 1) as usize * t.size[0] + x.clamp(0, t.size[0] as i32 - 1) as usize]);
    let sample = |u: f32, v: f32| {
        let (x, y) = (u * t.size[0] as f32 - 0.5, v * t.size[1] as f32 - 0.5);
        let (fx, fy, x, y) = (x - x.floor(), y - y.floor(), x.floor() as i32, y.floor() as i32);
        let (a, b, c, d) = (texel(x, y), texel(x + 1, y), texel(x, y + 1), texel(x + 1, y + 1));
        std::array::from_fn::<f32, 4, _>(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
    };
    for tri in m.indices.chunks_exact(3) {
        let mut v = [0, 1, 2].map(|i| m.vertices[tri[i] as usize]);
        let edge = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) as f64 * (p.y - a.y) as f64 - (b.y - a.y) as f64 * (p.x - a.x) as f64;
        let mut area = edge(v[0].pos, v[1].pos, v[2].pos);
        if area < 0.0 { v.swap(1, 2); area = -area; }
        if area < 1e-9 { continue; }
        let range = |get: fn(&Pos2) -> f32, from: f32, to: f32, max: usize| {
            let (lo, hi) = v.iter().map(|v| get(&v.pos)).fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p), h.max(p)));
            (lo.max(from).floor().max(0.0) as usize)..(hi.min(to).ceil().clamp(0.0, max as f32) as usize)
        };
        let (xs, ys) = (range(|p| p.x, clip.left(), clip.right(), SIZE[0]), range(|p| p.y, clip.top(), clip.bottom(), SIZE[1]));
        // a pixel right on a shared edge belongs to one of the two triangles only
        let owns = |a: Pos2, b: Pos2| (b.y < a.y) || (b.y == a.y && b.x > a.x);
        let own = [owns(v[1].pos, v[2].pos), owns(v[2].pos, v[0].pos), owns(v[0].pos, v[1].pos)];
        let colors = v.map(|v| floats(v.color));
        for y in ys {
            for x in xs.clone() {
                let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let e = [edge(v[1].pos, v[2].pos, p), edge(v[2].pos, v[0].pos, p), edge(v[0].pos, v[1].pos, p)];
                if (0..3).any(|i| e[i] < 0.0 || (e[i] == 0.0 && !own[i])) { continue; }
                let k = e.map(|e| (e / area) as f32);
                let mix = |get: &dyn Fn(usize) -> f32| k[0] * get(0) + k[1] * get(1) + k[2] * get(2);
                let tex = sample(mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                let over: [f32; 4] = std::array::from_fn(|c| mix(&|i| colors[i][c]) * tex[c] / 255.0);
                let at = &mut pixels[y * SIZE[0] + x];
                let under = floats(*at);
                let n: [u8; 4] = std::array::from_fn(|c| (over[c] + under[c] * (1.0 - over[3] / 255.0)).round().clamp(0.0, 255.0) as u8);
                *at = Color32::from_rgba_premultiplied(n[0], n[1], n[2], 255);
            }
        }
    }
}

pub fn png(image: &ColorImage) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, image.size[0] as u32, image.size[1] as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    e.write_header().and_then(|mut w| w.write_image_data(&rgb)).map_err(|e| e.to_string())?;
    Ok(out)
}

/// A file name from any title.
pub fn file_name(title: &str) -> String {
    let t: String = title.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let t = t.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if t.is_empty() { "NEXUS.png".into() } else { format!("NEXUS-{t}.png") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(before: f32, after: f32, more: bool, noise: f32, absolute: bool) -> Row { Row { label: "Pobór prądu".into(), unit: if absolute { "°C" } else { "W" }, before, after, more_is_better: more, noise, absolute, full: None } }
    fn picture(rows: Vec<Row>) -> Picture { Picture { title: "GeForce RTX 5060 Ti".into(), tag: "Ciszej i chłodniej".into(), about: "rdzeń +255 MHz · zegar do 2670 MHz".into(), rows, earlier: "wcześniej".into(), note: "Zmierzone w teście NEXUSA. W grach wynik może być inny.".into(), comma: true } }

    #[test]
    fn differences_are_named_honestly() {
        let (power, temp, speed) = (row(155.0, 104.0, false, 1.0, false), row(68.0, 54.0, false, 1.0, true), row(100.0, 95.3, true, 2.0, false));
        assert_eq!([&power, &temp, &speed].map(|r| (r.verdict(), r.difference(true))), [(Verdict::Better, "33%".into()), (Verdict::Better, "14°C".into()), (Verdict::Worse, "4,7%".into())]);
        assert_eq!(row(100.0, 99.0, true, 2.0, false).verdict(), Verdict::Same);
        assert_eq!(row(0.0, 50.0, true, 2.0, false).verdict(), Verdict::Same, "nothing to compare with");
        assert_eq!([file_name("GeForce RTX 5060 Ti: quiet"), file_name("—")], ["NEXUS-GeForce-RTX-5060-Ti-quiet.png", "NEXUS.png"]);
    }

    #[test]
    fn a_shared_edge_is_painted_once() {
        let mut m = Mesh::default();
        for p in [(100.0, 100.0), (200.0, 100.0), (200.0, 200.0), (100.0, 200.0)] { m.colored_vertex(pos2(p.0, p.1), Color32::from_rgba_premultiplied(100, 100, 100, 100)); }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        let mut px = vec![Color32::BLACK; SIZE[0] * SIZE[1]];
        fill(&mut px, Rect::EVERYTHING, &m, &ColorImage { size: [1, 1], pixels: vec![Color32::WHITE] });
        // all of the square, each pixel once, nothing outside
        assert_eq!(px.iter().filter(|c| c.r() == 100).count(), 100 * 100);
        assert!(px.iter().all(|c| c.r() == 100 || c.r() == 0));
    }

    #[test]
    fn the_picture_can_be_read_back() {
        let image = draw(&picture(vec![row(155.0, 104.0, false, 1.0, false)]));
        let data = png(&image).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(&data)).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut buf).unwrap();
        assert_eq!((r.info().width, r.info().height, buf.len()), (1600, 900, 1600 * 900 * 3));
        assert!(buf.chunks(3).filter(|c| c.iter().all(|v| *v > 230)).count() > 3000, "there is text on it");
        if let Ok(to) = std::env::var("NEXUS_OUT") {
            let rows = vec![row(155.0, 104.0, false, 1.0, false), Row { label: "Temperatura".into(), full: Some(100.0), ..row(68.0, 54.0, false, 1.0, true) }, Row { label: "Szybkość".into(), unit: "%", ..row(100.0, 95.3, true, 2.0, false) }];
            std::fs::write(to, png(&draw(&picture(rows))).unwrap()).unwrap();
        }
    }
}
