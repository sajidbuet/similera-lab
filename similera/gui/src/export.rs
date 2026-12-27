// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Image export of the waveform: a small vector scene is built from the waveform model (see `Wave::export_scene`) and written as
//   * SVG text (own writer, <text> with a generic font stack, nothing external),
//   * a PNG (own software rasteriser: filled polygons with 2x supersampling, glyph outlines read with `skrifa` from egui's built-in fonts),
//   * a Windows clipboard image (CF_DIB plus the registered "PNG" format), through raw user32/kernel32 declarations (no new crate).
// Everything here is independent of egui drawing, so it is unit tested without a window.
#![allow(dead_code)]

pub type Rgba = [u8; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor { Start, Middle, End }

#[derive(Clone, Debug)]
pub enum Prim {
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Option<Rgba>, stroke: Option<(Rgba, f32)> },
    Line { a: (f32, f32), b: (f32, f32), col: Rgba, width: f32, dash: Option<(f32, f32)> },
    Poly { pts: Vec<(f32, f32)>, fill: Option<Rgba>, stroke: Option<(Rgba, f32)> },
    /// `y` is the vertical middle of the text.
    Text { x: f32, y: f32, anchor: Anchor, size: f32, mono: bool, col: Rgba, text: String },
}

#[derive(Clone, Debug)]
pub struct Item { pub clip: Option<[f32; 4]>, pub prim: Prim }

#[derive(Clone, Debug)]
pub struct Scene { pub w: f32, pub h: f32, pub bg: Rgba, pub items: Vec<Item> }

#[derive(Clone, Copy, Debug)]
pub struct ExportOpts { pub names: bool, pub whole: bool, pub light: bool, pub scale: u8 }

impl Default for ExportOpts { fn default() -> Self { ExportOpts { names: true, whole: false, light: false, scale: 1 } } }

impl Scene {
    pub fn new(w: f32, h: f32, bg: Rgba) -> Scene { Scene { w, h, bg, items: vec![] } }
    pub fn add(&mut self, clip: Option<[f32; 4]>, prim: Prim) { self.items.push(Item { clip, prim }); }
    pub fn rect(&mut self, clip: Option<[f32; 4]>, x: f32, y: f32, w: f32, h: f32, fill: Option<Rgba>, stroke: Option<(Rgba, f32)>) { self.add(clip, Prim::Rect { x, y, w, h, fill, stroke }); }
    pub fn line(&mut self, clip: Option<[f32; 4]>, a: (f32, f32), b: (f32, f32), col: Rgba, width: f32) { self.add(clip, Prim::Line { a, b, col, width, dash: None }); }
    pub fn dashed(&mut self, clip: Option<[f32; 4]>, a: (f32, f32), b: (f32, f32), col: Rgba, width: f32, on: f32, off: f32) { self.add(clip, Prim::Line { a, b, col, width, dash: Some((on, off)) }); }
    pub fn text(&mut self, clip: Option<[f32; 4]>, x: f32, y: f32, anchor: Anchor, size: f32, mono: bool, col: Rgba, text: &str) { self.add(clip, Prim::Text { x, y, anchor, size, mono, col, text: text.to_string() }); }
}

// ---------------------------------------------------------------- SVG

pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&apos;"),
                  c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => o.push(' '), // control characters are not allowed in XML 1.0
                  c => o.push(c) }
    }
    o
}

fn num(x: f32) -> String { let s = format!("{:.2}", x); s.trim_end_matches('0').trim_end_matches('.').to_string() }
fn rgb(c: Rgba) -> String { format!("rgb({},{},{})", c[0], c[1], c[2]) }
fn alpha_attr(name: &str, c: Rgba) -> String { if c[3] == 255 { String::new() } else { format!(" {}=\"{}\"", name, num(c[3] as f32 / 255.0)) } }
const SANS: &str = "'Segoe UI','Helvetica Neue',Arial,sans-serif";
const MONO: &str = "Consolas,'Courier New',monospace";

