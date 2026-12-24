// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Waveform figures for documents: SVG and TikZ drawn from the exact change lists of a VCD (`Vcd.ch`), not from a resampled grid.
// Used by `similera-cli wave-figure` and by the waveform view's "Export figure..." (the Lab edition has no command line).
//
// Rules (documented for users in docs/user/waveform-figure-export.md):
//  * Same VCD + same options + same style give the same bytes: no time stamps, no hash-map order, numbers written with at most two
//    decimals by one formatter, markers sorted by time then label.
//  * Changes at the same time stamp: the last one counts. A change to the value already shown is not a change.
//  * A value that lasts less than `min_pulse` drawing units is never dropped. One such value between two longer ones is a glitch: it is
//    drawn `min_pulse` wide (the next value starts that much later) and, with `glitch_mark`, marked with a small triangle above the row.
//    Two or more such values in a row (more changes than drawable columns) become one "busy" band from the first change to the last
//    (at least `min_pulse` wide).
//  * X: a band (fill and hatching per style); Z: a line at mid level; a bus that is partly X or Z shows its value text by the rules of
//    `value4::fmt_val` (a hexadecimal digit with some unknown bits is `?`).
use crate::value4::{fmt_val, Bit4, Radix, V4};
use crate::vcd::Vcd;
use serde::{Deserialize, Serialize};

/// Output format: an SVG file, a standalone LaTeX document holding one tikzpicture, or the tikzpicture alone (for `\input`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Format { #[default] Svg, Tikz, TikzBody }

impl Format {
    pub fn from_key(k: &str) -> Option<Format> { match k { "svg" => Some(Format::Svg), "tikz" => Some(Format::Tikz), "tikz-body" => Some(Format::TikzBody), _ => None } }
    pub fn key(self) -> &'static str { match self { Format::Svg => "svg", Format::Tikz => "tikz", Format::TikzBody => "tikz-body" } }
    /// The format a file name implies: `.svg` SVG, `.tex` a standalone TikZ document.
    pub fn from_path(p: &str) -> Option<Format> {
        let l = p.to_ascii_lowercase();
        if l.ends_with(".svg") { Some(Format::Svg) } else if l.ends_with(".tex") { Some(Format::Tikz) } else { None }
    }
}

/// How a row is named: the variable's name alone, or its scope path and name (`tb.dut.q`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Names { #[default] Short, Full }

/// One row of the figure: VCD variable `var` (its index in `Vcd.vars`), or one bit of it; the radix of a bus (hexadecimal when None);
/// value names (an enum's labels) that replace the number when a value has one; a label that replaces the name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SigSel { pub var: usize, pub bit: Option<u8>, pub radix: Option<Radix>, pub names: Vec<(u64, String)>, pub label: Option<String> }

/// A labelled vertical line at a time (ps).
#[derive(Clone, Debug, PartialEq)]
pub struct Marker { pub t_ps: f64, pub label: String }

/// What to draw. `from_ps`/`to_ps`: the time window (default: 0 to the end of the dump); `clock`: the row whose edges get tick marks;
/// `width`: the figure width in drawing units (replaces the style's `width`).
#[derive(Clone, Debug, Default)]
pub struct FigOpts {
    pub signals: Vec<SigSel>,
    pub from_ps: Option<f64>,
    pub to_ps: Option<f64>,
    pub clock: Option<SigSel>,
    pub markers: Vec<Marker>,
    pub width: Option<f64>,
    pub names: Names,
    pub format: Format,
}

/// The look of a figure (a JSON style file; unknown keys are refused). Lengths are drawing units: SVG user units, TikZ points.
/// Colours are `#RRGGBB`; `null` where allowed means "none".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Style {
    /// free text, ignored (a style file may say what it is for)
    pub comment: Option<String>,
    pub width: f64,
    /// width of the names column; null: from the longest name
    pub name_width: Option<f64>,
    pub margin: f64,
    pub row_height: f64,
    pub row_gap: f64,
    pub font_family: String,
    pub font_size: f64,
    pub tikz_font: String,
    /// estimated width of one character as a fraction of `font_size` (used to decide whether a bus value fits and to size the names column)
    pub char_width: f64,
    pub background: Option<String>,
    pub text_color: String,
    pub line_color: String,
    pub line_width: f64,
    pub bus_slant: f64,
    pub bus_fill: Option<String>,
    pub partial_fill: Option<String>,
    pub x_color: String,
    pub x_fill: Option<String>,
    pub x_hatch: bool,
    pub hatch_spacing: f64,
    pub hatch_width: f64,
    pub z_color: String,
    pub z_dash: bool,
    pub busy_fill: String,
    pub min_pulse: f64,
    pub glitch_mark: bool,
    pub glitch_color: String,
    pub show_grid: bool,
    pub grid_color: String,
    pub grid_width: f64,
    /// "bottom", "top" or "none"
    pub axis: String,
    pub axis_color: String,
    pub axis_width: f64,
    pub tick_spacing: f64,
    /// "rising", "falling" or "both"
    pub clock_edges: String,
    pub clock_lines: bool,
    pub clock_line_color: String,
    pub clock_line_width: f64,
    pub marker_color: String,
    pub marker_width: f64,
    pub marker_dash: bool,
}

impl Default for Style {
    fn default() -> Style {
        let s = |x: &str| x.to_string();
        Style {
            comment: None, width: 360.0, name_width: None, margin: 4.0, row_height: 14.0, row_gap: 6.0,
            font_family: s("sans-serif"), font_size: 7.0, tikz_font: s("\\sffamily"), char_width: 0.6,
            background: None, text_color: s("#000000"), line_color: s("#000000"), line_width: 0.8,
            bus_slant: 2.0, bus_fill: None, partial_fill: None,
            x_color: s("#000000"), x_fill: Some(s("#E0E0E0")), x_hatch: true, hatch_spacing: 3.0, hatch_width: 0.4,
            z_color: s("#808080"), z_dash: true, busy_fill: s("#A0A0A0"),
            min_pulse: 1.0, glitch_mark: true, glitch_color: s("#000000"),
            show_grid: false, grid_color: s("#D0D0D0"), grid_width: 0.4,
            axis: s("bottom"), axis_color: s("#000000"), axis_width: 0.6, tick_spacing: 40.0,
            clock_edges: s("rising"), clock_lines: true, clock_line_color: s("#B0B0B0"), clock_line_width: 0.4,
            marker_color: s("#000000"), marker_width: 0.6, marker_dash: true,
        }
    }
}

fn check_color(key: &str, c: &str) -> Result<(), String> {
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit());
    if ok { Ok(()) } else { Err(format!("style key `{key}`: `{c}` is not a colour of the form #RRGGBB")) }
}

