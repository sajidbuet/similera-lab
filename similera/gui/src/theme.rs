// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Colours, fonts and egui style for the SIMILERA GUI polish prototype. Own palette; nothing taken from any vendor tool.
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Stroke, TextStyle};

/// Colours of the waveform viewer, derived from the theme (the drawing code reads `palette.wave`). Edges and levels have separate colours so that
/// the vertical edges can be drawn thinner and a little quieter than the horizontal levels.
#[derive(Clone, Copy)]
pub struct WavePalette {
    pub bg: Color32, pub grid_minor: Color32, pub grid_major: Color32, pub ruler_text: Color32, pub ruler_line: Color32,
    pub trace_level: Color32, pub trace_edge: Color32, pub trace_input: Color32, pub trace_output: Color32,
    pub bus_fill: Color32, pub bus_stroke: Color32, pub bus_text: Color32,
    pub x_fill: Color32, pub x_stroke: Color32, pub z_line: Color32,
    pub cursor_a: Color32, pub cursor_b: Color32, pub selection: Color32, pub snap_marker: Color32,
    pub signal_name_bg: Color32, pub signal_name_text: Color32, pub value_col_bg: Color32,
    /// ruler band, lines between rows, secondary text (bit rows, hints), the selection accent (handles, outlines, snap marker text), the soft row highlight,
    /// the shade over the part after the end time, and the text colour on the cursor label chips (black or white, whichever contrasts with the cursor colour)
    pub ruler_bg: Color32, pub row_line: Color32, pub dim_text: Color32, pub accent: Color32, pub row_sel: Color32, pub end_shade: Color32, pub chip_ink_a: Color32, pub chip_ink_b: Color32,
}

impl WavePalette {
    const NONE: WavePalette = { let z = Color32::TRANSPARENT; WavePalette { bg: z, grid_minor: z, grid_major: z, ruler_text: z, ruler_line: z, trace_level: z, trace_edge: z, trace_input: z, trace_output: z, bus_fill: z, bus_stroke: z, bus_text: z, x_fill: z, x_stroke: z, z_line: z, cursor_a: z, cursor_b: z, selection: z, snap_marker: z, signal_name_bg: z, signal_name_text: z, value_col_bg: z, ruler_bg: z, row_line: z, dim_text: z, accent: z, row_sel: z, end_shade: z, chip_ink_a: z, chip_ink_b: z } };
}

/// Colours of the SIMILERA logo (wordmark and emblem) in a theme: `structure` (letters, gate cards, traces) and `accent` (the blue fold, selected routes, active
/// state) meet 4.5:1 and 3:1 against every background the logo sits on; `ink` (the lines drawn over structure and accent shapes) meets 4.5:1 on the structure
/// colour and 3:1 on the accent; `tile` and `alt` (logic tiles, alternate routes) meet 3:1. `pulse`, `flash` and `sweep` are short highlights, not constrained.
#[derive(Clone, Copy)]
pub struct LogoPalette { pub structure: Color32, pub accent: Color32, pub ink: Color32, pub tile: Color32, pub alt: Color32, pub pulse: Color32, pub flash: Color32, pub sweep: Color32 }

impl LogoPalette {
    const NONE: LogoPalette = { let z = Color32::TRANSPARENT; LogoPalette { structure: z, accent: z, ink: z, tile: z, alt: z, pulse: z, flash: z, sweep: z } };
}

/// Black or white, whichever has the higher contrast against `bg`.
pub fn ink_for(bg: Color32) -> Color32 { if contrast(Color32::BLACK, bg) >= contrast(Color32::WHITE, bg) { Color32::BLACK } else { Color32::WHITE } }

#[derive(Clone, Copy)]
pub struct Palette {
    /// theme id (see `THEMES`; a user theme file gives its own)
    pub id: &'static str,
    pub wave: WavePalette,
    pub logo: LogoPalette,
    pub dark: bool,
    pub window: Color32,   // deepest background, behind panels
    pub panel: Color32,    // side panels
    pub raised: Color32,   // headers, toolbars, tab bars
    pub editor: Color32,   // editor and waveform background
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub info: Color32,
    pub hover: Color32,
    pub wave_in: Color32,
    pub wave_out: Color32,
    pub grid: Color32,
    pub grid_major: Color32,
    pub cursor: Color32,
    pub cursor_b: Color32,
    pub sel: Color32,
    // syntax
    pub kw: Color32,
    pub ty: Color32,
    pub num: Color32,
    pub string: Color32,
    pub comment: Color32,
    pub sys: Color32,
    pub ident: Color32,
    pub gutter: Color32,
    pub cur_line: Color32,
}