pub fn to_svg(scene: &Scene) -> String {
    let mut clips: Vec<[f32; 4]> = vec![];
    for it in &scene.items { if let Some(c) = it.clip { if !clips.contains(&c) { clips.push(c); } } }
    let mut s = String::new();
    s.push_str(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n", w = num(scene.w), h = num(scene.h)));
    s.push_str("<title>SIMILERA waveform</title>\n");
    if !clips.is_empty() {
        s.push_str("<defs>");
        for (i, c) in clips.iter().enumerate() { s.push_str(&format!("<clipPath id=\"c{}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>", i, num(c[0]), num(c[1]), num(c[2] - c[0]), num(c[3] - c[1]))); }
        s.push_str("</defs>\n");
    }
    s.push_str(&format!("<rect width=\"{}\" height=\"{}\" fill=\"{}\"{}/>\n", num(scene.w), num(scene.h), rgb(scene.bg), alpha_attr("fill-opacity", scene.bg)));
    for it in &scene.items {
        let clip = it.clip.map(|c| format!(" clip-path=\"url(#c{})\"", clips.iter().position(|x| *x == c).unwrap_or(0))).unwrap_or_default();
        match &it.prim {
            Prim::Rect { x, y, w, h, fill, stroke } => {
                s.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", num(*x), num(*y), num(*w), num(*h)));
                match fill { Some(f) => s.push_str(&format!(" fill=\"{}\"{}", rgb(*f), alpha_attr("fill-opacity", *f))), None => s.push_str(" fill=\"none\"") }
                if let Some((c, wd)) = stroke { s.push_str(&format!(" stroke=\"{}\" stroke-width=\"{}\"{}", rgb(*c), num(*wd), alpha_attr("stroke-opacity", *c))); }
                s.push_str(&format!("{clip}/>\n"));
            }
            Prim::Line { a, b, col, width, dash } => {
                s.push_str(&format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"{}", num(a.0), num(a.1), num(b.0), num(b.1), rgb(*col), num(*width), alpha_attr("stroke-opacity", *col)));
                if let Some((on, off)) = dash { s.push_str(&format!(" stroke-dasharray=\"{} {}\"", num(*on), num(*off))); }
                s.push_str(&format!("{clip}/>\n"));
            }
            Prim::Poly { pts, fill, stroke } => {
                let p: Vec<String> = pts.iter().map(|q| format!("{},{}", num(q.0), num(q.1))).collect();
                s.push_str(&format!("<polygon points=\"{}\"", p.join(" ")));
                match fill { Some(f) => s.push_str(&format!(" fill=\"{}\"{}", rgb(*f), alpha_attr("fill-opacity", *f))), None => s.push_str(" fill=\"none\"") }
                if let Some((c, wd)) = stroke { s.push_str(&format!(" stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"{}", rgb(*c), num(*wd), alpha_attr("stroke-opacity", *c))); }
                s.push_str(&format!("{clip}/>\n"));
            }
            Prim::Text { x, y, anchor, size, mono, col, text } => {
                let a = match anchor { Anchor::Start => "start", Anchor::Middle => "middle", Anchor::End => "end" };
                s.push_str(&format!("<text x=\"{}\" y=\"{}\" text-anchor=\"{}\" font-size=\"{}\" font-family=\"{}\" fill=\"{}\"{}{clip}>{}</text>\n", num(*x), num(*y + size * 0.35), a, num(*size), if *mono { MONO } else { SANS }, rgb(*col), alpha_attr("fill-opacity", *col), xml_escape(text)));
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

// ---------------------------------------------------------------- rasteriser

struct Canvas { w: usize, h: usize, px: Vec<u8> }

impl Canvas {
    fn new(w: usize, h: usize, bg: Rgba) -> Canvas {
        let mut px = vec![0u8; w * h * 4];
        for p in px.chunks_exact_mut(4) { p.copy_from_slice(&[bg[0], bg[1], bg[2], 255]); }
        Canvas { w, h, px }
    }

    /// Fills the union of closed contours (non-zero winding rule) with `col`, inside the clip box (canvas pixels, x0 y0 x1 y1).
    fn fill(&mut self, contours: &[Vec<(f32, f32)>], col: Rgba, clip: [f32; 4]) {
        let (mut ymin, mut ymax) = (f32::MAX, f32::MIN);
        for c in contours { for p in c { ymin = ymin.min(p.1); ymax = ymax.max(p.1); } }
        if ymin > ymax { return; }
        let y0 = ymin.max(clip[1]).max(0.0).floor() as usize;
        let y1 = (ymax.min(clip[3]).min(self.h as f32)).ceil().max(0.0) as usize;
        let a = col[3] as u32;
        let mut xs: Vec<(f32, i32)> = vec![];
        for y in y0..y1 {
            let yc = y as f32 + 0.5;
            xs.clear();
            for c in contours {
                let n = c.len();
                for i in 0..n {
                    let (p, q) = (c[i], c[(i + 1) % n]);
                    if (p.1 <= yc && q.1 > yc) || (q.1 <= yc && p.1 > yc) {
                        xs.push((p.0 + (yc - p.1) * (q.0 - p.0) / (q.1 - p.1), if q.1 > p.1 { 1 } else { -1 }));
                    }
                }
            }
            if xs.len() < 2 { continue; }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut wind = 0;
            for i in 0..xs.len() - 1 {
                wind += xs[i].1;
                if wind == 0 { continue; }
                let xa = (xs[i].0 - 0.5).ceil().max(clip[0]).max(0.0) as usize;
                let xb = ((xs[i + 1].0 - 0.5).ceil().min(clip[2]).min(self.w as f32)).max(0.0) as usize;
                for x in xa..xb {
                    let o = (y * self.w + x) * 4;
                    if a == 255 { self.px[o] = col[0]; self.px[o + 1] = col[1]; self.px[o + 2] = col[2]; }
                    else { for k in 0..3 { self.px[o + k] = ((col[k] as u32 * a + self.px[o + k] as u32 * (255 - a) + 127) / 255) as u8; } }
                }
            }
        }
    }
}

fn line_quad(a: (f32, f32), b: (f32, f32), w: f32, extend: bool) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 { let h = w * 0.5; return vec![(a.0 - h, a.1 - h), (a.0 + h, a.1 - h), (a.0 + h, a.1 + h), (a.0 - h, a.1 + h)]; }
    let (ux, uy) = (dx / len, dy / len);
    let h = w * 0.5;
    let e = if extend { h } else { 0.0 };
    let (a, b) = ((a.0 - ux * e, a.1 - uy * e), (b.0 + ux * e, b.1 + uy * e));
    let (nx, ny) = (-uy * h, ux * h);
    vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]
}

fn dash_segments(a: (f32, f32), b: (f32, f32), on: f32, off: f32) -> Vec<((f32, f32), (f32, f32))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    let mut v = vec![];
    if len < 1e-6 || on <= 0.0 { return v; }
    let (ux, uy) = (dx / len, dy / len);
    let mut t = 0.0;
    while t < len {
        let e = (t + on).min(len);
        v.push(((a.0 + ux * t, a.1 + uy * t), (a.0 + ux * e, a.1 + uy * e)));
        t += on + off.max(0.0);
        if v.len() > 100_000 { break; }
    }
    v
}

// ---- text
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

pub struct FontBytes { pub sans: Vec<u8>, pub mono: Vec<u8> }

/// egui's built-in fonts (the same ones the UI falls back to), independent of the fonts installed on the PC.
pub fn builtin_fonts() -> FontBytes {
    let defs = eframe::egui::FontDefinitions::default();
    let get = |fam: eframe::egui::FontFamily| -> Vec<u8> {
        defs.families.get(&fam).and_then(|v| v.first()).and_then(|n| defs.font_data.get(n)).map(|d| AsRef::<[u8]>::as_ref(&*d.font).to_vec()).unwrap_or_default()
    };
    FontBytes { sans: get(eframe::egui::FontFamily::Proportional), mono: get(eframe::egui::FontFamily::Monospace) }
}

struct Pen { done: Vec<Vec<(f32, f32)>>, cur: Vec<(f32, f32)>, ox: f32, oy: f32 }
impl Pen {
    fn p(&self, x: f32, y: f32) -> (f32, f32) { (self.ox + x, self.oy - y) }
    fn flush(&mut self) { if self.cur.len() > 2 { self.done.push(std::mem::take(&mut self.cur)); } else { self.cur.clear(); } }
}
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.flush(); let p = self.p(x, y); self.cur.push(p); }
    fn line_to(&mut self, x: f32, y: f32) { let p = self.p(x, y); self.cur.push(p); }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let a = *self.cur.last().unwrap_or(&(self.ox, self.oy)); let c = self.p(cx, cy); let b = self.p(x, y);
        for i in 1..=8 { let t = i as f32 / 8.0; let u = 1.0 - t; self.cur.push((u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)); }
    }
    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let a = *self.cur.last().unwrap_or(&(self.ox, self.oy)); let c0 = self.p(c0x, c0y); let c1 = self.p(c1x, c1y); let b = self.p(x, y);
        for i in 1..=10 { let t = i as f32 / 10.0; let u = 1.0 - t; self.cur.push((u * u * u * a.0 + 3.0 * u * u * t * c0.0 + 3.0 * u * t * t * c1.0 + t * t * t * b.0, u * u * u * a.1 + 3.0 * u * u * t * c0.1 + 3.0 * u * t * t * c1.1 + t * t * t * b.1)); }
    }
    fn close(&mut self) { self.flush(); }
}