impl Style {
    /// Reads a style file's JSON: keys not given keep the built-in value; an unknown key or a wrong value is an error that names it.
    pub fn from_json(text: &str) -> Result<Style, String> {
        let s: Style = serde_json::from_str(text).map_err(|e| format!("style file: {e}"))?;
        s.check()?;
        Ok(s)
    }
    /// The built-in style as JSON (every key; a starting point for a style file).
    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() + "\n" }

    pub fn check(&self) -> Result<(), String> {
        for (k, v) in [("width", self.width), ("margin", self.margin), ("row_height", self.row_height), ("row_gap", self.row_gap), ("font_size", self.font_size), ("char_width", self.char_width),
            ("line_width", self.line_width), ("bus_slant", self.bus_slant), ("hatch_spacing", self.hatch_spacing), ("hatch_width", self.hatch_width), ("min_pulse", self.min_pulse),
            ("grid_width", self.grid_width), ("axis_width", self.axis_width), ("tick_spacing", self.tick_spacing), ("clock_line_width", self.clock_line_width), ("marker_width", self.marker_width)] {
            if !v.is_finite() || v < 0.0 { return Err(format!("style key `{k}`: {v} is not a number of 0 or more")); }
        }
        for (k, v) in [("width", self.width), ("row_height", self.row_height), ("font_size", self.font_size), ("min_pulse", self.min_pulse), ("hatch_spacing", self.hatch_spacing), ("tick_spacing", self.tick_spacing)] {
            if v <= 0.0 { return Err(format!("style key `{k}` must be more than 0")); }
        }
        if let Some(n) = self.name_width { if !n.is_finite() || n < 0.0 { return Err(format!("style key `name_width`: {n} is not a number of 0 or more")); } }
        for (k, c) in [("text_color", &self.text_color), ("line_color", &self.line_color), ("x_color", &self.x_color), ("z_color", &self.z_color), ("busy_fill", &self.busy_fill),
            ("glitch_color", &self.glitch_color), ("grid_color", &self.grid_color), ("axis_color", &self.axis_color), ("clock_line_color", &self.clock_line_color), ("marker_color", &self.marker_color)] {
            check_color(k, c)?;
        }
        for (k, c) in [("background", &self.background), ("bus_fill", &self.bus_fill), ("partial_fill", &self.partial_fill), ("x_fill", &self.x_fill)] {
            if let Some(c) = c { check_color(k, c)?; }
        }
        if !["bottom", "top", "none"].contains(&self.axis.as_str()) { return Err(format!("style key `axis`: `{}` (use bottom, top or none)", self.axis)); }
        if !["rising", "falling", "both"].contains(&self.clock_edges.as_str()) { return Err(format!("style key `clock_edges`: `{}` (use rising, falling or both)", self.clock_edges)); }
        if self.font_family.contains(['"', '<', '>', '&']) { return Err("style key `font_family`: no quotes, <, > or & (use a list such as Arial, sans-serif)".into()); }
        Ok(())
    }
}

/// The result: the file text, its size in drawing units, and notes for the user (glitches widened, busy bands, markers outside the window).
#[derive(Clone, Debug)]
pub struct Figure { pub text: String, pub width: f64, pub height: f64, pub notes: Vec<String> }

// ---------------------------------------------------------------------------------------------------------------------------------
// times and names

const UNITS: [(&str, f64); 6] = [("fs", 0.001), ("ps", 1.0), ("ns", 1e3), ("us", 1e6), ("ms", 1e9), ("s", 1e12)];

/// A time with a unit (fs, ps, ns, us or µs, ms, s) in ps. `0` needs no unit.
pub fn parse_time_ps(s: &str) -> Result<f64, String> {
    let t = s.trim().to_ascii_lowercase().replace('\u{b5}', "u");
    let split = t.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(t.len());
    let (num, unit) = (t[..split].trim(), t[split..].trim());
    let v: f64 = num.parse().map_err(|_| format!("`{s}` is not a time (for example 35ns, 1.5us)"))?;
    if !v.is_finite() || v < 0.0 { return Err(format!("`{s}` is not a time of 0 or more")); }
    if unit.is_empty() { return if v == 0.0 { Ok(0.0) } else { Err(format!("`{s}` needs a unit (fs, ps, ns, us, ms, s)")) }; }
    let k = UNITS.iter().find(|u| u.0 == unit).ok_or_else(|| format!("`{s}`: unknown time unit `{unit}` (fs, ps, ns, us, ms, s)"))?.1;
    Ok(v * k)
}

/// `35ns` or `35ns:label` (a marker).
pub fn parse_marker(s: &str) -> Result<Marker, String> {
    let (t, l) = match s.split_once(':') { Some((t, l)) => (t, l.to_string()), None => (s, String::new()) };
    Ok(Marker { t_ps: parse_time_ps(t)?, label: l })
}

fn full_name(vcd: &Vcd, i: usize) -> String { let v = &vcd.vars[i]; if v.scope.is_empty() { v.name.clone() } else { format!("{}.{}", v.scope, v.name) } }

/// Finds a variable by name: the full path (`tb.dut.q`) exactly; else the variables whose full path ends with `.name` (the one with the
/// fewest scope levels; two at that level are an error that lists them).
pub fn find_var(vcd: &Vcd, name: &str) -> Result<Option<usize>, String> {
    if let Some(i) = (0..vcd.vars.len()).find(|&i| full_name(vcd, i) == name) { return Ok(Some(i)); }
    let tail = format!(".{name}");
    let hits: Vec<usize> = (0..vcd.vars.len()).filter(|&i| full_name(vcd, i).ends_with(&tail) || (vcd.vars[i].scope.is_empty() && vcd.vars[i].name == name)).collect();
    let Some(min) = hits.iter().map(|&i| vcd.vars[i].scope.matches('.').count() + usize::from(!vcd.vars[i].scope.is_empty())).min() else { return Ok(None) };
    let best: Vec<usize> = hits.into_iter().filter(|&i| vcd.vars[i].scope.matches('.').count() + usize::from(!vcd.vars[i].scope.is_empty()) == min).collect();
    if best.len() > 1 { return Err(format!("signal `{name}` is ambiguous: {} (give the full path)", best.iter().map(|&i| full_name(vcd, i)).collect::<Vec<_>>().join(", "))); }
    Ok(best.first().copied())
}