/// The two original palettes (SIMILERA Dark and Light).
fn base_palette(dark: bool) -> Palette {
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    if dark {
        Palette {
            id: "dark", wave: WavePalette::NONE, logo: LogoPalette::NONE, dark, window: c(0x12, 0x15, 0x1a), panel: c(0x1a, 0x1e, 0x25), raised: c(0x22, 0x27, 0x30), editor: c(0x16, 0x19, 0x1f),
            border: c(0x2c, 0x33, 0x3d), text: c(0xd9, 0xdf, 0xe8), dim: c(0x8a, 0x94, 0xa4), accent: c(0x35, 0xa0, 0xe0),
            accent_soft: Color32::from_rgba_unmultiplied(0x35, 0xa0, 0xe0, 46), ok: c(0x4e, 0xc2, 0x7d), warn: c(0xe3, 0xb3, 0x41),
            err: c(0xf0, 0x5f, 0x5f), info: c(0x5a, 0xa9, 0xe6), hover: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            wave_in: c(0x5f, 0xd0, 0x8f), wave_out: c(0xf0, 0xa8, 0x4e), grid: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            grid_major: Color32::from_rgba_unmultiplied(255, 255, 255, 34), cursor: c(0xff, 0xd1, 0x66), cursor_b: c(0x7f, 0xe0, 0xf0),
            sel: Color32::from_rgba_unmultiplied(0x35, 0xa0, 0xe0, 60),
            kw: c(0xf0, 0x8d, 0x5a), ty: c(0x6c, 0xc8, 0xe8), num: c(0x8f, 0xd1, 0x7a), string: c(0xe6, 0xc0, 0x7b),
            comment: c(0x6b, 0x7b, 0x6f), sys: c(0xc6, 0x92, 0xf0), ident: c(0xd9, 0xdf, 0xe8), gutter: c(0x5a, 0x64, 0x74),
            cur_line: Color32::from_rgba_unmultiplied(255, 255, 255, 9),
        }
    } else {
        Palette {
            id: "light", wave: WavePalette::NONE, logo: LogoPalette::NONE, dark, window: c(0xe6, 0xe9, 0xef), panel: c(0xf4, 0xf6, 0xf9), raised: c(0xea, 0xee, 0xf4), editor: c(0xff, 0xff, 0xff),
            border: c(0xcb, 0xd2, 0xdc), text: c(0x1d, 0x24, 0x30), dim: c(0x5d, 0x68, 0x78), accent: c(0x1b, 0x7b, 0xbf),
            accent_soft: Color32::from_rgba_unmultiplied(0x1b, 0x7b, 0xbf, 38), ok: c(0x1f, 0x93, 0x4f), warn: c(0xb5, 0x7d, 0x07),
            err: c(0xc8, 0x32, 0x32), info: c(0x1f, 0x6f, 0xb5), hover: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
            wave_in: c(0x1a, 0x8a, 0x52), wave_out: c(0xc2, 0x6a, 0x10), grid: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
            grid_major: Color32::from_rgba_unmultiplied(0, 0, 0, 36), cursor: c(0xd0, 0x7a, 0x00), cursor_b: c(0x00, 0x8f, 0xa8),
            sel: Color32::from_rgba_unmultiplied(0x1b, 0x7b, 0xbf, 50),
            kw: c(0xb8, 0x4a, 0x0e), ty: c(0x0b, 0x6f, 0x93), num: c(0x2c, 0x7a, 0x1c), string: c(0x9a, 0x6a, 0x00),
            comment: c(0x6e, 0x7d, 0x70), sys: c(0x7a, 0x3d, 0xb8), ident: c(0x1d, 0x24, 0x30), gutter: c(0x9a, 0xa4, 0xb4),
            cur_line: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------ themes
// A theme is a named set of colours (data, no code). The built-in ones are SIMILERA Dark and Light plus the family of the author's own MAVILERA
// workspace (src/ui/theme.css of that project: Light, Dark, Dim, Black, two high-contrast themes, Sepia, Green, BUET maroon), re-authored here as
// colour tokens. User themes are JSON files in <settings folder>\themes\*.json (colours only):
//   {"id":"mine","name":"My theme","base":"dark","colors":{"panel":"#101820","accent":"#40c0a0", ...}}
// where the colour names are the fields of `Palette` that are colours (window, panel, raised, editor, border, text, dim, accent, ok, warn, err, info,
// wave_in, wave_out, cursor, cursor_b, kw, ty, num, string, comment, sys). Text colours are nudged until they meet the contrast limits below.

struct Def { id: &'static str, name: &'static str, dark: bool, app_bg: u32, surface: u32, surface3: u32, code_bg: u32, border: u32, text: u32, text2: u32, primary: u32,
    ok: u32, warn: u32, err: u32, info: u32, kw: u32, ty: u32, num: u32, string: u32, comment: u32, sys: u32 }

const THEME_DEFS: &[Def] = &[
    Def { id: "mavilera-dark", name: "MAVILERA Dark", dark: true, app_bg: 0x0a1120, surface: 0x101a2b, surface3: 0x1a283e, code_bg: 0x0d1626, border: 0x24344d, text: 0xe3eaf4, text2: 0x94a5bd, primary: 0x5b9bd5,
        ok: 0x5cc7aa, warn: 0xe3a453, err: 0xec8484, info: 0x8fb4dc, kw: 0x6cc4b8, ty: 0x8fb4dc, num: 0xe0b46a, string: 0xe0b46a, comment: 0x7f9097, sys: 0xd7a6e6 },
    Def { id: "mavilera-light", name: "MAVILERA Light", dark: false, app_bg: 0xf2f5fa, surface: 0xffffff, surface3: 0xecf1f8, code_bg: 0xfbfcfe, border: 0xd8e0eb, text: 0x0b2a55, text2: 0x5a6b82, primary: 0x1a4f8b,
        ok: 0x16836c, warn: 0xa85a00, err: 0xc44444, info: 0x1f4e79, kw: 0x145e56, ty: 0x1f4e79, num: 0x8a4b00, string: 0x8a4b00, comment: 0x6b7d84, sys: 0x6b2c7a },
    Def { id: "dim", name: "Dim", dark: true, app_bg: 0x1d232b, surface: 0x262d37, surface3: 0x333c48, code_bg: 0x212831, border: 0x3e4855, text: 0xd3dae3, text2: 0xa1adbb, primary: 0x7aafe3,
        ok: 0x5cc7aa, warn: 0xe3a453, err: 0xf29898, info: 0x8fb4dc, kw: 0x6cc4b8, ty: 0x8fb4dc, num: 0xe0b46a, string: 0xe0b46a, comment: 0x93a0ad, sys: 0xd7a6e6 },
    Def { id: "black", name: "Black", dark: true, app_bg: 0x000000, surface: 0x050505, surface3: 0x171717, code_bg: 0x000000, border: 0x2c2c2c, text: 0xe8e8e8, text2: 0xa8a8a8, primary: 0x6aa8e8,
        ok: 0x5cc7aa, warn: 0xe3a453, err: 0xec8484, info: 0x8fb4dc, kw: 0x6cc4b8, ty: 0x8fb4dc, num: 0xe0b46a, string: 0xe0b46a, comment: 0x7f9097, sys: 0xd7a6e6 },
    Def { id: "hc-dark", name: "High contrast dark", dark: true, app_bg: 0x000000, surface: 0x000000, surface3: 0x1a1a1a, code_bg: 0x000000, border: 0x9a9a9a, text: 0xffffff, text2: 0xe2e2e2, primary: 0x80c8ff,
        ok: 0x70f0c8, warn: 0xffc56b, err: 0xff8c8c, info: 0xa2ccff, kw: 0x5fe3d2, ty: 0xa2ccff, num: 0xffd37d, string: 0xffd37d, comment: 0xcfcfcf, sys: 0xf2b8ff },
    Def { id: "hc-light", name: "High contrast light", dark: false, app_bg: 0xffffff, surface: 0xffffff, surface3: 0xededed, code_bg: 0xffffff, border: 0x3c3c3c, text: 0x000000, text2: 0x222222, primary: 0x0034a0,
        ok: 0x00593d, warn: 0x763b00, err: 0x9c0000, info: 0x00376f, kw: 0x00544a, ty: 0x0034a0, num: 0x763b00, string: 0x763b00, comment: 0x3b3b3b, sys: 0x66007a },
    Def { id: "sepia", name: "Sepia", dark: false, app_bg: 0xece2cf, surface: 0xfaf4e8, surface3: 0xebe0ca, code_bg: 0xfbf6ec, border: 0xdbcdb1, text: 0x3a2d1c, text2: 0x66553c, primary: 0x8a4a13,
        ok: 0x176951, warn: 0x8f4c00, err: 0xac3636, info: 0x29496b, kw: 0x1d5f56, ty: 0x29496b, num: 0x8a4500, string: 0x8a4500, comment: 0x6e6150, sys: 0x6a2f72 },
    Def { id: "green", name: "Green", dark: false, app_bg: 0xedf4ef, surface: 0xffffff, surface3: 0xe5efe8, code_bg: 0xfbfdfb, border: 0xd0e1d5, text: 0x12351f, text2: 0x4f6a58, primary: 0x1f6f43,
        ok: 0x16836c, warn: 0xa85a00, err: 0xc44444, info: 0x1f4e79, kw: 0x145e56, ty: 0x1f4e79, num: 0x8a4b00, string: 0x8a4b00, comment: 0x6b7d84, sys: 0x6b2c7a },
    Def { id: "buet", name: "BUET maroon", dark: false, app_bg: 0xf6efef, surface: 0xffffff, surface3: 0xf2e6e6, code_bg: 0xfffcfc, border: 0xe6d3d3, text: 0x3d1013, text2: 0x6e4b4d, primary: 0xac1f24,
        ok: 0x16836c, warn: 0xa85a00, err: 0xb8410e, info: 0x1f4e79, kw: 0x145e56, ty: 0x1f4e79, num: 0x8a4b00, string: 0x8a4b00, comment: 0x6b7d84, sys: 0x6b2c7a },
];

/// (id, name) of the built-in themes in menu order.
pub const BUILTIN: &[(&str, &str)] = &[("dark", "SIMILERA Dark"), ("light", "SIMILERA Light"), ("mavilera-dark", "MAVILERA Dark"), ("mavilera-light", "MAVILERA Light"), ("dim", "Dim"), ("black", "Black"),
    ("hc-dark", "High contrast dark"), ("hc-light", "High contrast light"), ("sepia", "Sepia"), ("green", "Green"), ("buet", "BUET maroon")];

pub struct ThemeInfo { pub id: &'static str, pub name: String, pub dark: bool, pub user: bool }

fn rgb(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }

fn lum(c: Color32) -> f32 {
    let f = |v: u8| { let s = v as f32 / 255.0; if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}
/// WCAG contrast ratio of two opaque colours.
pub fn contrast(a: Color32, b: Color32) -> f32 { let (x, y) = (lum(a), lum(b)); (x.max(y) + 0.05) / (x.min(y) + 0.05) }
fn mix(a: Color32, b: Color32, t: f32) -> Color32 { let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8; Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b())) }
fn alpha(c: Color32, a: u8) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a) }

/// Moves `fg` toward white (dark backgrounds) or black (light ones) until it has at least `min` contrast against every background.
fn fix(fg: Color32, bgs: &[Color32], min: f32, name: &str, log: &mut Vec<String>) -> Color32 {
    if bgs.iter().all(|b| contrast(fg, *b) >= min) { return fg; }
    let dark_bg = (bgs.iter().map(|b| lum(*b)).sum::<f32>() / bgs.len() as f32) < 0.4;
    let target = if dark_bg { Color32::WHITE } else { Color32::BLACK };
    let mut c = fg;
    for k in 1..=40 { c = mix(fg, target, k as f32 * 0.025); if bgs.iter().all(|b| contrast(c, *b) >= min) { break; } }
    log.push(format!("{name}: #{:02x}{:02x}{:02x} -> #{:02x}{:02x}{:02x}", fg.r(), fg.g(), fg.b(), c.r(), c.g(), c.b()));
    c
}

/// Fills the derived fields (contrast limits, waveform colours). Limits: text, dim, status colours and syntax colours 4.5:1, accent and waveform colours 3:1.
fn finish(mut p: Palette, log: &mut Vec<String>) -> Palette {
    let bgs = [p.panel, p.editor, p.raised, p.window];
    p.text = fix(p.text, &bgs, 4.5, "text", log);
    p.ident = p.text;
    p.dim = fix(p.dim, &bgs, 4.5, "dim", log);
    let pe = [p.panel, p.editor];
    p.accent = fix(p.accent, &[p.panel, p.editor, p.raised], 3.0, "accent", log);
    p.ok = fix(p.ok, &pe, 4.5, "ok", log); p.warn = fix(p.warn, &pe, 4.5, "warn", log); p.err = fix(p.err, &pe, 4.5, "err", log); p.info = fix(p.info, &pe, 4.5, "info", log);
    let ed = [p.editor];
    p.kw = fix(p.kw, &ed, 4.5, "kw", log); p.ty = fix(p.ty, &ed, 4.5, "ty", log); p.num = fix(p.num, &ed, 4.5, "num", log);
    p.string = fix(p.string, &ed, 4.5, "string", log); p.comment = fix(p.comment, &ed, 4.5, "comment", log); p.sys = fix(p.sys, &ed, 4.5, "sys", log);
    p.gutter = fix(p.gutter, &ed, 3.0, "gutter", log);
    // trace and cursor colours are also used as text (the value column and the cursor read-outs sit on the panel colour), so they meet 4.5:1 on both backgrounds
    p.wave_in = fix(p.wave_in, &pe, 4.5, "wave_in", log); p.wave_out = fix(p.wave_out, &pe, 4.5, "wave_out", log);
    p.cursor = fix(p.cursor, &pe, 4.5, "cursor", log); p.cursor_b = fix(p.cursor_b, &pe, 4.5, "cursor_b", log);
    p.accent_soft = alpha(p.accent, if p.dark { 46 } else { 38 });
    p.sel = alpha(p.accent, if p.dark { 60 } else { 50 });
    let x = fix(p.err, &ed, 3.0, "wave x", log);
    p.wave = WavePalette {
        bg: p.editor, grid_minor: alpha(p.text, 30), grid_major: alpha(p.text, if p.dark { 64 } else { 72 }), ruler_text: p.dim, ruler_line: p.border,
        trace_level: p.text, trace_edge: mix(p.text, p.editor, 0.35), trace_input: p.wave_in, trace_output: p.wave_out,
        bus_fill: alpha(p.accent, if p.dark { 34 } else { 26 }), bus_stroke: p.accent, bus_text: p.text,
        x_fill: alpha(x, if p.dark { 80 } else { 60 }), x_stroke: x, z_line: fix(p.warn, &ed, 3.0, "wave z", log),
        cursor_a: p.cursor, cursor_b: p.cursor_b, selection: p.sel, snap_marker: p.accent,
        signal_name_bg: p.panel, signal_name_text: p.text, value_col_bg: p.panel,
        ruler_bg: p.raised, row_line: p.border, dim_text: p.dim, accent: p.accent, row_sel: alpha(p.accent, if p.dark { 21 } else { 17 }),
        end_shade: if p.dark { Color32::from_black_alpha(60) } else { Color32::from_black_alpha(14) },
        chip_ink_a: ink_for(p.cursor), chip_ink_b: ink_for(p.cursor_b),
    };
    p.logo = logo_palette(&p, log);
    p
}

/// The logo colours of a theme (see `LogoPalette` for the contrast limits). Called by `finish` once the other colours are fixed.
fn logo_palette(p: &Palette, log: &mut Vec<String>) -> LogoPalette {
    let bgs = [p.panel, p.editor, p.raised, p.window];
    let structure = fix(p.text, &bgs, 4.5, "logo structure", log);
    let accent = fix(p.accent, &bgs, 3.0, "logo accent", log);
    // the ink over structure and accent shapes: black or white (a little toward the window colour), chosen for the worse of its two contrasts
    let worst = |c: Color32| contrast(c, structure).min(contrast(c, accent));
    let pick = if worst(Color32::BLACK) >= worst(Color32::WHITE) { Color32::BLACK } else { Color32::WHITE };
    let soft = mix(pick, p.window, 0.12);
    let ink = if contrast(soft, structure) >= 4.5 && contrast(soft, accent) >= 3.0 { soft } else { pick };
    let tile = fix(mix(p.editor, accent, 0.55), &bgs, 3.0, "logo tile", log);
    let alt = fix(mix(p.editor, structure, 0.55), &bgs, 3.0, "logo alt", log);
    LogoPalette {
        structure, accent, ink, tile, alt,
        pulse: if p.dark { Color32::WHITE } else { mix(Color32::WHITE, accent, 0.12) },
        flash: mix(accent, Color32::WHITE, 0.45), sweep: mix(accent, Color32::WHITE, 0.25),
    }
}

fn from_def(d: &Def, log: &mut Vec<String>) -> Palette { finish(def_palette(d), log) }

/// The palette of a definition as authored (before the contrast fixes).
fn def_palette(d: &Def) -> Palette {
    let c = rgb;
    let (text, text2, border, primary) = (c(d.text), c(d.text2), c(d.border), c(d.primary));
    let white_or_black = |a: u8| if d.dark { Color32::from_rgba_unmultiplied(255, 255, 255, a) } else { Color32::from_rgba_unmultiplied(0, 0, 0, a) };
    Palette {
        id: d.id, wave: WavePalette::NONE, logo: LogoPalette::NONE, dark: d.dark, window: c(d.app_bg), panel: c(d.surface), raised: c(d.surface3), editor: c(d.code_bg), border, text, dim: text2,
        accent: primary, accent_soft: alpha(primary, 40), ok: c(d.ok), warn: c(d.warn), err: c(d.err), info: c(d.info), hover: white_or_black(if d.dark { 16 } else { 14 }),
        wave_in: c(d.ok), wave_out: c(d.warn), grid: white_or_black(14), grid_major: white_or_black(if d.dark { 34 } else { 36 }), cursor: c(d.warn), cursor_b: primary, sel: alpha(primary, 55),
        kw: c(d.kw), ty: c(d.ty), num: c(d.num), string: c(d.string), comment: c(d.comment), sys: c(d.sys), ident: text, gutter: mix(text2, c(d.code_bg), 0.4),
        cur_line: white_or_black(if d.dark { 9 } else { 10 }),
    }
}

fn parse_hex(s: &str) -> Option<Color32> { let s = s.trim().trim_start_matches('#'); if s.len() != 6 { return None; } u32::from_str_radix(s, 16).ok().map(rgb) }

struct User { id: &'static str, name: String, pal: Palette }

/// User themes, read once from <settings folder>\themes\*.json (colours only; a file that does not parse is skipped).
fn user_themes() -> &'static Vec<User> {
    static U: std::sync::OnceLock<Vec<User>> = std::sync::OnceLock::new();
    U.get_or_init(|| {
        let mut out = vec![];
        let dir = crate::config::dir().join("themes");
        let Ok(rd) = similera_core::fsx::read_dir(&dir) else { return out };
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().map_or(true, |x| x != "json") { continue; }
            let Ok(text) = similera_core::fsx::read_to_string(&path) else { continue };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            let id = v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()).or_else(|| path.file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_default();
            if id.is_empty() || BUILTIN.iter().any(|(b, _)| *b == id) { continue; }
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or(&id).to_string();
            let base = builtin_palette(v.get("base").and_then(|x| x.as_str()).unwrap_or("dark"));
            let mut p = base;
            p.id = Box::leak(id.clone().into_boxed_str());
            if let Some(cols) = v.get("colors").and_then(|x| x.as_object()) {
                for (k, val) in cols {
                    let Some(c) = val.as_str().and_then(parse_hex) else { continue };
                    match k.as_str() {
                        "window" => p.window = c, "panel" => p.panel = c, "raised" => p.raised = c, "editor" => p.editor = c, "border" => p.border = c, "text" => p.text = c, "dim" => p.dim = c,
                        "accent" => p.accent = c, "ok" => p.ok = c, "warn" => p.warn = c, "err" => p.err = c, "info" => p.info = c, "wave_in" => p.wave_in = c, "wave_out" => p.wave_out = c,
                        "cursor" => p.cursor = c, "cursor_b" => p.cursor_b = c, "kw" => p.kw = c, "ty" => p.ty = c, "num" => p.num = c, "string" => p.string = c, "comment" => p.comment = c, "sys" => p.sys = c,
                        _ => {}
                    }
                }
            }
            if let Some(d) = v.get("dark").and_then(|x| x.as_bool()) { p.dark = d; }
            let p = finish(p, &mut vec![]);
            out.push(User { id: p.id, name, pal: p });
        }
        out
    })
}