/// Width of `text` at `size` pixels in the given font (characters without a glyph count as half an em).
pub fn text_width(font: &[u8], text: &str, size: f32) -> f32 {
    let Ok(f) = FontRef::new(font) else { return text.chars().count() as f32 * size * 0.55 };
    let (cm, gm) = (f.charmap(), f.glyph_metrics(Size::new(size), LocationRef::default()));
    text.chars().map(|c| cm.map(c).and_then(|g| gm.advance_width(g)).unwrap_or(size * 0.5)).sum()
}

/// Glyph outlines of `text` as closed contours in canvas pixels; (x, baseline y) is the start of the text.
fn text_contours(font: &[u8], text: &str, size: f32, x: f32, base: f32) -> Vec<Vec<(f32, f32)>> {
    let Ok(f) = FontRef::new(font) else { return vec![] };
    let (cm, gm, outlines) = (f.charmap(), f.glyph_metrics(Size::new(size), LocationRef::default()), f.outline_glyphs());
    let mut pen = Pen { done: vec![], cur: vec![], ox: x, oy: base };
    for ch in text.chars() {
        let Some(g) = cm.map(ch) else { pen.ox += size * 0.5; continue };
        if let Some(og) = outlines.get(g) { let _ = og.draw(DrawSettings::unhinted(Size::new(size), LocationRef::default()), &mut pen); pen.flush(); }
        pen.ox += gm.advance_width(g).unwrap_or(size * 0.5);
    }
    pen.flush();
    pen.done
}