/// A row as typed on the command line: `name[\[range\]][:radix][=label]`. `name` as in [`find_var`]; `[7:0]` (a range as wide as the
/// variable) is the whole bus, `[3]` bit 3 (counted from the least significant bit, which is bit 0); radix bin, oct, hex, dec, sdec or ascii.
/// A name that holds brackets itself (`q[3]` as one VCD name) is found as it is first.
pub fn resolve(vcd: &Vcd, spec: &str) -> Result<SigSel, String> {
    let spec = spec.trim();
    let (head, label) = match spec.split_once('=') { Some((h, l)) => (h.trim(), Some(l.to_string())), None => (spec, None) };
    let (name, radix) = match head.rsplit_once(':') {
        Some((n, r)) if Radix::from_key(&r.to_ascii_lowercase()).is_some() && r != "enum" => (n.trim(), Radix::from_key(&r.to_ascii_lowercase())),
        Some((_, r)) if !r.contains(']') => return Err(format!("signal `{spec}`: unknown radix `{r}` (bin, oct, hex, dec, sdec, ascii)")),
        _ => (head, None),
    };
    if name.is_empty() { return Err(format!("signal `{spec}`: no name")); }
    if let Some(i) = find_var(vcd, name)? { return Ok(SigSel { var: i, radix, label, ..Default::default() }); }
    if let Some(open) = name.rfind('[').filter(|_| name.ends_with(']')) {
        let (base, inner) = (&name[..open], &name[open + 1..name.len() - 1]);
        if let Some(i) = find_var(vcd, base)? {
            let w = vcd.vars[i].width.clamp(1, 64);
            let num = |x: &str| x.trim().parse::<u32>().map_err(|_| format!("signal `{spec}`: `[{inner}]` is not a bit or a range"));
            return match inner.split_once(':') {
                Some((a, b)) => {
                    let (a, b) = (num(a)?, num(b)?);
                    if a.abs_diff(b) + 1 != w { return Err(format!("signal `{spec}`: range [{inner}] is {} bits, the variable has {w}", a.abs_diff(b) + 1)); }
                    Ok(SigSel { var: i, radix, label, ..Default::default() })
                }
                None => {
                    let b = num(inner)?;
                    if b >= w { return Err(format!("signal `{spec}`: bit {b} is outside the {w}-bit variable")); }
                    if w == 1 { Ok(SigSel { var: i, radix, label, ..Default::default() }) } else { Ok(SigSel { var: i, bit: Some(b as u8), radix, label, ..Default::default() }) }
                }
            };
        }
    }
    let some: Vec<String> = (0..vcd.vars.len().min(12)).map(|i| full_name(vcd, i)).collect();
    Err(format!("signal `{name}` is not in the VCD (it has: {}{})", some.join(", "), if vcd.vars.len() > 12 { ", ..." } else { "" }))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// numbers and the primitives both writers share

/// A number with at most two decimals, trailing zeros dropped (`3`, `2.5`, `0.33`); never `-0`.
pub fn num(x: f64) -> String {
    let s = format!("{:.2}", x);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

#[derive(Clone, Copy, PartialEq)]
enum Anchor { Start, Middle }

#[derive(Clone)]
enum Prim {
    Line { pts: Vec<(f64, f64)>, col: String, width: f64, dash: Option<(f64, f64)>, class: &'static str },
    Poly { pts: Vec<(f64, f64)>, fill: Option<String>, stroke: Option<(String, f64)>, class: &'static str },
    Text { x: f64, y: f64, anchor: Anchor, text: String, col: String, class: &'static str },
}

const Z_DASH: (f64, f64) = (2.0, 1.5);
const MARK_DASH: (f64, f64) = (3.0, 2.0);
const CLOCK_DASH: (f64, f64) = (1.0, 1.5);

fn rect_pts(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> { vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)] }

/// Diagonal hatching (lines of x + y = c, c a multiple of `s`, so the hatching of neighbouring bands lines up) cut to a rectangle.
fn hatch(out: &mut Vec<Prim>, x0: f64, y0: f64, x1: f64, y1: f64, s: f64, col: &str, w: f64) {
    if x1 - x0 <= 0.01 || y1 - y0 <= 0.01 { return; }
    let mut k = ((x0 + y0) / s).floor() as i64 + 1;
    while (k as f64) * s < x1 + y1 {
        let c = k as f64 * s;
        let (xa, xb) = ((c - y1).max(x0), (c - y0).min(x1));
        if xb - xa > 0.01 { out.push(Prim::Line { pts: vec![(xa, c - xa), (xb, c - xb)], col: col.into(), width: w, dash: None, class: "hatch" }); }
        k += 1;
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the values of one row in the window

/// The value runs of a row in the window `[from, to)` (VCD units): (start, end, value). Before the first change the value is all X.
fn runs(vcd: &Vcd, sel: &SigSel, from: u64, to: u64) -> (u8, Vec<(u64, u64, V4)>) {
    let ch = &vcd.ch[sel.var];
    let vw = vcd.vars[sel.var].width.clamp(1, 64) as u8;
    let w = if sel.bit.is_some() { 1 } else { vw };
    let conv = |v: V4| match sel.bit { Some(b) => V4::from_bit(v.bit(b)), None => v };
    let k = ch.partition_point(|c| c.0 <= from);
    let mut cur = if k == 0 { V4::all_x(w) } else { conv(ch[k - 1].1) };
    let (mut out, mut start, mut i) = (vec![], from, k);
    while i < ch.len() && ch[i].0 < to {
        let t = ch[i].0;
        while i + 1 < ch.len() && ch[i + 1].0 == t { i += 1; }
        let v = conv(ch[i].1);
        if v != cur { out.push((start, t, cur)); start = t; cur = v; }
        i += 1;
    }
    out.push((start, to, cur));
    (w, out)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece { Val { xs: f64, xe: f64, v: V4, glitch: bool, cut_l: bool, cut_r: bool }, Busy { xs: f64, xe: f64 } }

/// Runs in drawing units with the minimum-width rule (see the module comment). Returns the pieces, the number of glitches widened and the
/// number of busy bands.
fn pieces(rs: &[(u64, u64, V4)], tx: &dyn Fn(u64) -> f64, x0: f64, x1: f64, minw: f64) -> (Vec<Piece>, usize, usize) {
    let xs: Vec<(f64, f64, V4)> = rs.iter().map(|r| (tx(r.0), tx(r.1), r.2)).collect();
    let n = xs.len();
    let narrow = |i: usize| xs[i].1 - xs[i].0 < minw - 1e-9;
    let (mut out, mut cursor, mut glitches, mut busy) = (Vec::<Piece>::new(), x0, 0usize, 0usize);
    let trim_last = |out: &mut Vec<Piece>, a: f64| {
        if let Some(Piece::Val { xe, .. } | Piece::Busy { xe, .. }) = out.last_mut() { if *xe > a { *xe = a; } }
    };
    let mut i = 0;
    while i < n {
        if !narrow(i) || n == 1 {
            let a = xs[i].0.max(cursor).min(xs[i].1);
            if xs[i].1 > a { out.push(Piece::Val { xs: a, xe: xs[i].1, v: xs[i].2, glitch: false, cut_l: i == 0, cut_r: i == n - 1 }); }
            cursor = xs[i].1.max(cursor);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && narrow(j) { j += 1; }
        let mut a = xs[i].0.max(cursor);
        let mut b = if j - i == 1 { a + minw } else { xs[j - 1].1.max(a + minw) };
        if b > x1 { b = x1; a = (x1 - minw).max(x0); trim_last(&mut out, a); }
        if j - i == 1 {
            let real = i > 0 && i < n - 1;
            if real { glitches += 1; }
            out.push(Piece::Val { xs: a, xe: b, v: xs[i].2, glitch: real, cut_l: i == 0, cut_r: i == n - 1 });
        } else {
            busy += 1;
            out.push(Piece::Busy { xs: a, xe: b });
        }
        cursor = b;
        i = j;
    }
    (out, glitches, busy)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// layout

fn label_of(vcd: &Vcd, s: &SigSel, names: Names) -> String {
    if let Some(l) = &s.label { return l.clone(); }
    let base = match names { Names::Short => vcd.vars[s.var].name.clone(), Names::Full => full_name(vcd, s.var) };
    match s.bit { Some(b) => format!("{base}[{b}]"), None => base }
}

fn nice_step(raw: f64) -> f64 {
    let p = 10f64.powf(raw.log10().floor());
    let m = raw / p;
    let k = if m <= 1.0 + 1e-9 { 1.0 } else if m <= 2.0 + 1e-9 { 2.0 } else if m <= 5.0 + 1e-9 { 5.0 } else { 10.0 };
    k * p
}

/// Axis ticks for `[from_ps, to_ps]` over `plot_w` units: (step, unit name, unit in ps, ticks as (time ps, label)).
fn axis_ticks(from_ps: f64, to_ps: f64, plot_w: f64, spacing: f64) -> (f64, &'static str, f64, Vec<(f64, String)>) {
    let span = (to_ps - from_ps).max(1e-9);
    let n = (plot_w / spacing).floor().max(1.0);
    let step = nice_step(span / n);
    let (uname, ups) = UNITS.iter().rev().find(|u| u.1 <= step * (1.0 + 1e-9)).copied().unwrap_or(UNITS[0]);
    let (k0, k1) = ((from_ps / step - 1e-9).ceil() as i64, (to_ps / step + 1e-9).floor() as i64);
    let ticks = (k0..=k1).map(|k| { let t = k as f64 * step; (t, format!("{}", (t / ups).round() as i64)) }).collect();
    (step, uname, ups, ticks)
}

/// Renders the figure. Errors: no signals, a signal index outside the VCD, an empty or reversed window, a clock that is a bus, a figure too
/// narrow for its names column.
pub fn render(vcd: &Vcd, o: &FigOpts, st: &Style) -> Result<Figure, String> {
    st.check()?;
    if o.signals.is_empty() { return Err("no signals selected: name at least one (for example --signals tb.clk,tb.q)".into()); }
    for s in o.signals.iter().chain(o.clock.iter()) {
        if s.var >= vcd.vars.len() { return Err(format!("signal index {} is outside the VCD ({} variables)", s.var, vcd.vars.len())); }
        if let Some(b) = s.bit { if b as u32 >= vcd.vars[s.var].width.max(1) { return Err(format!("bit {b} is outside `{}`", full_name(vcd, s.var))); } }
    }
    if let Some(c) = &o.clock { if c.bit.is_none() && vcd.vars[c.var].width > 1 { return Err(format!("the clock `{}` is {} bits wide: name one bit, for example {}[0]", full_name(vcd, c.var), vcd.vars[c.var].width, full_name(vcd, c.var))); } }
    let ps = vcd.ps_per_unit;
    if !(ps > 0.0) { return Err("the VCD has no usable timescale".into()); }
    let from = (o.from_ps.unwrap_or(0.0) / ps).round() as u64;
    let to = match o.to_ps { Some(t) => (t / ps).round() as u64, None => vcd.end_units };
    if to <= from { return Err(format!("the time window is empty: from {} ps to {} ps", num(from as f64 * ps), num(to as f64 * ps))); }
    let (from_ps, to_ps) = (from as f64 * ps, to as f64 * ps);

    let fs = st.font_size;
    let cw = fs * st.char_width;
    let labels: Vec<String> = o.signals.iter().map(|s| label_of(vcd, s, o.names)).collect();
    let width = o.width.unwrap_or(st.width);
    if !width.is_finite() || width <= 0.0 { return Err(format!("figure width {width} must be more than 0")); }
    let axis = st.axis.as_str();
    let mut notes = vec![];

    // axis unit (decided on the provisional plot width; the final one differs by a few units only)
    let longest = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let mut name_w = st.name_width.unwrap_or(longest as f64 * cw + 3.0 * st.margin);
    let x0_try = name_w;
    let (_, uname0, _, _) = axis_ticks(from_ps, to_ps, (width - st.margin - x0_try).max(1.0), st.tick_spacing);
    let axis_title = format!("t ({uname0})");
    if st.name_width.is_none() && axis != "none" { name_w = name_w.max(axis_title.chars().count() as f64 * cw + 3.0 * st.margin); }
    let x0 = name_w;
    let mut x1 = width - st.margin;
    if axis != "none" {
        let (_, _, _, t) = axis_ticks(from_ps, to_ps, (x1 - x0).max(1.0), st.tick_spacing);
        let lw = t.iter().map(|(_, l)| l.chars().count()).max().unwrap_or(1) as f64 * cw;
        x1 -= lw / 2.0;
    }
    if x1 - x0 < 10.0 { return Err(format!("the figure is too narrow: {} units for the waveforms (make it wider or the names shorter)", num(x1 - x0))); }
    let plot_w = x1 - x0;
    let tx = |t: u64| x0 + (t.saturating_sub(from)) as f64 / (to - from) as f64 * plot_w;
    let tps = |t: f64| x0 + (t - from_ps) / (to_ps - from_ps) * plot_w;

    let mut markers: Vec<Marker> = vec![];
    for m in &o.markers {
        if m.t_ps < from_ps - 1e-9 || m.t_ps > to_ps + 1e-9 { notes.push(format!("marker {} at {} ps is outside the window, not drawn", if m.label.is_empty() { "(no label)" } else { &m.label }, num(m.t_ps))); } else { markers.push(m.clone()); }
    }
    markers.sort_by(|a, b| a.t_ps.total_cmp(&b.t_ps).then_with(|| a.label.cmp(&b.label)));
    let label_band = if markers.iter().any(|m| !m.label.is_empty()) { fs * 1.6 } else if markers.is_empty() { 0.0 } else { 2.0 };
    let axis_h = 4.0 + fs * 1.6;
    let mut y = st.margin + label_band;
    let axis_y_top = y + fs * 1.6 + 1.0;
    if axis == "top" { y = axis_y_top + 4.0; }
    let rows_top = y;
    let n = o.signals.len() as f64;
    let rows_bot = rows_top + n * st.row_height + (n - 1.0) * st.row_gap;
    let (axis_y, height) = match axis {
        "bottom" => (rows_bot + st.row_gap / 2.0 + 1.0, rows_bot + st.row_gap / 2.0 + 1.0 + axis_h + st.margin),
        "top" => (axis_y_top, rows_bot + st.margin),
        _ => (rows_bot, rows_bot + st.margin),
    };

    let mut p: Vec<Prim> = vec![];
    if let Some(bg) = &st.background { p.push(Prim::Poly { pts: rect_pts(0.0, 0.0, width, height), fill: Some(bg.clone()), stroke: None, class: "background" }); }

    // time axis ticks (and the grid at them)
    let (_, uname, _, ticks) = axis_ticks(from_ps, to_ps, plot_w, st.tick_spacing);
    let tick_x: Vec<(f64, String)> = ticks.iter().map(|(t, l)| (tps(*t), l.clone())).collect();
    if st.show_grid { for (x, _) in &tick_x { p.push(Prim::Line { pts: vec![(*x, rows_top), (*x, rows_bot)], col: st.grid_color.clone(), width: st.grid_width, dash: None, class: "grid" }); } }

    // clock edges
    let mut edge_x: Vec<f64> = vec![];
    if let Some(c) = &o.clock {
        let (_, rs) = runs(vcd, c, from, to);
        for w in rs.windows(2) {
            let (a, b) = (w[0].2.bit(0), w[1].2.bit(0));
            let rising = a == Bit4::L && b == Bit4::H;
            let falling = a == Bit4::H && b == Bit4::L;
            let want = match st.clock_edges.as_str() { "rising" => rising, "falling" => falling, _ => rising || falling };
            if want { edge_x.push(tx(w[1].0)); }
        }
        if edge_x.len() as f64 > plot_w / st.min_pulse { notes.push(format!("{} clock edges are more than the {} drawable columns: no edge ticks drawn (zoom in with --from/--to)", edge_x.len(), plot_w / st.min_pulse)); edge_x.clear(); }
        if st.clock_lines { for x in &edge_x { p.push(Prim::Line { pts: vec![(*x, rows_top), (*x, rows_bot)], col: st.clock_line_color.clone(), width: st.clock_line_width, dash: Some(CLOCK_DASH), class: "clock-line" }); } }
    }

    // rows
    let (mut n_glitch, mut n_busy) = (0usize, 0usize);
    for (ri, s) in o.signals.iter().enumerate() {
        let top = rows_top + ri as f64 * (st.row_height + st.row_gap);
        let (yh, yl, ym) = (top, top + st.row_height, top + st.row_height / 2.0);
        p.push(Prim::Text { x: st.margin, y: ym, anchor: Anchor::Start, text: labels[ri].clone(), col: st.text_color.clone(), class: "name" });
        let (w, rs) = runs(vcd, s, from, to);
        let radix = s.radix.unwrap_or(Radix::Hex);
        let (ps_, g, b) = pieces(&rs, &tx, x0, x1, st.min_pulse);
        n_glitch += g; n_busy += b;
        let lw = st.line_width;
        let x_band = |p: &mut Vec<Prim>, xs: f64, xe: f64, ya: f64, yb: f64| {
            p.push(Prim::Poly { pts: rect_pts(xs, ya, xe, yb), fill: st.x_fill.clone(), stroke: None, class: "x" });
            if st.x_hatch { hatch(p, xs, ya, xe, yb, st.hatch_spacing, &st.x_color, st.hatch_width); }
        };
        let mark = |p: &mut Vec<Prim>, xs: f64, xe: f64| {
            if st.glitch_mark { let c = (xs + xe) / 2.0; p.push(Prim::Poly { pts: vec![(c - 1.5, yh - 3.0), (c + 1.5, yh - 3.0), (c, yh - 0.5)], fill: Some(st.glitch_color.clone()), stroke: None, class: "glitch" }); }
        };
        if w == 1 {
            let mut pl: Vec<(f64, f64)> = vec![];
            let flush = |p: &mut Vec<Prim>, pl: &mut Vec<(f64, f64)>| { if pl.len() >= 2 { p.push(Prim::Line { pts: std::mem::take(pl), col: st.line_color.clone(), width: lw, dash: None, class: "level" }); } else { pl.clear(); } };
            let mut prev: Option<Bit4> = None;
            for pc in &ps_ {
                match *pc {
                    Piece::Val { xs, xe, v, glitch, .. } => {
                        let bit = v.bit(0);
                        match bit {
                            Bit4::L | Bit4::H => {
                                let y = if bit == Bit4::H { yh } else { yl };
                                if pl.is_empty() && prev == Some(Bit4::Z) { pl.push((xs, ym)); }
                                pl.push((xs, y)); pl.push((xe, y));
                            }
                            Bit4::Z => {
                                if !pl.is_empty() { pl.push((xs, ym)); }
                                flush(&mut p, &mut pl);
                                p.push(Prim::Line { pts: vec![(xs, ym), (xe, ym)], col: st.z_color.clone(), width: lw, dash: if st.z_dash { Some(Z_DASH) } else { None }, class: "z" });
                            }
                            Bit4::X => {
                                flush(&mut p, &mut pl);
                                x_band(&mut p, xs, xe, yh, yl);
                                p.push(Prim::Line { pts: vec![(xs, yh), (xe, yh)], col: st.x_color.clone(), width: lw, dash: None, class: "x-edge" });
                                p.push(Prim::Line { pts: vec![(xs, yl), (xe, yl)], col: st.x_color.clone(), width: lw, dash: None, class: "x-edge" });
                            }
                        }
                        if glitch { mark(&mut p, xs, xe); }
                        prev = Some(bit);
                    }
                    Piece::Busy { xs, xe } => {
                        flush(&mut p, &mut pl);
                        p.push(Prim::Poly { pts: rect_pts(xs, yh, xe, yl), fill: Some(st.busy_fill.clone()), stroke: Some((st.line_color.clone(), lw)), class: "busy" });
                        prev = None;
                    }
                }
            }
            flush(&mut p, &mut pl);
        } else {
            for pc in &ps_ {
                match *pc {
                    Piece::Val { xs, xe, v, glitch, cut_l, cut_r } => {
                        if v.is_all_z(w) {
                            p.push(Prim::Line { pts: vec![(xs, ym), (xe, ym)], col: st.z_color.clone(), width: lw, dash: if st.z_dash { Some(Z_DASH) } else { None }, class: "z" });
                        } else {
                            let d = st.bus_slant.min((xe - xs) / 2.0);
                            let (dl, dr) = (if cut_l { 0.0 } else { d }, if cut_r { 0.0 } else { d });
                            let pts = vec![(xs, if cut_l { yh } else { ym }), (xs + dl, yh), (xe - dr, yh), (xe, if cut_r { yh } else { ym }), (xe, if cut_r { yl } else { ym }), (xe - dr, yl), (xs + dl, yl), (xs, if cut_l { yl } else { ym })];
                            let all_x = v.x == crate::value4::mask_of(w) && v.z == 0;
                            let fill = if all_x { st.x_fill.clone() } else if !v.is_known() { st.partial_fill.clone() } else { st.bus_fill.clone() };
                            if all_x {
                                p.push(Prim::Poly { pts: pts.clone(), fill, stroke: None, class: "x" });
                                if st.x_hatch { hatch(&mut p, xs + dl, yh, xe - dr, yl, st.hatch_spacing, &st.x_color, st.hatch_width); }
                                p.push(Prim::Poly { pts, fill: None, stroke: Some((st.x_color.clone(), lw)), class: "x-edge" });
                            } else {
                                p.push(Prim::Poly { pts, fill, stroke: Some((st.line_color.clone(), lw)), class: if v.is_known() { "bus" } else { "bus-partial" } });
                            }
                            let txt = match v.as_u64().and_then(|n| s.names.iter().find(|x| x.0 == n)) { Some((_, l)) => l.clone(), None => fmt_val(v, w, radix) };
                            if txt.chars().count() as f64 * cw <= (xe - xs) - dl - dr - 1.0 {
                                p.push(Prim::Text { x: (xs + xe) / 2.0, y: ym, anchor: Anchor::Middle, text: txt, col: st.text_color.clone(), class: "value" });
                            }
                        }
                        if glitch { mark(&mut p, xs, xe); }
                    }
                    Piece::Busy { xs, xe } => p.push(Prim::Poly { pts: rect_pts(xs, yh, xe, yl), fill: Some(st.busy_fill.clone()), stroke: Some((st.line_color.clone(), lw)), class: "busy" }),
                }
            }
        }
    }
    if n_glitch > 0 { notes.push(format!("{n_glitch} value(s) shorter than {} unit(s) drawn {} wide{}", num(st.min_pulse), num(st.min_pulse), if st.glitch_mark { " and marked" } else { "" })); }
    if n_busy > 0 { notes.push(format!("{n_busy} region(s) with more changes than drawable columns drawn as busy bands")); }

    // axis
    if axis != "none" {
        let up = axis == "top";
        p.push(Prim::Line { pts: vec![(x0, axis_y), (x1, axis_y)], col: st.axis_color.clone(), width: st.axis_width, dash: None, class: "axis" });
        let dir = if up { -1.0 } else { 1.0 };
        let ly = axis_y + dir * (3.0 + fs * 0.8);
        for (x, l) in &tick_x {
            p.push(Prim::Line { pts: vec![(*x, axis_y), (*x, axis_y + dir * 3.0)], col: st.axis_color.clone(), width: st.axis_width, dash: None, class: "tick" });
            p.push(Prim::Text { x: *x, y: ly, anchor: Anchor::Middle, text: l.clone(), col: st.text_color.clone(), class: "tick-label" });
        }
        let title = format!("t ({uname})");
        p.push(Prim::Text { x: st.margin, y: ly, anchor: Anchor::Start, text: title, col: st.text_color.clone(), class: "axis-title" });
        for x in &edge_x { p.push(Prim::Line { pts: vec![(*x, axis_y), (*x, axis_y - dir * 3.0)], col: st.axis_color.clone(), width: st.axis_width, dash: None, class: "clock-edge" }); }
    } else {
        for x in &edge_x { p.push(Prim::Line { pts: vec![(*x, rows_bot + 1.0), (*x, rows_bot + 4.0)], col: st.axis_color.clone(), width: st.axis_width, dash: None, class: "clock-edge" }); }
    }

    // markers and cursors
    for m in &markers {
        let x = tps(m.t_ps);
        let y_end = if axis == "bottom" { axis_y } else { rows_bot };
        p.push(Prim::Line { pts: vec![(x, rows_top - 2.0), (x, y_end)], col: st.marker_color.clone(), width: st.marker_width, dash: if st.marker_dash { Some(MARK_DASH) } else { None }, class: "marker" });
        if !m.label.is_empty() { p.push(Prim::Text { x, y: st.margin + fs * 0.7, anchor: Anchor::Middle, text: m.label.clone(), col: st.marker_color.clone(), class: "marker-label" }); }
    }

    let what = format!("{} signal(s), window {} to {} ps", o.signals.len(), num(from_ps), num(to_ps));
    let text = match o.format {
        Format::Svg => svg(&p, width, height, st, &what),
        Format::Tikz => format!("% SIMILERA waveform figure: {what}\n\\documentclass[tikz,border=1pt]{{standalone}}\n\\begin{{document}}\n{}\\end{{document}}\n", tikz(&p, width, height, st, &what)),
        Format::TikzBody => tikz(&p, width, height, st, &what),
    };
    Ok(Figure { text, width, height, notes })
}

// ---------------------------------------------------------------------------------------------------------------------------------
// writers

pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&apos;"), c if (c as u32) < 0x20 => o.push(' '), c => o.push(c) } }
    o
}

fn pts_text(pts: &[(f64, f64)]) -> String { pts.iter().map(|(x, y)| format!("{},{}", num(*x), num(*y))).collect::<Vec<_>>().join(" ") }

fn svg(p: &[Prim], w: f64, h: f64, st: &Style, what: &str) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str(&format!("<!-- SIMILERA waveform figure: {} -->\n", xml_escape(what).replace("--", "- -")));
    s.push_str(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"{ff}\" font-size=\"{fs}\">\n", w = num(w), h = num(h), ff = xml_escape(&st.font_family), fs = num(st.font_size)));
    for x in p {
        match x {
            Prim::Line { pts, col, width, dash, class } => {
                let d = dash.map_or(String::new(), |(a, b)| format!(" stroke-dasharray=\"{} {}\"", num(a), num(b)));
                s.push_str(&format!("<polyline class=\"{class}\" points=\"{}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"{}\"{d}/>\n", pts_text(pts), num(*width)));
            }
            Prim::Poly { pts, fill, stroke, class } => {
                let f = fill.as_deref().unwrap_or("none");
                let k = stroke.as_ref().map_or(String::new(), |(c, w)| format!(" stroke=\"{c}\" stroke-width=\"{}\" stroke-linejoin=\"miter\"", num(*w)));
                s.push_str(&format!("<polygon class=\"{class}\" points=\"{}\" fill=\"{f}\"{k}/>\n", pts_text(pts)));
            }
            Prim::Text { x, y, anchor, text, col, class } => {
                let a = match anchor { Anchor::Start => "start", Anchor::Middle => "middle" };
                // baseline 0.35 em below the centre line: the text is centred on `y` in every viewer (no dominant-baseline)
                s.push_str(&format!("<text class=\"{class}\" x=\"{}\" y=\"{}\" text-anchor=\"{a}\" fill=\"{col}\">{}</text>\n", num(*x), num(*y + st.font_size * 0.35), xml_escape(text)));
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

/// TeX text: the characters TeX gives a meaning are written as their commands.
pub fn tex_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\textbackslash{}"), '{' => o.push_str("\\{"), '}' => o.push_str("\\}"), '_' => o.push_str("\\_"), '#' => o.push_str("\\#"),
            '$' => o.push_str("\\$"), '%' => o.push_str("\\%"), '&' => o.push_str("\\&"), '~' => o.push_str("\\textasciitilde{}"), '^' => o.push_str("\\textasciicircum{}"),
            '\u{b5}' => o.push_str("$\\mu$"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn color_name(i: usize) -> String {
    let mut n = i; let mut s = String::new();
    loop { s.insert(0, (b'a' + (n % 26) as u8) as char); n /= 26; if n == 0 { break; } n -= 1; }
    format!("wfc{s}")
}

fn tikz(p: &[Prim], w: f64, h: f64, st: &Style, what: &str) -> String {
    // the colours in order of first use, each defined once inside the picture (no preamble needed beyond TikZ)
    let mut cols: Vec<String> = vec![];
    let use_col = |c: &str, cols: &mut Vec<String>| -> String { match cols.iter().position(|x| x == c) { Some(i) => color_name(i), None => { cols.push(c.to_string()); color_name(cols.len() - 1) } } };
    let mut body = String::new();
    let pts = |v: &[(f64, f64)]| v.iter().map(|(x, y)| format!("({},{})", num(*x), num(*y))).collect::<Vec<_>>().join(" -- ");
    for x in p {
        match x {
            Prim::Line { pts: v, col, width, dash, .. } => {
                let c = use_col(col, &mut cols);
                let d = dash.map_or(String::new(), |(a, b)| format!(",dash pattern=on {}pt off {}pt", num(a), num(b)));
                body.push_str(&format!("\\draw[{c},line width={}pt{d}] {};\n", num(*width), pts(v)));
            }
            Prim::Poly { pts: v, fill, stroke, .. } => {
                let f = fill.as_deref().map(|c| use_col(c, &mut cols));
                let k = stroke.as_ref().map(|(c, w)| (use_col(c, &mut cols), *w));
                match (f, k) {
                    (Some(f), Some((k, w))) => body.push_str(&format!("\\filldraw[fill={f},draw={k},line width={}pt] {} -- cycle;\n", num(w), pts(v))),
                    (Some(f), None) => body.push_str(&format!("\\fill[{f}] {} -- cycle;\n", pts(v))),
                    (None, Some((k, w))) => body.push_str(&format!("\\draw[{k},line width={}pt] {} -- cycle;\n", num(w), pts(v))),
                    (None, None) => {}
                }
            }
            Prim::Text { x, y, anchor, text, col, .. } => {
                let c = use_col(col, &mut cols);
                let a = match anchor { Anchor::Start => "west", Anchor::Middle => "center" };
                body.push_str(&format!("\\node[wftext,anchor={a},text={c}] at ({},{}) {{{}}};\n", num(*x), num(*y), tex_escape(text)));
            }
        }
    }
    let mut s = String::new();
    s.push_str(&format!("% SIMILERA waveform figure: {what}; size {} x {} pt\n", num(w), num(h)));
    let font = format!("{}\\fontsize{{{}}}{{{}}}\\selectfont", st.tikz_font, num(st.font_size), num(st.font_size * 1.2));
    s.push_str(&format!("\\begin{{tikzpicture}}[x=1pt,y=-1pt,line cap=butt,line join=miter,wftext/.style={{inner sep=0pt,outer sep=0pt,font={font}}}]\n"));
    for (i, c) in cols.iter().enumerate() { s.push_str(&format!("\\definecolor{{{}}}{{HTML}}{{{}}}\n", color_name(i), &c[1..])); }
    // the picture's bounding box is the whole figure, as in the SVG
    s.push_str(&format!("\\path[use as bounding box] (0,0) rectangle ({},{});\n", num(w), num(h)));
    s.push_str(&body);
    s.push_str("\\end{tikzpicture}\n");
    s
}

// ---------------------------------------------------------------------------------------------------------------------------------
// command line

pub const USAGE: &str = "usage: similera-cli wave-figure <file.vcd> -o <out.svg|out.tex|-> [--format svg|tikz|tikz-body] --signals <sig>[,<sig>...] [--from <time>] [--to <time>] [--style <style.json>] [--clock <sig>] [--marker <time>[:<label>]]... [--width <units>] [--names short|full]\n       similera-cli wave-figure --default-style [-o <style.json>]\n  <sig>: name[[msb:lsb] | [bit]][:bin|oct|hex|dec|sdec|ascii][=label]   <time>: a number with fs, ps, ns, us, ms or s (35ns, 1.5us)";

const FLAGS_WITH_VALUE: [&str; 11] = ["-o", "--format", "--signals", "--from", "--to", "--style", "--clock", "--marker", "--width", "--names", "--out"];

/// `similera-cli wave-figure`. Exit codes: 0 written; 1 the VCD, the style or a signal could not be used; 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let opts = |n: &str| -> Vec<String> { a.iter().enumerate().filter(|(_, x)| *x == n).filter_map(|(i, _)| a.get(i + 1).cloned()).collect() };
    // every flag is known (a typo is a usage error, not silently ignored)
    let mut i = 0;
    let mut positional = vec![];
    while i < a.len() {
        let x = a[i].as_str();
        if FLAGS_WITH_VALUE.contains(&x) { if i + 1 >= a.len() { eprintln!("{x} needs a value\n{USAGE}"); return 2; } i += 2; continue; }
        if x == "--default-style" { i += 1; continue; }
        if x.starts_with("--") { eprintln!("unknown option `{x}`\n{USAGE}"); return 2; }
        positional.push(x.to_string());
        i += 1;
    }
    let out = opt("-o").or_else(|| opt("--out"));
    let write_out = |out: &str, text: &str| -> i32 {
        if out == "-" { print!("{text}"); return 0; }
        match crate::fsx::write(out, text.as_bytes()) { Ok(()) => 0, Err(e) => { eprintln!("cannot write {out}: {e}"); 1 } }
    };
    if a.iter().any(|x| x == "--default-style") {
        let t = Style::default().to_json();
        return match out { Some(o) => { let c = write_out(&o, &t); if c == 0 && o != "-" { println!("wrote {o} (the built-in style)"); } c } None => { print!("{t}"); 0 } };
    }
    let [vcd_path] = positional.as_slice() else { eprintln!("{}\n{USAGE}", if positional.is_empty() { "wave-figure needs a VCD file" } else { "wave-figure takes one VCD file" }); return 2 };
    let Some(out) = out else { eprintln!("wave-figure needs -o <file> (or -o - for standard output)\n{USAGE}"); return 2 };
    let format = match opt("--format") {
        Some(f) => match Format::from_key(&f) { Some(f) => f, None => { eprintln!("unknown --format `{f}` (svg, tikz, tikz-body)\n{USAGE}"); return 2 } },
        None if out == "-" => Format::Svg,
        None => match Format::from_path(&out) { Some(f) => f, None => { eprintln!("cannot tell the format from `{out}`: give --format svg|tikz|tikz-body\n{USAGE}"); return 2 } },
    };
    let names = match opt("--names").as_deref() { None | Some("short") => Names::Short, Some("full") => Names::Full, Some(x) => { eprintln!("unknown --names `{x}` (short, full)\n{USAGE}"); return 2 } };
    let time = |n: &str| -> Result<Option<f64>, i32> { match opt(n) { None => Ok(None), Some(t) => parse_time_ps(&t).map(Some).map_err(|e| { eprintln!("{n}: {e}\n{USAGE}"); 2 }) } };
    let (from_ps, to_ps) = match (time("--from"), time("--to")) { (Ok(f), Ok(t)) => (f, t), (Err(c), _) | (_, Err(c)) => return c };
    let width = match opt("--width") { None => None, Some(w) => match w.parse::<f64>() { Ok(v) if v.is_finite() && v > 0.0 => Some(v), _ => { eprintln!("--width needs a number more than 0\n{USAGE}"); return 2 } } };
    let mut markers = vec![];
    for m in opts("--marker") { match parse_marker(&m) { Ok(x) => markers.push(x), Err(e) => { eprintln!("--marker: {e}\n{USAGE}"); return 2 } } }
    let style = match opt("--style") {
        None => Style::default(),
        Some(f) => match crate::fsx::read_to_string(&f) { Ok(t) => match Style::from_json(&t) { Ok(s) => s, Err(e) => { eprintln!("{f}: {e}"); return 1 } }, Err(e) => { eprintln!("cannot read {f}: {e}"); return 1 } },
    };
    let text = match crate::fsx::read(vcd_path) { Ok(b) => String::from_utf8_lossy(&b).to_string(), Err(e) => { eprintln!("cannot read {vcd_path}: {e}"); return 1 } };
    let vcd = match crate::vcd::parse(&text) { Ok(v) => v, Err(e) => { eprintln!("{vcd_path}: {e}"); return 1 } };
    let mut signals = vec![];
    for s in opts("--signals").iter().flat_map(|l| l.split(',').map(|x| x.trim().to_string()).collect::<Vec<_>>()).filter(|x| !x.is_empty()) {
        match resolve(&vcd, &s) { Ok(x) => signals.push(x), Err(e) => { eprintln!("{e}"); return 1 } }
    }
    let clock = match opt("--clock") { None => None, Some(c) => match resolve(&vcd, &c) { Ok(x) => Some(x), Err(e) => { eprintln!("--clock: {e}"); return 1 } } };
    let o = FigOpts { signals, from_ps, to_ps, clock, markers, width, names, format };
    match render(&vcd, &o, &style) {
        Ok(f) => {
            for n in &f.notes { eprintln!("note: {n}"); }
            let c = write_out(&out, &f.text);
            if c == 0 && out != "-" { println!("wrote {out} ({}, {} x {} units)", format.key(), num(f.width), num(f.height)); }
            c
        }
        Err(e) => { eprintln!("{e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_one_way() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(2.5), "2.5");
        assert_eq!(num(1.0 / 3.0), "0.33");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(10.0), "10");
        assert_eq!(num(100.005), "100"); // the two-decimal rounding of Rust's formatter, the same on every run
    }

    #[test]
    fn times_parse_with_units() {
        assert_eq!(parse_time_ps("35ns").unwrap(), 35_000.0);
        assert_eq!(parse_time_ps("1.5 us").unwrap(), 1_500_000.0);
        assert_eq!(parse_time_ps("0").unwrap(), 0.0);
        assert_eq!(parse_time_ps("2\u{b5}s").unwrap(), 2_000_000.0);
        assert!(parse_time_ps("35").is_err());
        assert!(parse_time_ps("35 hours").is_err());
        assert!(parse_time_ps("-1ns").is_err());
        assert_eq!(parse_marker("35ns:A").unwrap(), Marker { t_ps: 35_000.0, label: "A".into() });
        assert_eq!(parse_marker("1ps").unwrap().label, "");
    }

    #[test]
    fn axis_picks_a_unit_and_whole_numbers() {
        let (step, u, _, t) = axis_ticks(0.0, 200_000.0, 300.0, 40.0);
        assert_eq!((step, u), (50_000.0, "ns"));
        assert_eq!(t.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["0", "50", "100", "150", "200"]);
        let (_, u, _, t) = axis_ticks(0.0, 800.0, 300.0, 40.0);
        assert_eq!(u, "ps");
        assert_eq!(t.first().unwrap().1, "0");
        let (_, u, _, _) = axis_ticks(0.0, 5e6, 300.0, 40.0);
        assert_eq!(u, "us");
    }

    #[test]
    fn colour_names_are_letters() {
        assert_eq!(color_name(0), "wfca");
        assert_eq!(color_name(25), "wfcz");
        assert_eq!(color_name(26), "wfcaa");
    }

    #[test]
    fn tex_and_xml_escapes() {
        assert_eq!(tex_escape("a_b#1%&{}$"), "a\\_b\\#1\\%\\&\\{\\}\\$");
        assert_eq!(xml_escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
    }

    #[test]
    fn glitch_and_busy_rules() {
        // 10 VCD units per drawing unit, minimum width 1 unit
        let tx = |t: u64| t as f64 / 10.0;
        let k = |v| V4::known(v, 1);
        // a 0.2-unit pulse between long runs: one glitch, drawn 1 unit wide, and the next run starts 1 unit after it began
        let (p, g, b) = pieces(&[(0, 500, k(0)), (500, 502, k(1)), (502, 1000, k(0))], &tx, 0.0, 100.0, 1.0);
        assert_eq!((g, b), (1, 0));
        assert_eq!(p[1], Piece::Val { xs: 50.0, xe: 51.0, v: k(1), glitch: true, cut_l: false, cut_r: false });
        assert!(matches!(p[2], Piece::Val { xs, xe, .. } if xs == 51.0 && xe == 100.0));
        // three short values in a row: one busy band from the first change, at least 1 unit wide
        let (p, g, b) = pieces(&[(0, 500, k(0)), (500, 502, k(1)), (502, 504, k(0)), (504, 506, k(1)), (506, 1000, k(0))], &tx, 0.0, 100.0, 1.0);
        assert_eq!((g, b), (0, 1));
        assert_eq!(p[1], Piece::Busy { xs: 50.0, xe: 51.0 });
        assert_eq!(p.len(), 3);
        // a short value cut by the window's end: kept 1 unit wide inside the window, not counted as a glitch
        let (p, g, _) = pieces(&[(0, 999, k(0)), (999, 1000, k(1))], &tx, 0.0, 100.0, 1.0);
        assert_eq!(g, 0);
        assert!(matches!(p[1], Piece::Val { xs, xe, .. } if xs == 99.0 && xe == 100.0));
        assert!(matches!(p[0], Piece::Val { xe, .. } if xe == 99.0));
    }
}