/// A built-in theme by id (falls back to SIMILERA Dark).
pub fn builtin_palette(id: &str) -> Palette {
    let mut log = vec![];
    match id {
        "dark" => finish(base_palette(true), &mut log),
        "light" => finish(base_palette(false), &mut log),
        _ => match THEME_DEFS.iter().find(|d| d.id == id) { Some(d) => from_def(d, &mut log), None => finish(base_palette(true), &mut log) },
    }
}

/// Any theme (built-in or user) by id; an unknown id gives SIMILERA Dark.
pub fn palette_by_id(id: &str) -> Palette {
    if let Some(u) = user_themes().iter().find(|u| u.id == id) { return u.pal; }
    builtin_palette(id)
}

/// U-7 (P3): waveform-only themes, kept in the wave style (`ws_theme`). `""` follows the app theme; `WAVE_BW` is black on white and `WAVE_WB`
/// white on black (D9: one colour for traces and text, one for the background, one grey for the grid; per-signal colours are not used);
/// any other id takes the waveform colours of that theme (built-in or user).
pub const WAVE_BW: &str = "bw";
pub const WAVE_WB: &str = "wb";

/// True for the two black-and-white waveform palettes (`wave_palette` of `WAVE_BW` or `WAVE_WB`).
pub fn is_mono(p: &Palette) -> bool { p.id == WAVE_BW || p.id == WAVE_WB }