/// Renders the scene at `scale` points-to-pixels (1, 2, 4 ...). Returns width, height and RGBA bytes (opaque). Errors instead of allocating more
/// than about 400 MB of working memory or an image side over 16384 pixels.
pub fn rasterize(scene: &Scene, scale: f32, fonts: &FontBytes) -> Result<(u32, u32, Vec<u8>), String> {
    let ss: usize = if scale <= 2.0 { 2 } else { 1 };
    let k = scale * ss as f32;
    let (ow, oh) = ((scene.w * scale).ceil().max(1.0) as usize, (scene.h * scale).ceil().max(1.0) as usize);
    if ow > 16384 || oh > 16384 { return Err(format!("the image would be {ow} x {oh} pixels; the limit is 16384 on a side. Use a smaller scale, the visible range, or zoom out first")); }
    let (w, h) = (ow * ss, oh * ss);
    if w * h * 4 > 400_000_000 { return Err("the image is too large to render in memory; use a smaller scale or the visible range".into()); }
    let mut cv = Canvas::new(w, h, scene.bg);
    let full = [0.0, 0.0, w as f32, h as f32];
    for it in &scene.items {
        let clip = it.clip.map(|c| [c[0] * k, c[1] * k, c[2] * k, c[3] * k]).unwrap_or(full);
        let sc = |p: (f32, f32)| (p.0 * k, p.1 * k);
        match &it.prim {
            Prim::Rect { x, y, w: rw, h: rh, fill, stroke } => {
                let pts = vec![sc((*x, *y)), sc((*x + rw, *y)), sc((*x + rw, *y + rh)), sc((*x, *y + rh))];
                if let Some(f) = fill { cv.fill(&[pts.clone()], *f, clip); }
                if let Some((c, wd)) = stroke { for i in 0..4 { cv.fill(&[line_quad(pts[i], pts[(i + 1) % 4], wd * k, true)], *c, clip); } }
            }
            Prim::Line { a, b, col, width, dash } => {
                match dash {
                    None => cv.fill(&[line_quad(sc(*a), sc(*b), width * k, false)], *col, clip),
                    Some((on, off)) => for (p, q) in dash_segments(*a, *b, *on, *off) { cv.fill(&[line_quad(sc(p), sc(q), width * k, false)], *col, clip); },
                }
            }
            Prim::Poly { pts, fill, stroke } => {
                let p: Vec<(f32, f32)> = pts.iter().map(|q| sc(*q)).collect();
                if p.len() < 2 { continue; }
                if let Some(f) = fill { cv.fill(&[p.clone()], *f, clip); }
                if let Some((c, wd)) = stroke { for i in 0..p.len() { cv.fill(&[line_quad(p[i], p[(i + 1) % p.len()], wd * k, true)], *c, clip); } }
            }
            Prim::Text { x, y, anchor, size, mono, col, text } => {
                let font = if *mono { &fonts.mono } else { &fonts.sans };
                if font.is_empty() { continue; }
                let px = size * k;
                let tw = text_width(font, text, px);
                let x0 = match anchor { Anchor::Start => x * k, Anchor::Middle => x * k - tw * 0.5, Anchor::End => x * k - tw };
                let contours = text_contours(font, text, px, x0, (y + size * 0.35) * k);
                if !contours.is_empty() { cv.fill(&contours, *col, clip); }
            }
        }
    }
    if ss == 1 { return Ok((ow as u32, oh as u32, cv.px)); }
    // box filter down to the output size
    let mut out = vec![255u8; ow * oh * 4];
    for y in 0..oh { for x in 0..ow {
        let mut acc = [0u32; 3];
        for dy in 0..ss { for dx in 0..ss { let o = ((y * ss + dy) * w + x * ss + dx) * 4; for c in 0..3 { acc[c] += cv.px[o + c] as u32; } } }
        let o = (y * ow + x) * 4;
        for c in 0..3 { out[o + c] = (acc[c] / (ss * ss) as u32) as u8; }
    } }
    Ok((ow as u32, oh as u32, out))
}

pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Bytes of a CF_DIB clipboard block: BITMAPINFOHEADER (40 bytes) followed by bottom-up 32-bit BGRX rows.
pub fn dib_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut d = Vec::with_capacity(40 + (w * h * 4) as usize);
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(h as i32).to_le_bytes()); // positive height: bottom-up
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    d.extend_from_slice(&(w * h * 4).to_le_bytes());
    d.extend_from_slice(&[0u8; 16]);
    for y in (0..h as usize).rev() {
        for x in 0..w as usize { let o = (y * w as usize + x) * 4; d.extend_from_slice(&[rgba[o + 2], rgba[o + 1], rgba[o], 255]); }
    }
    d
}

// ---------------------------------------------------------------- file names

/// `<project>-wave-<YYYYMMDD>-<HHMMSS>.<ext>`; characters that are not letters, digits, `_`, `-` or `.` in the project name become `_`.
pub fn export_file_name(project: &str, ext: &str, t: (u16, u16, u16, u16, u16, u16)) -> String {
    let mut p: String = project.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' { c } else { '_' }).collect();
    p = p.trim_matches('.').to_string();
    if p.is_empty() { p = "waveform".into(); }
    format!("{}-wave-{:04}{:02}{:02}-{:02}{:02}{:02}.{}", p, t.0, t.1, t.2, t.3, t.4, t.5, ext)
}

#[cfg(windows)]
pub fn local_time() -> (u16, u16, u16, u16, u16, u16) {
    #[repr(C)] #[derive(Default)] struct SystemTime { y: u16, mo: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
    #[link(name = "kernel32")] extern "system" { fn GetLocalTime(t: *mut SystemTime); }
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    (st.y, st.mo, st.d, st.h, st.mi, st.s)
}
#[cfg(not(windows))]
pub fn local_time() -> (u16, u16, u16, u16, u16, u16) { (1970, 1, 1, 0, 0, 0) }

// ---------------------------------------------------------------- clipboard

#[cfg(windows)]
mod clip {
    #[link(name = "user32")]
    extern "system" {
        pub fn OpenClipboard(h: isize) -> i32;
        pub fn CloseClipboard() -> i32;
        pub fn EmptyClipboard() -> i32;
        pub fn SetClipboardData(fmt: u32, h: isize) -> isize;
        pub fn GetClipboardData(fmt: u32) -> isize;
        pub fn IsClipboardFormatAvailable(fmt: u32) -> i32;
        pub fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GlobalAlloc(flags: u32, size: usize) -> isize;
        pub fn GlobalLock(h: isize) -> *mut u8;
        pub fn GlobalUnlock(h: isize) -> i32;
        pub fn GlobalSize(h: isize) -> usize;
        pub fn GlobalFree(h: isize) -> isize;
    }
    pub const CF_DIB: u32 = 8;
    pub const CF_UNICODETEXT: u32 = 13;
    pub const GMEM_MOVEABLE: u32 = 2;
}

#[cfg(windows)]
fn put_global(fmt: u32, data: &[u8]) -> Result<(), String> {
    unsafe {
        let h = clip::GlobalAlloc(clip::GMEM_MOVEABLE, data.len());
        if h == 0 { return Err("GlobalAlloc failed".into()); }
        let p = clip::GlobalLock(h);
        if p.is_null() { clip::GlobalFree(h); return Err("GlobalLock failed".into()); }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        clip::GlobalUnlock(h);
        if clip::SetClipboardData(fmt, h) == 0 { clip::GlobalFree(h); return Err("SetClipboardData failed".into()); }
    }
    Ok(())
}