/// The one grey of the black-and-white waveform themes (grid, row lines, the soft highlights): light on white, dark on black.
pub fn mono_grid(white_bg: bool) -> Color32 { if white_bg { Color32::from_gray(200) } else { Color32::from_gray(80) } }

fn mono_palette(white_bg: bool) -> Palette {
    let mut p = builtin_palette(if white_bg { "light" } else { "dark" });
    let grid = mono_grid(white_bg);
    let (ink, bg) = if white_bg { (Color32::BLACK, Color32::WHITE) } else { (Color32::WHITE, Color32::BLACK) };
    p.id = if white_bg { WAVE_BW } else { WAVE_WB };
    p.wave = WavePalette { bg, grid_minor: grid, grid_major: grid, ruler_text: ink, ruler_line: ink, trace_level: ink, trace_edge: ink, trace_input: ink, trace_output: ink,
        bus_fill: bg, bus_stroke: ink, bus_text: ink, x_fill: bg, x_stroke: ink, z_line: ink, cursor_a: ink, cursor_b: ink, selection: alpha(grid, 110), snap_marker: ink,
        signal_name_bg: bg, signal_name_text: ink, value_col_bg: bg, ruler_bg: bg, row_line: grid, dim_text: ink, accent: ink, row_sel: alpha(grid, 90), end_shade: alpha(grid, 70),
        chip_ink_a: bg, chip_ink_b: bg };
    for c in [&mut p.text, &mut p.dim, &mut p.accent, &mut p.ok, &mut p.warn, &mut p.err, &mut p.info, &mut p.wave_in, &mut p.wave_out, &mut p.cursor, &mut p.cursor_b] { *c = ink; }
    p.editor = bg; p.panel = bg;
    p.accent_soft = alpha(grid, 90); p.hover = alpha(grid, 60); p.grid = grid; p.grid_major = grid; p.sel = alpha(grid, 110);
    p
}