/// Puts the image on the Windows clipboard as CF_DIB and as the registered "PNG" format.
#[cfg(windows)]
pub fn copy_image_to_clipboard(w: u32, h: u32, rgba: &[u8], png: &[u8]) -> Result<(), String> {
    let dib = dib_bytes(w, h, rgba);
    unsafe {
        let mut opened = false;
        for _ in 0..10 { if clip::OpenClipboard(0) != 0 { opened = true; break; } std::thread::sleep(std::time::Duration::from_millis(30)); }
        if !opened { return Err("the clipboard is in use by another program".into()); }
        clip::EmptyClipboard();
        let r1 = put_global(clip::CF_DIB, &dib);
        let name: Vec<u16> = "PNG\0".encode_utf16().collect();
        let fmt = clip::RegisterClipboardFormatW(name.as_ptr());
        let r2 = if fmt != 0 && !png.is_empty() { put_global(fmt, png) } else { Ok(()) };
        clip::CloseClipboard();
        r1?; let _ = r2;
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn copy_image_to_clipboard(_w: u32, _h: u32, _rgba: &[u8], _png: &[u8]) -> Result<(), String> { Err("the clipboard is only supported on Windows".into()) }

/// Puts text on the Windows clipboard as CF_UNICODETEXT (line breaks as CR LF). This build of eframe has no clipboard support (no `arboard` in the
/// dependency tree), so `egui::Context::copy_text` alone does nothing: found 2026-12-03 when "Copy report" left the clipboard unchanged.
#[cfg(windows)]
pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut u: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().collect();
    u.push(0);
    let bytes: Vec<u8> = u.iter().flat_map(|c| c.to_le_bytes()).collect();
    unsafe {
        let mut opened = false;
        for _ in 0..10 { if clip::OpenClipboard(0) != 0 { opened = true; break; } std::thread::sleep(std::time::Duration::from_millis(30)); }
        if !opened { return Err("the clipboard is in use by another program".into()); }
        clip::EmptyClipboard();
        let r = put_global(clip::CF_UNICODETEXT, &bytes);
        clip::CloseClipboard();
        r
    }
}
#[cfg(not(windows))]
pub fn copy_text_to_clipboard(_text: &str) -> Result<(), String> { Err("the clipboard is only supported on Windows".into()) }

/// Text on the Windows clipboard, if any.
#[cfg(windows)]
pub fn clipboard_text() -> Option<String> {
    unsafe {
        // another program (Windows' clipboard history, for one) may hold the clipboard for a moment after a change: retry as the copy does
        let mut opened = false;
        for _ in 0..10 { if clip::OpenClipboard(0) != 0 { opened = true; break; } std::thread::sleep(std::time::Duration::from_millis(30)); }
        if !opened { return None; }
        let mut r = None;
        let h = clip::GetClipboardData(clip::CF_UNICODETEXT);
        if h != 0 {
            let p = clip::GlobalLock(h) as *const u16;
            if !p.is_null() {
                let n = clip::GlobalSize(h) / 2;
                let s = std::slice::from_raw_parts(p, n);
                let end = s.iter().position(|c| *c == 0).unwrap_or(n);
                r = Some(String::from_utf16_lossy(&s[..end]).replace("\r\n", "\n"));
                clip::GlobalUnlock(h);
            }
        }
        clip::CloseClipboard();
        r
    }
}
#[cfg(not(windows))]
pub fn clipboard_text() -> Option<String> { None }

/// The text the window library's private clipboard always holds (see `link_clipboard`); never shown, never put on the Windows clipboard.
#[cfg(windows)]
const CLIP_MARK: &str = "\u{0}similera-windows-clipboard\u{0}";

/// Connects every text field to the Windows clipboard. This build of eframe keeps a private clipboard: Ctrl+C in a field did not reach other
/// programs, and Ctrl+V gave the text last copied inside SIMILERA, or nothing at all when there was none (found 2026-12-27). At the end of each
/// pass a copied text goes to Windows and a mark takes its place in the private clipboard; Ctrl+V then always arrives as a Paste event with
/// the mark, which `fill_paste` replaces by the text on the Windows clipboard at that moment.
#[cfg(windows)]
pub fn link_clipboard(ctx: &eframe::egui::Context) {
    let primed = std::sync::atomic::AtomicBool::new(false);
    ctx.on_end_pass("similera clipboard", std::sync::Arc::new(move |ui: &mut eframe::egui::Ui| {
        let ctx = ui.ctx().clone();
        let prime = !primed.swap(true, std::sync::atomic::Ordering::Relaxed);
        let copied = ctx.output_mut(|o| {
            let mut last = None;
            for c in o.commands.iter_mut() {
                if let eframe::egui::OutputCommand::CopyText(t) = c { if t != CLIP_MARK { last = Some(std::mem::replace(t, CLIP_MARK.to_string())); } }
            }
            if prime { o.commands.push(eframe::egui::OutputCommand::CopyText(CLIP_MARK.to_string())); }
            last
        });
        if let Some(t) = copied { let _ = copy_text_to_clipboard(&t); }
    }));
}
#[cfg(not(windows))]
pub fn link_clipboard(_ctx: &eframe::egui::Context) {}

/// Puts the Windows clipboard's text into the Paste events of `link_clipboard`; an event is dropped when the clipboard holds no text (a picture).
#[cfg(windows)]
pub fn fill_paste(events: &mut Vec<eframe::egui::Event>) {
    events.retain_mut(|e| match e {
        eframe::egui::Event::Paste(t) if t == CLIP_MARK => match clipboard_text() { Some(x) if !x.is_empty() => { *t = x; true } _ => false },
        _ => true,
    });
}
/// SIMILERA Web: Ctrl+V already carries the browser's text (eframe's own paste event); only the text a menu's Paste asked for is added here.
#[cfg(target_arch = "wasm32")]
pub fn fill_paste(events: &mut Vec<eframe::egui::Event>) {
    if let Ok(mut v) = WEB_PASTE.lock() { events.extend(v.drain(..).map(eframe::egui::Event::Paste)); }
}
#[cfg(not(any(windows, target_arch = "wasm32")))]
pub fn fill_paste(_events: &mut Vec<eframe::egui::Event>) {}

/// The events of a menu's Paste item (on Windows the same path as Ctrl+V). A browser gives the clipboard's text to a click only after a request
/// it may ask the user about: nothing now, and `fill_paste` adds the text when it comes.
#[cfg(windows)]
pub fn paste_events(_ctx: &eframe::egui::Context) -> Vec<eframe::egui::Event> { vec![eframe::egui::Event::Paste(CLIP_MARK.to_string())] }
#[cfg(target_arch = "wasm32")]
pub fn paste_events(ctx: &eframe::egui::Context) -> Vec<eframe::egui::Event> {
    let clip = web_sys::window().filter(|w| w.is_secure_context()).map(|w| w.navigator().clipboard());
    // a browser without readText has no such function: the call would throw, so it is looked up first
    let Some(clip) = clip.filter(|c| js_sys::Reflect::get(c, &"readText".into()).is_ok_and(|f| f.is_function())) else { crate::dlgutil::web_notice(WEB_PASTE_NO); return vec![] };
    let (promise, ctx) = (clip.read_text(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        match wasm_bindgen_futures::JsFuture::from(promise).await {
            Ok(t) => {
                let t = t.as_string().unwrap_or_default().replace("\r\n", "\n");
                if !t.is_empty() { if let Ok(mut v) = WEB_PASTE.lock() { v.push(t); } }
            }
            Err(_) => crate::dlgutil::web_notice(WEB_PASTE_NO),
        }
        ctx.request_repaint();
    });
    vec![]
}
#[cfg(not(any(windows, target_arch = "wasm32")))]
pub fn paste_events(_ctx: &eframe::egui::Context) -> Vec<eframe::egui::Event> { vec![] }
/// Texts the browser gave to a menu's Paste, for the next frame.
#[cfg(target_arch = "wasm32")]
static WEB_PASTE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
#[cfg(target_arch = "wasm32")]
const WEB_PASTE_NO: &str = "The browser did not give SIMILERA the clipboard's text: click in the editor and press Ctrl+V, which needs no permission";

/// Copy text (a button or a menu item): the window's clipboard link puts it on the Windows clipboard at the end of the pass; in a browser eframe
/// puts it on the browser's clipboard.
pub fn copy_text(ctx: &eframe::egui::Context, text: String) {
    ctx.copy_text(text);
}

/// Size (width, height) of the DIB on the clipboard, if there is one (used by tests and the README check).
#[cfg(windows)]
pub fn clipboard_dib_size() -> Option<(u32, u32, usize)> {
    unsafe {
        if clip::OpenClipboard(0) == 0 { return None; }
        let mut r = None;
        if clip::IsClipboardFormatAvailable(clip::CF_DIB) != 0 {
            let h = clip::GetClipboardData(clip::CF_DIB);
            if h != 0 {
                let p = clip::GlobalLock(h);
                if !p.is_null() {
                    let len = clip::GlobalSize(h);
                    if len >= 40 { let b = std::slice::from_raw_parts(p, 40); r = Some((u32::from_le_bytes([b[4], b[5], b[6], b[7]]), i32::from_le_bytes([b[8], b[9], b[10], b[11]]).unsigned_abs(), len)); }
                    clip::GlobalUnlock(h);
                }
            }
        }
        clip::CloseClipboard();
        r
    }
}
#[cfg(not(windows))]
pub fn clipboard_dib_size() -> Option<(u32, u32, usize)> { None }

#[cfg(test)]
/// A small well-formedness check: every opening tag is closed or self-closed, attribute values are quoted, no stray `&` or `<` in text.
pub(crate) fn well_formed(x: &str) -> Result<(), String> {
    let mut stack: Vec<String> = vec![];
    let b = x.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            let end = x[i..].find('>').ok_or("unterminated tag")? + i;
            let tag = &x[i + 1..end];
            if tag.starts_with('?') || tag.starts_with('!') { i = end + 1; continue; }
            if let Some(name) = tag.strip_prefix('/') { if stack.pop().as_deref() != Some(name.trim()) { return Err(format!("mismatched </{name}>")); } }
            else {
                let self_closed = tag.ends_with('/');
                let name = tag.trim_end_matches('/').split_whitespace().next().unwrap_or("").to_string();
                if tag.matches('"').count() % 2 != 0 { return Err(format!("odd quotes in <{tag}>")); }
                if tag.contains('<') { return Err("'<' inside a tag".into()); }
                if !self_closed { stack.push(name); }
            }
            i = end + 1;
        } else if b[i] == b'&' {
            let end = x[i..].find(';').ok_or("unterminated entity")? + i;
            if !["amp", "lt", "gt", "quot", "apos"].contains(&&x[i + 1..end]) { return Err(format!("unknown entity &{};", &x[i + 1..end])); }
            i = end + 1;
        } else { i += 1; }
    }
    if stack.is_empty() { Ok(()) } else { Err(format!("unclosed {:?}", stack)) }
}


#[cfg(test)]
pub mod tests {
    use super::*;

    fn scene() -> Scene {
        let mut s = Scene::new(120.0, 60.0, [255, 255, 255, 255]);
        let clip = Some([10.0, 0.0, 120.0, 60.0]);
        s.rect(None, 0.0, 0.0, 10.0, 60.0, Some([240, 240, 240, 255]), None);
        s.line(clip, (10.0, 30.0), (100.0, 30.0), [0, 128, 0, 255], 2.0);
        s.dashed(clip, (10.0, 10.0), (100.0, 10.0), [200, 120, 0, 255], 2.0, 5.0, 3.0);
        s.add(clip, Prim::Poly { pts: vec![(20.0, 40.0), (30.0, 35.0), (60.0, 35.0), (70.0, 40.0), (60.0, 45.0), (30.0, 45.0)], fill: Some([0, 128, 0, 60]), stroke: Some(([0, 128, 0, 255], 1.5)) });
        s.text(None, 2.0, 20.0, Anchor::Start, 10.0, false, [0, 0, 0, 255], "A<B & \"C\" 'd'");
        s.text(None, 60.0, 50.0, Anchor::Middle, 10.0, true, [0, 0, 0, 255], "1F");
        s
    }

    /// One test at a time uses the real Windows clipboard.
    pub static CLIPBOARD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// "Copy report", "Copy command", "Copy message" and the other text copies reach the real Windows clipboard (eframe has no clipboard support in this build).
    /// The previous clipboard text is put back afterwards.
    #[cfg(windows)]
    #[test]
    fn text_reaches_the_windows_clipboard() {
        let _g = CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = clipboard_text();
        let s = "SIMILERA environment check\nline two with \u{e9} and \u{4e2d}";
        copy_text_to_clipboard(s).unwrap();
        assert_eq!(clipboard_text().as_deref(), Some(s));
        copy_text_to_clipboard("").unwrap();
        assert_eq!(clipboard_text().as_deref(), Some(""));
        if let Some(o) = old { let _ = copy_text_to_clipboard(&o); }
    }