/// The palette the waveform canvas is drawn with (U-7): `app` for `""`, the black-and-white ones, else the theme `id` (an unknown id: SIMILERA Dark).
pub fn wave_palette(app: &Palette, id: &str) -> Palette {
    match id { "" => *app, WAVE_BW => mono_palette(true), WAVE_WB => mono_palette(false), _ => palette_by_id(id) }
}

/// The waveform theme of a `ws_theme` value: `""` or `app` follow the app theme; `None` for an id this program does not know (the caller keeps
/// its value, as for the other `ws_` keys).
pub fn wave_theme_id(v: &str) -> Option<&'static str> {
    match v.trim() { "" | "app" => Some(""), WAVE_BW => Some(WAVE_BW), WAVE_WB => Some(WAVE_WB), x => all_themes().into_iter().find(|t| t.id == x).map(|t| t.id) }
}

/// The choices of the Wave style dialog's Colours list: (id, name).
pub fn wave_theme_choices() -> Vec<(&'static str, String)> {
    let mut v = vec![("", "Follow the app theme".to_string()), (WAVE_BW, "Black on white".to_string()), (WAVE_WB, "White on black".to_string())];
    v.extend(all_themes().into_iter().map(|t| (t.id, t.name)));
    v
}

/// All themes for the pickers: the built-in ones, then the user ones.
pub fn all_themes() -> Vec<ThemeInfo> {
    let mut v: Vec<ThemeInfo> = BUILTIN.iter().map(|(id, name)| ThemeInfo { id, name: name.to_string(), dark: builtin_palette(id).dark, user: false }).collect();
    for u in user_themes() { v.push(ThemeInfo { id: u.id, name: format!("{} (user)", u.name), dark: u.pal.dark, user: true }); }
    v
}