    /// Ctrl+C in a text field reaches the Windows clipboard, and Ctrl+V gives the text another program put there (not the last text copied in
    /// SIMILERA, which was the fault of 1.0.2); without text on the clipboard nothing is pasted.
    #[cfg(windows)]
    #[test]
    fn text_fields_use_the_windows_clipboard_both_ways() {
        use eframe::egui::{self, Event, OutputCommand};
        let _g = CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = clipboard_text();
        let ctx = egui::Context::default();
        link_clipboard(&ctx);
        let id = egui::Id::new("field");
        let mut text = String::from("from SIMILERA");
        // what the window library does: its private clipboard keeps the last CopyText and Ctrl+V gives it back
        let mut private = String::new();
        let mut frame = |events: Vec<Event>, text: &mut String, private: &mut String| {
            let mut ri = egui::RawInput { events, ..Default::default() };
            fill_paste(&mut ri.events);
            let mut o = ctx.run_ui(ri, |ui| { let r = ui.add(egui::TextEdit::multiline(text).id(id)); r.request_focus(); });
            o.textures_delta.clear();
            for c in o.platform_output.commands { if let OutputCommand::CopyText(t) = c { *private = t; } }
        };
        copy_text_to_clipboard("kept").unwrap();
        for _ in 0..3 { frame(vec![], &mut text, &mut private); }
        assert_eq!(clipboard_text().as_deref(), Some("kept"), "starting SIMILERA leaves the clipboard alone");
        assert!(!private.is_empty(), "Ctrl+V arrives as a Paste event from the start");
        let all = Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        frame(vec![all.clone()], &mut text, &mut private);
        frame(vec![Event::Copy], &mut text, &mut private);
        assert_eq!(clipboard_text().as_deref(), Some("from SIMILERA"));
        copy_text_to_clipboard("a = 0; b = 0;\nline two").unwrap(); // another program copies
        frame(vec![all.clone()], &mut text, &mut private);
        frame(vec![Event::Paste(private.clone())], &mut text, &mut private);
        assert_eq!(text, "a = 0; b = 0;\nline two");
        unsafe { clip::OpenClipboard(0); clip::EmptyClipboard(); clip::CloseClipboard(); }
        frame(vec![Event::Paste(private.clone())], &mut text, &mut private);
        assert_eq!(text, "a = 0; b = 0;\nline two", "nothing to paste");
        if let Some(o) = old { let _ = copy_text_to_clipboard(&o); }
    }

    #[test]
    fn xml_escapes() {
        assert_eq!(xml_escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
        assert_eq!(xml_escape("tab\there\u{1}x"), "tab\there x", "control characters are replaced, tab kept");
        assert_eq!(xml_escape("caf\u{e9} \u{b5}s"), "caf\u{e9} \u{b5}s");
    }

    #[test]
    fn svg_is_well_formed_and_escaped() {
        let svg = to_svg(&scene());
        super::well_formed(&svg).unwrap_or_else(|e| panic!("{e}\n{svg}"));
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("A&lt;B &amp; &quot;C&quot; &apos;d&apos;"), "{svg}");
        assert!(svg.contains("width=\"120\" height=\"60\" viewBox=\"0 0 120 60\""));
        assert!(svg.contains("<clipPath id=\"c0\">"), "clip paths are defined once");
        assert_eq!(svg.matches("<clipPath").count(), 1);
        assert!(svg.contains("stroke-dasharray=\"5 3\""));
        assert!(svg.contains("fill-opacity=\"0.24\""), "alpha of the bus box fill is kept (60/255)");
        assert!(svg.contains("font-family=\"Consolas,'Courier New',monospace\""));
        assert!(!svg.contains("href"), "nothing external is referenced");
    }