/// The SIMILERA Dark or Light palette (used by the export, which has its own light background option).
pub fn palette(dark: bool) -> Palette { builtin_palette(if dark { "dark" } else { "light" }) }

/// Segoe UI (proportional) and the monospace font of the saved choice (GS-16: default Consolas, built-in, an installed font or a custom
/// file) are read from disk at run time if present (nothing is shipped); otherwise egui's built-in fonts stay. See fonts.rs.
pub fn install_fonts(ctx: &egui::Context, choice: &crate::fonts::Choice) -> crate::fonts::Applied { crate::fonts::install(ctx, choice) }

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.raised;
    v.extreme_bg_color = p.editor;
    v.faint_bg_color = p.hover;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.weak_bg_fill = p.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    let r = CornerRadius::same(5);
    for (w, fill) in [(&mut v.widgets.inactive, p.raised), (&mut v.widgets.hovered, p.hover), (&mut v.widgets.active, p.accent_soft), (&mut v.widgets.open, p.raised)] {
        w.bg_fill = fill;
        w.weak_bg_fill = if p.dark { Color32::from_rgba_unmultiplied(255, 255, 255, 10) } else { Color32::from_rgba_unmultiplied(0, 0, 0, 8) };
        w.corner_radius = r;
        w.fg_stroke = Stroke::new(1.0, p.text);
    }
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.bg_fill = p.border; // slider rails and similar
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.expansion = 0.0;
    // both theme slots get the same visuals and the preference is pinned, so that popups and menus never fall back to the other theme
    ctx.set_theme(if p.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);

    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false; // labels are not text-selectable: no I-beam over tab titles, headings and panels
        s.spacing.item_spacing = egui::vec2(8.0, 5.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.menu_margin = Margin::symmetric(6, 5);
        s.spacing.window_margin = Margin::same(10);
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(17.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}

pub fn dock_style(base: &egui::Style, p: &Palette) -> egui_dock::Style {
    let mut s = egui_dock::Style::from_egui(base);
    s.dock_area_padding = Some(Margin::same(0));
    s.main_surface_border_stroke = Stroke::NONE;
    s.separator.width = 1.0;
    s.separator.extra_interact_width = 6.0;
    s.separator.color_idle = p.border;
    s.separator.color_hovered = p.accent;
    s.separator.color_dragged = p.accent;
    s.tab_bar.bg_fill = p.raised;
    s.tab_bar.height = 30.0;
    s.tab_bar.hline_color = p.border;
    s.tab_bar.corner_radius = CornerRadius::ZERO;
    s.tab.tab_body.bg_fill = p.panel;
    s.tab.tab_body.stroke = Stroke::NONE;
    s.tab.tab_body.inner_margin = Margin::ZERO;
    s.tab.tab_body.corner_radius = CornerRadius::ZERO;
    s.tab.hline_below_active_tab_name = true;
    s.tab.spacing = 2.0;
    for (st, bg, fg) in [
        (&mut s.tab.active, p.panel, p.text), (&mut s.tab.focused, p.panel, p.text), (&mut s.tab.inactive, p.raised, p.dim),
        (&mut s.tab.hovered, p.hover, p.text), (&mut s.tab.active_with_kb_focus, p.panel, p.text),
        (&mut s.tab.focused_with_kb_focus, p.panel, p.text), (&mut s.tab.inactive_with_kb_focus, p.raised, p.dim),
    ] {
        st.bg_fill = bg;
        st.text_color = fg;
        st.outline_color = p.border;
        st.corner_radius = CornerRadius::ZERO;
    }
    s.buttons.close_tab_color = p.dim;
    s.buttons.close_tab_active_color = p.text;
    s.buttons.close_tab_bg_fill = Color32::TRANSPARENT;
    s.overlay.selection_color = p.accent_soft;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints the contrast table of every built-in theme (run: cargo test -p similera theme -- --nocapture) and checks the limits after the fixes.
    #[test]
    fn every_theme_meets_the_contrast_limits() {
        for (id, name) in BUILTIN {
            let mut log = vec![];
            // the palette as authored, to list what had to be nudged
            let authored = match *id { "dark" => base_palette(true), "light" => base_palette(false), _ => def_palette(THEME_DEFS.iter().find(|d| d.id == *id).unwrap()) };
            let _ = finish(authored, &mut log);
            let p = builtin_palette(id);
            let worst_text = [p.panel, p.editor, p.raised, p.window].iter().map(|b| contrast(p.text, *b)).fold(f32::MAX, f32::min);
            let worst_dim = [p.panel, p.editor, p.raised, p.window].iter().map(|b| contrast(p.dim, *b)).fold(f32::MAX, f32::min);
            let status = [p.ok, p.warn, p.err, p.info].iter().flat_map(|c| [p.panel, p.editor].map(|b| contrast(*c, b))).fold(f32::MAX, f32::min);
            let syntax = [p.kw, p.ty, p.num, p.string, p.comment, p.sys].iter().map(|c| contrast(*c, p.editor)).fold(f32::MAX, f32::min);
            let wave = [p.wave.trace_input, p.wave.trace_output, p.wave.x_stroke, p.wave.z_line, p.wave.cursor_a, p.wave.cursor_b, p.wave.bus_stroke].iter().map(|c| contrast(*c, p.wave.bg)).fold(f32::MAX, f32::min);
            let acc = [p.panel, p.editor, p.raised].iter().map(|b| contrast(p.accent, *b)).fold(f32::MAX, f32::min);
            // waveform graphics (3:1) and waveform text (4.5:1) against the backgrounds they are drawn on
            let w = &p.wave;
            let wave_gfx = [(w.trace_input, w.bg), (w.trace_output, w.bg), (w.x_stroke, w.bg), (w.z_line, w.bg), (w.cursor_a, w.bg), (w.cursor_b, w.bg), (w.accent, w.bg), (w.snap_marker, w.bg)]
                .iter().map(|(c, b)| contrast(*c, *b)).fold(f32::MAX, f32::min);
            let wave_txt = [(w.bus_text, w.bg), (w.signal_name_text, w.signal_name_bg), (w.dim_text, w.signal_name_bg), (w.dim_text, w.bg), (w.ruler_text, w.ruler_bg), (w.cursor_a, w.signal_name_bg), (w.cursor_b, w.signal_name_bg),
                (w.chip_ink_a, w.cursor_a), (w.chip_ink_b, w.cursor_b), (w.trace_input, w.signal_name_bg), (w.trace_output, w.signal_name_bg)]
                .iter().map(|(c, b)| contrast(*c, *b)).fold(f32::MAX, f32::min);
            println!("{name:<22} text {worst_text:5.1}  dim {worst_dim:5.1}  status {status:5.1}  syntax {syntax:5.1}  accent {acc:4.1}  wave {wave:4.1}  wave-graphics {wave_gfx:4.1}  wave-text {wave_txt:4.1}  nudged: {}", if log.is_empty() { "-".to_string() } else { log.join("; ") });
            assert!(worst_text >= 4.5 && worst_dim >= 4.5 && status >= 4.5 && syntax >= 4.5, "{name}");
            assert!(acc >= 3.0 && wave >= 3.0 && wave_gfx >= 3.0, "{name} wave graphics");
            assert!(wave_txt >= 4.5, "{name} wave text");
            // the logo: structure 4.5:1 and accent, tile, alt 3:1 on every background it sits on; the ink 4.5:1 on the structure and 3:1 on the accent
            let l = &p.logo;
            let bgs = [p.panel, p.editor, p.raised, p.window];
            let worst = |c: Color32| bgs.iter().map(|b| contrast(c, *b)).fold(f32::MAX, f32::min);
            let (ls, la, lt, lal) = (worst(l.structure), worst(l.accent), worst(l.tile), worst(l.alt));
            let (ink_s, ink_a) = (contrast(l.ink, l.structure), contrast(l.ink, l.accent));
            println!("{name:<22} logo: structure {ls:5.1}  accent {la:4.1}  tile {lt:4.1}  alt {lal:4.1}  ink/structure {ink_s:5.1}  ink/accent {ink_a:4.1}");
            assert!(ls >= 4.5 && la >= 3.0 && lt >= 3.0 && lal >= 3.0 && ink_s >= 4.5 && ink_a >= 3.0, "{name} logo");
        }
    }

    /// U-7: the black-and-white waveform palettes meet the waveform limits of `every_theme_meets_the_contrast_limits` (3:1 graphics, 4.5:1 text).
    #[test]
    fn the_black_and_white_waveform_palettes_meet_the_contrast_limits() {
        for id in [WAVE_BW, WAVE_WB] {
            let p = wave_palette(&palette(true), id);
            assert!(is_mono(&p) && p.id == id);
            let w = &p.wave;
            let gfx = [(w.trace_input, w.bg), (w.trace_output, w.bg), (w.x_stroke, w.bg), (w.z_line, w.bg), (w.cursor_a, w.bg), (w.cursor_b, w.bg), (w.accent, w.bg), (w.snap_marker, w.bg), (w.bus_stroke, w.bg), (p.err, w.bg)]
                .iter().map(|(c, b)| contrast(*c, *b)).fold(f32::MAX, f32::min);
            let txt = [(w.bus_text, w.bg), (w.signal_name_text, w.signal_name_bg), (w.dim_text, w.signal_name_bg), (w.dim_text, w.bg), (w.ruler_text, w.ruler_bg), (w.cursor_a, w.signal_name_bg), (w.cursor_b, w.signal_name_bg),
                (w.chip_ink_a, w.cursor_a), (w.chip_ink_b, w.cursor_b), (w.trace_input, w.signal_name_bg), (w.trace_output, w.signal_name_bg)]
                .iter().map(|(c, b)| contrast(*c, *b)).fold(f32::MAX, f32::min);
            assert!(gfx >= 3.0 && txt >= 4.5, "{id}: graphics {gfx:.1}, text {txt:.1}");
            assert!(contrast(w.grid_minor, w.bg) > 1.2, "{id}: the grid is visible");
        }
        assert!(!is_mono(&wave_palette(&palette(true), "")));
        assert_eq!(wave_palette(&palette(false), "").id, "light");
        assert_eq!(wave_palette(&palette(true), "light").id, "light");
        assert_eq!(wave_theme_id("app"), Some(""));
        assert_eq!(wave_theme_id("no-such-theme"), None);
    }

    #[test]
    fn ids_are_unique_and_resolve() {
        let all = all_themes();
        for (i, a) in all.iter().enumerate() { for b in &all[i + 1..] { assert_ne!(a.id, b.id); } assert_eq!(palette_by_id(a.id).id, a.id); }
        assert_eq!(palette_by_id("no-such-theme").id, "dark");
    }
}