    #[test]
    fn svg_numbers_are_trimmed() {
        assert_eq!(num(10.0), "10");
        assert_eq!(num(10.5), "10.5");
        assert_eq!(num(0.126), "0.13");
        assert_eq!(num(-3.001), "-3");
    }

    #[test]
    fn raster_draws_where_expected() {
        let fonts = builtin_fonts();
        assert!(!fonts.sans.is_empty() && !fonts.mono.is_empty(), "egui's built-in fonts are available");
        let (w, h, px) = rasterize(&scene(), 1.0, &fonts).unwrap();
        assert_eq!((w, h), (120, 60));
        let at = |x: usize, y: usize| { let o = (y * w as usize + x) * 4; [px[o], px[o + 1], px[o + 2], px[o + 3]] };
        assert_eq!(at(115, 55), [255, 255, 255, 255], "background");
        assert_eq!(at(5, 5), [240, 240, 240, 255], "left column rectangle");
        let g = at(50, 30);
        assert!(g[0] < 40 && g[1] > 100 && g[2] < 40, "green line, got {g:?}");
        // the line is clipped at x = 10 (the left column is not overdrawn)
        assert_eq!(at(5, 30), [240, 240, 240, 255]);
        // text produced some dark pixels near its start
        let dark = (0..30usize).any(|x| (14..26usize).any(|y| at(x, y)[0] < 100 && at(x, y)[1] < 100));
        assert!(dark, "text pixels");
        // dashed line has gaps: at y=10 some pixels are the dash colour and some are background
        let on = (12..60usize).filter(|x| at(*x, 10)[2] < 100).count();
        assert!(on > 10 && on < 40, "dash coverage {on}");
    }

    #[test]
    fn raster_scales_and_checks_limits() {
        let fonts = builtin_fonts();
        let (w2, h2, px2) = rasterize(&scene(), 2.0, &fonts).unwrap();
        assert_eq!((w2, h2), (240, 120));
        assert_eq!(px2.len(), 240 * 120 * 4);
        let (w4, h4, _) = rasterize(&scene(), 4.0, &fonts).unwrap();
        assert_eq!((w4, h4), (480, 240));
        let mut big = scene(); big.w = 5000.0;
        assert!(rasterize(&big, 4.0, &fonts).is_err(), "20000 pixels wide is refused");
    }

    #[test]
    fn png_has_the_right_size_and_decodes() {
        let fonts = builtin_fonts();
        let (w, h, px) = rasterize(&scene(), 2.0, &fonts).unwrap();
        let bytes = encode_png(w, h, &px).unwrap();
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 13, 10, 26, 10]);
        let dec = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut rd = dec.read_info().unwrap();
        assert_eq!((rd.info().width, rd.info().height), (240, 120));
        let mut buf = vec![0u8; rd.output_buffer_size().unwrap()];
        let info = rd.next_frame(&mut buf).unwrap();
        assert_eq!(&buf[..info.buffer_size()], &px[..]);
    }

    #[test]
    fn dib_layout() {
        let rgba = [1u8, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]; // 2 x 2
        let d = dib_bytes(2, 2, &rgba);
        assert_eq!(d.len(), 40 + 16);
        assert_eq!(u32::from_le_bytes([d[0], d[1], d[2], d[3]]), 40);
        assert_eq!(i32::from_le_bytes([d[4], d[5], d[6], d[7]]), 2);
        assert_eq!(i32::from_le_bytes([d[8], d[9], d[10], d[11]]), 2, "positive height = bottom-up");
        assert_eq!(u16::from_le_bytes([d[14], d[15]]), 32);
        // first stored row is the last image row, as BGRX
        assert_eq!(&d[40..48], &[9, 8, 7, 255, 12, 11, 10, 255]);
        assert_eq!(&d[48..56], &[3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn file_names() {
        let t = (2026, 12, 3, 9, 5, 7);
        assert_eq!(export_file_name("tri", "png", t), "tri-wave-20261203-090507.png");
        assert_eq!(export_file_name("my design/v2", "svg", t), "my_design_v2-wave-20261203-090507.svg");
        assert_eq!(export_file_name("", "png", t), "waveform-wave-20261203-090507.png");
        assert_eq!(export_file_name("..", "png", t), "waveform-wave-20261203-090507.png");
        assert_eq!(export_file_name("a:b*c?.d", "png", t), "a_b_c_.d-wave-20261203-090507.png");
        assert_eq!(export_file_name("caf\u{e9}", "svg", t), "caf_-wave-20261203-090507.svg");
        let lt = local_time();
        assert!(lt.0 >= 2024 && (1..=12).contains(&lt.1) && (1..=31).contains(&lt.2) && lt.3 < 24 && lt.4 < 60 && lt.5 < 61, "{lt:?}");
    }

    #[test]
    fn text_width_is_positive_and_monospace_is_even() {
        let f = builtin_fonts();
        assert!(text_width(&f.sans, "Hello", 10.0) > 10.0);
        let (a, b) = (text_width(&f.mono, "iiii", 10.0), text_width(&f.mono, "WWWW", 10.0));
        assert!((a - b).abs() < 0.01, "monospace {a} vs {b}");
        assert!(text_width(&[], "abc", 10.0) > 0.0, "a broken font does not panic");
    }
}
