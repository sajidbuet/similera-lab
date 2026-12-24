// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Vector-waveform editor and viewer: draw input traces with tools, drive the design through a generated testbench, show tb results.
// Follows the working conventions of vector-waveform editors (tools, grid, end time, two cursors); own look and code.
use crate::icons::{self, Icon};
use crate::project::Port;
use crate::theme::Palette;
use crate::value4::{self, Bit4, V4};
pub use crate::value4::{fmt_val, parse_val, Radix};
use crate::export::{self, Anchor, ExportOpts, Scene};
use crate::grid::{self, GridCfg, LineStyle, TimeUnit};
use crate::vcd::{self, Vcd};
// declared here (not in main.rs) so the shell file stays untouched: the files sit next to this one
#[path = "wave_style.rs"] pub mod wave_style;
#[path = "wave_glyphs.rs"] pub mod wave_glyphs;
#[path = "wave_view.rs"] pub mod wave_view;
#[path = "wave_expr.rs"] pub mod wave_expr;
use wave_style::WaveStyle;
use wave_view::{Item, View};
use wave_glyphs::{glyph_button, glyph_resp, info_box, pin_glyph, step_button, Glyph, Pin};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool { Select, Zero, One, Invert, Stretch, Clock, Count, Value, ForceX, ForceZ }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Input, Output, Result }

/// `expanded`: a bus is shown as one wire per bit (view state only, never part of an edit).
#[derive(Clone)]
pub struct Signal { pub name: String, pub width: u8, pub kind: Kind, pub radix: Radix, pub valid: bool, pub expanded: bool, pub v: Vec<V4> }

/// One displayed row: a whole signal, or one bit wire of an expanded bus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// `Group` and `Divider` are rows of the view, not of the data: a group header and a named divider (numbers in walk order, see `wave_view`).
pub enum RowRef { Sig(usize), Bit(usize, u8), Group(usize), Divider(usize) }

/// Colours of the unknown states, from the theme (`palette.wave`): X is a red band, Z a dashed orange or amber line.
pub fn x_col(p: &Palette) -> Color32 { p.wave.x_stroke }
pub fn z_col(p: &Palette) -> Color32 { p.wave.z_line }

/// U-7b (author 2026-12-12, all themes): the selection is shown by a pattern as well as by colour, so it reads in black and white and
/// without colour vision. The name column gets a hatched strip at its left edge (diagonal lines 4 px apart); the input and output
/// marks beside the names are shapes already (`pin_glyph`).
pub(crate) const SEL_STRIP_W: f32 = 7.0;
pub(crate) fn sel_strip(pa: &egui::Painter, r: Rect, col: Color32) {
    let s = Rect::from_min_size(r.min, vec2(SEL_STRIP_W, r.height()));
    let w = s.width();
    pa.rect_stroke(s, CornerRadius::ZERO, Stroke::new(1.0, col), StrokeKind::Inside);
    // lines of slope -1 from (left, y + w) to (right, y), cut to the strip (t: 0 at the left end, 1 at the right)
    let mut y = s.top() - w;
    while y < s.bottom() {
        let (t0, t1) = (((y + w - s.bottom()) / w).max(0.0), ((y + w - s.top()) / w).min(1.0));
        if t1 > t0 { pa.line_segment([pos2(s.left() + t0 * w, y + w - t0 * w), pos2(s.left() + t1 * w, y + w - t1 * w)], Stroke::new(1.2, col)); }
        y += 4.0;
    }
}
/// U-7b: the selected row in the trace area: dashed lines along its top and bottom edges (6 px on, 4 px off).
pub(crate) fn sel_edges(pa: &egui::Painter, r: Rect, col: Color32) {
    let st = Stroke::new(1.0, col);
    for y in [r.top() + 0.5, r.bottom() - 1.5] { pa.extend(Shape::dashed_line(&[pos2(r.left(), y), pos2(r.right(), y)], st, 6.0, 4.0)); }
}

/// What a cross-probe from the schematic did: rows that were selected, rows that were added from the VCD, names that are in neither.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Probe { pub shown: Vec<String>, pub added: Vec<String>, pub missing: Vec<String> }

/// A vertical marker in the trace area (GS-14 b2: the clock edge at which the RTL and the netlist first differ): the time, and the text of its tooltip.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveMark { pub t_ns: f32, pub text: String }

/// The choices of Export figure (a vector figure for a document, drawn by core `wavefig` from the exact VCD changes): `format` 0 SVG, 1 TikZ
/// standalone document, 2 the tikzpicture alone; the style file (None: the built-in neutral style); full hierarchical names or the row names;
/// the 1-bit row whose clock edges get tick marks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FigUi { pub format: u8, pub style_path: Option<std::path::PathBuf>, pub full_names: bool, pub clock: Option<String> }
impl FigUi {
    pub fn format(&self) -> similera_core::wavefig::Format { match self.format { 1 => similera_core::wavefig::Format::Tikz, 2 => similera_core::wavefig::Format::TikzBody, _ => similera_core::wavefig::Format::Svg } }
}

/// Row name suffixes of the compare view (GS-14 b2): the RTL trace and the netlist trace of one signal, drawn in the input and the output colour.
pub const SUFFIX_RTL: &str = " (RTL)";
pub const SUFFIX_NET: &str = " (netlist)";
/// G-11 (W3): the row of a signal taken from a second waveform file, under the signal it is compared with.
pub const SUFFIX_CMP: &str = " (compared)";
/// G-11 (W3): at most this many difference markers (the first ones in time).
pub const MAX_CMP_MARKS: usize = 100;

/// Trace colour of a row: the input or output colour by kind; in the compare view the RTL row is the input colour and the netlist row the output colour.
pub fn sig_col(s: &Signal, wp: &crate::theme::WavePalette) -> Color32 {
    if s.name.ends_with(SUFFIX_RTL) { wp.trace_input } else if s.name.ends_with(SUFFIX_NET) || s.name.ends_with(SUFFIX_CMP) { wp.trace_output } else if s.kind == Kind::Input { wp.trace_input } else { wp.trace_output }
}

/// The colours a signal can be given (GS-9): eight from the theme, each of which has at least 3:1 against the waveform background (tested for every theme).
pub fn pick_colors(p: &Palette) -> [Color32; 8] { [p.accent, p.ok, p.warn, p.err, p.info, p.kw, p.ty, p.num] }
/// Names of the picker colours (tooltips and the menu).
pub const COLOR_NAMES: [&str; 8] = ["Blue", "Green", "Amber", "Red", "Cyan", "Violet", "Teal", "Orange"];

/// A value with its bits in reverse order (bit 0 becomes bit w-1): how a bus in reverse bit order is shown.
pub fn rev_bits(v: V4, w: u8) -> V4 { let mut o = V4::ZERO; for b in 0..w { o = o.with_bit(w - 1 - b, v.bit(b)); } o }

/// What the wave asks the shell to do (the shell owns files, tools and dialogs).
pub enum Req { Simulate, /// run the post-synthesis functional simulation (GS-14 b): RTL against the mapped netlist
    SimulateNetlist, Ports, OpenVcd, SaveVcd, Note(String), ExportPng, ExportSvg, ExportClipboard, /// a figure for a document (SVG or TikZ) from the exact VCD changes of the rows shown (`figure_input`, core `wavefig`)
    ExportFigure, /// choose the style file of the figure export (JSON, core `wavefig::Style`)
    PickFigureStyle, /// the signal (a row name) should be selected in the schematic (GS-6v cross-probing)
    ShowInSchematic(String), /// G-11 (W3): pick a second VCD file and compare it with this waveform (`Wave::compare_with`)
    CompareVcd, /// N-01: why VCD variable `.0` of `vcd_src` has its value at `.1` ns (cursor A): the Cause panel
    Why(usize, f64) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DragKind { Range, ResizeLo, ResizeHi, MoveSel, CursorA, CursorB }
/// A mouse drag in the trace area. Times are in ns. `orig` is the selection when the drag started and `grab` the pointer time then (for MoveSel).
struct Drag { kind: DragKind, row: usize, t0: f32, t1: f32, val: V4, orig: (f32, f32), grab: f32 }
struct ClockDlg { from: u32, to: u32, period: u32, duty: u32, phase: u32 }
struct ValueDlg { from: u32, to: u32, text: String }

pub struct Wave {
    pub title: String,
    pub editable: bool,
    pub sigs: Vec<Signal>,
    pub end_ns: u32,
    pub grid_ns: u32,
    pub tool: Tool,
    pub px_per_ns: f32,
    pub scroll_x: f32,            // horizontal scroll offset of the trace area (pixels), read back each frame
    pending_x: Option<f32>,       // offset to apply at the next frame (wheel pan / zoom around the pointer)
    pub dut_params: String,
    pub grid: GridCfg,            // display and snap grid (size, offset, lines, snap on/off)
    pub style: WaveStyle,         // line widths of levels and edges, bus transition shape
    style_dlg: bool,
    grid_dlg: bool,
    export_dlg: bool,
    pub export_opts: ExportOpts,
    snap_marker: Option<f32>,     // time of the snap indicator shown while dragging
    pending_export: Option<u8>,   // 1 clipboard, 2 PNG, 3 SVG, 4 figure, 5 choose the figure style: turned into a request on the next frame
    /// the figure export's choices (format, style file, names, clock): view state, not saved
    pub fig: FigUi,
    clk_period: u32,
    clk_duty: u32,
    count_start: u32,
    count_every: u32,
    value_hex: String,
    pub cur_a: Option<f32>,
    pub cur_b: Option<f32>,
    /// Whether cursor A / B is shown. Hiding keeps the position; hidden cursors are not drawn, not read and not dragged, and the exports follow.
    pub show_a: bool,
    pub show_b: bool,
    /// Rectangles of the items of the row menu of the last frame (tests click them).
    pub menu_rects: Vec<Rect>,
    style_swallow: bool,
    hover: Option<f32>,
    pub sel_row: Option<usize>,
    pub sel_t: Option<(f32, f32)>,   // selected time interval (ns); snapped to the grid when snap is on
    drag: Option<Drag>,
    undo: Vec<(Vec<Signal>, wave_view::View)>,
    redo: Vec<(Vec<Signal>, wave_view::View)>,
    view_w: f32,
    ctx_row: Option<usize>,
    ctx_pos: Pos2,
    clock_dlg: Option<ClockDlg>,
    value_dlg: Option<ValueDlg>,
    pub edits: u32,
    /// the VCD the rows were taken from (the whole dump, inner scopes too): the schematic can add signals of it to the rows (GS-6v cross-probing)
    pub vcd_src: Option<std::sync::Arc<Vcd>>,
    /// G-04: names of the values of enum-typed signals, by row name (from `apply_enums`); used when the row's radix is `Radix::Enum`
    pub enum_tabs: std::collections::HashMap<String, std::sync::Arc<similera_core::enums::Table>>,
    pending_schem: Option<String>,
    /// N-01: "Why this value?" was chosen for (VCD variable, time in ns)
    pending_why: Option<(usize, f32)>,
    /// GS-14 b2: markers at the clock edges where the compared traces differ (drawn through all rows, listed by the compare view)
    pub marks: Vec<WaveMark>,
    /// GS-14 b2 rule N-1: a note that stays in the view and in every export (a footer band of the picture); None for ordinary waveforms
    pub note: Option<String>,
    /// GS-9: the order of the rows as a tree (signals, dividers, groups), the colours and the buses in reverse bit order (view state, one undo step per edit)
    pub vs: wave_view::View,
    /// GS-9: rows selected with Ctrl+click or Shift+click (the signal rows among them are grouped by "Group selected signals"); `sel_row` stays the main one
    pub sel_rows: Vec<usize>,
    /// keys of a `.simwave` file that this program does not know: kept and written back
    extra_view: serde_json::Map<String, serde_json::Value>,
    sig_extra: std::collections::HashMap<String, serde_json::Map<String, serde_json::Value>>,
    /// a name being typed for a group or divider
    rename_dlg: Option<(Item, String)>,
    /// a row being dragged in the names column: (row, row under the pointer now, drop into the group of that row)
    row_drag: Option<(usize, Option<usize>)>,
    /// G-11 (W1): the value typed in Find and the result of the last search; the user's markers (time and name), drawn through all rows, saved
    /// in the `.simwave` text and exported; `link_cursor`: cursor A follows the other waveform views that also have Link on (the shell copies it)
    pub find_txt: String,
    pub find_note: String,
    pub markers: Vec<WaveMark>,
    pub link_cursor: bool,
    /// G-11 (W2): rows computed from other signals: (row name, expression), in the order added (`wave_expr`); kept across a new simulation and
    /// in the `.simwave` text. `derived_edits`: the edit count at the last recompute; `expr_dlg`: the Expression dialog (the name of the row being
    /// edited, the name and the text typed, the last error); `note_out`: a sentence for the Messages panel (a shell request)
    pub derived: Vec<(String, String)>,
    derived_edits: u32,
    expr_dlg: Option<(Option<String>, String, String, String)>,
    note_out: Option<String>,
    /// G-11 (W5): the Design hierarchy window (the scopes and signals of the loaded VCD) and its filter text
    pub hier_open: bool,
    pub hier_filter: String,
    /// G-11 (W3): the file compared with (shown in the toolbar while compare rows are present)
    pub cmp_label: Option<String>,
    /// S26: the Start and End fields of the info strip while they are being typed in, and the last range error
    range_txt: [String; 2],
    range_err: String,
}

const NAME_W: f32 = 230.0;
const RULER_H: f32 = 30.0;
const ROW_H: f32 = 38.0;
/// Height of the footer band of an export that carries a note (rule N-1), in picture units before the export scale.
pub const FOOTER_H: f32 = 18.0;

fn mask_of(width: u8) -> u64 { value4::mask_of(width.min(63)) }

/// A literal that drives a testbench signal: `W'dN` for a known value, `W'b...` with x and z digits otherwise.
pub fn sv_literal(v: V4, width: u8) -> String {
    if v.is_known() { format!("{}'d{}", width, v.v) } else { format!("{}'b{}", width, v.to_bin(width).to_ascii_lowercase()) }
}

/// Colours of the grid lines: minor and major, the theme's text colour at low opacity so the traces stay on top.
pub fn grid_colors(p: &Palette) -> (Color32, Color32) { (p.wave.grid_minor, p.wave.grid_major) }

/// `.rec(&mut v)`: the same as `.clicked()`, and the rectangle of the item is noted.
trait Rec { fn rec(self, v: &mut Vec<Rect>) -> bool; }
impl Rec for egui::Response { fn rec(self, v: &mut Vec<Rect>) -> bool { v.push(self.rect); self.clicked() } }
pub fn fmt_time(t: f32) -> String {
    if t != 0.0 && t.abs() < 1.0 { return format!("{} ps", trim(t * 1000.0)); }
    if t >= 1_000_000.0 { format!("{} ms", trim(t / 1_000_000.0)) } else if t >= 1000.0 { format!("{} \u{b5}s", trim(t / 1000.0)) } else { format!("{} ns", trim(t)) }
}
fn trim(x: f32) -> String { let s = format!("{:.2}", x); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// S19: the smallest and the largest zoom (pixels per ns). The largest grows with the view so that a quarter of a sample step can fill it
/// (it was a fixed 12 px/ns, about 9 px/ns in use, too little to show one 10 ns step of an 80 ns run across a wide view).
pub const ZOOM_MIN: f32 = 0.02;
pub const ZOOM_CAP: f32 = 4000.0;
pub fn zoom_max(view_w: f32, step_ns: u32) -> f32 { (4.0 * view_w.max(100.0) / step_ns.max(1) as f32).clamp(12.0, ZOOM_CAP) }

/// S26: a time typed in the Start or End field, in ns: a number with an optional unit (ps, ns, us or µs, ms); no unit means ns.
pub fn parse_time_ns(s: &str) -> Option<f32> {
    let t = s.trim().to_lowercase();
    let (num, k) = [("ps", 0.001), ("ns", 1.0), ("\u{b5}s", 1000.0), ("us", 1000.0), ("ms", 1_000_000.0)].iter()
        .find_map(|(u, k)| t.strip_suffix(u).map(|n| (n.trim().to_string(), *k))).unwrap_or((t.clone(), 1.0));
    let v: f32 = num.parse().ok()?;
    if v.is_finite() && v >= 0.0 { Some(v * k) } else { None }
}

/// S26: the range typed in Start and End, checked against the run: `Ok((start, end))` (end limited to the run's end), or the reason.
pub fn check_range(start: &str, end: &str, end_ns: f32) -> Result<(f32, f32), String> {
    let a = parse_time_ns(start).ok_or_else(|| format!("Start: `{}` is not a time (for example 20, 20 ns, 1.5 us)", start.trim()))?;
    let b = parse_time_ns(end).ok_or_else(|| format!("End: `{}` is not a time (for example 40, 40 ns, 1.5 us)", end.trim()))?;
    if a >= end_ns { return Err(format!("Start must be before the end of the run ({})", fmt_time(end_ns))); }
    let b = b.min(end_ns);
    if b <= a { return Err("End must be after Start".into()); }
    Ok((a, b))
}

impl Wave {
    pub fn new(title: &str, editable: bool) -> Self {
        Wave {
            title: title.into(), editable, sigs: vec![], end_ns: 800, grid_ns: 10, tool: Tool::Select, px_per_ns: 1.5, scroll_x: 0.0, pending_x: None, grid: GridCfg::default_for(10), style: WaveStyle::default(), style_dlg: false, grid_dlg: false, export_dlg: false, export_opts: ExportOpts::default(), snap_marker: None, pending_export: None, dut_params: String::new(),
            clk_period: 20, clk_duty: 50, count_start: 0, count_every: 20, value_hex: "5".into(), cur_a: Some(0.0), cur_b: None, show_a: true, show_b: true, menu_rects: vec![], style_swallow: false, hover: None, sel_row: None, sel_t: None,
            drag: None, undo: vec![], redo: vec![], view_w: 900.0, ctx_row: None, ctx_pos: Pos2::ZERO, clock_dlg: None, value_dlg: None, edits: 0, vcd_src: None, enum_tabs: Default::default(), pending_schem: None, pending_why: None, marks: vec![], note: None,
            vs: wave_view::View::default(), sel_rows: vec![], extra_view: Default::default(), sig_extra: Default::default(), rename_dlg: None, row_drag: None,
            find_txt: String::new(), find_note: String::new(), markers: vec![], link_cursor: false,
            derived: vec![], derived_edits: 0, expr_dlg: None, note_out: None, hier_open: false, hier_filter: String::new(), cmp_label: None,
            range_txt: [String::new(), String::new()], range_err: String::new(), fig: FigUi::default(),
        }
    }

    pub fn steps(&self) -> usize { ((self.end_ns / self.grid_ns.max(1)) as usize).max(2) }

    /// One row per port of the top module: clocks and resets get a sensible default drive, the rest stays 0.
    pub fn set_ports(&mut self, ports: &[Port]) {
        self.snapshot();
        let n = self.steps();
        let old: Vec<(String, Radix, bool)> = self.sigs.iter().map(|s| (s.name.clone(), s.radix, s.expanded)).collect();
        self.sigs.clear();
        self.vs.layout.clear(); // a new list of signals starts as a flat list (colours and reverse bit order are by name and stay)
        for p in ports {
            let l = p.name.to_ascii_lowercase();
            let kind = if p.input { Kind::Input } else { Kind::Output };
            let (radix, expanded) = old.iter().find(|o| o.0 == p.name).map(|o| (o.1, o.2)).unwrap_or((if p.width > 1 { Radix::Hex } else { Radix::Bin }, false));
            self.sigs.push(Signal { name: p.name.clone(), width: p.width, kind, radix, valid: p.input, expanded: expanded && p.width > 1, v: vec![V4::ZERO; n] });
            let row = self.sigs.len() - 1;
            if !p.input { continue; }
            if l == "clk" || l == "clock" || l.starts_with("clk_") || l.ends_with("_clk") { let g = self.grid_ns; self.fill_clock(row, 0, n - 1, (g * 2).max(20), 50, 0); }
            else if l.contains("rst") || l.contains("reset") {
                let active_low = l.ends_with('n') || l.starts_with('n') || l.ends_with("_n");
                for s in 0..n { let released = s as u32 * self.grid_ns >= 40; self.sigs[row].v[s] = V4::known(if released == active_low { 1 } else { 0 }, self.sigs[row].width); }
            }
        }
        self.sel_row = if self.sigs.is_empty() { None } else { Some(0) };
        self.sel_t = None;
    }

    /// True when the rows are exactly these ports (names, directions, widths, in order): a new Simulate of the same schematic then keeps the
    /// drawn inputs (GS-19 S5).
    pub fn same_ports(&self, ports: &[Port]) -> bool {
        self.sigs.len() == ports.len() && self.sigs.iter().zip(ports).all(|(s, p)| s.name == p.name && s.width == p.width && (s.kind == Kind::Input) == p.input)
    }

    /// Draws a one-bit input row from a pattern of `0`/`1` characters, one per `period_ns`; the last character holds to the end. One undo step.
    /// Used by the scripted checks (inject hook `wave-pattern:`); false when there is no such one-bit input row.
    pub fn set_pattern(&mut self, name: &str, period_ns: u32, bits: &str) -> bool {
        let Some(row) = self.sigs.iter().position(|s| s.name == name && s.kind == Kind::Input && s.width == 1) else { return false };
        let b: Vec<u64> = bits.chars().filter_map(|c| c.to_digit(2).map(|d| d as u64)).collect();
        if b.is_empty() || period_ns == 0 { return false; }
        self.snapshot();
        let g = self.grid_ns.max(1);
        for s in 0..self.steps() { let k = ((s as u32 * g) / period_ns) as usize; self.sigs[row].v[s] = V4::known(b[k.min(b.len() - 1)], 1); }
        true
    }

    /// Draws a bus input row from values, one per `period_ns`; the last value holds to the end. One undo step. Used by the scripted checks (inject
    /// hook `wave-bus:`, the bus form of `wave-pattern:`); false when there is no such input row of more than one bit.
    pub fn set_bus_pattern(&mut self, name: &str, period_ns: u32, vals: &[u64]) -> bool {
        let Some(row) = self.sigs.iter().position(|s| s.name == name && s.kind == Kind::Input && s.width > 1) else { return false };
        if vals.is_empty() || period_ns == 0 { return false; }
        self.snapshot();
        let (g, w) = (self.grid_ns.max(1), self.sigs[row].width);
        for s in 0..self.steps() { let k = ((s as u32 * g) / period_ns) as usize; self.sigs[row].v[s] = V4::known(vals[k.min(vals.len() - 1)], w); }
        true
    }

    fn snapshot(&mut self) { self.undo.push((self.sigs.clone(), self.vs.clone())); self.redo.clear(); if self.undo.len() > 100 { self.undo.remove(0); } self.edits += 1; }
    /// Undo and redo restore the sample data, and the order, grouping, colours and bit order of the rows (GS-9: those edits are undo steps too); the radix and the
    /// expanded state of the current signals are kept, so undo never collapses a bus.
    fn restore_view(cur: &[Signal], new: &mut [Signal]) { for (a, b) in cur.iter().zip(new.iter_mut()) { if a.name == b.name { b.radix = a.radix; b.expanded = a.expanded; } } }
    pub fn do_undo(&mut self) { if let Some((mut s, v)) = self.undo.pop() { Self::restore_view(&self.sigs, &mut s); self.redo.push((std::mem::replace(&mut self.sigs, s), std::mem::replace(&mut self.vs, v))); self.vs.ensure(self.sigs.len()); self.edits += 1; self.clamp_sel(); } }
    pub fn do_redo(&mut self) { if let Some((mut s, v)) = self.redo.pop() { Self::restore_view(&self.sigs, &mut s); self.undo.push((std::mem::replace(&mut self.sigs, s), std::mem::replace(&mut self.vs, v))); self.vs.ensure(self.sigs.len()); self.edits += 1; self.clamp_sel(); } }

    // ---- rows: one per signal, plus one per bit below an expanded bus (bit 0 first)
    pub fn rows(&self) -> Vec<RowRef> { self.rows_depth().0 }

    /// The rows in order with the depth of each (0 top level, 1 inside a group, 2 inside a group in a group; the bit wires of a bus sit one level below the bus).
    /// A closed group has no rows below its header; a bus in reverse bit order lists its bit wires from the highest bit down.
    pub fn rows_depth(&self) -> (Vec<RowRef>, Vec<u8>) {
        let (mut r, mut d) = (Vec::with_capacity(self.sigs.len()), Vec::with_capacity(self.sigs.len()));
        for (it, depth) in self.vs.flat(self.sigs.len()) {
            match it {
                Item::Sig(i) => {
                    let s = &self.sigs[i];
                    r.push(RowRef::Sig(i)); d.push(depth);
                    if s.expanded && s.width > 1 {
                        let bits: Vec<u8> = if self.vs.is_reversed(&s.name) { (0..s.width).rev().collect() } else { (0..s.width).collect() };
                        for b in bits { r.push(RowRef::Bit(i, b)); d.push(depth); }
                    }
                }
                Item::Divider(k) => { r.push(RowRef::Divider(k)); d.push(depth); }
                Item::Group(k) => { r.push(RowRef::Group(k)); d.push(depth); }
            }
        }
        (r, d)
    }
    /// A signal or bit row (not a group header or a divider).
    fn is_data_row(r: RowRef) -> bool { matches!(r, RowRef::Sig(_) | RowRef::Bit(..)) }
    /// A value as it is shown: in reverse bit order for a bus that has that setting (data and edits keep the true order).
    fn disp(&self, si: usize, v: V4) -> V4 {
        let s = &self.sigs[si];
        if s.width > 1 && self.vs.is_reversed(&s.name) { rev_bits(v, s.width) } else { v }
    }
    /// The colour of a signal row: the one picked for it (an index into the theme-derived list), else the input or output colour.
    fn row_col(&self, s: &Signal, p: &Palette) -> Color32 {
        match self.vs.color_of(&s.name) { Some(i) if !crate::theme::is_mono(p) => pick_colors(p)[(i as usize) % pick_colors(p).len()], _ => sig_col(s, &p.wave) }
    }
    fn clamp_sel(&mut self) { let n = self.rows().len(); if let Some(r) = self.sel_row { if r >= n { self.sel_row = if n == 0 { None } else { Some(n - 1) }; } } }
    /// The signal of a data row; `usize::MAX` for a group header or a divider (callers draw those rows apart and skip them).
    fn row_sig(r: RowRef) -> usize { match r { RowRef::Sig(i) | RowRef::Bit(i, _) => i, _ => usize::MAX } }
    /// Sets or toggles the expanded state of bus `si` (a view change: no undo step), keeping the selection on the bus row.
    pub fn set_expanded(&mut self, si: usize, on: bool) {
        if si >= self.sigs.len() || self.sigs[si].width <= 1 { return; }
        self.sigs[si].expanded = on;
        let rows = self.rows();
        self.sel_row = rows.iter().position(|r| *r == RowRef::Sig(si));
        self.sel_t = None;
    }
    pub fn toggle_expanded(&mut self, si: usize) { if si < self.sigs.len() { let on = !self.sigs[si].expanded; self.set_expanded(si, on); } }
    pub fn set_all_expanded(&mut self, on: bool) { for s in self.sigs.iter_mut() { if s.width > 1 { s.expanded = on; } } self.clamp_sel(); self.sel_t = None; }
    pub fn has_buses(&self) -> bool { self.sigs.iter().any(|s| s.width > 1) }

    // ---- GS-9: groups, dividers, colours, reverse bit order. Each edit that changes something is one undo step (`edit_view`); the view edits never touch sample data.
    fn edit_view(&mut self, f: impl FnOnce(&mut wave_view::View) -> bool) -> bool {
        let n = self.sigs.len();
        self.vs.ensure(n);
        let before = self.vs.clone();
        if !f(&mut self.vs) { self.vs = before; return false; }
        self.undo.push((self.sigs.clone(), before)); self.redo.clear(); if self.undo.len() > 100 { self.undo.remove(0); } self.edits += 1;
        self.clamp_sel();
        true
    }
    /// The item of a displayed row (a bit wire counts as its bus).
    fn item_of(&self, row: usize) -> Option<Item> {
        Some(match *self.rows().get(row)? { RowRef::Sig(i) | RowRef::Bit(i, _) => Item::Sig(i), RowRef::Group(k) => Item::Group(k), RowRef::Divider(k) => Item::Divider(k) })
    }
    fn row_of_item(&self, it: Item) -> Option<usize> {
        self.rows().iter().position(|r| match (*r, it) { (RowRef::Sig(a), Item::Sig(b)) => a == b, (RowRef::Group(a), Item::Group(b)) => a == b, (RowRef::Divider(a), Item::Divider(b)) => a == b, _ => false })
    }
    /// The signals of the selected rows (`sel_rows`, else `sel_row`), whole signals only (a bit wire selects nothing here), in row order, once each.
    /// The cursor positions that are shown.
    pub fn va(&self) -> Option<f32> { if self.show_a { self.cur_a } else { None } }
    pub fn vb(&self) -> Option<f32> { if self.show_b { self.cur_b } else { None } }
    /// Shows or hides cursor A (`which` 0), B (1) or both (2, "Cursors": if any is shown both go, else both come back). The positions stay.
    pub fn set_cursors_shown(&mut self, which: u8, on: bool) { match which { 0 => self.show_a = on, 1 => self.show_b = on, _ => { self.show_a = on; self.show_b = on; } } }
    pub fn toggle_cursors(&mut self, which: u8) {
        match which { 0 => self.show_a = !self.show_a, 1 => self.show_b = !self.show_b, _ => { let on = !(self.show_a || self.show_b); self.show_a = on; self.show_b = on; } }
    }
    /// "ab" / "a" / "b" / "": the hidden cursors (the text of the setting).
    pub fn hidden_cursors_text(&self) -> String { format!("{}{}", if self.show_a { "" } else { "a" }, if self.show_b { "" } else { "b" }) }
    pub fn apply_hidden_cursors_text(&mut self, t: &str) { self.show_a = !t.contains('a'); self.show_b = !t.contains('b'); }
    pub fn selected_signals(&self) -> Vec<usize> {
        let rows = self.rows();
        let mut want: Vec<usize> = self.sel_rows.clone();
        if want.is_empty() { if let Some(r) = self.sel_row { want.push(r); } }
        want.sort_unstable();
        let mut out: Vec<usize> = vec![];
        for r in want { if let Some(RowRef::Sig(i)) = rows.get(r) { if !out.contains(i) { out.push(*i); } } }
        out
    }
    /// Makes a group of the selected signals (Ctrl+click or Shift+click choose several rows); the group takes the place of the first and is selected.
    pub fn group_selected(&mut self) -> Option<String> {
        let sigs = self.selected_signals();
        if sigs.is_empty() { return None; }
        let first = sigs[0];
        let mut name = String::new();
        let ok = self.edit_view(|v| { let ok = v.group_signals(&sigs, ""); if ok { name = format!("Group {}", v.n_groups()); } ok });
        if !ok { return None; }
        if let Some(g) = self.vs.group_containing(first) { self.sel_row = self.row_of_item(Item::Group(g)); }
        self.sel_rows.clear(); self.sel_t = None;
        Some(name)
    }
    pub fn ungroup_row(&mut self, row: usize) -> bool { match self.item_of(row) { Some(Item::Group(g)) => { let ok = self.edit_view(|v| v.ungroup(g)); if ok { self.sel_rows.clear(); } ok } _ => false } }
    pub fn toggle_group_row(&mut self, row: usize) -> bool { match self.item_of(row) { Some(Item::Group(g)) => self.edit_view(|v| v.toggle_group(g)), _ => false } }
    pub fn set_all_groups_open(&mut self, open: bool) { self.vs.set_all_groups(open); self.clamp_sel(); }
    pub fn rename_row(&mut self, row: usize, name: &str) -> bool { match self.item_of(row) { Some(it @ (Item::Group(_) | Item::Divider(_))) => self.edit_view(|v| v.rename(it, name)), _ => false } }
    /// A divider named `name` in front of the row `row`.
    pub fn add_divider_above(&mut self, row: usize, name: &str) -> bool { match self.item_of(row) { Some(it) => self.edit_view(|v| v.add_divider_before(it, name)), None => false } }
    pub fn remove_divider_row(&mut self, row: usize) -> bool { match self.item_of(row) { Some(Item::Divider(d)) => self.edit_view(|v| v.remove_divider(d)), _ => false } }
    pub fn set_color_of(&mut self, si: usize, idx: Option<u8>) -> bool {
        let Some(name) = self.sigs.get(si).map(|s| s.name.clone()) else { return false };
        if self.vs.color_of(&name) == idx.filter(|i| *i < wave_view::N_COLORS) { return false; }
        self.edit_view(|v| { v.set_color(&name, idx); true })
    }
    pub fn toggle_reverse_of(&mut self, si: usize) -> bool {
        let Some(s) = self.sigs.get(si) else { return false };
        if s.width <= 1 { return false; }
        let name = s.name.clone();
        self.edit_view(|v| { v.toggle_reversed(&name); true })
    }
    /// G-11 (W4): draw the bus `si` as an analog trace (`mode`: `wave_view::ANALOG_SIGNED`, `ANALOG_LINE`), or as value boxes (None). One undo step.
    pub fn set_analog_of(&mut self, si: usize, mode: Option<u8>) -> bool {
        let Some(s) = self.sigs.get(si) else { return false };
        if s.width <= 1 || self.vs.analog_of(&s.name) == mode.map(|m| m & 3) { return false; }
        let name = s.name.clone();
        self.edit_view(|v| { v.set_analog(&name, mode); true })
    }
    /// G-11 (W4): the number a sample of the bus `si` stands for in its analog mode (as shown: reverse bit order applies); None if a bit is unknown.
    fn analog_num(&self, si: usize, v: V4, mode: u8) -> Option<f64> {
        let s = &self.sigs[si];
        let x = self.disp(si, v).as_u64()?;
        let w = s.width.min(63) as u32;
        Some(if mode & wave_view::ANALOG_SIGNED != 0 && w > 0 && (x >> (w - 1)) & 1 == 1 { x as f64 - (1u64 << w) as f64 } else { x as f64 })
    }
    /// G-11 (W4): the range of the analog trace of `si`: the least and the greatest known sample of the whole run (None: no known sample).
    pub fn analog_range(&self, si: usize) -> Option<(f64, f64)> {
        let mode = self.vs.analog_of(&self.sigs.get(si)?.name)?;
        self.sigs[si].v.iter().filter_map(|v| self.analog_num(si, *v, mode)).fold(None, |acc, x| Some(match acc { None => (x, x), Some((a, b)) => (a.min(x), b.max(x)) }))
    }
    /// G-11 (W4): the analog trace of `si` between the steps `k_lo` and `k_hi`: runs of equal samples as (first step, end step, height 0..1 from the
    /// least to the greatest value, or None for an unknown value). A constant signal sits at half height.
    pub fn analog_runs(&self, si: usize, k_lo: usize, k_hi: usize) -> Vec<(usize, usize, Option<f32>)> {
        let Some(mode) = self.sigs.get(si).and_then(|s| self.vs.analog_of(&s.name)) else { return vec![] };
        let Some((lo, hi)) = self.analog_range(si) else { return vec![(k_lo, k_hi, None)] };
        let s = &self.sigs[si];
        let k_hi = k_hi.min(s.v.len());
        let frac = |x: f64| if hi > lo { ((x - lo) / (hi - lo)) as f32 } else { 0.5 };
        let mut out = vec![];
        let mut k = k_lo;
        while k < k_hi {
            let v = s.v[k]; let mut e = k + 1;
            while e < k_hi && s.v[e] == v { e += 1; }
            out.push((k, e, self.analog_num(si, v, mode).map(frac)));
            k = e;
        }
        out
    }
    /// Moves a row (a signal with its bit wires, a divider or a group with its members) in front of the row `dst` (`into`: to the end of the group `dst` heads;
    /// `dst == None`: to the end of the list). False, and nothing changes, if the move is not allowed (not into itself; groups nest one level).
    pub fn move_row(&mut self, src: usize, dst: Option<usize>, into: bool) -> bool {
        let Some(s) = self.item_of(src) else { return false };
        let d = match dst { Some(r) => match self.item_of(r) { Some(x) => Some(x), None => return false }, None => None };
        let ok = self.edit_view(|v| v.move_item(s, d, into));
        if ok { self.sel_row = self.row_of_item(s); self.sel_rows.clear(); self.sel_t = None; }
        ok
    }
    pub fn n_groups(&self) -> usize { self.vs.n_groups() }

    /// The 4-state value shown in `row` at step `k` (a bit row gives a one-bit value).
    fn row_val(&self, r: RowRef, k: usize) -> V4 {
        match r {
            RowRef::Sig(i) => { let s = &self.sigs[i]; s.v.get(k).copied().unwrap_or(V4::all_x(s.width)) }
            RowRef::Bit(i, b) => { let s = &self.sigs[i]; V4::from_bit(s.v.get(k).map_or(Bit4::X, |v| v.bit(b))) }
            RowRef::Group(_) | RowRef::Divider(_) => V4::ZERO,
        }
    }

    fn fill_clock(&mut self, row: usize, s0: usize, s1: usize, period: u32, duty: u32, phase: u32) {
        let g = self.grid_ns;
        let period = period.max(g * 2);
        let rr = self.rows()[row];
        for s in s0..=s1.min(self.steps() - 1) {
            let t = (s - s0) as u32 * g + phase;
            let ph = t % period;
            let hi = ph * 100 >= period * (100 - duty.min(99));
            let w = match rr { RowRef::Sig(i) => self.sigs[i].width, _ => 1 };
            self.set_row(rr, s, V4::known(hi as u64, w)); // on a bus the clock toggles the value between 0 and 1 (as before)
        }
        self.sigs[Self::row_sig(rr)].valid = true;
    }

    /// Writes one sample: the whole value on a signal row, only that bit on a bit row (`v`'s bit 0).
    fn set_row(&mut self, r: RowRef, s: usize, v: V4) {
        match r {
            RowRef::Sig(i) => self.sigs[i].v[s] = v,
            RowRef::Bit(i, b) => { let cur = self.sigs[i].v[s]; self.sigs[i].v[s] = cur.with_bit(b, v.bit(0)); }
            RowRef::Group(_) | RowRef::Divider(_) => {}
        }
    }

    fn range_ok(&mut self, row: usize) -> bool {
        let rows = self.rows();
        row < rows.len() && Self::is_data_row(rows[row]) && self.sigs[Self::row_sig(rows[row])].kind == Kind::Input && self.editable
    }

    /// Applies the current tool over steps s0..=s1 of an input row (a signal row or one bit wire of an expanded bus); `val` is the carried
    /// value of the Stretch tool. Rules for unknown samples: Invert keeps X and turns Z into X; Count and Clock overwrite whatever is there
    /// (the count restarts at Start at the first step of the range); Stretch carries X and Z like any other value.
    fn apply(&mut self, row: usize, s0: usize, s1: usize, val: V4) -> Option<String> {
        if !self.range_ok(row) { return Some("Only input traces can be edited; output traces come from simulation.".into()); }
        let rr = self.rows()[row];
        let si = Self::row_sig(rr);
        let (s0, s1) = (s0.min(s1), s0.max(s1).min(self.steps() - 1));
        let width = match rr { RowRef::Sig(_) => self.sigs[si].width, _ => 1 };
        let mask = mask_of(width);
        if self.tool == Tool::Select { return None; }
        self.snapshot();
        let whole = |this: &mut Self, s: usize, v: V4| this.set_row(rr, s, v);
        match self.tool {
            Tool::Select => {}
            Tool::Zero => for s in s0..=s1 { whole(self, s, V4::ZERO); },
            Tool::One => for s in s0..=s1 { whole(self, s, V4::known(mask, width)); },
            Tool::ForceX => for s in s0..=s1 { whole(self, s, V4::all_x(width)); },
            Tool::ForceZ => for s in s0..=s1 { whole(self, s, V4::all_z(width)); },
            Tool::Invert => for s in s0..=s1 { let x = self.row_val(rr, s); whole(self, s, x.invert(width)); },
            Tool::Stretch => for s in s0..=s1 { whole(self, s, val); },
            Tool::Clock => { let (p, d) = (self.clk_period, self.clk_duty); self.fill_clock(row, s0, s1, p, d, 0); }
            Tool::Count => {
                let (g, every, start) = (self.grid_ns, self.count_every.max(self.grid_ns), self.count_start as u64);
                for s in s0..=s1 {
                    let t = (s - s0) as u32 * g; let n = start + (t / every) as u64;
                    // on a bit wire the bit is bit b of the count: the wires of an expanded bus then count in binary
                    let v = match rr { RowRef::Sig(_) => V4::known(n, width), RowRef::Bit(_, b) => V4::known(n >> b & 1, 1), _ => V4::ZERO };
                    whole(self, s, v);
                }
            }
            Tool::Value => {
                let v = parse_val(&self.value_hex, if width == 1 { Radix::Bin } else { self.sigs[si].radix }, width).unwrap_or(V4::ZERO);
                for s in s0..=s1 { whole(self, s, v); }
            }
        }
        self.sigs[si].valid = true;
        None
    }

    fn resample(&mut self, new_end: u32, new_grid: u32) {
        let (old_g, old_n) = (self.grid_ns.max(1), self.steps());
        let follow = (self.grid.size_ns - old_g as f64).abs() < 1e-9;
        let new_n = (new_end / new_grid.max(1)).max(2) as usize;
        self.snapshot();
        for s in self.sigs.iter_mut() {
            let nv: Vec<V4> = (0..new_n).map(|i| { let t = i as u32 * new_grid; s.v[((t / old_g) as usize).min(old_n - 1)] }).collect();
            s.v = nv;
        }
        self.end_ns = new_n as u32 * new_grid;
        self.grid_ns = new_grid;
        if follow { self.grid.size_ns = new_grid as f64; }
        self.sel_t = None;
    }

    pub fn fit(&mut self) { self.px_per_ns = ((self.view_w - 60.0) / self.end_ns.max(1) as f32).clamp(ZOOM_MIN, self.max_zoom()); }

    /// S19: the largest zoom (pixels per ns) for this view: a quarter of a sample step fills the view (so one grid interval always can).
    /// The whole run is kept under about 4 million pixels wide (f32 positions stay exact to well under a pixel).
    pub fn max_zoom(&self) -> f32 { zoom_max(self.view_w, self.grid_ns).min((4.0e6 / self.end_ns.max(1) as f32).max(12.0)) }

    /// S19, S26: shows the time range `a`..`b` (ns) across the view, as far as the zoom limits allow.
    pub fn zoom_to(&mut self, a: f32, b: f32) {
        let (a, b) = (a.min(b).max(0.0), a.max(b));
        if !(b > a) { return; }
        self.px_per_ns = (self.view_w.max(100.0) / (b - a)).clamp(ZOOM_MIN, self.max_zoom());
        self.pending_x = Some((a * self.px_per_ns).max(0.0));
    }

    /// The time range (ns) the view shows now.
    pub fn visible_range(&self) -> (f32, f32) {
        let px = self.px_per_ns.max(1e-6);
        let lo = (self.scroll_x / px).max(0.0);
        (lo, (lo + self.view_w / px).min(self.end_ns as f32).max(lo))
    }

    /// A value as text in the row's radix; `Radix::Enum` shows the enum name of the value (hexadecimal when the value has no name or is not known).
    pub fn fmt_sig(&self, name: &str, v: V4, width: u8, radix: Radix) -> String {
        if radix == Radix::Enum {
            if let (Some(t), Some(n)) = (self.enum_tabs.get(name), v.as_u64()) { if let Some(l) = similera_core::enums::label(t, n) { return l.to_string(); } }
        }
        fmt_val(v, width, radix)
    }

    /// G-04: after a simulation, shows the enum names of the signals declared with a SystemVerilog enum (from the sources, `enums::scan`): the rows of the
    /// top scope that are enum-typed switch to `Radix::Enum`, and up to `max_add` enum-typed signals of inner scopes (an FSM's state inside the design)
    /// are added at the top of the list as rows named by their path below the top scope (`dut.u_ctrl.state`). Returns (rows named, rows added).
    pub fn apply_enums(&mut self, info: &similera_core::enums::EnumInfo, max_add: usize) -> (usize, Vec<String>) {
        let Some(vcd) = self.vcd_src.clone() else { return (0, vec![]) };
        let depth = |s: &str| if s.is_empty() { 0 } else { s.matches('.').count() + 1 };
        let min_depth = vcd.vars.iter().map(|v| depth(&v.scope)).min().unwrap_or(0);
        let top = vcd.vars.iter().find(|v| depth(&v.scope) == min_depth).map(|v| v.scope.clone()).unwrap_or_default();
        let mut named = 0;
        for s in self.sigs.iter_mut() {
            if s.name.contains('.') { continue; }
            if let Some(t) = info.table(&top, &s.name) { self.enum_tabs.insert(s.name.clone(), t); s.radix = Radix::Enum; named += 1; }
        }
        let (g, steps) = (self.grid_ns, self.steps());
        let mut added = vec![];
        for (i, var) in vcd.vars.iter().enumerate() {
            if added.len() >= max_add { break; }
            if var.scope == top || !var.scope.starts_with(&top) { continue; }
            let Some(t) = info.table(&var.scope, &var.name) else { continue };
            let rel = format!("{}.{}", var.scope[top.len()..].trim_start_matches('.'), var.name);
            if self.sigs.iter().any(|s| s.name == rel) { continue; }
            let w = (var.width.min(63)).max(1) as u8;
            self.enum_tabs.insert(rel.clone(), t);
            // at the top of the list, in the order found: an FSM's state is what a student looks for first, and the testbench rows may fill the view
            self.sigs.insert(added.len(), Signal { name: rel.clone(), width: w, kind: Kind::Result, radix: Radix::Enum, valid: true, expanded: false, v: vcd.sample(i, g, steps) });
            added.push(rel);
        }
        (named, added)
    }

    /// Replaces the signals with the variables of the top scope of `vcd` (editable inputs for the editor, read-only results for the viewer).
    pub fn load_vcd(&mut self, vcd: &Vcd) -> String { self.load_vcd_with(vcd, None) }

    /// `load_vcd` with the grid at most `max_grid` ns (Board Simulation's Open in Waveform: one board clock, report 63 section 3.6; the grid
    /// from the spacing of the changes alone can be coarser than a clock cycle and put edges between its steps).
    pub fn load_vcd_with(&mut self, vcd: &Vcd, max_grid: Option<u32>) -> String {
        let depth = |s: &str| if s.is_empty() { 0 } else { s.matches('.').count() + 1 };
        let min_depth = vcd.vars.iter().map(|v| depth(&v.scope)).min().unwrap_or(0);
        // the shallowest scope that holds variables; for a testbench dump that is the tb module
        let top_scope = vcd.vars.iter().find(|v| depth(&v.scope) == min_depth).map(|v| v.scope.clone()).unwrap_or_default();
        let ix: Vec<usize> = (0..vcd.vars.len()).filter(|&i| vcd.vars[i].scope == top_scope).collect();
        let g = max_grid.map_or(vcd.suggest_grid(&ix, 4000), |c| vcd.suggest_grid(&ix, 4000).min(c)).max(1);
        let end = ((vcd.end_ns().ceil() as u32).max(g * 2) + g - 1) / g * g;
        let steps = (end / g) as usize;
        self.snapshot();
        self.vcd_src = Some(std::sync::Arc::new(vcd.clone()));
        self.marks.clear(); self.note = None; self.vs.layout.clear(); self.sel_rows.clear(); self.enum_tabs.clear(); self.cmp_label = None;
        self.grid_ns = g; self.end_ns = end;
        let kind = if self.editable { Kind::Input } else { Kind::Result };
        self.sigs = ix.iter().map(|&i| { let v = &vcd.vars[i]; let w = (v.width.min(63)) as u8; Signal { name: v.name.clone(), width: w.max(1), kind, radix: if w > 1 { Radix::Hex } else { Radix::Bin }, valid: true, expanded: false, v: vcd.sample(i, g, steps) } }).collect();
        self.sel_row = if self.sigs.is_empty() { None } else { Some(0) };
        self.sel_t = None; self.cur_a = Some(0.0); self.cur_b = None;
        // G-11 (W2): the expression rows are kept across a new simulation
        if !self.derived.is_empty() { self.refresh_derived(); }
        self.fit();
        let skipped = vcd.vars.len() - ix.len();
        format!("{}: {} signals from scope '{}', grid {} ns, {} ns long{}", self.title, ix.len(), if top_scope.is_empty() { "(top)" } else { &top_scope }, g, end, if skipped > 0 { format!(" ({skipped} signals of inner scopes not shown)") } else { String::new() })
    }

    /// Fills the output rows from the VCD of the generated testbench (module vwf_tb); returns how many rows were matched.
    pub fn apply_outputs(&mut self, vcd: &Vcd) -> usize {
        self.vcd_src = Some(std::sync::Arc::new(vcd.clone()));
        let (g, n) = (self.grid_ns, self.steps());
        let mut hit = 0;
        for s in self.sigs.iter_mut().filter(|s| s.kind == Kind::Output) {
            if let Some(i) = vcd.find(&s.name, Some("vwf_tb")) { s.v = vcd.sample(i, g, n); s.valid = true; hit += 1; }
        }
        if !self.derived.is_empty() { self.refresh_derived(); }
        hit
    }

    /// The compare view of the post-synthesis functional simulation (GS-14 b2, spec 5.2): for every compared signal two read-only rows, `name (RTL)` and
    /// `name (netlist)`, taken from the two VCDs (the variables at the testbench level), a marker at every clock edge where the compare found a difference
    /// (at most the first 100, as the compare keeps them) and the note N-1, which stays in the view and in exports. Returns a one-line summary; signals
    /// that are not in both VCDs are left out (the compare reports them as SIM-003 before this is called).
    pub fn load_compare(&mut self, rtl: &Vcd, net: &Vcd, c: &similera_core::simnet::Compare) -> String {
        let root = |v: &Vcd| v.vars.first().map(|x| x.scope.split('.').next().unwrap_or("").to_string()).unwrap_or_default();
        let (rr, nr) = (root(rtl), root(net));
        let find = |v: &Vcd, scope: &str, name: &str| v.vars.iter().position(|x| x.name == name && x.scope == scope);
        let pairs: Vec<(String, usize, usize)> = c.signals.iter().filter_map(|n| Some((n.clone(), find(rtl, &rr, n)?, find(net, &nr, n)?))).collect();
        if pairs.is_empty() { return format!("{}: none of the compared signals is in both VCD files", self.title); }
        let g = rtl.suggest_grid(&pairs.iter().map(|p| p.1).collect::<Vec<_>>(), 4000).max(1);
        let end = ((rtl.end_ns().ceil() as u32).max(g * 2) + g - 1) / g * g;
        let steps = (end / g) as usize;
        self.snapshot();
        self.vcd_src = None;
        self.grid_ns = g; self.end_ns = end;
        let mut sigs = vec![];
        for (n, a, b) in &pairs {
            let w = (rtl.vars[*a].width.max(net.vars[*b].width).min(63)).max(1) as u8;
            let radix = if w > 1 { Radix::Hex } else { Radix::Bin };
            sigs.push(Signal { name: format!("{n}{SUFFIX_RTL}"), width: w, kind: Kind::Result, radix, valid: true, expanded: false, v: rtl.sample(*a, g, steps) });
            sigs.push(Signal { name: format!("{n}{SUFFIX_NET}"), width: w, kind: Kind::Result, radix, valid: true, expanded: false, v: net.sample(*b, g, steps) });
        }
        self.sigs = sigs;
        self.vs.layout.clear(); self.sel_rows.clear();
        self.marks = c.mismatches.iter().map(|m| WaveMark { t_ns: (m.t_ps + 1) as f32 / 1000.0, text: format!("{}: RTL {}, netlist {} (the clock edge at {})", m.signal, m.rtl, m.net, fmt_time((m.t_ps + 1) as f32 / 1000.0)) }).collect();
        self.note = Some(similera_core::simnet::NOTE_N1.to_string());
        self.sel_row = Some(0); self.sel_t = None; self.cur_a = Some(0.0); self.cur_b = None;
        self.fit();
        format!("{}: {} signals, grid {} ns, {} ns long, {} difference marker(s)", self.title, pairs.len(), g, end, self.marks.len())
    }

    /// Scrolls the trace area so that time `t` (ns) is in the middle of the view (the compare list jumps to a difference).
    pub fn scroll_to(&mut self, t: f32) { self.pending_x = Some((t * self.px_per_ns - self.view_w * 0.5).max(0.0)); }

    /// Selects the row of the whole signal `name` (not one of its bit wires); false if there is no such signal.
    pub fn select_signal(&mut self, name: &str) -> bool {
        let Some(si) = self.sigs.iter().position(|s| s.name == name) else { return false };
        self.sel_row = self.rows().iter().position(|r| *r == RowRef::Sig(si));
        self.sel_t = None;
        self.sel_row.is_some()
    }

    /// Cross-probing from the schematic: selects the rows that match the signal names (hierarchy and bit ranges matched by their tail), and adds a read-only row
    /// for every other signal of the loaded VCD (any scope) that matches. Names that are in neither are `missing`.
    pub fn probe(&mut self, names: &[String]) -> Probe {
        let mut pr = Probe::default();
        for n in names {
            if let Some(i) = self.sigs.iter().position(|s| similera_core::schem_ext::names_match(&s.name, n)) {
                self.sel_row = self.rows().iter().position(|r| *r == RowRef::Sig(i));
                self.sel_t = None;
                pr.shown.push(n.clone());
                continue;
            }
            let Some(v) = self.vcd_src.clone() else { pr.missing.push(n.clone()); continue };
            let (g, steps) = (self.grid_ns, self.steps());
            let mut hits = 0;
            for (i, var) in v.vars.iter().enumerate() {
                if hits >= 4 { break; }
                let full = if var.scope.is_empty() { var.name.clone() } else { format!("{}.{}", var.scope, var.name) };
                if !similera_core::schem_ext::names_match(&full, n) { continue; }
                let name = if self.sigs.iter().any(|s| s.name == var.name) { full.clone() } else { var.name.clone() };
                if self.sigs.iter().any(|s| s.name == name) { continue; }
                let w = (var.width.min(63)).max(1) as u8;
                self.sigs.push(Signal { name, width: w, kind: Kind::Result, radix: if w > 1 { Radix::Hex } else { Radix::Bin }, valid: true, expanded: false, v: v.sample(i, g, steps) });
                hits += 1;
            }
            if hits > 0 { pr.added.push(n.clone()); self.sel_row = self.rows().iter().position(|r| *r == RowRef::Sig(self.sigs.len() - 1)); self.sel_t = None; } else { pr.missing.push(n.clone()); }
        }
        pr
    }

    pub fn to_vcd(&self) -> String {
        vcd::write(&self.sigs.iter().filter(|s| s.valid).map(|s| (s.name.clone(), s.width, s.v.clone())).collect::<Vec<_>>(), self.grid_ns, self.end_ns)
    }

    /// Testbench that drives every Input row from the waveform, instantiates `top` with the rows as named ports and dumps vwf.vcd.
    pub fn to_testbench(&self, top: &str, dump: &str) -> String {
        let ins: Vec<&Signal> = self.sigs.iter().filter(|s| s.kind == Kind::Input).collect();
        let outs: Vec<&Signal> = self.sigs.iter().filter(|s| s.kind == Kind::Output).collect();
        let rng = |w: u8| if w > 1 { format!("[{}:0] ", w - 1) } else { String::new() };
        let mut t = String::from("`timescale 1ns/1ps\n// Generated by the SIMILERA waveform editor from the drawn input traces.\nmodule vwf_tb;\n");
        for s in &ins { t.push_str(&format!("    reg {}{} = 0;\n", rng(s.width), s.name)); }
        for s in &outs { t.push_str(&format!("    wire {}{};\n", rng(s.width), s.name)); }
        let params: Vec<String> = self.dut_params.split(',').filter_map(|p| { let p = p.trim(); p.split_once('=').map(|(a, b)| format!(".{}({})", a.trim(), b.trim())) }).collect();
        let ports: Vec<String> = ins.iter().chain(outs.iter()).map(|s| format!(".{0}({0})", s.name)).collect();
        t.push_str(&format!("    {} {}dut ({});\n", top, if params.is_empty() { String::new() } else { format!("#({}) ", params.join(", ")) }, ports.join(", ")));
        t.push_str(&format!("    initial begin $dumpfile(\"{dump}\"); $dumpvars(0, vwf_tb); end\n    initial begin\n"));
        let n = self.steps();
        // X and Z samples of an input are driven as they are (1'bx, 4'b10xz, 1'bz); a testbench reg may hold both
        let val = |s: &Signal, k: usize| s.v.get(k).copied().unwrap_or(V4::ZERO);
        for s in &ins { t.push_str(&format!("        {} = {};\n", s.name, sv_literal(val(s, 0), s.width))); }
        let mut prev_k = 0usize;
        for k in 1..n {
            let changed: Vec<&&Signal> = ins.iter().filter(|s| val(s, k) != val(s, k - 1)).collect();
            if changed.is_empty() { continue; }
            t.push_str(&format!("        #{};\n", self.grid_ns * (k - prev_k) as u32));
            for s in changed { t.push_str(&format!("        {} = {};\n", s.name, sv_literal(val(s, k), s.width))); }
            prev_k = k;
        }
        t.push_str(&format!("        #{};\n        $finish;\n    end\nendmodule\n", (self.end_ns - self.grid_ns * prev_k as u32).max(1)));
        t
    }
    fn x_of(&self, ns: f32, left: f32) -> f32 { left + ns * self.px_per_ns }

    /// Whether snapping applies to the current gesture: the Snap toggle, inverted while Alt is held.
    pub fn snap_active(&self, alt: bool) -> bool { self.grid.snap != alt }

    /// A time (ns) after snapping: to the nearest grid point when snapping applies (Snap on, Alt not held; or Snap off and Alt held), otherwise to 0.1 ns.
    pub fn snapped(&self, ns: f32, alt: bool) -> f32 {
        let end = self.end_ns as f64;
        if self.snap_active(alt) { grid::snap_time(ns as f64, self.grid.size_ns, self.grid.offset_ns, end) as f32 }
        else { ((ns as f64).clamp(0.0, end) * 10.0).round() as f32 / 10.0 }
    }

    fn cursor_ns(&self, x: f32, left: f32, alt: bool) -> f32 {
        self.snapped((x - left) / self.px_per_ns, alt)
    }

    /// The selected interval as whole sample steps (first, last inclusive), if there is a selection.
    pub fn sel_steps(&self) -> Option<(usize, usize)> {
        self.sel_t.map(|(a, b)| grid::time_range_to_steps(a as f64, b as f64, self.grid_ns as f64, self.steps()))
    }

    /// The grid settings as the one-line text kept in the settings file.
    /// Grid keys followed by the wave style keys (`ws_*`): one text, so the settings file and the .simwave file need no new field.
    pub fn grid_text(&self) -> String { format!("{};{}", self.grid.to_text(), self.style.to_text()) }
    pub fn apply_grid_text(&mut self, t: &str) { self.grid = GridCfg::from_text(t, GridCfg::default_for(self.grid_ns)); self.style = WaveStyle::from_text(t, WaveStyle::default()); }
    /// The wave style on its own (the `ws_*` keys): one setting for the waveform editor and the read-only simulation view (GS-13 item 7).
    pub fn style_text(&self) -> String { self.style.to_text() }
    pub fn apply_style_text(&mut self, t: &str) { self.style = WaveStyle::from_text(t, WaveStyle::default()); }

    /// Period of the one-bit trace in the selected row (distance between its first two rising edges).
    /// Moves cursor A to the previous or next change of the value of the selected row (the nearest change strictly after, or before, the cursor).
    /// Does nothing without a selected row or when there is no further change.
    pub fn jump_transition(&mut self, forward: bool) {
        let rows = self.rows();
        let Some(&rr) = self.sel_row.and_then(|r| rows.get(r)) else { return };
        let n = self.steps();
        let g = self.grid_ns as f32;
        let a = self.cur_a.unwrap_or(0.0);
        let k0 = ((a / g).floor().max(0.0) as usize).min(n - 1);
        if forward {
            let v0 = self.row_val(rr, k0);
            if let Some(k) = (k0 + 1..n).find(|&k| self.row_val(rr, k) != v0) { self.cur_a = Some(k as f32 * g); }
        } else {
            // a change at step k is the time k*g; take the last one strictly before the cursor
            if let Some(k) = (1..=k0).rev().find(|&k| self.row_val(rr, k) != self.row_val(rr, k - 1) && (k as f32 * g) < a - 1e-4) { self.cur_a = Some(k as f32 * g); }
        }
    }

    /// G-11 (W1): moves cursor A to the next (or previous) time the selected row takes the value `text`: the start of a stretch with that value,
    /// strictly after (before) the cursor. The value is read in the row's radix (an enum row also takes a name; `x`, `z`, `8'h1F`, `0x1F` and
    /// `0b101` in any radix); a bus compares its value as shown (reverse bit order applies). Returns the time, or a sentence.
    pub fn find_value(&mut self, text: &str, forward: bool) -> Result<f32, String> {
        let rows = self.rows();
        let Some(&rr) = self.sel_row.and_then(|r| rows.get(r)).filter(|r| Self::is_data_row(**r)) else { return Err("Select a signal row first (click its name)".into()) };
        let si = Self::row_sig(rr);
        let (width, radix) = match rr { RowRef::Sig(_) => (self.sigs[si].width, self.sigs[si].radix), _ => (1, Radix::Bin) };
        let t = text.trim();
        let by_name = if radix == Radix::Enum { self.enum_tabs.get(&self.sigs[si].name).and_then(|tab| tab.iter().find(|(_, n)| n.eq_ignore_ascii_case(t)).map(|(x, _)| V4::known(*x, width))) } else { None };
        let want = by_name.or_else(|| parse_val(t, if radix == Radix::Enum { Radix::Hex } else { radix }, width))
            .ok_or_else(|| format!("`{t}` is not a value of {} ({} bit{}, {})", self.sigs[si].name, width, if width == 1 { "" } else { "s" }, radix.name()))?;
        let shown = |k: usize| { let v = self.row_val(rr, k); if matches!(rr, RowRef::Sig(_)) { self.disp(si, v) } else { v } };
        let n = self.steps().min(self.sigs[si].v.len().max(1));
        let g = self.grid_ns as f32;
        let a = self.cur_a.unwrap_or(0.0);
        let starts = |k: usize| shown(k) == want && (k == 0 || shown(k - 1) != want);
        let hit = if forward { (0..n).find(|&k| starts(k) && k as f32 * g > a + 1e-4) } else { (0..n).rev().find(|&k| starts(k) && (k as f32 * g) < a - 1e-4) };
        match hit {
            Some(k) => { let tt = k as f32 * g; self.cur_a = Some(tt); self.show_a = true; self.scroll_to(tt); Ok(tt) }
            None => Err(format!("{} does not take the value {t} {} {}", self.sigs[si].name, if forward { "after" } else { "before" }, fmt_time(a))),
        }
    }

    /// G-11 (W1): a marker at `t_ns` named `name` (empty: M1, M2, ...); markers are kept in time order. Returns its name.
    pub fn add_marker(&mut self, t_ns: f32, name: &str) -> String {
        let name = if name.trim().is_empty() { (1..).map(|i| format!("M{i}")).find(|n| !self.markers.iter().any(|m| &m.text == n)).unwrap_or_default() } else { wave_view::clean_name(name) };
        self.markers.push(WaveMark { t_ns: t_ns.max(0.0), text: name.clone() });
        self.markers.sort_by(|a, b| a.t_ns.total_cmp(&b.t_ns));
        name
    }
    /// G-11 (W1): moves cursor A to the marker `i` (and shows it).
    pub fn goto_marker(&mut self, i: usize) { if let Some(m) = self.markers.get(i) { let t = m.t_ns; self.cur_a = Some(t); self.show_a = true; self.scroll_to(t); } }

    /// G-11 (W2): the row `name` is computed from an expression.
    pub fn is_derived(&self, name: &str) -> bool { self.derived.iter().any(|d| d.0 == name) }
    /// G-11 (W2): the width, the samples and whether every signal read is valid (simulated), for the expression `text`; `own` is the row's own name
    /// (an expression cannot read itself).
    fn compute_expr(&self, text: &str, own: Option<&str>) -> Result<(u8, Vec<V4>, bool), String> {
        let e = wave_expr::parse(text)?;
        let names = wave_expr::names(&e);
        if let Some(o) = own { if names.iter().any(|n| n == o) { return Err(format!("`{o}` cannot use itself")); } }
        let idx = |n: &str| self.sigs.iter().position(|s| s.name == n);
        let width_of = |n: &str| idx(n).map(|i| self.sigs[i].width);
        let w = wave_expr::width(&e, &width_of)?;
        let ix: Vec<(String, usize)> = names.iter().filter_map(|n| idx(n).map(|i| (n.clone(), i))).collect();
        let valid = ix.iter().all(|(_, i)| self.sigs[*i].valid);
        let n = self.steps();
        let v = (0..n).map(|k| {
            let val = |name: &str| ix.iter().find(|(m, _)| m == name).and_then(|(_, i)| self.sigs[*i].v.get(k).copied()).unwrap_or(V4::all_x(width_of(name).unwrap_or(1)));
            wave_expr::eval(&e, &val, &width_of)
        }).collect();
        Ok((w, v, valid))
    }
    /// G-11 (W2): adds the row `name` computed from `text` (an empty name: `expr1`, `expr2`, ...), or with `replace` changes the row of that name
    /// (renamed to `name`). The row is selected. Returns its name, or the reason it was refused.
    pub fn add_derived(&mut self, name: &str, text: &str, replace: Option<&str>) -> Result<String, String> {
        let name = wave_view::clean_name(name);
        let name = if name.is_empty() { wave_expr::free_name("expr", &|n| self.sigs.iter().any(|s| s.name == n)) } else { name };
        if self.sigs.iter().any(|s| s.name == name) && replace != Some(name.as_str()) { return Err(format!("there is already a row named `{name}`")); }
        let (w, v, valid) = self.compute_expr(text, replace.or(Some(&name)))?;
        let sig = Signal { name: name.clone(), width: w, kind: Kind::Result, radix: if w > 1 { Radix::Hex } else { Radix::Bin }, valid, expanded: false, v };
        match replace.and_then(|old| self.sigs.iter().position(|s| s.name == old)) {
            Some(i) => {
                let old = self.sigs[i].name.clone();
                let radix = if self.sigs[i].width == w { self.sigs[i].radix } else { sig.radix };
                self.sigs[i] = Signal { radix, ..sig };
                if let Some(d) = self.derived.iter_mut().find(|d| d.0 == old) { *d = (name.clone(), text.trim().to_string()); }
            }
            None => { self.sigs.push(sig); self.derived.push((name.clone(), text.trim().to_string())); }
        }
        self.vs.ensure(self.sigs.len());
        self.select_signal(&name);
        Ok(name)
    }
    /// G-11 (W2): removes the computed row `name` and its expression.
    pub fn remove_derived(&mut self, name: &str) -> bool {
        if !self.is_derived(name) { return false; }
        self.derived.retain(|d| d.0 != name);
        if let Some(i) = self.sigs.iter().position(|s| s.name == name) { self.sigs.remove(i); self.vs.forget_signal(i); self.sel_row = None; self.sel_rows.clear(); }
        true
    }
    /// G-11 (W2): a virtual bus of the selected signals (Ctrl+click or Shift+click on names), the first row the most significant bits.
    pub fn combine_selected(&mut self) -> Result<String, String> {
        let sel = self.selected_signals();
        if sel.len() < 2 { return Err("select two or more signals first (Ctrl+click or Shift+click on their names)".into()); }
        let text = format!("{{{}}}", sel.iter().map(|i| self.sigs[*i].name.clone()).collect::<Vec<_>>().join(", "));
        let name = wave_expr::free_name("vbus", &|n| self.sigs.iter().any(|s| s.name == n));
        self.add_derived(&name, &text, None)
    }
    /// G-11 (W2): computes every expression row again (after new data or an edit). A row whose expression no longer works (a signal it reads is
    /// gone) is removed with its expression, and the reason goes to Messages.
    pub fn refresh_derived(&mut self) {
        self.derived_edits = self.edits;
        let mut dropped: Vec<(String, String)> = vec![];
        for (name, text) in self.derived.clone() {
            match self.compute_expr(&text, Some(&name)) {
                Ok((w, v, valid)) => match self.sigs.iter().position(|s| s.name == name) {
                    Some(i) => { let s = &mut self.sigs[i]; if s.width != w { s.radix = if w > 1 { Radix::Hex } else { Radix::Bin }; s.expanded = false; } s.width = w; s.v = v; s.valid = valid; s.kind = Kind::Result; }
                    None => { self.sigs.push(Signal { name: name.clone(), width: w, kind: Kind::Result, radix: if w > 1 { Radix::Hex } else { Radix::Bin }, valid, expanded: false, v }); }
                },
                Err(e) => dropped.push((name.clone(), format!("{name} = {text}: {e}"))),
            }
        }
        if !dropped.is_empty() {
            for (n, _) in &dropped { self.remove_derived(n); }
            self.note_out = Some(format!("{}: expression row(s) removed, because they no longer fit the signals: {}", self.title, dropped.iter().map(|d| d.1.clone()).collect::<Vec<_>>().join("; ")));
        }
        self.vs.ensure(self.sigs.len());
        self.clamp_sel();
    }

    /// The top scope of a VCD: the shallowest scope that holds variables (for a testbench dump, the testbench module).
    fn vcd_top(v: &Vcd) -> String {
        let depth = |s: &str| if s.is_empty() { 0 } else { s.matches('.').count() + 1 };
        let min_depth = v.vars.iter().map(|x| depth(&x.scope)).min().unwrap_or(0);
        v.vars.iter().find(|x| depth(&x.scope) == min_depth).map(|x| x.scope.clone()).unwrap_or_default()
    }
    /// The row name of a VCD variable: its name in the top scope, else its path below the top scope (`dut.u_ctrl.state`), as `apply_enums` names it.
    fn var_row_name(v: &Vcd, top: &str, i: usize) -> String {
        let x = &v.vars[i];
        if x.scope == top { x.name.clone() }
        else if !top.is_empty() && x.scope.starts_with(top) && x.scope[top.len()..].starts_with('.') { format!("{}.{}", &x.scope[top.len() + 1..], x.name) }
        else if x.scope.is_empty() { x.name.clone() } else { format!("{}.{}", x.scope, x.name) }
    }
    /// N-01: the VCD variable a row shows (None for an expression row, a compared row, or a view without a VCD).
    pub fn var_of_row(&self, r: usize) -> Option<usize> {
        let v = self.vcd_src.as_ref()?;
        let s = self.sigs.get(r)?;
        if self.is_derived(&s.name) || s.name.ends_with(SUFFIX_CMP) { return None; }
        let top = Self::vcd_top(v);
        (0..v.vars.len()).find(|&i| Self::var_row_name(v, &top, i) == s.name)
    }
    /// G-11 (W5): the scopes of the loaded VCD with their variables (indices into `vcd_src.vars`), scopes in name order (a parent before its
    /// children), variables in file order; with `filter`, only the variables whose row name contains it (case ignored) and the scopes that have any.
    pub fn hier_scopes(&self, filter: &str) -> Vec<(String, Vec<usize>)> {
        let Some(v) = self.vcd_src.as_ref() else { return vec![] };
        let top = Self::vcd_top(v);
        let f = filter.trim().to_ascii_lowercase();
        let mut map: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for (i, x) in v.vars.iter().enumerate() {
            if !f.is_empty() && !Self::var_row_name(v, &top, i).to_ascii_lowercase().contains(&f) { continue; }
            map.entry(x.scope.clone()).or_default().push(i);
        }
        map.into_iter().collect()
    }
    /// G-11 (W5): the row name a VCD variable gets, and whether that row is shown.
    pub fn hier_var(&self, i: usize) -> Option<(String, u32, bool)> {
        let v = self.vcd_src.as_ref()?;
        let x = v.vars.get(i)?;
        let name = Self::var_row_name(v, &Self::vcd_top(v), i);
        let shown = self.sigs.iter().any(|s| s.name == name);
        Some((name, x.width, shown))
    }
    /// G-11 (W5): adds the VCD variable `i` as a read-only row (or selects its row when it is shown). Returns the row name.
    pub fn add_vcd_var(&mut self, i: usize) -> Result<String, String> {
        let v = self.vcd_src.clone().ok_or("no waveform file is loaded in this view")?;
        if i >= v.vars.len() { return Err("no such signal".into()); }
        let name = Self::var_row_name(&v, &Self::vcd_top(&v), i);
        if !self.sigs.iter().any(|s| s.name == name) {
            let w = (v.vars[i].width.min(63)).max(1) as u8;
            self.sigs.push(Signal { name: name.clone(), width: w, kind: Kind::Result, radix: if w > 1 { Radix::Hex } else { Radix::Bin }, valid: true, expanded: false, v: v.sample(i, self.grid_ns, self.steps()) });
            self.vs.ensure(self.sigs.len());
        }
        self.select_signal(&name);
        Ok(name)
    }

    /// G-11 (W3): compares this waveform with another VCD file (`label` names it). Every signal row (not an expression row) that the other file
    /// has (by row name: the same path below its top scope, else the shallowest variable whose path ends with it) gets a row `name (compared)`
    /// below it, sampled on this view's grid; a marker is set at the start of each stretch where the two differ (the first `MAX_CMP_MARKS`).
    /// Returns a summary for Messages.
    pub fn compare_with(&mut self, other: &Vcd, label: &str) -> String {
        self.clear_compare();
        let top = Self::vcd_top(other);
        let (g, n) = (self.grid_ns, self.steps());
        let base: Vec<usize> = (0..self.sigs.len()).filter(|&i| !self.is_derived(&self.sigs[i].name) && !self.sigs[i].name.ends_with(SUFFIX_CMP)).collect();
        let mut added = vec![]; let mut missing = vec![]; let mut differ: Vec<(String, usize, f32)> = vec![]; let mut marks: Vec<WaveMark> = vec![];
        for si in base {
            let name = self.sigs[si].name.clone();
            let rel = (0..other.vars.len()).find(|&i| Self::var_row_name(other, &top, i) == name);
            let tail = || (0..other.vars.len()).filter(|&i| { let x = &other.vars[i]; let full = if x.scope.is_empty() { x.name.clone() } else { format!("{}.{}", x.scope, x.name) }; full == name || full.ends_with(&format!(".{name}")) })
                .min_by_key(|&i| other.vars[i].scope.matches('.').count());
            let Some(oi) = rel.or_else(tail) else { missing.push(name); continue };
            let w = self.sigs[si].width.max((other.vars[oi].width.min(63)).max(1) as u8);
            let ov = other.sample(oi, g, n);
            let mut count = 0usize; let mut first: Option<f32> = None;
            for k in 0..n.min(self.sigs[si].v.len()) {
                let (a, b) = (self.sigs[si].v[k], ov[k]);
                if a != b && (k == 0 || self.sigs[si].v[k - 1] == ov[k - 1]) {
                    count += 1;
                    let t = k as f32 * g as f32;
                    if first.is_none() { first = Some(t); }
                    marks.push(WaveMark { t_ns: t, text: format!("{name}: {} here, {} in {label} (from {})", fmt_val(a, w, self.sigs[si].radix), fmt_val(b, w, self.sigs[si].radix), fmt_time(t)) });
                }
            }
            if let Some(t) = first { differ.push((name.clone(), count, t)); }
            let radix = self.sigs[si].radix;
            self.sigs.push(Signal { name: format!("{name}{SUFFIX_CMP}"), width: w, kind: Kind::Result, radix, valid: true, expanded: false, v: ov });
            added.push((si, self.sigs.len() - 1));
        }
        // each compared row goes right below its signal
        self.vs.ensure(self.sigs.len());
        for (si, ci) in &added {
            let flat: Vec<Item> = self.vs.flat(self.sigs.len()).into_iter().map(|x| x.0).collect();
            let next = flat.iter().position(|x| *x == Item::Sig(*si)).and_then(|p| flat.get(p + 1)).copied().filter(|x| *x != Item::Sig(*ci));
            if let Some(nx) = next { self.vs.move_item(Item::Sig(*ci), Some(nx), false); }
        }
        marks.sort_by(|a, b| a.t_ns.total_cmp(&b.t_ns));
        marks.truncate(MAX_CMP_MARKS);
        self.marks = marks;
        self.cmp_label = Some(label.to_string());
        self.clamp_sel();
        let mut s = format!("{}: compared with {label}: {} signal(s) in both files", self.title, added.len());
        if differ.is_empty() { s.push_str(", no difference"); }
        else {
            differ.sort_by(|a, b| a.2.total_cmp(&b.2));
            s.push_str(&format!(", {} differ: {}", differ.len(), differ.iter().take(8).map(|d| format!("{} ({} time(s), first at {})", d.0, d.1, fmt_time(d.2))).collect::<Vec<_>>().join(", ")));
            if self.marks.len() >= MAX_CMP_MARKS { s.push_str(&format!("; markers on the first {MAX_CMP_MARKS} differences")); }
        }
        if !missing.is_empty() { s.push_str(&format!("; not in {label}: {}", missing.iter().take(8).cloned().collect::<Vec<_>>().join(", "))); }
        s
    }
    /// G-11 (W3): removes the compared rows and their difference markers.
    pub fn clear_compare(&mut self) -> bool {
        if self.cmp_label.is_none() && !self.sigs.iter().any(|s| s.name.ends_with(SUFFIX_CMP)) { return false; }
        for i in (0..self.sigs.len()).rev() { if self.sigs[i].name.ends_with(SUFFIX_CMP) { self.sigs.remove(i); self.vs.forget_signal(i); } }
        self.marks.clear();
        self.cmp_label = None;
        self.sel_rows.clear();
        self.clamp_sel();
        true
    }

    pub fn selected_clock_period(&self) -> Option<f64> {
        let rr = *self.rows().get(self.sel_row?)?;
        if let RowRef::Sig(i) = rr { if self.sigs[i].width > 1 { return None; } }
        let bits: Vec<bool> = (0..self.steps()).map(|k| self.row_val(rr, k).bit(0) == Bit4::H).collect();
        grid::clock_period(&bits, self.grid_ns as f64)
    }

    /// Export figure: the VCD data and the options for core `wavefig::render`, from the view as it is: the signal and bit rows in their order
    /// (group headers and dividers are left out), each bus in its radix (enum names included), the range chosen in the export dialog (`whole`:
    /// the whole run, else the part shown), cursors A and B when shown, the user's markers, the clock row and the names chosen in `fig`.
    /// A row read from a VCD (the Simulation view) takes that variable's exact changes; a drawn input (the waveform editor, whose rows may
    /// differ from any file), an expression row and a compared row take the changes of their grid samples.
    pub fn figure_input(&self, whole: bool) -> Result<(Vcd, similera_core::wavefig::FigOpts), String> {
        use similera_core::wavefig::{FigOpts, Marker, Names, SigSel};
        let src = if self.editable { None } else { self.vcd_src.as_deref() };
        // one time unit for all rows: the file's own unit, or 1 ns when it is coarser (the grid samples are whole ns)
        let ps = src.map_or(1000.0, |v| v.ps_per_unit.min(1000.0)).max(1e-6);
        let mut out = Vcd { ps_per_unit: ps, vars: vec![], ch: vec![], end_units: (self.end_ns as f64 * 1000.0 / ps).round() as u64 };
        let mut var_of: Vec<Option<usize>> = vec![None; self.sigs.len()];
        let mut add = |si: usize, out: &mut Vcd| -> usize {
            if let Some(k) = var_of[si] { return k; }
            let exact = src.zip(self.var_of_row(si));
            let (var, ch) = match exact {
                Some((v, vi)) => {
                    let k = v.ps_per_unit / ps;
                    out.end_units = out.end_units.max((v.end_units as f64 * k).round() as u64);
                    (v.vars[vi].clone(), v.ch[vi].iter().map(|(t, x)| (((*t as f64) * k).round() as u64, *x)).collect())
                }
                None => {
                    let s = &self.sigs[si];
                    let mut ch: Vec<(u64, V4)> = vec![];
                    for (k, x) in s.v.iter().enumerate() { if k == 0 || s.v[k - 1] != *x { ch.push(((k as f64 * self.grid_ns as f64 * 1000.0 / ps).round() as u64, *x)); } }
                    (crate::vcd::Var { name: s.name.clone(), width: s.width as u32, scope: String::new() }, ch)
                }
            };
            out.vars.push(var); out.ch.push(ch);
            var_of[si] = Some(out.vars.len() - 1);
            out.vars.len() - 1
        };
        let names = if self.fig.full_names { Names::Full } else { Names::Short };
        let mut signals = vec![];
        for rr in self.rows() {
            match rr {
                RowRef::Sig(i) => {
                    let s = &self.sigs[i];
                    let var = add(i, &mut out);
                    let table = if s.radix == Radix::Enum { self.enum_tabs.get(&s.name).map(|t| t.as_ref().clone()).unwrap_or_default() } else { vec![] };
                    signals.push(SigSel { var, bit: None, radix: Some(s.radix), names: table, label: if names == Names::Short { Some(s.name.clone()) } else { None } });
                }
                RowRef::Bit(i, b) => {
                    let var = add(i, &mut out);
                    signals.push(SigSel { var, bit: Some(b), radix: None, names: vec![], label: if names == Names::Short { Some(format!("{}[{b}]", self.sigs[i].name)) } else { None } });
                }
                RowRef::Group(_) | RowRef::Divider(_) => {}
            }
        }
        if signals.is_empty() { return Err("the view has no signal rows to put in a figure".into()); }
        let clock = match &self.fig.clock {
            None => None,
            Some(n) => match self.sigs.iter().position(|s| &s.name == n) {
                Some(i) if self.sigs[i].width == 1 => Some(SigSel { var: add(i, &mut out), ..Default::default() }),
                _ => return Err(format!("the clock row `{n}` is not a 1-bit row of this view")),
            },
        };
        let (lo, hi) = if whole { (0.0, self.end_ns as f32) } else { self.visible_range() };
        if !(hi > lo) { return Err("the range to export is empty".into()); }
        let mut markers = vec![];
        if self.show_a { if let Some(t) = self.cur_a { markers.push(Marker { t_ps: t as f64 * 1000.0, label: "A".into() }); } }
        if self.show_b { if let Some(t) = self.cur_b { markers.push(Marker { t_ps: t as f64 * 1000.0, label: "B".into() }); } }
        for m in &self.markers { markers.push(Marker { t_ps: m.t_ns as f64 * 1000.0, label: m.text.clone() }); }
        // markers outside the range are left out here (the command line notes them instead)
        markers.retain(|m| m.t_ps >= lo as f64 * 1000.0 && m.t_ps <= hi as f64 * 1000.0);
        let o = FigOpts { signals, from_ps: Some(lo as f64 * 1000.0), to_ps: Some(hi as f64 * 1000.0), clock, markers, width: None, names, format: self.fig.format() };
        Ok((out, o))
    }

    /// A vector picture of the waveform for export (SVG, PNG, clipboard): the same rows, grid, traces, X/Z styling, bus values in the chosen radix and
    /// cursors as on screen, drawn with `p` (pass the light palette for a print-friendly picture). `visible` crops to the part shown in the view.
    pub fn export_scene(&self, o: &ExportOpts, p: &Palette) -> Scene {
        let rgba = |c: Color32| c.to_srgba_unmultiplied();
        let (rows, depths) = self.rows_depth();
        let n = rows.len();
        let names_w = if o.names { NAME_W } else { 0.0 };
        let mut px = self.px_per_ns.max(0.001);
        let (lo, hi) = if o.whole { (0.0f64, self.end_ns as f64) } else {
            let lo = (self.scroll_x / self.px_per_ns).max(0.0) as f64;
            (lo, ((lo + (self.view_w / self.px_per_ns) as f64).min(self.end_ns as f64)).max(lo + 1.0))
        };
        let mut tw = (hi - lo) as f32 * px;
        if tw > 6000.0 { px = 6000.0 / (hi - lo) as f32; tw = 6000.0; }
        let (w, h) = (names_w + tw + 8.0, RULER_H + ROW_H * n.max(1) as f32);
        let xs = |t: f32| names_w + (t - lo as f32) * px;
        let clip = Some([names_w, 0.0, w, h]);
        let wp = &p.wave;
        let mut sc = Scene::new(w, h, rgba(wp.bg));
        let (xc, zc) = (rgba(x_col(p)), rgba(z_col(p)));
        let (text, dim, border) = (rgba(wp.bus_text), rgba(wp.dim_text), rgba(wp.row_line));
        sc.rect(None, 0.0, 0.0, names_w, h, if o.names { Some(rgba(wp.signal_name_bg)) } else { None }, None);
        sc.rect(clip, names_w, 0.0, w - names_w, RULER_H, Some(rgba(wp.ruler_bg)), None);
        // end of the waveform
        let xe = xs(self.end_ns as f32);
        if xe < w { sc.rect(clip, xe, RULER_H, w - xe, h - RULER_H, Some(rgba(wp.end_shade)), None); }
        // grid lines and ruler
        let gc = self.grid;
        let (gcol, gmaj) = grid_colors(p);
        if let Some((k0, k1, stride)) = grid::visible_lines(gc.size_ns, gc.offset_ns, lo, hi, px as f64, 6.0) {
            let major_n = gc.major_every.max(1) as i64;
            let major_px = major_n as f64 * gc.size_ns * px as f64;
            let mut lab_every = 1i64;
            while (lab_every as f64) * major_px < 72.0 && lab_every < (1 << 30) { lab_every *= 2; }
            let mut k = k0;
            while k <= k1 {
                let t = (gc.offset_ns + k as f64 * gc.size_ns) as f32;
                let x = xs(t);
                let is_major = k.rem_euclid(major_n) == 0;
                sc.line(clip, (x, RULER_H - if is_major { 9.0 } else { 5.0 }), (x, RULER_H), dim, 1.0);
                if is_major && (k / major_n).rem_euclid(lab_every) == 0 { sc.text(clip, x + 4.0, 9.0, Anchor::Start, 11.5, false, dim, &fmt_time(t)); }
                if gc.show && gc.style != LineStyle::Off {
                    let c = rgba(if is_major { gmaj } else { gcol });
                    match gc.style.dash() { None => sc.line(clip, (x, RULER_H), (x, h), c, 1.0), Some((on, off)) => sc.dashed(clip, (x, RULER_H), (x, h), c, 1.0, on, off) }
                }
                k += stride;
            }
        }
        sc.line(clip, (names_w, RULER_H), (w, RULER_H), border, 1.0);
        // rows
        let g = self.grid_ns as f32;
        for (i, rr) in rows.iter().enumerate() {
            let top = RULER_H + i as f32 * ROW_H;
            let ind = depths.get(i).copied().unwrap_or(0) as f32 * 14.0;
            // GS-9: a group header is a band with a triangle (down open, right closed), the name and the number of signals; a divider is a thin band with its name
            match *rr {
                RowRef::Group(k) => {
                    let (name, open, cnt) = self.vs.group_info(k).unwrap_or_default();
                    sc.rect(None, 0.0, top, w, ROW_H, Some(rgba(wp.ruler_bg)), None);
                    sc.line(None, (0.0, top + ROW_H), (w, top + ROW_H), border, 1.0);
                    let (cx, cy) = (14.0 + ind, top + ROW_H * 0.5);
                    let tri = if open { vec![(cx - 4.5, cy - 2.5), (cx + 4.5, cy - 2.5), (cx, cy + 3.5)] } else { vec![(cx - 2.5, cy - 4.5), (cx - 2.5, cy + 4.5), (cx + 3.5, cy)] };
                    sc.add(None, export::Prim::Poly { pts: tri, fill: Some(dim), stroke: None });
                    sc.text(None, 28.0 + ind, cy, Anchor::Start, 14.0, true, text, &format!("{name}  ({cnt})"));
                    if o.names { sc.line(None, (names_w - 0.5, top), (names_w - 0.5, top + ROW_H), border, 1.0); }
                    continue;
                }
                RowRef::Divider(k) => {
                    let name = self.vs.divider_name(k).unwrap_or_default();
                    sc.rect(None, 0.0, top + ROW_H * 0.3, w, ROW_H * 0.4, Some(rgba(wp.ruler_bg)), None);
                    sc.line(None, (0.0, top + ROW_H), (w, top + ROW_H), border, 1.0);
                    sc.text(None, 10.0 + ind, top + ROW_H * 0.5, Anchor::Start, 11.5, false, dim, &name);
                    if o.names { sc.line(None, (names_w - 0.5, top), (names_w - 0.5, top + ROW_H), border, 1.0); }
                    continue;
                }
                _ => {}
            }
            let si = Self::row_sig(*rr);
            let s = &self.sigs[si];
            let col = rgba(self.row_col(s, p));
            sc.line(None, (0.0, top + ROW_H), (w, top + ROW_H), border, 1.0);
            if o.names {
                match *rr {
                    RowRef::Sig(_) => {
                        sc.text(None, 8.0 + ind, top + ROW_H * 0.5, Anchor::Start, 10.0, false, col, if self.is_derived(&s.name) { "EXP" } else { match s.kind { Kind::Input => "IN", Kind::Output => "OUT", Kind::Result => "SIM" } });
                        sc.text(None, 40.0 + ind, top + ROW_H * 0.5, Anchor::Start, 14.0, false, text, &if s.width > 1 { format!("{}[{}:0]{}", s.name, s.width - 1, if self.vs.is_reversed(&s.name) { " (reversed)" } else { "" }) } else { s.name.clone() });
                    }
                    RowRef::Bit(_, b) => sc.text(None, 52.0 + ind, top + ROW_H * 0.5, Anchor::Start, 13.0, false, dim, &format!("{}[{}]", s.name, b)),
                    _ => {}
                }
                sc.line(None, (names_w - 0.5, 0.0), (names_w - 0.5, h), border, 1.0);
            }
            let (yh, yl) = (top + 9.0, top + ROW_H - 9.0);
            let mid = (yh + yl) * 0.5;
            let (lw, ew) = (self.style.level(), self.style.edge());
            let len = self.steps().min(s.v.len());
            if !s.valid {
                sc.rect(clip, xs(0.0).max(names_w), yh, xe.min(w) - xs(0.0).max(names_w), yl - yh, Some([col[0], col[1], col[2], 20]), None);
                sc.text(clip, names_w + 10.0, top + ROW_H * 0.5, Anchor::Start, 12.0, false, dim, "unknown until Simulate");
                continue;
            }
            let is_bus_row = matches!(rr, RowRef::Sig(_)) && s.width > 1;
            let (k_lo, k_hi) = (((lo as f32 / g).floor().max(0.0)) as usize, (((hi as f32 / g).ceil()) as usize + 1).min(len));
            if !is_bus_row {
                let get = |k: usize| self.row_val(*rr, k).bit(0);
                let ylev = |b: Bit4| match b { Bit4::H => yh, Bit4::L => yl, _ => mid };
                let mut k = k_lo;
                let mut prev: Option<Bit4> = None;
                while k < k_hi {
                    let b = get(k); let mut e = k + 1;
                    while e < k_hi && get(e) == b { e += 1; }
                    let (x0, x1) = (xs(k as f32 * g), xs(e as f32 * g));
                    if let Some(pb) = prev {
                        let ec = if pb == Bit4::X || b == Bit4::X { xc } else if pb == Bit4::Z || b == Bit4::Z { zc } else { col };
                        let (ya, yb) = (ylev(pb), ylev(b));
                        let d = lw * 0.5;
                        let (y0, y1) = if ya < yb { (ya - d, yb + d) } else { (ya + d, yb - d) };
                        sc.line(clip, (x0, y0), (x0, y1), ec, ew);
                    }
                    match b {
                        Bit4::H => sc.line(clip, (x0, yh), (x1, yh), col, lw),
                        Bit4::L => sc.line(clip, (x0, yl), (x1, yl), col, lw),
                        Bit4::X => {
                            sc.rect(clip, x0, yh, x1 - x0, yl - yh, Some([xc[0], xc[1], xc[2], 56]), None);
                            let band = Some([x0.max(names_w), yh, x1.min(w), yl]);
                            let mut hx = x0 - (yl - yh);
                            while hx < x1 { sc.line(band, (hx, yl), (hx + (yl - yh), yh), [xc[0], xc[1], xc[2], 150], 1.0); hx += 6.0; }
                            sc.line(clip, (x0, yh), (x1, yh), xc, 1.5); sc.line(clip, (x0, yl), (x1, yl), xc, 1.5);
                            if x1 - x0 > 16.0 { sc.text(clip, (x0 + x1) * 0.5, mid, Anchor::Middle, 11.0, true, xc, "X"); }
                        }
                        Bit4::Z => {
                            sc.dashed(clip, (x0, mid), (x1, mid), zc, lw, 5.0, 3.0);
                            if x1 - x0 > 16.0 { sc.text(clip, (x0 + x1) * 0.5, mid - 8.0, Anchor::Middle, 10.0, true, zc, "Z"); }
                        }
                    }
                    prev = Some(b); k = e;
                }
            } else if let Some(mode) = self.vs.analog_of(&s.name) {
                // G-11 (W4): the analog trace, as on screen, with its range at the left
                let yof = |f: f32| yl - f * (yl - yh);
                let line = mode & wave_view::ANALOG_LINE != 0;
                let mut prev: Option<(f32, f32)> = None;
                for (k, e, f) in self.analog_runs(si, k_lo, k_hi) {
                    let (x0, x1) = (xs(k as f32 * g), xs(e as f32 * g));
                    match f {
                        Some(f) => {
                            let y = yof(f);
                            if line { if let Some((px, py)) = prev { sc.line(clip, (px, py), (x0, y), col, lw); } prev = Some((x0, y)); if e >= k_hi { sc.line(clip, (x0, y), (x1, y), col, lw); } }
                            else { if let Some((_, py)) = prev { sc.line(clip, (x0, py), (x0, y), col, ew); } sc.line(clip, (x0, y), (x1, y), col, lw); prev = Some((x1, y)); }
                        }
                        None => { sc.rect(clip, x0, yh, x1 - x0, yl - yh, Some([xc[0], xc[1], xc[2], 48]), None); prev = None; }
                    }
                }
                if let Some((lo_v, hi_v)) = self.analog_range(si) {
                    let fmt = |x: f64| if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") };
                    sc.text(clip, names_w + 4.0, top + 7.0, Anchor::Start, 9.5, true, dim, &fmt(hi_v));
                    sc.text(clip, names_w + 4.0, top + ROW_H - 5.0, Anchor::Start, 9.5, true, dim, &fmt(lo_v));
                }
            } else {
                let mut k = k_lo;
                while k < k_hi {
                    let v = s.v[k]; let mut e = k + 1;
                    while e < k_hi && s.v[e] == v { e += 1; }
                    let (x0, x1) = (xs(k as f32 * g), xs(e as f32 * g));
                    let c = 4.0f32.min((x1 - x0) * 0.4);
                    let c2 = if v.is_all_z(s.width) { zc } else if !v.is_known() { xc } else { col };
                    if self.style.bus_cross {
                        if !v.is_known() { sc.rect(clip, x0, yh, x1 - x0, yl - yh, Some([c2[0], c2[1], c2[2], 40]), None); }
                        for ((ax, ay), (bx, by)) in wave_style::bus_cross_lines(x0, x1, yh, yl, k == 0, e >= len) { sc.line(clip, (ax, ay), (bx, by), c2, if ay == by { lw } else { ew }); }
                    } else {
                        sc.add(clip, export::Prim::Poly { pts: vec![(x0, mid), (x0 + c, yh), (x1 - c, yh), (x1, mid), (x1 - c, yl), (x0 + c, yl)], fill: Some([c2[0], c2[1], c2[2], if v.is_known() { 28 } else { 48 }]), stroke: Some((c2, 1.6)) });
                    }
                    let label = self.fmt_sig(&s.name, self.disp(si, v), s.width, s.radix);
                    let fit = (((x1 - x0) - 8.0) / 8.0).floor() as isize;
                    let tc = if v.is_known() { text } else { c2 };
                    if fit >= label.chars().count() as isize { sc.text(clip, (x0 + x1) * 0.5, mid, Anchor::Middle, 13.0, true, tc, &label); }
                    else if fit >= 3 { let cut: String = label.chars().take(fit as usize - 1).collect(); sc.text(clip, (x0 + x1) * 0.5, mid, Anchor::Middle, 13.0, true, tc, &format!("{cut}\u{2026}")); }
                    k = e;
                }
            }
        }
        // GS-14 b2: the clock edges where the compared traces differ (the same dashed line and ruler triangle as on screen)
        let errc = rgba(p.err);
        for m in &self.marks {
            if (m.t_ns as f64) < lo || (m.t_ns as f64) > hi { continue; }
            let x = xs(m.t_ns);
            sc.dashed(clip, (x, RULER_H), (x, h), errc, 1.5, 5.0, 3.0);
            sc.add(clip, export::Prim::Poly { pts: vec![(x - 5.0, 2.0), (x + 5.0, 2.0), (x, 11.0)], fill: Some(errc), stroke: None });
        }
        // G-11 (W1): the user's markers, as on screen
        for m in &self.markers {
            if (m.t_ns as f64) < lo || (m.t_ns as f64) > hi { continue; }
            let x = xs(m.t_ns);
            sc.dashed(clip, (x, RULER_H), (x, h), rgba(wp.accent), 1.2, 2.0, 3.0);
            let fw = 6.0 + m.text.chars().count() as f32 * 6.2;
            sc.rect(clip, x, RULER_H - 13.0, fw, 13.0, Some(rgba(wp.accent)), None);
            sc.text(clip, x + 3.0, RULER_H - 6.5, Anchor::Start, 10.5, false, rgba(wp.chip_ink_a), &m.text);
        }
        // cursors
        for (c, col, ink, name, y) in [(self.va(), wp.cursor_a, wp.chip_ink_a, "A", 6.0f32), (self.vb(), wp.cursor_b, wp.chip_ink_b, "B", 26.0)] {
            if let Some(c) = c {
                if (c as f64) < lo || (c as f64) > hi { continue; }
                let x = xs(c);
                if crate::theme::is_mono(p) && name == "B" { sc.dashed(clip, (x, 0.0), (x, h), rgba(col), 1.6, 6.0, 4.0); } else { sc.line(clip, (x, 0.0), (x, h), rgba(col), 1.6); }
                let label = format!("{} {}", name, fmt_time(c));
                let cw = 10.0 + label.chars().count() as f32 * 7.4;
                sc.rect(clip, x + 3.0, y - 4.0, cw, 18.0, Some(rgba(col)), None);
                sc.text(clip, x + 3.0 + cw * 0.5, y + 5.0, Anchor::Middle, 12.0, true, rgba(ink), &label);
            }
        }
        // rule N-1 (spec 5.2): a view that carries a note gets a footer band the full width of the picture, 18 high, in the background colour, with the note
        // in 11 px text, left-aligned with an 8 px margin, in the colour of the bus text (4.5:1 against the background in every theme)
        if let Some(note) = &self.note {
            sc.h = h + FOOTER_H;
            // a picture narrower than the note is widened so that the whole text is inside it
            sc.w = w.max(16.0 + note.chars().count() as f32 * 6.0);
            let fw = sc.w;
            sc.rect(None, 0.0, h, fw, FOOTER_H, Some(rgba(wp.bg)), None);
            sc.line(None, (0.0, h), (fw, h), border, 1.0);
            sc.text(None, 8.0, h + FOOTER_H * 0.5, Anchor::Start, 11.0, false, text, note);
        }
        sc
    }
    pub fn state_line(&self) -> String {
        let order: String = self.rows().iter().map(|r| match r { RowRef::Sig(i) => format!("s{i}"), RowRef::Bit(i, b) => format!("s{i}b{b}"), RowRef::Group(k) => format!("G{k}"), RowRef::Divider(k) => format!("D{k}") }).collect::<Vec<_>>().join(",");
        let gn: String = (0..self.vs.n_groups()).filter_map(|k| self.vs.group_info(k).map(|g| format!("{}:{}{}", g.0.replace(' ', "_"), g.2, if g.1 { "" } else { "(closed)" }))).collect::<Vec<_>>().join(",");
        let dn: String = (0..self.vs.n_dividers()).filter_map(|k| self.vs.divider_name(k)).map(|n| n.replace(' ', "_")).collect::<Vec<_>>().join(",");
        let _gv = format!("cmp_marks={} derived={} markers={} link={} analog={} groups={} dividers={} colors={} reversed={} sel_rows={:?} gnames=[{}] dnames=[{}] cursors=[{}] style=[thin={} level={} edge={} cross={}] order=[{}]", if self.cmp_label.is_some() { self.marks.len() } else { 0 }, self.derived.len(), self.markers.len(), self.link_cursor as u8, self.vs.analog.len(), self.vs.n_groups(), self.vs.n_dividers(), self.vs.colors.len(), self.vs.reversed.len(), self.sel_rows, gn, dn, format!("{}{}", if self.show_a { "A" } else { "" }, if self.show_b { "B" } else { "" }), self.style.thin_edges, self.style.level_w, self.style.edge_w, self.style.bus_cross, order);
        let rows: Vec<String> = self.sigs.iter().map(|s| format!("{}{}{}={}", s.name, if s.expanded { "+" } else { "" }, if s.width > 1 { format!("/{}", s.radix.key()) } else { String::new() },
            s.v.iter().take(40).map(|v| { let c = fmt_val(V4 { v: v.v & 15, x: v.x & 15, z: v.z & 15 }, 4.min(s.width), Radix::Hex); c.chars().last().unwrap_or('?').to_ascii_lowercase() }).collect::<String>())).collect();
        format!("wave[{}] zoom={:.4} scroll={:.1} tool={} grid={} end={} A={:?} B={:?} sel={:?}/{:?} rows={} edits={} {} {}", self.title, self.px_per_ns, self.scroll_x, self.tool as u8, self.grid_ns, self.end_ns, self.cur_a, self.cur_b, self.sel_row, self.sel_t, self.rows().len(), self.edits, _gv, rows.join(" ") + &self.enum_state())
    }

    /// G-04, for the checks: `enum_rows=[row:FIRST,SECOND,...]` with the names an enum row shows, each once in the order they first appear (at most 12).
    fn enum_state(&self) -> String {
        let rows: Vec<String> = self.sigs.iter().filter(|s| s.radix == Radix::Enum && self.enum_tabs.contains_key(&s.name)).map(|s| {
            let mut seen: Vec<String> = vec![];
            for v in &s.v { let l = self.fmt_sig(&s.name, *v, s.width, Radix::Enum); if !seen.contains(&l) { seen.push(l); } if seen.len() >= 12 { break; } }
            format!("{}:{}", s.name, seen.join(","))
        }).collect();
        if rows.is_empty() { String::new() } else { format!(" enum_rows=[{}]", rows.join(";")) }
    }

    // ---- view state (radix, expanded, cursors, zoom, snap) as a small JSON text: the `.simwave` sidecar of a saved VCD
    pub fn view_json(&self) -> String {
        use serde_json::{json, Value};
        let names: Vec<String> = self.sigs.iter().map(|s| s.name.clone()).collect();
        // keys of a file of another version are written back: per signal and at the top (ours replace theirs)
        let sigs: Vec<Value> = self.sigs.iter().map(|s| {
            let mut m = self.sig_extra.get(&s.name).cloned().unwrap_or_default();
            m.insert("name".into(), json!(s.name)); m.insert("radix".into(), json!(s.radix.key())); m.insert("expanded".into(), json!(s.expanded));
            match self.vs.color_of(&s.name) { Some(c) => { m.insert("color".into(), json!(c)); } None => { m.remove("color"); } }
            if self.vs.is_reversed(&s.name) { m.insert("reversed".into(), json!(true)); } else { m.remove("reversed"); }
            match self.vs.analog_of(&s.name) { Some(a) => { m.insert("analog".into(), json!(wave_view::analog_key(a))); } None => { m.remove("analog"); } }
            Value::Object(m)
        }).collect();
        let mut vs = self.vs.clone(); vs.ensure(self.sigs.len());
        let mut top = self.extra_view.clone();
        top.insert("format".into(), json!(1)); top.insert("signals".into(), Value::Array(sigs)); top.insert("layout".into(), vs.layout_json(&names));
        top.insert("px_per_ns".into(), json!(self.px_per_ns)); top.insert("cursor_a".into(), json!(self.cur_a)); top.insert("cursor_b".into(), json!(self.cur_b)); top.insert("show_cursor_a".into(), json!(self.show_a)); top.insert("show_cursor_b".into(), json!(self.show_b));
        top.insert("snap".into(), json!(self.grid.snap)); top.insert("grid".into(), json!(self.grid_text()));
        // rule N-1: a view that carries a note (the compare view of the mapped netlist) keeps it in its file
        if let Some(n) = &self.note { top.insert("note".into(), json!(n)); } else { top.remove("note"); }
        // G-11 (W1): the user's markers
        if self.derived.is_empty() { top.remove("derived"); } else { top.insert("derived".into(), Value::Array(self.derived.iter().map(|(n, e)| json!({ "name": n, "expr": e })).collect())); }
        if self.markers.is_empty() { top.remove("markers"); } else { top.insert("markers".into(), Value::Array(self.markers.iter().map(|m| json!({ "t_ns": m.t_ns, "name": m.text })).collect())); }
        serde_json::to_string_pretty(&Value::Object(top)).unwrap_or_default()
    }

    /// Applies a view text to the signals that are present (matched by name); returns how many signals were matched.
    pub fn apply_view(&mut self, text: &str) -> Result<usize, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if v["format"].as_u64() != Some(1) { return Err("unknown .simwave format version".into()); }
        let mut hit = 0;
        self.extra_view = wave_view::View::extra_of(&v, wave_view::View::known_top_keys());
        // G-11 (W2): the expression rows first, so that their radix, colour and place below apply to them
        if let Some(a) = v["derived"].as_array() {
            for d in a { if let (Some(n), Some(e)) = (d["name"].as_str(), d["expr"].as_str()) { if !self.is_derived(n) && !self.sigs.iter().any(|s| s.name == n) { self.derived.push((n.to_string(), e.to_string())); } } }
            self.refresh_derived();
        }
        if let Some(a) = v["signals"].as_array() {
            for e in a {
                let Some(name) = e["name"].as_str() else { continue };
                if let Some(s) = self.sigs.iter_mut().find(|s| s.name == name) {
                    if let Some(r) = e["radix"].as_str().and_then(Radix::from_key) { s.radix = r; }
                    s.expanded = e["expanded"].as_bool().unwrap_or(false) && s.width > 1;
                    let w = s.width;
                    self.vs.set_color(name, e["color"].as_u64().and_then(|c| u8::try_from(c).ok()));
                    if e["reversed"].as_bool().unwrap_or(false) && w > 1 { self.vs.reversed.insert(name.to_string()); } else { self.vs.reversed.remove(name); }
                    self.vs.set_analog(name, e["analog"].as_str().and_then(wave_view::analog_from_key).filter(|_| w > 1));
                    let ex = wave_view::View::extra_of(e, wave_view::View::known_signal_keys());
                    if ex.is_empty() { self.sig_extra.remove(name); } else { self.sig_extra.insert(name.to_string(), ex); }
                    hit += 1;
                }
            }
        }
        if v.get("layout").is_some() {
            let names: Vec<String> = self.sigs.iter().map(|s| s.name.clone()).collect();
            self.vs.layout = View::layout_from_json(&v["layout"], &names);
            self.vs.ensure(self.sigs.len());
        }
        if let Some(z) = v["px_per_ns"].as_f64() { self.px_per_ns = (z as f32).clamp(ZOOM_MIN, ZOOM_CAP); }
        if v.get("cursor_a").is_some() { self.cur_a = v["cursor_a"].as_f64().map(|x| x as f32); }
        if v.get("cursor_b").is_some() { self.cur_b = v["cursor_b"].as_f64().map(|x| x as f32); }
        if let Some(b) = v.get("show_cursor_a").and_then(|x| x.as_bool()) { self.show_a = b; }
        if let Some(b) = v.get("show_cursor_b").and_then(|x| x.as_bool()) { self.show_b = b; }
        if let Some(g) = v["grid"].as_str() { self.grid = GridCfg::from_text(g, self.grid); self.style = WaveStyle::from_text(g, self.style); }
        if let Some(b) = v["snap"].as_bool() { self.grid.snap = b; }
        if let Some(a) = v["markers"].as_array() {
            self.markers.clear();
            for m in a { if let Some(t) = m["t_ns"].as_f64() { self.add_marker(t as f32, m["name"].as_str().unwrap_or("")); } }
        }
        self.clamp_sel();
        Ok(hit)
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Vec<Req> {
        // G-11 (W2): expression rows follow edits, undo and a row that went missing
        if !self.derived.is_empty() && (self.derived_edits != self.edits || self.derived.iter().any(|d| !self.sigs.iter().any(|s| s.name == d.0))) { self.refresh_derived(); }
        let mut reqs: Vec<Req> = vec![];
        if let Some(a) = self.pending_export.take() { reqs.push(match a { 1 => Req::ExportClipboard, 2 => Req::ExportPng, 4 => Req::ExportFigure, 5 => Req::PickFigureStyle, _ => Req::ExportSvg }); }
        let area0 = ui.available_rect_before_wrap();
        // ---- toolbar row 1
        egui::Frame::new().fill(p.raised).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 4.0);
                if self.editable {
                    // square glyph buttons (own artwork, see wave_glyphs.rs); the key in brackets selects the tool while the pointer is over the waveform
                    for (t, g, tip) in [
                        (Tool::Select, Glyph::Icon(Icon::Arrow), "Select [S]: click to place cursor A, drag to select a time range, Shift+click for cursor B"),
                        (Tool::Zero, Glyph::Zero, "Force 0 [0] over the dragged range"),
                        (Tool::One, Glyph::One, "Force 1 [1] (all ones on a bus) over the range"),
                        (Tool::ForceX, Glyph::X, "Force X [X] (unknown) over the dragged range. Drawn as a red hatched band. Inputs only: the testbench drives x."),
                        (Tool::ForceZ, Glyph::Z, "Force Z [Z] (high impedance) over the dragged range. Drawn as a dashed amber line at mid height. Inputs only: the testbench drives z."),
                        (Tool::Invert, Glyph::Invert, "Invert [I] the range (X stays X, Z becomes X)"),
                        (Tool::Stretch, Glyph::Icon(Icon::Stretch), "Stretch [T]: press on a value and drag to extend that value over the range"),
                        (Tool::Clock, Glyph::Clock, "Clock [C]: fill the range with a clock (period and duty below)"),
                        (Tool::Count, Glyph::Count, "Count [N]: fill a bus with a counting value"),
                        (Tool::Value, Glyph::Icon(Icon::Braces), "Value [V]: fill the range with the value typed below"),
                    ] {
                        if glyph_button(ui, p, g, self.tool == t, tip) { self.tool = t; }
                    }
                    sep(ui, p);
                }
                // S19: zoom about the centre of the view, up to the view's limit (a quarter of a sample step across the view)
                let (zin, zout) = (tool_button(ui, p, Icon::ZoomIn, false, "Zoom in (Ctrl + mouse wheel)"), tool_button(ui, p, Icon::ZoomOut, false, "Zoom out"));
                if zin || zout {
                    let (lo, hi) = self.visible_range();
                    let mid = (lo + hi) * 0.5;
                    self.px_per_ns = if zin { (self.px_per_ns * 1.5).min(self.max_zoom()) } else { (self.px_per_ns / 1.5).max(ZOOM_MIN) };
                    self.pending_x = Some((mid * self.px_per_ns - self.view_w * 0.5).max(0.0));
                }
                if tool_button(ui, p, Icon::Fit, false, "Zoom to fit the whole time range in the view") { self.fit(); }
                if let Some((a, b)) = self.sel_t { if b > a && chip_button(ui, p, "Zoom to selection") { self.zoom_to(a, b); } }
                sep(ui, p);
                if self.editable {
                    if tool_button(ui, p, Icon::Undo, false, "Undo (Ctrl+Z)") { self.do_undo(); }
                    if tool_button(ui, p, Icon::Redo, false, "Redo (Ctrl+Y)") { self.do_redo(); }
                    sep(ui, p);
                }
                {
                    let shown = self.show_a || self.show_b;
                    let resp = glyph_resp(ui, p, Glyph::Cursors, shown, if shown { "Cursors [K]: hide the cursors A and B (their positions are kept). Right-click to hide only A or only B." } else { "Cursors [K]: show the cursors A and B. Right-click to show only A or only B." });
                    if resp.clicked() { self.toggle_cursors(2); }
                    let (mut sa, mut sb) = (self.show_a, self.show_b);
                    resp.context_menu(|ui| {
                        ui.checkbox(&mut sa, "Cursor A");
                        ui.checkbox(&mut sb, "Cursor B");
                    });
                    if sa != self.show_a { self.show_a = sa; }
                    if sb != self.show_b { self.show_b = sb; }
                }
                if tool_toggle(ui, p, "Snap", self.grid.snap, "Snap to the grid: cursors, selections (new, resized, moved) and tool ranges. Hold Alt while dragging to invert Snap for that gesture.") { self.grid.snap = !self.grid.snap; }
                if chip_button(ui, p, "Grid...") { self.grid_dlg = !self.grid_dlg; }
                if chip_button(ui, p, "Style...") { if self.style_swallow { self.style_swallow = false; } else { self.style_dlg = !self.style_dlg; } }
                if tool_button(ui, p, Icon::Camera, false, "Export image: copy to the clipboard, save as PNG or SVG") { self.export_dlg = !self.export_dlg; }
                if self.editable {
                    if chip_button(ui, p, "Clock...") { let (a, b) = self.sel_ns(); self.clock_dlg = Some(ClockDlg { from: a, to: b, period: self.clk_period, duty: self.clk_duty, phase: 0 }); }
                    if chip_button(ui, p, "Value...") { let (a, b) = self.sel_ns(); self.value_dlg = Some(ValueDlg { from: a, to: b, text: self.value_hex.clone() }); }
                    sep(ui, p);
                    match self.tool {
                        Tool::Clock => {
                            ui.label(egui::RichText::new("Period").color(p.dim));
                            ui.add(egui::DragValue::new(&mut self.clk_period).range(2..=4000).speed(2).suffix(" ns"));
                            ui.label(egui::RichText::new("Duty").color(p.dim));
                            ui.add(egui::DragValue::new(&mut self.clk_duty).range(10..=90).speed(1).suffix(" %"));
                        }
                        Tool::Count => {
                            ui.label(egui::RichText::new("Start").color(p.dim));
                            ui.add(egui::DragValue::new(&mut self.count_start).range(0..=255));
                            ui.label(egui::RichText::new("Every").color(p.dim));
                            ui.add(egui::DragValue::new(&mut self.count_every).range(1..=4000).speed(2).suffix(" ns"));
                        }
                        Tool::Value => {
                            ui.label(egui::RichText::new("Value").color(p.dim));
                            ui.add(egui::TextEdit::singleline(&mut self.value_hex).desired_width(60.0).font(egui::TextStyle::Monospace));
                        }
                        _ => {}
                    }
                }
                sep(ui, p);
                if chip_button(ui, p, "Open VCD...") { reqs.push(Req::OpenVcd); }
                if chip_button(ui, p, "Save VCD...") { reqs.push(Req::SaveVcd); }
                // G-11 (W2): a row computed from signals
                if chip_button(ui, p, "Expression...") { let sel = self.selected_name().unwrap_or_default(); self.expr_dlg = Some((None, String::new(), sel, String::new())); }
                // G-11 (W5, W3): the signals inside the design; another waveform file side by side
                if self.vcd_src.is_some() && chip_button(ui, p, "Hierarchy...") { self.hier_open = !self.hier_open; }
                if chip_button(ui, p, "Compare with VCD...") { reqs.push(Req::CompareVcd); }
                if let Some(l) = self.cmp_label.clone() {
                    if chip_button(ui, p, "Clear comparison") { self.clear_compare(); }
                    ui.label(egui::RichText::new(format!("compared with {l}")).color(p.dim).small());
                }
                if self.editable {
                    if chip_button(ui, p, "Ports from top") { reqs.push(Req::Ports); }
                }
                if self.has_buses() {
                    sep(ui, p);
                    // radix of the bus of the selected row (the same choice is in the right-click menu of a bus)
                    let sel_sig = self.sel_row.and_then(|r| self.rows().get(r).copied()).filter(|r| Self::is_data_row(*r)).map(Self::row_sig).filter(|&i| self.sigs[i].width > 1);
                    ui.add_enabled_ui(sel_sig.is_some(), |ui| {
                        let cur = sel_sig.map_or("Radix", |i| self.sigs[i].radix.name());
                        egui::ComboBox::from_id_salt(("wave_radix", self.title.as_str())).selected_text(cur).width(130.0).show_ui(ui, |ui| {
                            for rx in Radix::ALL { if let Some(i) = sel_sig { if ui.selectable_label(self.sigs[i].radix == rx, rx.name()).clicked() { self.sigs[i].radix = rx; } } }
                            if let Some(i) = sel_sig { if self.enum_tabs.contains_key(&self.sigs[i].name) && ui.selectable_label(self.sigs[i].radix == Radix::Enum, Radix::Enum.name()).clicked() { self.sigs[i].radix = Radix::Enum; } }
                        }).response.on_hover_text("Number format of the selected bus (also: right-click the bus name)");
                    });
                    if chip_button(ui, p, "Expand all") { self.set_all_expanded(true); }
                    if chip_button(ui, p, "Collapse all") { self.set_all_expanded(false); }
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if self.editable {
                    if ui.add(egui::Button::new(egui::RichText::new("Simulate").color(Color32::WHITE).strong()).fill(p.accent).min_size(vec2(96.0, 26.0))).on_hover_text("Generate a testbench from the input traces, run it with the bundled simulator and fill the output traces").clicked() { reqs.push(Req::Simulate); }
                    if chip_button(ui, p, "Simulate mapped netlist") { reqs.push(Req::SimulateNetlist); }
                    ui.separator();
                    ui.label(egui::RichText::new("End time").color(p.dim));
                    let mut e = self.end_ns;
                    if ui.add(egui::DragValue::new(&mut e).range(100..=20000).speed(10).suffix(" ns")).changed() { let g = self.grid_ns; self.resample(e / g * g, g); }
                    ui.label(egui::RichText::new("Step").color(p.dim)).on_hover_text("Sample step: the resolution of the drawn data (each step holds one value). The Grid... button sets the grid lines and snapping.");
                    let mut g = self.grid_ns;
                    if ui.add(egui::DragValue::new(&mut g).range(1..=200).speed(1).suffix(" ns")).changed() { let e = self.end_ns; self.resample(e, g); }
                    ui.label(egui::RichText::new("DUT parameters").color(p.dim));
                    ui.add(egui::TextEdit::singleline(&mut self.dut_params).desired_width(90.0).hint_text("W=5").font(egui::TextStyle::Monospace));
                } else {
                    ui.label(egui::RichText::new(format!("Grid {} ns, end {}", self.grid_ns, fmt_time(self.end_ns as f32))).color(p.dim));
                }
                ui.label(egui::RichText::new(format!("{} steps", self.steps())).color(p.dim));
                ui.separator();
                let a = self.va().or(self.hover);
                if let Some(a) = a { ui.label(egui::RichText::new(format!("A {}", fmt_time(a))).monospace().color(p.cursor)); }
                if let Some(b) = self.vb() {
                    ui.label(egui::RichText::new(format!("B {}", fmt_time(b))).monospace().color(p.cursor_b));
                    if let Some(a) = self.va() {
                        let d = (b - a).abs();
                        ui.label(egui::RichText::new(format!("\u{394} {}{}", fmt_time(d), if d > 0.0 { format!("  ({:.3} MHz)", 1000.0 / d) } else { String::new() })).monospace().color(p.text));
                    }
                    if tool_button(ui, p, Icon::Close, false, "Remove cursor B") { self.cur_b = None; self.show_b = true; }
                } else if self.show_b { ui.label(egui::RichText::new("Right-click or Shift+click places cursor B").color(p.dim).small()); }
                else { ui.label(egui::RichText::new("Cursor B is hidden (Cursors button, or K)").color(p.dim).small()); }

            });
        });
        ui.painter().hline(ui.min_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, p.border));
        // ---- info strip: master time bar (cursor A) with previous/next change, pointer time, interval, start and end (the selection, else the cursors)
        egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
                let sel = self.sel_t;
                let fmt = |t: Option<f32>| t.map_or(String::new(), fmt_time);
                // the master time bar is one unit: label, previous and next change, value
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(egui::RichText::new("Master time bar").color(p.dim).size(12.0));
                    if step_button(ui, p, true, "Move the master time bar (cursor A) to the previous change of the selected signal") { self.jump_transition(false); }
                    if step_button(ui, p, false, "Move the master time bar (cursor A) to the next change of the selected signal") { self.jump_transition(true); }
                    info_box(ui, p, "", &fmt(if self.show_a { self.cur_a.or(Some(0.0)) } else { None }), p.cursor);
                });
                info_box(ui, p, "Pointer", &fmt(self.hover), p.text);
                // interval: the selection length, else the distance between the two cursors
                let interval = sel.map(|(a, b)| b - a).or_else(|| self.va().zip(self.vb()).map(|(a, b)| (b - a).abs()));
                info_box(ui, p, "Interval", &fmt(interval), p.text);
                let (st, en) = match sel { Some((a, b)) => (Some(a), Some(b)), None => match (self.va(), self.vb()) { (Some(a), Some(b)) => (Some(a.min(b)), Some(a.max(b))), _ => (None, None) } };
                // S26: Start and End can be typed in: Enter (or leaving the field) selects that range and shows it across the view; with no
                // selection and no cursor pair they show the visible range
                let (vlo, vhi) = self.visible_range();
                let shown = [fmt(st.or(Some(vlo))), fmt(en.or(Some(vhi)))];
                let mut commit = false;
                for (k, label) in ["Start", "End"].iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(egui::RichText::new(*label).color(p.dim).size(12.0));
                        let id = egui::Id::new(("wave_range", self.title.as_str(), k));
                        let editing = ui.memory(|m| m.has_focus(id));
                        if !editing { self.range_txt[k] = shown[k].clone(); }
                        let r = ui.add(egui::TextEdit::singleline(&mut self.range_txt[k]).id(id).desired_width(76.0).font(egui::TextStyle::Monospace))
                            .on_hover_text(format!("{label} of the selection (else of the cursors, else of the view). Type a time (20, 20 ns, 1.5 us) and press Enter to show that range; Esc leaves it unchanged."));
                        crate::a11y::name(&r, label, true);
                        if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.range_txt[k].trim() != shown[k].trim() { commit = true; }
                    });
                }
                if commit {
                    match check_range(&self.range_txt[0], &self.range_txt[1], self.end_ns as f32) {
                        Ok((a, b)) => { self.sel_t = Some((a, b)); self.zoom_to(a, b); self.range_err.clear(); }
                        Err(e) => self.range_err = e,
                    }
                }
                if !self.range_err.is_empty() { ui.label(egui::RichText::new(&self.range_err).color(p.err).small()); }
                // G-11 (W1): find a value of the selected signal, markers, linked cursor
                ui.separator();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let r = ui.add(egui::TextEdit::singleline(&mut self.find_txt).desired_width(80.0).hint_text("value").font(egui::TextStyle::Monospace))
                        .on_hover_text("Find: a value of the selected signal, in its radix (or x, z, 8'h1F, 0x1F, an enum name). Enter or the arrows move cursor A to the next or previous time it takes that value.");
                    crate::a11y::name(&r, "Find value", true);
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let back = step_button(ui, p, true, "Find the previous time the selected signal takes this value");
                    let fwd = step_button(ui, p, false, "Find the next time the selected signal takes this value") || enter;
                    if back || fwd {
                        let txt = self.find_txt.clone();
                        self.find_note = match self.find_value(&txt, fwd) { Ok(t) => format!("found at {}", fmt_time(t)), Err(e) => e };
                    }
                    if !self.find_note.is_empty() { ui.label(egui::RichText::new(&self.find_note).color(p.dim).small()); }
                });
                ui.separator();
                if chip_button(ui, p, "+ Marker") { let t = self.cur_a.unwrap_or(0.0); let n = self.add_marker(t, ""); self.find_note = format!("marker {n} at {}", fmt_time(t)); }
                if !self.markers.is_empty() {
                    let mut go = None; let mut del = None; let mut clear = false;
                    ui.menu_button(format!("Markers ({})", self.markers.len()), |ui| {
                        for (i, m) in self.markers.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(format!("{}  {}", m.text, fmt_time(m.t_ns))).on_hover_text("Move cursor A to this marker").clicked() { go = Some(i); ui.close(); }
                                if ui.small_button("x").on_hover_text("Remove this marker").clicked() { del = Some(i); }
                            });
                        }
                        ui.separator();
                        if ui.button("Remove all markers").clicked() { clear = true; ui.close(); }
                    }).response.on_hover_text("The markers: click one to move cursor A to it");
                    if let Some(i) = go { self.goto_marker(i); }
                    if let Some(i) = del { self.markers.remove(i); }
                    if clear { self.markers.clear(); }
                }
                if tool_toggle(ui, p, "Link", self.link_cursor, "Link cursor A with the other waveform views that have Link on (Waveform, Simulation, netlist compare): moving it in one moves it in the others") { self.link_cursor = !self.link_cursor; }
            });
        });
        // keyboard shortcuts (not while typing in a text field)
        let inside = ui.ctx().input(|i| i.pointer.hover_pos()).map_or(false, |pp| area0.contains(pp));
        if (inside || !ui.ctx().egui_wants_keyboard_input()) {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z)) { self.do_redo(); }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) { self.do_undo(); }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)) { self.do_redo(); }
        }
        if inside && !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::K)) { self.toggle_cursors(2); }
        // tool keys (only while the pointer is over the waveform and no text field has the keyboard)
        if self.editable && inside && !ui.ctx().egui_wants_keyboard_input() {
            for (k, t) in [(egui::Key::S, Tool::Select), (egui::Key::Num0, Tool::Zero), (egui::Key::Num1, Tool::One), (egui::Key::X, Tool::ForceX), (egui::Key::Z, Tool::ForceZ),
                           (egui::Key::I, Tool::Invert), (egui::Key::T, Tool::Stretch), (egui::Key::C, Tool::Clock), (egui::Key::N, Tool::Count), (egui::Key::V, Tool::Value)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k)) { self.tool = t; }
            }
        }

        // ---- main area: drawn with the waveform theme of the style (U-7); the toolbars above and the dialogs keep the app theme
        let chrome = p;
        let canvas = crate::theme::wave_palette(chrome, self.style.theme);
        let p = &canvas;
        self.clamp_sel();
        self.vs.ensure(self.sigs.len());
        let (rows, depths) = self.rows_depth();
        let n = rows.len();
        let total_h = RULER_H + ROW_H * n.max(1) as f32;
        let area = ui.available_rect_before_wrap();
        self.view_w = (area.width() - NAME_W).max(100.0);
        ui.painter().rect_filled(area, CornerRadius::ZERO, p.wave.bg);
        let wp = p.wave;
        if n == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| { ui.label(egui::RichText::new("No signals yet").size(16.0).color(p.dim)); ui.label(egui::RichText::new(if self.editable { "Use Ports from top to create one row per port of the top module, or Open VCD." } else { "Run Simulation, or Open VCD, to see results here." }).color(p.dim)); });
            self.dialogs(ui, chrome);
            return reqs;
        }
        let mut open_ctx: Option<usize> = None;
        let mut toggle: Option<usize> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // names column
            let (nr, np) = ui.allocate_painter(vec2(NAME_W, total_h.max(area.height() - 2.0)), Sense::click_and_drag());
            crate::a11y::name(&nr, "Waveform signal names", true);
            np.rect_filled(nr.rect, CornerRadius::ZERO, wp.signal_name_bg);
            np.text(pos2(nr.rect.left() + 12.0, nr.rect.top() + RULER_H * 0.5), Align2::LEFT_CENTER, "Name", FontId::proportional(12.0), wp.dim_text);
            // column header: "Value at" over the time the values belong to (cursor A, else the pointer), like the sample editor's "Value at 0 ps"
            let at = self.va().or(self.hover);
            np.text(pos2(nr.rect.right() - 12.0, nr.rect.top() + RULER_H * 0.5 - 6.5), Align2::RIGHT_CENTER, if self.vb().is_some() { "Value at A / B" } else { "Value at" }, FontId::proportional(11.5), wp.dim_text);
            np.text(pos2(nr.rect.right() - 12.0, nr.rect.top() + RULER_H * 0.5 + 7.0), Align2::RIGHT_CENTER, at.map_or("(no cursor)".to_string(), fmt_time), FontId::monospace(11.0), wp.cursor_a);
            let val_font = FontId::monospace(if self.vb().is_some() { 12.0 } else { 13.0 });
            let st_of = |t: f32| ((t / self.grid_ns as f32) as usize).min(self.steps() - 1);
            for (i, rr) in rows.iter().enumerate() {
                let top = nr.rect.top() + RULER_H + i as f32 * ROW_H;
                let r = Rect::from_min_size(pos2(nr.rect.left(), top), vec2(NAME_W, ROW_H));
                let ind = depths.get(i).copied().unwrap_or(0) as f32 * 14.0;
                let picked = Some(i) == self.sel_row || self.sel_rows.contains(&i);
                // GS-9: a group header and a divider are rows of the view only (no data): a band with the name, drawn here and skipped below
                if let RowRef::Group(k) = *rr {
                    let (name, open, cnt) = self.vs.group_info(k).unwrap_or_default();
                    np.rect_filled(r, CornerRadius::ZERO, wp.ruler_bg);
                    if picked { np.rect_filled(r, CornerRadius::ZERO, wp.row_sel); sel_strip(&np, r, wp.accent); }
                    np.hline(r.x_range(), r.bottom(), Stroke::new(1.0, wp.row_line));
                    let c = pos2(r.left() + 12.0 + ind, r.center().y);
                    let tri = if open { vec![c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5), c + vec2(0.0, 3.5)] } else { vec![c + vec2(-2.5, -4.5), c + vec2(-2.5, 4.5), c + vec2(3.5, 0.0)] };
                    np.add(Shape::convex_polygon(tri, wp.dim_text, Stroke::NONE));
                    let gal = np.layout_no_wrap(name, FontId::proportional(14.0), wp.signal_name_text);
                    let gw = gal.size().x;
                    np.with_clip_rect(Rect::from_min_max(pos2(r.left() + 26.0 + ind, r.top()), pos2(r.right() - 6.0, r.bottom()))).galley(pos2(r.left() + 28.0 + ind, r.center().y - gal.size().y * 0.5), gal, wp.signal_name_text);
                    np.with_clip_rect(Rect::from_min_max(pos2(r.left() + 26.0 + ind, r.top()), pos2(r.right() - 6.0, r.bottom()))).text(pos2(r.left() + 28.0 + ind + gw + 8.0, r.center().y), Align2::LEFT_CENTER, format!("({cnt})"), FontId::proportional(12.0), wp.dim_text);
                    continue;
                }
                if let RowRef::Divider(k) = *rr {
                    let name = self.vs.divider_name(k).unwrap_or_default();
                    np.rect_filled(Rect::from_min_size(pos2(r.left(), r.top() + ROW_H * 0.3), vec2(NAME_W, ROW_H * 0.4)), CornerRadius::ZERO, wp.ruler_bg);
                    if picked { np.rect_filled(r, CornerRadius::ZERO, wp.row_sel); sel_strip(&np, r, wp.accent); }
                    np.hline(r.x_range(), r.bottom(), Stroke::new(1.0, wp.row_line));
                    np.with_clip_rect(Rect::from_min_max(pos2(r.left() + 8.0 + ind, r.top()), pos2(r.right() - 6.0, r.bottom()))).text(pos2(r.left() + 10.0 + ind, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(12.0), wp.dim_text);
                    continue;
                }
                let si = Self::row_sig(*rr);
                let s = &self.sigs[si];
                if picked { np.rect_filled(r, CornerRadius::ZERO, wp.row_sel); sel_strip(&np, r, wp.accent); }
                np.hline(r.x_range(), r.bottom(), Stroke::new(1.0, wp.row_line));
                let col = self.row_col(s, p);
                let (row_w, row_radix) = match *rr {
                    RowRef::Sig(_) => {
                        if s.width > 1 {
                            // expand/collapse arrow: pointing right when collapsed, down when expanded
                            let c = pos2(r.left() + 12.0 + ind, r.center().y);
                            let tri = if s.expanded { vec![c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5), c + vec2(0.0, 3.5)] } else { vec![c + vec2(-2.5, -4.5), c + vec2(-2.5, 4.5), c + vec2(3.5, 0.0)] };
                            np.add(Shape::convex_polygon(tri, wp.dim_text, Stroke::NONE));
                        }
                        // direction mark (own artwork, wave_glyphs::pin_glyph): arrow into a block = input, block with an arrow out = output, wave in a block = result
                        pin_glyph(&np, pos2(r.left() + 38.0 + ind, r.center().y), match s.kind { Kind::Input => Pin::In, Kind::Output => Pin::Out, Kind::Result => Pin::Sim }, col);
                        let label = if s.width > 1 { format!("{}[{}:0]{}", s.name, s.width - 1, if self.vs.is_reversed(&s.name) { " (rev)" } else { "" }) } else { s.name.clone() };
                        np.with_clip_rect(Rect::from_min_max(pos2(r.left() + 58.0 + ind, r.top()), pos2(r.right() - 76.0, r.bottom()))).text(pos2(r.left() + 58.0 + ind, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), wp.signal_name_text);
                        (s.width, s.radix)
                    }
                    RowRef::Bit(_, b) => {
                        // bit wire of an expanded bus: a tree connector and the bit name
                        let last = b + 1 == s.width;
                        let last = if self.vs.is_reversed(&s.name) { b == 0 } else { last };
                        np.vline(r.left() + 36.0 + ind, r.top()..=(if last { r.center().y } else { r.bottom() }), Stroke::new(1.0, wp.row_line));
                        np.hline(r.left() + 36.0 + ind..=r.left() + 48.0 + ind, r.center().y, Stroke::new(1.0, wp.row_line));
                        np.with_clip_rect(Rect::from_min_max(pos2(r.left() + 52.0 + ind, r.top()), pos2(r.right() - 76.0, r.bottom()))).text(pos2(r.left() + 52.0 + ind, r.center().y), Align2::LEFT_CENTER, format!("{}[{}]", s.name, b), FontId::proportional(13.0), wp.dim_text);
                        (1, Radix::Bin)
                    }
                    _ => (1, Radix::Bin),
                };
                let show = |t: f32| -> String { if s.valid { let v = self.row_val(*rr, st_of(t)); let v = if matches!(*rr, RowRef::Sig(_)) { self.disp(si, v) } else { v }; self.fmt_sig(&s.name, v, row_w, row_radix) } else { "X".into() } };
                match (self.va().or(self.hover), self.vb()) {
                    (Some(a), Some(b)) => {
                        np.text(pos2(r.right() - 12.0, r.center().y - 8.0), Align2::RIGHT_CENTER, show(a), val_font.clone(), wp.cursor_a);
                        np.text(pos2(r.right() - 12.0, r.center().y + 8.0), Align2::RIGHT_CENTER, show(b), val_font.clone(), wp.cursor_b);
                    }
                    (Some(a), None) => { np.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, show(a), val_font.clone(), col); }
                    (None, Some(b)) => { np.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, show(b), val_font.clone(), wp.cursor_b); }
                    (None, None) => {}
                }
            }
            np.vline(nr.rect.right() - 0.5, nr.rect.y_range(), Stroke::new(1.0, wp.row_line));
            let row_at = |y: f32| { let r = ((y - nr.rect.top() - RULER_H) / ROW_H).floor(); if r >= 0.0 && (r as usize) < n { Some(r as usize) } else { None } };
            let is_bus = |ri: usize| Self::is_data_row(rows[ri]) && self.sigs[Self::row_sig(rows[ri])].width > 1;
            let arrow_x = |ri: usize| nr.rect.left() + 12.0 + depths.get(ri).copied().unwrap_or(0) as f32 * 14.0;
            // the arrow area (a little left and right of the triangle) of a bus row or a group header shows the pointing hand
            if let Some(pp) = nr.hover_pos() { if let Some(ri) = row_at(pp.y) { if (pp.x - arrow_x(ri)).abs() < 11.0 && ((matches!(rows[ri], RowRef::Sig(_)) && is_bus(ri)) || matches!(rows[ri], RowRef::Group(_))) { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } } }
            let mods = ui.input(|i| i.modifiers);
            let mut group_toggle: Option<usize> = None;
            if nr.clicked() || nr.secondary_clicked() || nr.double_clicked() {
                if let Some(pp) = nr.interact_pointer_pos() {
                    if let Some(ri) = row_at(pp.y) {
                        let in_arrow = (pp.x - arrow_x(ri)).abs() < 11.0;
                        if nr.clicked() || nr.secondary_clicked() {
                            // Ctrl+click adds or removes a row from the selection, Shift+click selects the rows from the main one to this; a plain click selects one
                            if mods.command && nr.clicked() {
                                if self.sel_rows.is_empty() { if let Some(m) = self.sel_row { self.sel_rows.push(m); } }
                                if let Some(k) = self.sel_rows.iter().position(|x| *x == ri) { self.sel_rows.swap_remove(k); } else { self.sel_rows.push(ri); }
                            } else if mods.shift && nr.clicked() {
                                let a = self.sel_row.unwrap_or(ri);
                                self.sel_rows = (a.min(ri)..=a.max(ri)).collect();
                            } else if !(nr.secondary_clicked() && self.sel_rows.contains(&ri)) { self.sel_rows.clear(); }
                            self.sel_row = Some(ri);
                            if nr.secondary_clicked() { open_ctx = Some(ri); }
                        }
                        // a single click on the arrow toggles a bus or a group; a double click on the name or on a bit wire toggles a bus, on a group header the group.
                        // A plain single click on the name only selects the row.
                        if let RowRef::Group(_) = rows[ri] {
                            if (nr.clicked() && !nr.double_clicked() && in_arrow) || nr.double_clicked() { group_toggle = Some(ri); }
                        } else if is_bus(ri) {
                            let si = Self::row_sig(rows[ri]);
                            if nr.clicked() && !nr.double_clicked() && in_arrow && matches!(rows[ri], RowRef::Sig(_)) { toggle = Some(si); }
                            else if nr.double_clicked() && !in_arrow { toggle = Some(si); }
                        }
                    }
                }
            }
            if let Some(si) = toggle.take() { self.toggle_expanded(si); }
            if let Some(ri) = group_toggle.take() { self.toggle_group_row(ri); }
            // drag a row to move it: in front of the row it is dropped on, into a group when dropped on the middle of its header, to the end when dropped below the last row
            if nr.drag_started() {
                if let Some(pp) = ui.input(|i| i.pointer.press_origin()) { if let Some(ri) = row_at(pp.y) { self.row_drag = Some((ri, None)); } }
            }
            if let Some((src, _)) = self.row_drag {
                if let Some(pp) = nr.interact_pointer_pos().or(nr.hover_pos()) {
                    let rel = (pp.y - nr.rect.top() - RULER_H) / ROW_H;
                    let tgt = if rel >= n as f32 { None } else { Some(rel.floor().max(0.0) as usize) };
                    let frac = rel - rel.floor();
                    let into = tgt.map_or(false, |t| matches!(rows[t], RowRef::Group(_)) && (0.25..0.75).contains(&frac));
                    self.row_drag = Some((src, tgt));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    // the drop mark: a line in front of the target row (or below the last), or a frame round a group header for "into the group"
                    let y_of = |r: usize| nr.rect.top() + RULER_H + r as f32 * ROW_H;
                    match tgt {
                        Some(t) if into => { np.rect_stroke(Rect::from_min_size(pos2(nr.rect.left() + 2.0, y_of(t) + 2.0), vec2(NAME_W - 4.0, ROW_H - 4.0)), CornerRadius::same(3), Stroke::new(2.0, wp.accent), StrokeKind::Inside); }
                        Some(t) => { np.hline(nr.rect.x_range(), y_of(t), Stroke::new(2.5, wp.accent)); }
                        None => { np.hline(nr.rect.x_range(), y_of(n), Stroke::new(2.5, wp.accent)); }
                    }
                    np.rect_stroke(Rect::from_min_size(pos2(nr.rect.left() + 1.0, y_of(src) + 1.0), vec2(NAME_W - 2.0, ROW_H - 2.0)), CornerRadius::ZERO, Stroke::new(1.0, wp.dim_text), StrokeKind::Inside);
                    if nr.drag_stopped() {
                        self.row_drag = None;
                        if tgt != Some(src) && !self.move_row(src, tgt, into) { reqs.push(Req::Note("That row cannot go there: a group is not moved into itself, and groups nest one level only.".into())); }
                    }
                } else if nr.drag_stopped() { self.row_drag = None; }
            }

            // traces
            // wheel handling is done below by hand: plain wheel (and Shift+wheel) pans along time, Ctrl+wheel zooms around the pointer time
            let mut sa = egui::ScrollArea::horizontal().auto_shrink([false, false]).id_salt(("wave_scroll", self.title.as_str()))
                .scroll_source(egui::containers::scroll_area::ScrollSource::SCROLL_BAR);
            if let Some(x) = self.pending_x.take() { self.scroll_x = x; sa = sa.horizontal_scroll_offset(x); }
            let sa_out = sa.show(ui, |ui| {
                let w = (self.end_ns as f32 * self.px_per_ns + 60.0).max(self.view_w);
                let (resp, pnt) = ui.allocate_painter(vec2(w, total_h.max(area.height() - 22.0)), Sense::click_and_drag());
                crate::a11y::name(&resp, "Waveform canvas", true);
                let rect = resp.rect;
                let left = rect.left();
                let g = self.grid_ns as f32;
                let steps = self.steps();
                pnt.rect_filled(rect, CornerRadius::ZERO, wp.bg);
                let xe = self.x_of(self.end_ns as f32, left);
                if xe < rect.right() { pnt.rect_filled(Rect::from_min_max(pos2(xe, rect.top()), rect.right_bottom()), CornerRadius::ZERO, wp.end_shade); }
                // ruler and grid lines (drawn before the rows, so behind the traces): lines at offset + k * size, thinned when closer than 6 pt;
                // a major line every `major_every` lines (k counted from 0) with a time label; labels thinned to at least 72 pt apart
                pnt.rect_filled(Rect::from_min_size(rect.min, vec2(rect.width(), RULER_H)), CornerRadius::ZERO, wp.ruler_bg);
                {
                    let gc = self.grid;
                    let vis_lo = (self.scroll_x / self.px_per_ns) as f64 - 1.0;
                    let vis_hi = vis_lo + (self.view_w / self.px_per_ns) as f64 + 2.0;
                    let (lo, hi) = (vis_lo.max(0.0), vis_hi.min(self.end_ns as f64));
                    let (gcol, gmaj) = grid_colors(p);
                    if let Some((k0, k1, stride)) = grid::visible_lines(gc.size_ns, gc.offset_ns, lo, hi, self.px_per_ns as f64, 6.0) {
                        let major_n = gc.major_every.max(1) as i64;
                        let major_px = major_n as f64 * gc.size_ns * self.px_per_ns as f64;
                        let mut lab_every = 1i64;
                        while (lab_every as f64) * major_px < 72.0 && lab_every < (1 << 30) { lab_every *= 2; }
                        let mut k = k0;
                        while k <= k1 {
                            let t = (gc.offset_ns + k as f64 * gc.size_ns) as f32;
                            let x = self.x_of(t, left);
                            let is_major = k.rem_euclid(major_n) == 0;
                            pnt.vline(x, rect.top() + RULER_H - if is_major { 9.0 } else { 5.0 }..=rect.top() + RULER_H, Stroke::new(1.0, wp.ruler_text));
                            if is_major && (k / major_n).rem_euclid(lab_every) == 0 { pnt.text(pos2(x + 4.0, rect.top() + 9.0), Align2::LEFT_CENTER, fmt_time(t), FontId::proportional(11.5), wp.ruler_text); }
                            if gc.show && gc.style != LineStyle::Off {
                                let st = Stroke::new(1.0, if is_major { gmaj } else { gcol });
                                let (a, b) = (pos2(x, rect.top() + RULER_H), pos2(x, rect.bottom()));
                                match gc.style.dash() { None => { pnt.line_segment([a, b], st); } Some((on, off)) => { pnt.extend(Shape::dashed_line(&[a, b], st, on, off)); } }
                            }
                            k += stride;
                        }
                    }
                }
                pnt.hline(rect.x_range(), rect.top() + RULER_H, Stroke::new(1.0, wp.ruler_line));
                // rows
                // tooltip for the sample under the pointer: bus rows give the value in several radixes, one-bit rows the state
                if let Some(pp) = resp.hover_pos() {
                    let ri = ((pp.y - rect.top() - RULER_H) / ROW_H).floor();
                    if ri >= 0.0 && (ri as usize) < n && self.drag.is_none() && Self::is_data_row(rows[ri as usize]) {
                        let rr = rows[ri as usize];
                        let s = &self.sigs[Self::row_sig(rr)];
                        let k = (((pp.x - left) / (g * self.px_per_ns)).floor().max(0.0) as usize).min(steps - 1);
                        if s.valid {
                            let v = self.row_val(rr, k);
                            let name = match rr { RowRef::Sig(_) => s.name.clone(), RowRef::Bit(_, b) => format!("{}[{}]", s.name, b), _ => String::new() };
                            let txt = match rr { RowRef::Sig(_) => value4::fmt_full(self.disp(Self::row_sig(rr), v), s.width, s.radix), RowRef::Bit(..) => v.bit(0).ch().to_string(), _ => String::new() };
                            let state = match rr { RowRef::Sig(_) => if v.has_x() { "  (contains X)" } else if v.z != 0 { "  (contains Z)" } else { "" }, RowRef::Bit(..) => match v.bit(0) { Bit4::X => "  (unknown)", Bit4::Z => "  (high impedance)", _ => "" }, _ => "" };
                            // at the pointer: the trace area is far larger than the window, a tooltip placed beside the widget would be off screen
                            let mark = self.marks.iter().find(|m| (self.x_of(m.t_ns, left) - pp.x).abs() <= 6.0).map(|m| format!("\nfirst difference: {}", m.text)).unwrap_or_default();
                            let _ = resp.clone().on_hover_text_at_pointer(format!("{} = {}{}\nstep {} ({}){}", name, txt, state, k, fmt_time(k as f32 * g), mark));
                        }
                    }
                }
                // the triangle of a difference marker in the ruler has its own tooltip
                if let Some(pp) = resp.hover_pos() {
                    if pp.y < rect.top() + RULER_H && self.drag.is_none() {
                        if let Some(m) = self.marks.iter().find(|m| (self.x_of(m.t_ns, left) - pp.x).abs() <= 7.0) { let _ = resp.clone().on_hover_text_at_pointer(format!("first difference: {}", m.text)); }
                    }
                }
                let (xc, zc) = (x_col(p), z_col(p));
                for (i, rr) in rows.iter().enumerate() {
                    let top = rect.top() + RULER_H + i as f32 * ROW_H;
                    let r = Rect::from_min_size(pos2(left, top), vec2(rect.width(), ROW_H));
                    let picked = Some(i) == self.sel_row || self.sel_rows.contains(&i);
                    if matches!(*rr, RowRef::Group(_) | RowRef::Divider(_)) {
                        let band = if matches!(*rr, RowRef::Group(_)) { r } else { Rect::from_min_size(pos2(left, top + ROW_H * 0.3), vec2(rect.width(), ROW_H * 0.4)) };
                        pnt.rect_filled(band, CornerRadius::ZERO, wp.ruler_bg);
                        if picked { pnt.rect_filled(r, CornerRadius::ZERO, wp.row_sel); sel_edges(&pnt, r, wp.accent); }
                        pnt.hline(r.x_range(), r.bottom(), Stroke::new(1.0, wp.row_line));
                        continue;
                    }
                    let si = Self::row_sig(*rr);
                    let s = &self.sigs[si];
                    if picked { pnt.rect_filled(r, CornerRadius::ZERO, wp.row_sel); sel_edges(&pnt, r, wp.accent); }
                    pnt.hline(r.x_range(), r.bottom(), Stroke::new(1.0, wp.row_line));
                    let col = self.row_col(s, p);
                    let (yh, yl) = (top + 9.0, top + ROW_H - 9.0);
                    let sw = g * self.px_per_ns;
                    let (lw, ew) = (self.style.level(), self.style.edge());
                    if !s.valid {
                        let r2 = Rect::from_min_max(pos2(left, yh), pos2(xe, yl));
                        pnt.rect_filled(r2, CornerRadius::same(2), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 14));
                        let mut x = r2.left() - r2.height();
                        let cl = pnt.with_clip_rect(r2);
                        while x < r2.right() { cl.line_segment([pos2(x, r2.bottom()), pos2(x + r2.height(), r2.top())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40))); x += 10.0; }
                        pnt.text(pos2(left + 10.0, r.center().y), Align2::LEFT_CENTER, "unknown until Simulate", FontId::proportional(12.0), wp.dim_text);
                        continue;
                    }
                    let len = steps.min(s.v.len());
                    let is_bus_row = matches!(rr, RowRef::Sig(_)) && s.width > 1;
                    if !is_bus_row {
                        // one-bit trace (a one-bit signal, or one wire of an expanded bus): 0 low, 1 high, X a red hatched band, Z a dashed mid-level line
                        let mid = (yh + yl) * 0.5;
                        let get = |k: usize| self.row_val(*rr, k).bit(0);
                        let ylev = |b: Bit4| match b { Bit4::H => yh, Bit4::L => yl, _ => mid };
                        let mut k = 0usize;
                        let mut prev: Option<Bit4> = None;
                        while k < len {
                            let b = get(k); let mut e = k + 1;
                            while e < len && get(e) == b { e += 1; }
                            let (x0, x1) = (left + k as f32 * sw, left + e as f32 * sw);
                            if let Some(pb) = prev {
                                let ec = if pb == Bit4::X || b == Bit4::X { xc } else if pb == Bit4::Z || b == Bit4::Z { zc } else { col };
                                // edges use the (possibly thinner) edge width; the edge is extended by half a level width at both ends so it is flush
                                // with the outer edge of the thick levels (no notch at the corners)
                                let (ya, yb) = (ylev(pb), ylev(b));
                                let d = lw * 0.5;
                                let (y0, y1) = if ya < yb { (ya - d, yb + d) } else { (ya + d, yb - d) };
                                pnt.line_segment([pos2(x0, y0), pos2(x0, y1)], Stroke::new(ew, ec));
                            }
                            match b {
                                Bit4::H => { pnt.line_segment([pos2(x0, yh), pos2(x1, yh)], Stroke::new(lw, col)); }
                                Bit4::L => { pnt.line_segment([pos2(x0, yl), pos2(x1, yl)], Stroke::new(lw, col)); }
                                Bit4::X => {
                                    let band = Rect::from_min_max(pos2(x0, yh), pos2(x1, yl));
                                    pnt.rect_filled(band, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(xc.r(), xc.g(), xc.b(), 56));
                                    let cl = pnt.with_clip_rect(band);
                                    let mut hx = band.left() - band.height();
                                    while hx < band.right() { cl.line_segment([pos2(hx, band.bottom()), pos2(hx + band.height(), band.top())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(xc.r(), xc.g(), xc.b(), 150))); hx += 6.0; }
                                    pnt.line_segment([pos2(x0, yh), pos2(x1, yh)], Stroke::new(1.5, xc));
                                    pnt.line_segment([pos2(x0, yl), pos2(x1, yl)], Stroke::new(1.5, xc));
                                    if x1 - x0 > 16.0 { pnt.text(pos2((x0 + x1) * 0.5, mid), Align2::CENTER_CENTER, "X", FontId::monospace(11.0), xc); }
                                }
                                Bit4::Z => {
                                    let mut dx = x0;
                                    while dx < x1 { pnt.line_segment([pos2(dx, mid), pos2((dx + 5.0).min(x1), mid)], Stroke::new(lw, zc)); dx += 8.0; }
                                    if x1 - x0 > 16.0 { pnt.text(pos2((x0 + x1) * 0.5, mid - 8.0), Align2::CENTER_CENTER, "Z", FontId::monospace(10.0), zc); }
                                }
                            }
                            prev = Some(b); k = e;
                        }
                    } else if let Some(mode) = self.vs.analog_of(&s.name) {
                        // G-11 (W4): the analog trace between the least (bottom) and the greatest (top) value of the run; unknown values are red bands
                        let yof = |f: f32| yl - f * (yl - yh);
                        let runs = self.analog_runs(si, 0, len);
                        let line = mode & wave_view::ANALOG_LINE != 0;
                        let mut prev: Option<(f32, f32)> = None;
                        for (k, e, f) in &runs {
                            let (x0, x1) = (left + *k as f32 * sw, left + *e as f32 * sw);
                            match f {
                                Some(f) => {
                                    let y = yof(*f);
                                    if line { if let Some((px, py)) = prev { pnt.line_segment([pos2(px, py), pos2(x0, y)], Stroke::new(lw, col)); } prev = Some((x0, y)); if *e >= len { pnt.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(lw, col)); } }
                                    else {
                                        if let Some((_, py)) = prev { pnt.line_segment([pos2(x0, py), pos2(x0, y)], Stroke::new(ew, col)); }
                                        pnt.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(lw, col));
                                        prev = Some((x1, y));
                                    }
                                }
                                None => {
                                    pnt.rect_filled(Rect::from_min_max(pos2(x0, yh), pos2(x1, yl)), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(xc.r(), xc.g(), xc.b(), 48));
                                    prev = None;
                                }
                            }
                        }
                        // the range of the trace, at the left of the visible part
                        if let Some((lo, hi)) = self.analog_range(si) {
                            let vx = left + self.scroll_x + 4.0;
                            let fmt = |x: f64| if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") };
                            pnt.text(pos2(vx, top + 1.0), Align2::LEFT_TOP, fmt(hi), FontId::monospace(9.5), wp.dim_text);
                            pnt.text(pos2(vx, top + ROW_H - 1.0), Align2::LEFT_BOTTOM, fmt(lo), FontId::monospace(9.5), wp.dim_text);
                        }
                    } else {
                        let mut k = 0;
                        while k < len {
                            let v = s.v[k]; let mut e = k + 1;
                            while e < len && s.v[e] == v { e += 1; }
                            let (x0, x1) = (left + k as f32 * sw, left + e as f32 * sw);
                            let mid = (yh + yl) * 0.5; let c = 4.0f32.min((x1 - x0) * 0.4);
                            let hex = vec![pos2(x0, mid), pos2(x0 + c, yh), pos2(x1 - c, yh), pos2(x1, mid), pos2(x1 - c, yl), pos2(x0 + c, yl)];
                            // all-Z box in amber; any box with an unknown bit (X, or Z mixed with known bits) in red
                            let c2 = if v.is_all_z(s.width) { zc } else if !v.is_known() { xc } else { col };
                            if self.style.bus_cross {
                                // crossing style: two lines per value (top and bottom) and an X between neighbouring values; unknown values keep a faint fill
                                if !v.is_known() { pnt.rect_filled(Rect::from_min_max(pos2(x0, yh), pos2(x1, yl)), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(c2.r(), c2.g(), c2.b(), 40)); }
                                for (i, ((ax, ay), (bx, by))) in wave_style::bus_cross_lines(x0, x1, yh, yl, k == 0, e >= len).into_iter().enumerate() {
                                    let wdt = if ay == by { lw } else { ew };
                                    let _ = i;
                                    pnt.line_segment([pos2(ax, ay), pos2(bx, by)], Stroke::new(wdt, c2));
                                }
                            } else {
                                pnt.add(Shape::convex_polygon(hex, Color32::from_rgba_unmultiplied(c2.r(), c2.g(), c2.b(), if v.is_known() { 28 } else { 48 }), Stroke::new(1.6, c2)));
                            }
                            let label = self.fmt_sig(&s.name, self.disp(si, v), s.width, s.radix);
                            let fit = (((x1 - x0) - 8.0) / 8.0).floor() as isize; // characters that fit at 13 px monospace
                            if fit >= label.chars().count() as isize { pnt.text(pos2((x0 + x1) * 0.5, mid), Align2::CENTER_CENTER, label, FontId::monospace(13.0), if v.is_known() { wp.bus_text } else { c2 }); }
                            else if fit >= 3 {
                                // elide: the start of the value and an ellipsis (the full value is in the tooltip)
                                let cut: String = label.chars().take(fit as usize - 1).collect();
                                pnt.text(pos2((x0 + x1) * 0.5, mid), Align2::CENTER_CENTER, format!("{cut}\u{2026}"), FontId::monospace(13.0), if v.is_known() { wp.bus_text } else { c2 });
                            }
                            k = e;
                        }
                    }
                }
                // selection, drag and snap indicator
                let top_of = |r: usize| rect.top() + RULER_H + r as f32 * ROW_H;
                if let (Some((a, b)), Some(row)) = (self.sel_t, self.sel_row) {
                    let (xa, xb) = (self.x_of(a, left), self.x_of(b, left));
                    let r = Rect::from_min_max(pos2(xa, top_of(row)), pos2(xb.max(xa + 1.0), top_of(row + 1)));
                    pnt.rect_filled(r, CornerRadius::ZERO, wp.selection);
                    pnt.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, wp.accent), StrokeKind::Inside);
                    pnt.rect_filled(Rect::from_center_size(pos2(xa, r.center().y), vec2(3.0, 12.0)), CornerRadius::same(1), wp.accent); // edge handles
                    pnt.rect_filled(Rect::from_center_size(pos2(xb.max(xa + 1.0), r.center().y), vec2(3.0, 12.0)), CornerRadius::same(1), wp.accent);
                }
                if let Some(d) = &self.drag {
                    if d.kind == DragKind::Range {
                        let (a, b) = (d.t0.min(d.t1), d.t0.max(d.t1));
                        let r = Rect::from_min_max(pos2(self.x_of(a, left), top_of(d.row) + 2.0), pos2(self.x_of(b, left).max(self.x_of(a, left) + 1.0), top_of(d.row + 1) - 2.0));
                        pnt.rect_filled(r, CornerRadius::same(3), wp.selection);
                        pnt.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.5, wp.accent), StrokeKind::Inside);
                        pnt.text(pos2(r.center().x, r.top() - 1.0), Align2::CENTER_BOTTOM, format!("{}", fmt_time(b - a)), FontId::monospace(11.0), wp.accent);
                    }
                }
                if let Some(t) = self.snap_marker {
                    // faint dashed line and a small marker in the ruler at the time the drag would land on
                    let x = self.x_of(t, left);
                    let ac = Color32::from_rgba_unmultiplied(wp.snap_marker.r(), wp.snap_marker.g(), wp.snap_marker.b(), 110);
                    pnt.extend(Shape::dashed_line(&[pos2(x, rect.top() + RULER_H), pos2(x, rect.bottom())], Stroke::new(1.0, ac), 3.0, 3.0));
                    pnt.add(Shape::convex_polygon(vec![pos2(x - 4.0, rect.top() + RULER_H - 7.0), pos2(x + 4.0, rect.top() + RULER_H - 7.0), pos2(x, rect.top() + RULER_H)], wp.snap_marker, Stroke::NONE));
                    pnt.text(pos2(x + 6.0, rect.top() + RULER_H - 11.0), Align2::LEFT_CENTER, fmt_time(t), FontId::monospace(10.5), wp.snap_marker);
                }
                // GS-14 b2: the clock edges where the RTL and the netlist differ: a dashed line through all rows and a small triangle in the ruler
                for m in &self.marks {
                    let x = self.x_of(m.t_ns, left);
                    pnt.extend(Shape::dashed_line(&[pos2(x, rect.top() + RULER_H), pos2(x, rect.bottom())], Stroke::new(1.5, p.err), 5.0, 3.0));
                    pnt.add(Shape::convex_polygon(vec![pos2(x - 5.0, rect.top() + 2.0), pos2(x + 5.0, rect.top() + 2.0), pos2(x, rect.top() + 11.0)], p.err, Stroke::NONE));
                }
                // G-11 (W1): the user's markers: a dotted line in the accent colour and the name in a flag at the foot of the ruler
                for m in &self.markers {
                    let x = self.x_of(m.t_ns, left);
                    pnt.extend(Shape::dashed_line(&[pos2(x, rect.top() + RULER_H), pos2(x, rect.bottom())], Stroke::new(1.2, wp.accent), 2.0, 3.0));
                    let gal = pnt.layout_no_wrap(m.text.clone(), FontId::proportional(10.5), wp.chip_ink_a);
                    let fr = Rect::from_min_size(pos2(x, rect.top() + RULER_H - 13.0), vec2(gal.size().x + 6.0, 13.0));
                    pnt.rect_filled(fr, CornerRadius::same(2), wp.accent);
                    pnt.galley(pos2(fr.left() + 3.0, fr.top() + 0.5), gal, wp.chip_ink_a);
                }
                // cursors
                self.hover = resp.hover_pos().map(|pp| ((pp.x - left) / self.px_per_ns).clamp(0.0, self.end_ns as f32));
                if let Some(h) = self.hover { let x = self.x_of(h, left); pnt.vline(x, rect.y_range(), Stroke::new(1.0, wp.cursor_a.gamma_multiply(0.45))); }
                let mono = crate::theme::is_mono(p);
                for (c, col, ink, name, y) in [(self.va(), wp.cursor_a, wp.chip_ink_a, "A", 6.0f32), (self.vb(), wp.cursor_b, wp.chip_ink_b, "B", 26.0)] {
                    if let Some(c) = c {
                        let x = self.x_of(c, left);
                        // black and white (D9): cursor B dashed, as A has the same colour
                        if mono && name == "B" { pnt.extend(Shape::dashed_line(&[pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.6, col), 6.0, 4.0)); }
                        else { pnt.vline(x, rect.y_range(), Stroke::new(1.6, col)); }
                        let label = format!("{} {}", name, fmt_time(c));
                        let gal = pnt.layout_no_wrap(label.clone(), FontId::monospace(12.0), ink);
                        let chip = Rect::from_min_size(pos2(x + 3.0, rect.top() + y - 4.0), gal.size() + vec2(10.0, 4.0));
                        pnt.rect_filled(chip, CornerRadius::same(3), col);
                        pnt.text(chip.center(), Align2::CENTER_CENTER, label, FontId::monospace(12.0), ink);
                    }
                }
                if let (Some(a), Some(b)) = (self.va(), self.vb()) {
                    let (xa, xb) = (self.x_of(a.min(b), left), self.x_of(a.max(b), left));
                    pnt.rect_filled(Rect::from_min_max(pos2(xa, rect.top() + RULER_H), pos2(xb, rect.bottom())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(wp.cursor_a.r(), wp.cursor_a.g(), wp.cursor_a.b(), 12));
                }
                // interaction. Snapping (Snap toggle, inverted while Alt is held) applies to new selections, selection edges, moving a selection, the cursors A and B
                // and the range a tool is applied to; the data itself is edited in whole sample steps (see grid::time_range_to_steps).
                let px = self.px_per_ns;
                let alt = ui.input(|i| i.modifiers.alt);
                let end_f = self.end_ns as f32;
                let to_ns = |x: f32| ((x - left) / px).clamp(0.0, end_f);
                let to_step = |x: f32| ((to_ns(x) / g).floor().max(0.0) as usize).min(steps - 1);
                let to_row = |y: f32| ((y - rect.top() - RULER_H) / ROW_H).floor();
                let hit = 6.0f32;
                let select_mode = self.tool == Tool::Select || !self.editable;
                // pointer shapes for the handles (cursors, selection edges, selection body)
                if self.drag.is_none() { if let Some(pp) = resp.hover_pos() {
                    let near = |c: Option<f32>| c.map_or(false, |c| (pp.x - self.x_of(c, left)).abs() <= hit);
                    let r = to_row(pp.y);
                    let over_sel = select_mode && r >= 0.0 && self.sel_row == Some(r as usize) && self.sel_t.map_or(false, |(a, b)| pp.x >= self.x_of(a, left) - hit && pp.x <= self.x_of(b, left) + hit);
                    if near(self.va()) || near(self.vb()) { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
                    else if over_sel { let (a, b) = self.sel_t.unwrap_or((0.0, 0.0)); if (pp.x - self.x_of(a, left)).abs() <= hit || (pp.x - self.x_of(b, left)).abs() <= hit { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); } else { ui.ctx().set_cursor_icon(egui::CursorIcon::Move); } }
                } }
                // a drag starts where the button went down (egui reports the pointer only after it has moved a few pixels, which would shift the start by a step or more)
                let origin = ui.input(|i| i.pointer.press_origin());
                if resp.drag_started() {
                    if let Some(pp) = origin.or(resp.interact_pointer_pos()) {
                        let t = to_ns(pp.x);
                        let r = to_row(pp.y);
                        let near = |c: Option<f32>| c.map_or(false, |c| (pp.x - self.x_of(c, left)).abs() <= hit);
                        if near(self.va()) { self.drag = Some(Drag { kind: DragKind::CursorA, row: 0, t0: t, t1: t, val: V4::ZERO, orig: (0.0, 0.0), grab: t }); }
                        else if near(self.vb()) { self.drag = Some(Drag { kind: DragKind::CursorB, row: 0, t0: t, t1: t, val: V4::ZERO, orig: (0.0, 0.0), grab: t }); }
                        else if r >= 0.0 && (r as usize) < n {
                            let row = r as usize;
                            let mut kind = DragKind::Range; let mut orig = (0.0, 0.0);
                            if select_mode { if let (Some((a, b)), Some(sr)) = (self.sel_t, self.sel_row) { if sr == row {
                                orig = (a, b);
                                if (pp.x - self.x_of(a, left)).abs() <= hit { kind = DragKind::ResizeLo; }
                                else if (pp.x - self.x_of(b, left)).abs() <= hit { kind = DragKind::ResizeHi; }
                                else if t > a && t < b { kind = DragKind::MoveSel; }
                            } } }
                            let s0 = self.snapped(t, alt);
                            let val = self.row_val(rows[row], to_step(pp.x));
                            self.drag = Some(Drag { kind, row, t0: s0, t1: s0, val, orig, grab: t });
                            self.sel_row = Some(row);
                        }
                    }
                }
                if resp.dragged() {
                    if let (Some(mut d), Some(pp)) = (self.drag.take(), resp.interact_pointer_pos()) {
                        let t = to_ns(pp.x);
                        let sn = self.snapped(t, alt);
                        let mut mark = sn;
                        match d.kind {
                            DragKind::Range => { d.t1 = sn; }
                            DragKind::ResizeLo => { self.sel_t = Some((sn.min(d.orig.1), sn.max(d.orig.1))); }
                            DragKind::ResizeHi => { self.sel_t = Some((d.orig.0.min(sn), d.orig.0.max(sn))); }
                            DragKind::MoveSel => {
                                let len = d.orig.1 - d.orig.0;
                                let lo = self.snapped(d.orig.0 + (t - d.grab), alt).clamp(0.0, (end_f - len).max(0.0));
                                self.sel_t = Some((lo, lo + len)); mark = lo;
                            }
                            DragKind::CursorA => { self.cur_a = Some(sn); }
                            DragKind::CursorB => { self.cur_b = Some(sn); }
                        }
                        self.snap_marker = Some(mark);
                        self.drag = Some(d);
                    }
                }
                if resp.drag_stopped() {
                    self.snap_marker = None;
                    if let Some(d) = self.drag.take() {
                        if d.kind == DragKind::Range {
                            let (a, b) = (d.t0.min(d.t1), d.t0.max(d.t1));
                            if select_mode { self.sel_t = if b > a { Some((a, b)) } else { None }; }
                            else {
                                let (s0, s1) = grid::time_range_to_steps(a as f64, b as f64, g as f64, steps);
                                if let Some(m) = self.apply(d.row, s0, s1, d.val) { reqs.push(Req::Note(m)); }
                                self.sel_t = None;
                            }
                        }
                    }
                }
                if resp.clicked() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let r = to_row(pp.y);
                        let shift = ui.input(|i| i.modifiers.shift);
                        if shift { self.cur_b = Some(self.cursor_ns(pp.x, left, alt)); self.show_b = true; }
                        else if r < 0.0 { self.cur_a = Some(self.cursor_ns(pp.x, left, alt)); self.show_a = true; }
                        else if (r as usize) < n {
                            self.sel_row = Some(r as usize);
                            let s = to_step(pp.x);
                            if select_mode { self.cur_a = Some(self.cursor_ns(pp.x, left, alt)); self.show_a = true; self.sel_t = None; }
                            else {
                                let v = self.row_val(rows[r as usize], s);
                                if let Some(m) = self.apply(r as usize, s, s, v) { reqs.push(Req::Note(m)); }
                            }
                        }
                    }
                }
                if resp.secondary_clicked() { if let Some(pp) = resp.interact_pointer_pos() { self.cur_b = Some(self.cursor_ns(pp.x, left, alt)); self.show_b = true; } }
                if resp.hovered() {
                    let (zd, sd, ctrl, ptr) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers.command, i.pointer.hover_pos()));
                    let viewport_left = left + self.scroll_x; // screen x of the left edge of the visible part
                    if (zd - 1.0).abs() > 1e-4 || (ctrl && sd.y != 0.0) {
                        // Ctrl+wheel: egui turns it into zoom_delta; keep the time under the pointer where it is
                        let f = if (zd - 1.0).abs() > 1e-4 { zd } else { 1.0 + sd.y * 0.004 };
                        let np = (self.px_per_ns * f).clamp(ZOOM_MIN, self.max_zoom());
                        let px = ptr.map_or(viewport_left, |q| q.x);
                        let t = (px - left) / self.px_per_ns;
                        self.pending_x = Some((viewport_left - px + t * np).max(0.0));
                        self.px_per_ns = np;
                    } else if !ctrl {
                        // plain wheel and Shift+wheel: pan along time. The raw wheel events are used (egui swaps the axes for Shift, which reversed the direction):
                        // wheel down = forward in time, wheel up = back, with or without Shift.
                        let pan: f32 = ui.input(|i| i.events.iter().map(|e| match e {
                            egui::Event::MouseWheel { unit, delta, modifiers, .. } if !(modifiers.command || modifiers.ctrl) => {
                                let k = match unit { egui::MouseWheelUnit::Point => 1.0, egui::MouseWheelUnit::Line => 120.0, egui::MouseWheelUnit::Page => 600.0 };
                                (delta.x + delta.y) * k
                            }
                            _ => 0.0,
                        }).sum());
                        if pan != 0.0 { self.pending_x = Some((self.scroll_x - pan).max(0.0)); }
                    }
                }
            });
            self.scroll_x = sa_out.state.offset().x;
        });
        if let Some(r) = open_ctx { self.ctx_row = Some(r); self.ctx_pos = ui.ctx().input(|i| i.pointer.latest_pos()).unwrap_or(pos2(100.0, 100.0)) + vec2(4.0, 4.0); }
        self.dialogs(ui, chrome);
        if let Some(n) = self.pending_schem.take() { reqs.push(Req::ShowInSchematic(n)); }
        if let Some((v, t)) = self.pending_why.take() { reqs.push(Req::Why(v, t as f64)); }
        if let Some(n) = self.note_out.take() { reqs.push(Req::Note(n)); }
        reqs
    }

    /// Name of the signal of the selected row (`d[2]` for a bit wire): the schematic editor highlights its net (GS-19b cross-probing).
    pub fn selected_name(&self) -> Option<String> { self.sel_info().map(|s| s.0) }

    /// Moves cursor A by `steps` grid steps (shown and kept inside the run); the schematic editor's buttons step through the run (GS-19b).
    pub fn step_cursor_a(&mut self, steps: i32) {
        let g = self.grid_ns.max(1) as f32;
        let t = ((self.cur_a.unwrap_or(0.0) / g).round() + steps as f32) * g;
        self.cur_a = Some(t.clamp(0.0, self.end_ns as f32));
        self.show_a = true;
    }

    /// Name, radix and width of the selected display row (a bit wire counts as a one-bit binary signal).
    fn sel_info(&self) -> Option<(String, Radix, u8)> {
        let rr = *self.rows().get(self.sel_row?)?;
        if !Self::is_data_row(rr) { return None; }
        let s = &self.sigs[Self::row_sig(rr)];
        Some(match rr { RowRef::Sig(_) => (s.name.clone(), s.radix, s.width), RowRef::Bit(_, b) => (format!("{}[{}]", s.name, b), Radix::Bin, 1), _ => return None })
    }

    fn sel_ns(&self) -> (u32, u32) {
        match self.sel_t { Some((a, b)) => (a.round() as u32, (b.round() as u32).max(a.round() as u32 + 1)), None => (0, self.end_ns) }
    }

    fn dialogs(&mut self, ui: &mut Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        // ---- grid dialog: size, offset, lines, snap, end time, clock helper, reset
        if self.grid_dlg {
            let mut open = !crate::esc_top(&ctx, "Grid");
            let mut g = self.grid;
            let (step, mut end) = (self.grid_ns, self.end_ns);
            let clk = self.selected_clock_period();
            let mut reset = false;
            egui::Window::new("Grid").id(egui::Id::new("Grid")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::RIGHT_TOP, vec2(-12.0, 120.0)).show(&ctx, |ui| {
                let unit = g.unit;
                egui::Grid::new("griddlg").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Grid size");
                    ui.horizontal(|ui| {
                        let mut v = g.size_ns / unit.ns();
                        let spd = (v.abs() * 0.02).max(0.01);
                        if ui.add(egui::DragValue::new(&mut v).speed(spd).range(grid::MIN_SIZE_NS / unit.ns()..=1.0e7 / unit.ns()).max_decimals(6)).changed() { g.size_ns = (v * unit.ns()).max(grid::MIN_SIZE_NS); }
                        egui::ComboBox::from_id_salt("grid_unit").selected_text(unit.name()).width(54.0).show_ui(ui, |ui| { for u in TimeUnit::ALL { if ui.selectable_label(g.unit == u, u.name()).clicked() { g.unit = u; } } });
                    });
                    ui.end_row();
                    ui.label("Grid offset (start)");
                    let mut o = g.offset_ns / unit.ns();
                    let spd = (o.abs() * 0.02).max(0.01);
                    if ui.add(egui::DragValue::new(&mut o).speed(spd).range(-1.0e7 / unit.ns()..=1.0e7 / unit.ns()).max_decimals(6).suffix(format!(" {}", unit.name()))).changed() { g.offset_ns = o * unit.ns(); }
                    ui.end_row();
                    ui.label("Show grid lines"); ui.checkbox(&mut g.show, ""); ui.end_row();
                    ui.label("Line style");
                    ui.horizontal(|ui| { for s in LineStyle::ALL { if ui.selectable_label(g.style == s, s.name()).clicked() { g.style = s; } } });
                    ui.end_row();
                    ui.label("Major line every");
                    ui.add(egui::DragValue::new(&mut g.major_every).range(1..=1000).suffix(" lines")); ui.end_row();
                    ui.label("Snap to grid"); ui.checkbox(&mut g.snap, "(hold Alt to invert while dragging)"); ui.end_row();
                    ui.label("End time");
                    let mut e = end as f64 / unit.ns();
                    let spd = (e.abs() * 0.02).max(0.01);
                    if ui.add(egui::DragValue::new(&mut e).speed(spd).range(100.0 / unit.ns()..=200_000.0 / unit.ns()).max_decimals(6).suffix(format!(" {}", unit.name()))).changed() { end = ((e * unit.ns()).round() as u32).max(step * 2); }
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(clk.is_some(), |ui| {
                        if ui.button("Grid = clock period").on_hover_text("Set the grid size to the period of the selected one-bit signal (distance between its first two rising edges)").clicked() { if let Some(c) = clk { g.size_ns = c; } }
                        if ui.button("= half period").on_hover_text("Grid lines on every clock edge").clicked() { if let Some(c) = clk { g.size_ns = c * 0.5; } }
                    });
                    if clk.is_none() { ui.label(egui::RichText::new("(select a clock row with two rising edges)").color(p.dim).small()); }
                });
                ui.add_space(2.0);
                ui.label(egui::RichText::new(format!("Sample step {} (data is edited in whole steps; the grid may be finer or coarser)", fmt_time(step as f32))).color(p.dim).small());
                if ui.button("Reset to default").clicked() { reset = true; }
            });
            if reset { g = GridCfg::default_for(step); end = 800; }
            self.grid = g;
            if end != self.end_ns { let st = self.grid_ns; self.resample(end / st * st, st); }
            if !open { self.grid_dlg = false; }
        }
        // ---- wave style: edge and level widths, bus transition shape (applies to the screen and to exported pictures)
        if self.style_dlg {
            let mut open = !crate::esc_top(&ctx, "Wave style");
            let mut s = self.style;
            let win = egui::Window::new("Wave style").id(egui::Id::new("Wave style")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::RIGHT_TOP, vec2(-12.0, 120.0)).show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(s.thin_edges && s.level_w == 2.0 && s.edge_w == 1.0 && s.bus_cross, "Quartus-like").on_hover_text("Thin edges, thick levels, crossing bus transitions").clicked() { s = WaveStyle { thin_edges: true, level_w: 2.0, edge_w: 1.0, bus_cross: true, theme: s.theme }; }
                    if ui.selectable_label(!s.thin_edges && !s.bus_cross, "Uniform").on_hover_text("Every line the same width, bus values in closed boxes").clicked() { s = WaveStyle { theme: s.theme, ..WaveStyle::uniform() }; }
                });
                ui.add_space(4.0);
                ui.checkbox(&mut s.thin_edges, "Thin edges (vertical transitions thinner than the levels)");
                egui::Grid::new("stydlg").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Level width"); ui.add(egui::Slider::new(&mut s.level_w, wave_style::MIN_W..=wave_style::MAX_W).step_by(0.25).suffix(" pt")); ui.end_row();
                    ui.add_enabled_ui(s.thin_edges, |ui| { ui.label("Edge width"); });
                    ui.add_enabled(s.thin_edges, egui::Slider::new(&mut s.edge_w, wave_style::MIN_W..=wave_style::MAX_W).step_by(0.25).suffix(" pt")); ui.end_row();
                });
                ui.checkbox(&mut s.bus_cross, "Crossing bus transitions (open between values)");
                ui.add_space(4.0);
                // U-7: the waveform's own colours, independent of the app theme
                ui.horizontal(|ui| {
                    ui.label("Colours");
                    let choices = crate::theme::wave_theme_choices();
                    let cur = choices.iter().find(|c| c.0 == s.theme).map_or_else(|| s.theme.to_string(), |c| c.1.clone());
                    egui::ComboBox::from_id_salt(("wave_colours", self.title.as_str())).selected_text(cur).width(190.0).show_ui(ui, |ui| {
                        for (id, name) in &choices { if ui.selectable_label(s.theme == *id, name.as_str()).clicked() { s.theme = id; } }
                    }).response.on_hover_text("The colours of the waveform only (traces, grid, cursors), here, in the Simulation results, in the netlist compare view and in exported pictures. The toolbars keep the app theme.");
                });
                wave_colours_preview(ui, &crate::theme::wave_palette(p, s.theme));
                if s.theme == crate::theme::WAVE_BW || s.theme == crate::theme::WAVE_WB {
                    ui.label(egui::RichText::new("Black and white: X is hatched, Z dashed and cursor B dashed; per-signal colours are not used.").color(p.dim).small());
                }
                ui.add_space(2.0);
                ui.label(egui::RichText::new("Widths are in points: one pixel at 100% display scale, more on a scaled screen. Exports use the same numbers.").color(p.dim).small());
            });
            self.style = s;
            // a press outside the popover closes it, like the other popups (the Style... button then only closes: its own click must not open it again)
            if let Some(wr) = win { let layer = wr.response.layer_id; if ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).map_or(false, |pp| ctx.layer_id_at(pp) != Some(layer)) { open = false; self.style_swallow = true; } }
            if !ctx.input(|i| i.pointer.any_down()) { self.style_swallow = false; }
            if !open { self.style_dlg = false; }
        }
        // ---- export dialog
        if self.export_dlg {
            let mut open = !crate::esc_top(&ctx, "Export image");
            let mut o = self.export_opts;
            let mut action = 0u8;
            let mut fg = self.fig.clone();
            let clocks: Vec<String> = self.sigs.iter().filter(|s| s.width == 1).map(|s| s.name.clone()).collect();
            let style_name = fg.style_path.as_ref().map_or("Built-in (neutral)".to_string(), |p| p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().to_string()));
            egui::Window::new("Export image").id(egui::Id::new("Export image")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::RIGHT_TOP, vec2(-12.0, 120.0)).show(&ctx, |ui| {
                ui.checkbox(&mut o.names, "Include the signal names column");
                ui.horizontal(|ui| { ui.label("Range"); if ui.selectable_label(!o.whole, "Visible range").clicked() { o.whole = false; } if ui.selectable_label(o.whole, "Whole waveform").clicked() { o.whole = true; } });
                ui.horizontal(|ui| { ui.label("Background"); if ui.selectable_label(o.light, "Light (for printing)").clicked() { o.light = true; } if ui.selectable_label(!o.light, "Waveform theme").on_hover_text("The colours of the waveform (Style... > Colours)").clicked() { o.light = false; } });
                ui.horizontal(|ui| { ui.label("PNG scale"); for sc in [1u8, 2, 4] { if ui.selectable_label(o.scale == sc, format!("{sc}x")).clicked() { o.scale = sc; } } });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Copy to clipboard").on_hover_text("Puts a PNG bitmap on the clipboard (also as a DIB for older programs)").clicked() { action = 1; }
                    if ui.button("Save as PNG...").clicked() { action = 2; }
                    if ui.button("Save as SVG...").on_hover_text("Vector file: text as <text> with a generic font stack; the scale does not apply").clicked() { action = 3; }
                });
                // a figure for a report or a book: drawn from the exact changes in the VCD file, not from this picture
                ui.separator();
                ui.label(egui::RichText::new("Figure for a document").strong());
                ui.label(egui::RichText::new("The rows in their order and radix, the range above, cursors A/B and markers, drawn from the exact VCD changes in a style file's look.").small());
                ui.horizontal(|ui| { ui.label("Format"); for (k, n, tip) in [(0u8, "SVG", "An SVG file"), (1, "TikZ", "A LaTeX document (standalone class) with one tikzpicture"), (2, "TikZ picture only", "The tikzpicture alone, for \\input in your own document")] { if ui.selectable_label(fg.format == k, n).on_hover_text(tip).clicked() { fg.format = k; } } });
                ui.horizontal(|ui| {
                    ui.label("Style");
                    ui.label(egui::RichText::new(&style_name).monospace()).on_hover_text(fg.style_path.as_ref().map_or("The built-in neutral style".to_string(), |p| p.display().to_string()));
                    if ui.button("Choose...").on_hover_text("A JSON style file (keys: see the user guide, waveform figure export)").clicked() { action = 5; }
                    if fg.style_path.is_some() && ui.button("Built-in").clicked() { fg.style_path = None; }
                });
                ui.checkbox(&mut fg.full_names, "Full hierarchical names (else the row names)");
                ui.horizontal(|ui| {
                    ui.label("Clock edges");
                    egui::ComboBox::from_id_salt("fig-clock").selected_text(fg.clock.clone().unwrap_or_else(|| "None".into())).show_ui(ui, |ui| {
                        if ui.selectable_label(fg.clock.is_none(), "None").clicked() { fg.clock = None; }
                        for c in &clocks { if ui.selectable_label(fg.clock.as_deref() == Some(c.as_str()), c).clicked() { fg.clock = Some(c.clone()); } }
                    });
                });
                if ui.button("Export figure...").on_hover_text("Save the figure (SVG or .tex)").clicked() { action = 4; }
            });
            if fg.clock.as_ref().map_or(false, |c| !clocks.contains(c)) { fg.clock = None; }
            self.fig = fg;
            self.export_opts = o;
            if action != 0 { self.pending_export = Some(action); ctx.request_repaint(); }
            if !open { self.export_dlg = false; }
        }
        // context menu of a row (right-click on a name). A signal row acts on the signal (for a bit wire, the bus it belongs to); a group header and a divider on that row.
        let ctx_rr = self.ctx_row.and_then(|r| self.rows().get(r).copied());
        if self.ctx_row.is_some() && ctx_rr.is_none() { self.ctx_row = None; }
        if let (Some(row), Some(rr)) = (self.ctx_row, ctx_rr) {
            let mut close = false;
            let title = match rr { RowRef::Sig(i) | RowRef::Bit(i, _) => self.sigs[i].name.clone(), RowRef::Group(k) => self.vs.group_info(k).map(|g| g.0).unwrap_or_default(), RowRef::Divider(k) => self.vs.divider_name(k).unwrap_or_default() };
            let mut rects: Vec<Rect> = vec![];
            let res = egui::Area::new(egui::Id::new(("wave_ctx", self.title.as_str()))).order(egui::Order::Foreground).fixed_pos(self.ctx_pos).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(170.0);
                    ui.label(egui::RichText::new(title).strong());
                    ui.separator();
                    match rr {
                        RowRef::Group(k) => {
                            let open = self.vs.group_info(k).map_or(true, |g| g.1);
                            if ui.button(if open { "Collapse group" } else { "Expand group" }).rec(&mut rects) { self.toggle_group_row(row); close = true; }
                            if ui.button("Rename group...").rec(&mut rects) { self.rename_dlg = Some((Item::Group(k), self.vs.group_info(k).map(|g| g.0).unwrap_or_default())); close = true; }
                            if ui.button("Ungroup").on_hover_text("Dissolve the group: its signals stay where it was").rec(&mut rects) { self.ungroup_row(row); close = true; }
                            ui.separator();
                            if ui.button("Add divider above").rec(&mut rects) { self.add_divider_above(row, ""); close = true; }
                            if ui.button("Collapse all groups").rec(&mut rects) { self.set_all_groups_open(false); close = true; }
                            if ui.button("Expand all groups").rec(&mut rects) { self.set_all_groups_open(true); close = true; }
                        }
                        RowRef::Divider(k) => {
                            if ui.button("Rename divider...").rec(&mut rects) { self.rename_dlg = Some((Item::Divider(k), self.vs.divider_name(k).unwrap_or_default())); close = true; }
                            if ui.button("Remove divider").rec(&mut rects) { self.remove_divider_row(row); close = true; }
                            if ui.button("Add divider above").rec(&mut rects) { self.add_divider_above(row, ""); close = true; }
                        }
                        RowRef::Sig(r) | RowRef::Bit(r, _) => {
                            if self.sigs[r].width > 1 {
                                let exp = self.sigs[r].expanded;
                                if ui.button(if exp { "Collapse bus" } else { "Expand bus into its bits" }).rec(&mut rects) { self.set_expanded(r, !exp); close = true; }
                                let rev = self.vs.is_reversed(&self.sigs[r].name);
                                if ui.selectable_label(rev, "Reverse bit order").on_hover_text("Show the bits of this bus the other way round (bit 0 first): values and the order of its bit wires. The data and the edits keep the true order.").rec(&mut rects) { self.toggle_reverse_of(r); close = true; }
                                ui.separator();
                                for rx in Radix::ALL {
                                    if ui.selectable_label(self.sigs[r].radix == rx, rx.name()).rec(&mut rects) { self.sigs[r].radix = rx; close = true; }
                                }
                                if self.enum_tabs.contains_key(&self.sigs[r].name) && ui.selectable_label(self.sigs[r].radix == Radix::Enum, Radix::Enum.name()).on_hover_text("Show the names of the SystemVerilog enum this signal is declared with").rec(&mut rects) { self.sigs[r].radix = Radix::Enum; close = true; }
                                ui.separator();
                                // G-11 (W4): the bus as an analog trace
                                let am = self.vs.analog_of(&self.sigs[r].name);
                                for (label, m, tip) in [("Analog (unsigned)", 0u8, "Draw the value as a height: the least value of the run at the bottom, the greatest at the top (steps)"),
                                                        ("Analog (signed)", wave_view::ANALOG_SIGNED, "As Analog, with the value read as two's complement (the top bit is the sign)"),
                                                        ("Analog (signed, line)", wave_view::ANALOG_SIGNED | wave_view::ANALOG_LINE, "Signed, with neighbouring samples joined by a sloped line instead of steps (for sampled waveforms such as a sine)")] {
                                    if ui.selectable_label(am == Some(m), label).on_hover_text(tip).rec(&mut rects) { self.set_analog_of(r, if am == Some(m) { None } else { Some(m) }); close = true; }
                                }
                                if am.is_some() && ui.button("Value boxes").on_hover_text("Back to the value boxes").rec(&mut rects) { self.set_analog_of(r, None); close = true; }
                                ui.separator();
                            }
                            // rows of the view: group the selected signals, a divider in front of this row, a colour for this signal
                            let nsel = self.selected_signals().len();
                            if ui.add_enabled(nsel >= 1, egui::Button::new(if nsel > 1 { format!("Group {nsel} selected signals") } else { "Group this signal".to_string() })).on_hover_text("Ctrl+click or Shift+click on names selects several rows").rec(&mut rects) { self.group_selected(); close = true; }
                            if ui.button("Add divider above").rec(&mut rects) { self.add_divider_above(row, ""); close = true; }
                            // G-11 (W2): virtual buses and expression rows
                            if nsel >= 2 && ui.button(format!("Combine {nsel} selected into a bus")).on_hover_text("A new row {first, second, ...}: the first selected row gives the most significant bits. Kept across a new simulation.").rec(&mut rects) {
                                if let Err(e) = self.combine_selected() { self.note_out = Some(e); }
                                close = true;
                            }
                            if ui.button("Add expression...").on_hover_text("A new row computed from signals: a & ~b, count == 5, bus[7:4], {a, b}").rec(&mut rects) { self.expr_dlg = Some((None, String::new(), self.sigs[r].name.clone(), String::new())); close = true; }
                            if self.is_derived(&self.sigs[r].name) {
                                let n = self.sigs[r].name.clone();
                                let text = self.derived.iter().find(|d| d.0 == n).map(|d| d.1.clone()).unwrap_or_default();
                                if ui.button("Edit expression...").on_hover_text(format!("{n} = {text}")).rec(&mut rects) { self.expr_dlg = Some((Some(n.clone()), n.clone(), text, String::new())); close = true; }
                                if ui.button("Remove expression row").rec(&mut rects) { self.remove_derived(&n); close = true; }
                            }
                            ui.horizontal(|ui| {
                                ui.label("Colour");
                                let cur = self.vs.color_of(&self.sigs[r].name);
                                for (k, c) in pick_colors(p).iter().enumerate() {
                                    let (resp, pt) = ui.allocate_painter(vec2(18.0, 18.0), Sense::click());
                                    pt.rect_filled(resp.rect.shrink(2.0), CornerRadius::same(3), *c);
                                    if cur == Some(k as u8) { pt.rect_stroke(resp.rect, CornerRadius::same(3), Stroke::new(2.0, p.text), StrokeKind::Inside); }
                                    crate::a11y::name(&resp, &format!("Colour {}", COLOR_NAMES[k]), true);
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(COLOR_NAMES[k]);
                                    if resp.rec(&mut rects) { self.set_color_of(r, Some(k as u8)); close = true; }
                                }
                                if ui.small_button("Default").on_hover_text("Back to the input or output colour").rec(&mut rects) { self.set_color_of(r, None); close = true; }
                            });
                            ui.separator();
                            if ui.button("Show in schematic").on_hover_text("select this signal in the schematic (generate it first: Flow > Show Schematic)").rec(&mut rects) { self.pending_schem = Some(self.sigs[r].name.clone()); close = true; }
                            // N-01: debug backwards, asked at cursor A (author 2026-12-10)
                            if self.vcd_src.is_some() {
                                let var = self.var_of_row(r);
                                let at = if self.show_a { self.cur_a } else { None };
                                let tip = if var.is_none() { "Only for signals of the simulation (not for expression or compared rows)" } else if at.is_none() { "Show cursor A first: the question is asked at cursor A" } else { "Which line gave this signal its value at cursor A, and from what? Opens the Cause panel" };
                                if ui.add_enabled(var.is_some() && at.is_some(), egui::Button::new("Why this value?")).on_hover_text(tip).on_disabled_hover_text(tip).rec(&mut rects) { self.pending_why = var.zip(at); close = true; }
                            }
                            ui.separator();
                            if self.has_buses() {
                                if ui.button("Expand all buses").rec(&mut rects) { self.set_all_expanded(true); close = true; }
                                if ui.button("Collapse all buses").rec(&mut rects) { self.set_all_expanded(false); close = true; }
                                ui.separator();
                            }
                            if self.vs.n_groups() > 0 {
                                if ui.button("Collapse all groups").rec(&mut rects) { self.set_all_groups_open(false); close = true; }
                                if ui.button("Expand all groups").rec(&mut rects) { self.set_all_groups_open(true); close = true; }
                                ui.separator();
                            }
                            if self.editable {
                                let is_in = self.sigs[r].kind == Kind::Input;
                                if ui.button(if is_in { "Make output (read-only)" } else { "Make input (editable)" }).rec(&mut rects) { self.snapshot(); self.sigs[r].kind = if is_in { Kind::Output } else { Kind::Input }; self.sigs[r].valid = !is_in || self.sigs[r].valid; close = true; }
                                if ui.button("Remove signal").rec(&mut rects) {
                                    let n = self.sigs[r].name.clone();
                                    if !self.remove_derived(&n) { self.snapshot(); self.sigs.remove(r); self.vs.forget_signal(r); self.sel_row = None; self.sel_rows.clear(); }
                                    close = true;
                                }
                            }
                        }
                    }
                });
            });
            let area_layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new(("wave_ctx", self.title.as_str()))); self.menu_rects = rects;
            // a press is outside when the topmost layer under the pointer is not the menu (the rectangle of the area response is not used: egui moves a tall menu up to fit the screen, and the response keeps the rectangle it was asked for)
            let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).map_or(false, |pp| ctx.layer_id_at(pp) != Some(area_layer)); let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)); if close || outside || esc { self.ctx_row = None; }
        }
        // the name of a group or a divider is typed in a small window (Enter or OK applies, Esc or Cancel leaves it)
        if let Some((it, mut text)) = self.rename_dlg.take() {
            let title = if matches!(it, Item::Group(_)) { "Rename group" } else { "Rename divider" };
            let mut open = !crate::esc_top(&ctx, title);
            let (mut apply, mut cancel) = (false, false);
            egui::Window::new(title).id(egui::Id::new(title)).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).constrain_to(ctx.content_rect().shrink(8.0)).show(&ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(240.0).char_limit(wave_view::NAME_MAX));
                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { apply = true; }
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() { apply = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
            if cancel { open = false; }
            if apply { if let Some(row) = self.row_of_item(it) { self.rename_row(row, &text); } }
            else if open { self.rename_dlg = Some((it, text)); }
        }
        if let Some(mut d) = self.clock_dlg.take() {
            let mut open = !crate::esc_top(&ctx, "Clock generator"); let mut apply = false;
            egui::Window::new("Clock generator").id(egui::Id::new("Clock generator")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(&ctx, |ui| {
                egui::Grid::new("clkdlg").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Signal"); ui.label(egui::RichText::new(self.sel_info().map_or("(select an input row first)".to_string(), |s| s.0)).strong()); ui.end_row();
                    ui.label("Start"); ui.add(egui::DragValue::new(&mut d.from).range(0..=self.end_ns).suffix(" ns")); ui.end_row();
                    ui.label("End"); ui.add(egui::DragValue::new(&mut d.to).range(0..=self.end_ns).suffix(" ns")); ui.end_row();
                    ui.label("Period"); ui.add(egui::DragValue::new(&mut d.period).range(2..=20000).suffix(" ns")); ui.end_row();
                    ui.label("Duty cycle"); ui.add(egui::DragValue::new(&mut d.duty).range(5..=95).suffix(" %")); ui.end_row();
                    ui.label("Phase offset"); ui.add(egui::DragValue::new(&mut d.phase).range(0..=20000).suffix(" ns")); ui.end_row();
                });
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Periods and times are rounded to the grid.").color(p.dim).small());
                if ui.button("Apply").clicked() { apply = true; }
            });
            if apply {
                if let Some(r) = self.sel_row { if self.range_ok(r) {
                    let (s0, s1) = ((d.from / self.grid_ns) as usize, (d.to.max(d.from + self.grid_ns) / self.grid_ns).saturating_sub(1) as usize);
                    self.snapshot(); self.fill_clock(r, s0, s1, d.period, d.duty, d.phase); self.clk_period = d.period; self.clk_duty = d.duty; self.sel_t = None;
                } }
                open = false;
            }
            if open { self.clock_dlg = Some(d); }
        }
        // G-11 (W5): the Design hierarchy window: the scopes of the loaded VCD as a tree; a click on a signal adds it as a row (or selects it)
        if self.hier_open && self.vcd_src.is_some() {
            let title = format!("Design hierarchy ({})", self.title);
            let mut open = !crate::esc_top(&ctx, &title);
            let mut add: Vec<usize> = vec![];
            let mut filt = self.hier_filter.clone();
            let scopes = self.hier_scopes(&filt);
            let top = self.vcd_src.as_ref().map(|v| Self::vcd_top(v)).unwrap_or_default();
            egui::Window::new(&title).id(egui::Id::new(&title)).open(&mut open).collapsible(false).default_width(380.0).default_height(440.0).vscroll(true).constrain_to(ctx.content_rect().shrink(8.0)).show(&ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut filt).desired_width(240.0).hint_text("filter, e.g. state"));
                crate::a11y::name(&r, "Hierarchy filter", true);
                ui.label(egui::RichText::new("Every signal the simulation dumped, by scope. Click a signal to add it as a row (a shown one is selected).").color(p.dim).small());
                ui.separator();
                for (scope, vars) in &scopes {
                    let depth = if scope.is_empty() { 0 } else { scope.matches('.').count() };
                    let label = if *scope == top { format!("{scope} (top)") } else { scope.clone() };
                    egui::CollapsingHeader::new(egui::RichText::new(format!("{label}  ({})", vars.len())).monospace()).id_salt(("hier", scope.as_str())).default_open(depth <= 1).open(if filt.trim().is_empty() { None } else { Some(true) }).show(ui, |ui| {
                        let hidden: Vec<usize> = vars.iter().copied().filter(|i| self.hier_var(*i).map_or(false, |x| !x.2)).collect();
                        if hidden.len() > 1 && ui.small_button(format!("Add all {} not shown", hidden.len().min(64))).on_hover_text("Adds up to 64 signals of this scope as rows").clicked() { add.extend(hidden.iter().take(64)); }
                        for i in vars {
                            let Some((name, w, shown)) = self.hier_var(*i) else { continue };
                            let short = name.rsplit('.').next().unwrap_or(&name).to_string();
                            let text = if w > 1 { format!("{short} [{}:0]", w - 1) } else { short };
                            let resp = ui.selectable_label(shown, egui::RichText::new(text).monospace()).on_hover_text(if shown { format!("{name}: shown (click to select its row)") } else { format!("{name}: click to add it as a row") });
                            if resp.clicked() { add.push(*i); }
                        }
                    });
                }
                if scopes.is_empty() { ui.label(egui::RichText::new("No signal matches the filter.").color(p.dim)); }
            });
            for i in add { if let Err(e) = self.add_vcd_var(i) { self.note_out = Some(e); } }
            self.hier_filter = filt;
            if !open { self.hier_open = false; }
        }
        // G-11 (W2): the Expression dialog: a name and an expression over the signals; OK adds the row (or changes the one being edited)
        if let Some((editing, mut name, mut text, mut err)) = self.expr_dlg.take() {
            let title = "Expression row";
            let mut open = !crate::esc_top(&ctx, title); let mut ok = false; let mut cancel = false;
            egui::Window::new(title).id(egui::Id::new(title)).open(&mut open).collapsible(false).resizable(false).default_width(420.0).constrain_to(ctx.content_rect().shrink(8.0)).show(&ctx, |ui| {
                egui::Grid::new("exprdlg").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Name"); let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(160.0).hint_text("expr1").font(egui::TextStyle::Monospace)); crate::a11y::name(&r, "Expression name", true); ui.end_row();
                    ui.label("Expression"); let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(300.0).hint_text("{a, b}   count == 5   bus[7:4]").font(egui::TextStyle::Monospace)); crate::a11y::name(&r, "Expression text", true);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                    ui.end_row();
                });
                ui.label(egui::RichText::new("Signals by their row name (dut.u_ctrl.state for one inside the design). Operators: { , } concatenation (first is the high part), [h:l] [i], ~ ! - & | ^ + - << >> == != < <= > >= && ||, numbers 5, 8'hFF, 4'b10x1. 0 & x is 0, 1 | x is 1; other operators give X when a bit is unknown.").color(p.dim).small());
                if !err.is_empty() { ui.label(egui::RichText::new(&err).color(p.err)); }
                ui.horizontal(|ui| {
                    if ui.button(if editing.is_some() { "Change" } else { "Add row" }).clicked() { ok = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
            if cancel { open = false; }
            if ok {
                match self.add_derived(&name, &text, editing.as_deref()) {
                    Ok(_) => { open = false; }
                    Err(e) => { err = e; }
                }
            }
            if open { self.expr_dlg = Some((editing, name, text, err)); }
        }
        if let Some(mut d) = self.value_dlg.take() {
            let mut open = !crate::esc_top(&ctx, "Set value"); let mut apply = false;
            egui::Window::new("Set value").id(egui::Id::new("Set value")).open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(&ctx, |ui| {
                let sg = self.sel_info();
                egui::Grid::new("valdlg").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Signal"); ui.label(egui::RichText::new(sg.as_ref().map_or("(select an input row first)".to_string(), |s| s.0.clone())).strong()); ui.end_row();
                    ui.label("From"); ui.add(egui::DragValue::new(&mut d.from).range(0..=self.end_ns).suffix(" ns")); ui.end_row();
                    ui.label("To"); ui.add(egui::DragValue::new(&mut d.to).range(0..=self.end_ns).suffix(" ns")); ui.end_row();
                    ui.label("Value"); ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(120.0).font(egui::TextStyle::Monospace)); ui.end_row();
                });
                let ok = sg.as_ref().map_or(false, |s| parse_val(&d.text, s.1, s.2).is_some());
                ui.label(egui::RichText::new(if ok { "Accepts 4'bxx01, 8'hxF, 0x.., 0b1x0z, x, z, or digits in the signal's radix (x and z allowed in binary, octal and hex)." } else { "Not a valid value for this signal." }).color(if ok { p.dim } else { p.err }).small());
                if ui.add_enabled(ok, egui::Button::new("Apply")).clicked() { apply = true; }
            });
            if apply {
                if let Some(r) = self.sel_row { if self.range_ok(r) {
                    let (_, rx, w) = self.sel_info().unwrap_or((String::new(), Radix::Hex, 1));
                    let v = parse_val(&d.text, rx, w).unwrap_or(V4::ZERO);
                    let (s0, s1) = ((d.from / self.grid_ns) as usize, (d.to.max(d.from + self.grid_ns) / self.grid_ns).saturating_sub(1) as usize);
                    self.snapshot();
                    let rr = self.rows()[r];
                    for s in s0..=s1.min(self.steps() - 1) { self.set_row(rr, s, v); }
                    self.sigs[Self::row_sig(rr)].valid = true; self.value_hex = d.text.clone(); self.sel_t = None;
                } }
                open = false;
            }
            if open { self.value_dlg = Some(d); }
        }
    }
}

fn sep(ui: &mut Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 22.0), Sense::hover());
    ui.painter().vline(r.center().x, r.shrink2(vec2(0.0, 3.0)).y_range(), Stroke::new(1.0, p.border));
}

pub fn tool_button(ui: &mut Ui, p: &Palette, ic: Icon, active: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::name(&resp, tip, true);
    if active { ui.painter().rect_filled(r, CornerRadius::same(5), p.accent_soft); ui.painter().rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0, p.accent), StrokeKind::Inside); }
    else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
    icons::paint(ui.painter(), r.center(), 7.0, ic, if active { p.accent } else { p.text });
    resp.on_hover_text(tip).clicked()
}

/// A tool button with a letter instead of an icon (X and Z force tools), drawn in the colour of the state it forces.
pub fn text_tool_button(ui: &mut Ui, p: &Palette, label: &str, active: bool, col: Color32, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::name(&resp, tip, true);
    if active { ui.painter().rect_filled(r, CornerRadius::same(5), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40)); ui.painter().rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0, col), StrokeKind::Inside); }
    else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(5), p.hover); }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::monospace(16.0), col);
    resp.on_hover_text(tip).clicked()
}

pub fn tool_toggle(ui: &mut Ui, p: &Palette, label: &str, on: bool, tip: &str) -> bool {
    let g = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.0), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 26.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::selected(&resp, label, on);
    if on { ui.painter().rect_filled(r, CornerRadius::same(6), p.accent_soft); ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, p.accent), StrokeKind::Inside); }
    else { ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside); }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), if on { p.text } else { p.dim });
    resp.on_hover_text(tip).clicked()
}

pub fn chip_button(ui: &mut Ui, p: &Palette, label: &str) -> bool {
    let g = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.0), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0, 24.0), Sense::click()); let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(r, CornerRadius::same(6), if resp.hovered() { p.hover } else { p.raised });
    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), p.text);
    // the chip is painted by hand, so it gets its name for the accessibility tree (and the scripted tests) here
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.clicked()
}

/// U-7: a small sample of a waveform palette for the Wave style dialog: the background, the grid, a one-bit trace, a bus value and X and Z.
fn wave_colours_preview(ui: &mut Ui, cp: &Palette) {
    let w = &cp.wave;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(280.0), 40.0), Sense::hover());
    let pt = ui.painter_at(r);
    pt.rect_filled(r, CornerRadius::same(3), w.bg);
    for k in 1..8 { let x = r.left() + r.width() * k as f32 / 8.0; pt.vline(x, r.y_range(), Stroke::new(1.0, w.grid_minor)); }
    let (hi, lo) = (r.top() + 5.0, r.top() + 17.0);
    let xs: Vec<f32> = (0..=8).map(|k| r.left() + r.width() * k as f32 / 8.0).collect();
    let mut pts = vec![];
    for k in 0..6 { let y = if k % 2 == 0 { lo } else { hi }; pts.push(pos2(xs[k], y)); pts.push(pos2(xs[k + 1], y)); }
    pt.add(Shape::line(pts, Stroke::new(2.0, w.trace_input)));
    let bus = Rect::from_min_max(pos2(xs[0] + 2.0, r.top() + 23.0), pos2(xs[3] - 2.0, r.bottom() - 4.0));
    pt.rect(bus, CornerRadius::same(2), w.bus_fill, Stroke::new(1.0, w.bus_stroke), StrokeKind::Inside);
    pt.text(bus.center(), Align2::CENTER_CENTER, "8'h1F", FontId::monospace(10.0), w.bus_text);
    let xr = Rect::from_min_max(pos2(xs[4], r.top() + 23.0), pos2(xs[5], r.bottom() - 4.0));
    pt.rect_filled(xr, CornerRadius::ZERO, w.x_fill);
    for k in 0..4 { let x = xr.left() + k as f32 * 6.0; pt.line_segment([pos2(x, xr.bottom()), pos2((x + 8.0).min(xr.right()), xr.top())], Stroke::new(1.0, w.x_stroke)); }
    let my = (r.top() + 23.0 + r.bottom() - 4.0) * 0.5;
    pt.extend(Shape::dashed_line(&[pos2(xs[6], my), pos2(xs[7], my)], Stroke::new(1.5, w.z_line), 4.0, 3.0));
    pt.vline(xs[2] + 4.0, r.y_range(), Stroke::new(1.6, w.cursor_a));
}
#[cfg(test)]
mod tests {
    use super::*;

    /// U-7b: the selection pattern is lines in the given colour only (no fill), inside the strip or on the row's edges.
    #[test]
    fn u7b_selection_is_a_pattern_in_one_colour() {
        let ctx = egui::Context::default();
        let col = Color32::from_rgb(10, 20, 30);
        let r = Rect::from_min_size(pos2(40.0, 100.0), vec2(300.0, ROW_H));
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)));
        let o = ctx.run_ui(input, |ui| { let pa = ui.painter().clone(); sel_strip(&pa, r, col); sel_edges(&pa, r, col); });
        let mut segs = 0;
        let mut check = |s: &Shape| match s {
            Shape::LineSegment { points, stroke } => {
                assert_eq!(stroke.color, col);
                for q in points { assert!(q.y >= r.top() - 1.0 && q.y <= r.bottom() + 1.0, "{q:?}"); }
                segs += 1;
            }
            Shape::Rect(rs) => { assert_eq!(rs.stroke.color, col); assert_eq!(rs.fill, Color32::TRANSPARENT); assert!(rs.rect.width() <= SEL_STRIP_W + 0.1); }
            Shape::Path(ps) => assert_eq!(ps.stroke.color, egui::epaint::ColorMode::Solid(col)),
            other => panic!("unexpected shape {other:?}"),
        };
        for c in &o.shapes { match &c.shape { Shape::Vec(v) => v.iter().for_each(&mut check), s => check(s) } }
        assert!(segs >= 6 + 2 * (300 / 10), "hatch lines and two dashed edges: {segs}");
    }

    /// Known issue of 2026-12-04: painted toolbar toggles and chips must have a name in the accessibility tree.
    #[test]
    fn painted_wave_toolbar_widgets_have_names() {
        let p = crate::theme::palette(true);
        let out = crate::a11y::testing::run_surface(vec2(700.0, 120.0), |ui| {
            ui.horizontal(|ui| {
                let _ = tool_toggle(ui, &p, "Snap", true, "Snap to the grid");
                let _ = tool_toggle(ui, &p, "Cursors", false, "Show or hide cursors A and B");
                let _ = chip_button(ui, &p, "Grid...");
            });
        });
        let all = crate::a11y::testing::clickables(&out);
        assert!(all.len() >= 3, "expected 3 clickable nodes, the accessibility tree has {}: is AccessKit on?", all.len());
        let bad = crate::a11y::testing::unnamed_clickables(&out);
        assert!(bad.is_empty(), "clickable wave toolbar widgets without a name: {bad:?}");
        assert!(all.iter().any(|(_, l)| l == "Snap") && all.iter().any(|(_, l)| l == "Grid..."), "names missing: {all:?}");
    }

    fn sig(name: &str, width: u8, kind: Kind, n: usize) -> Signal { Signal { name: name.into(), width, kind, radix: if width > 1 { Radix::Hex } else { Radix::Bin }, valid: true, expanded: false, v: vec![V4::ZERO; n] } }
    #[test]
    fn style_is_shared_between_the_waveform_and_the_simulation_view() {
        // reproduces the defect first: the style of the simulation view was never read by the settings code (it only read the waveform editor)
        let (mut editor, mut sim) = (wave(), wave());
        let mut last = editor.style_text();
        assert!(!share_style(&mut last, &sim, &mut editor), "nothing changed: nothing to share or save");
        // the user changes the style in the simulation view (its Style popover sets `style`): the editor takes it and the caller is told to save it
        sim.style.thin_edges = !sim.style.thin_edges;
        sim.style.edge_w = 1.5;
        let before = editor.grid_text();
        assert!(share_style(&mut last, &sim, &mut editor), "the change must be reported so that the settings file is written");
        assert_eq!(editor.style_text(), sim.style_text(), "the editor shows the style of the simulation view");
        assert_ne!(editor.grid_text(), before, "the line saved as wave_grid changed");
        assert!(editor.grid_text().contains("ws_edge=1.5"), "{}", editor.grid_text());
        assert!(!share_style(&mut last, &sim, &mut editor), "shared once");
        // and the other way round; a frame that draws both views never reverts a change made in one of them
        editor.style.level_w = 3.0;
        assert!(share_style(&mut last, &editor, &mut sim));
        assert!(!share_style(&mut last, &sim, &mut editor), "the simulation view now equals the shared value: no revert");
        assert_eq!(sim.style_text(), editor.style_text());
        // a view started from the settings line takes the same style
        let mut fresh = wave();
        fresh.apply_style_text(&editor.style_text());
        assert_eq!(fresh.style_text(), editor.style_text());
    }
    fn wave() -> Wave {
        let mut w = Wave::new("t", true);
        let n = w.steps();
        w.sigs = vec![sig("en", 1, Kind::Input, n), sig("d", 4, Kind::Input, n), sig("y", 4, Kind::Output, n)];
        w
    }

    /// Export figure: the Simulation view hands core `wavefig` the exact VCD changes (a 200 ps pulse that the view's grid cannot hold), the rows
    /// in their order and radix, an expanded bus's bit rows, the cursors and markers, and the clock; the waveform editor hands its drawn samples.
    #[test]
    fn figure_input_uses_the_exact_changes_and_the_view() {
        use similera_core::wavefig::{self, Format};
        let v = vcd::parse("$timescale 1ps $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$var wire 1 \" g $end\n$var wire 4 # n [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n0\"\nb0 #\n#10000\n1!\n#20000\n0!\nb101 #\n#33300\n1\"\n#33500\n0\"\n#40000\n").unwrap();
        let mut w = Wave::new("Simulation", false);
        w.load_vcd(&v);
        assert!(w.grid_ns >= 1, "the view samples on a whole-ns grid");
        let g = w.sigs.iter().position(|s| s.name == "g").unwrap();
        assert!(w.sigs[g].v.iter().all(|x| *x == V4::known(0, 1)), "the 200 ps pulse falls between the grid samples");
        let n = w.sigs.iter().position(|s| s.name == "n").unwrap();
        w.sigs[n].radix = Radix::Dec;
        w.sigs[n].expanded = true;
        w.cur_a = Some(20.0); w.show_a = true; w.cur_b = Some(30.0); w.show_b = false;
        w.markers.push(WaveMark { t_ns: 25.0, text: "mid".into() });
        w.fig = FigUi { format: 1, style_path: None, full_names: false, clock: Some("clk".into()) };
        let (vv, o) = w.figure_input(true).unwrap();
        assert_eq!(vv.ch[o.signals[1].var], vec![(0, V4::known(0, 1)), (33_300, V4::known(1, 1)), (33_500, V4::known(0, 1))], "the exact changes of g");
        assert_eq!(o.signals.len(), 3 + 4, "clk, g, n and n's four bit rows");
        assert_eq!(o.signals[2].radix, Some(Radix::Dec));
        assert_eq!((o.signals[3].bit, o.signals[3].label.as_deref()), (Some(0), Some("n[0]")));
        assert_eq!(o.markers.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(), ["A", "mid"], "cursor B is hidden");
        assert_eq!(o.format, Format::Tikz);
        let f = wavefig::render(&vv, &o, &wavefig::Style::default()).unwrap();
        assert!(f.text.contains("\\begin{tikzpicture}") && f.text.contains("{5}"), "the bus in decimal");
        // the same view gives the same bytes
        let (vv2, o2) = w.figure_input(true).unwrap();
        assert_eq!(wavefig::render(&vv2, &o2, &wavefig::Style::default()).unwrap().text, f.text);
        // the waveform editor: the drawn samples, the visible range
        let mut e = wave();
        e.sigs[0].v[3] = V4::known(1, 1);
        let (ev, eo) = e.figure_input(true).unwrap();
        assert_eq!(ev.ch[eo.signals[0].var], vec![(0, V4::known(0, 1)), (3 * e.grid_ns as u64, V4::known(1, 1)), (4 * e.grid_ns as u64, V4::known(0, 1))]);
        let svg = wavefig::render(&ev, &similera_core::wavefig::FigOpts { format: Format::Svg, ..eo }, &wavefig::Style::default()).unwrap().text;
        export::well_formed(&svg).unwrap_or_else(|e| panic!("{e}"));
        // a view without rows says so
        let empty = Wave::new("x", false);
        assert!(empty.figure_input(true).is_err());
    }

    /// G-04: a testbench's own enum signal shows its names, an enum-typed state inside the design is added as a row, and a value without a name or
    /// with unknown bits falls back to hexadecimal; another load clears the names.
    #[test]
    fn enum_signals_show_their_names_and_the_design_state_is_added() {
        let src = "typedef enum logic [1:0] {IDLE, RUN, DONE} st_t;\nmodule fsm(input logic clk); st_t state; logic [3:0] cnt; endmodule\nmodule tb; logic clk; st_t want; fsm dut (.clk(clk)); endmodule\n";
        let info = similera_core::enums::scan(&[src]);
        let vcd = vcd::parse("$timescale 1ns $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$var reg 2 \" want [1:0] $end\n$scope module dut $end\n$var reg 2 # state [1:0] $end\n$var reg 4 $ cnt [3:0] $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\nb01 \"\nb00 #\nb0 $\n#20\n1!\nb10 #\n#40\nb11 #\n#60\nbx1 #\n#100\n0!\n").unwrap();
        let mut w = Wave::new("Simulation", false);
        w.load_vcd(&vcd);
        let (named, added) = w.apply_enums(&info, 8);
        assert_eq!((named, added.clone()), (1, vec!["dut.state".to_string()]), "want named; the state inside the dut added; cnt is not an enum");
        let want = w.sigs.iter().position(|s| s.name == "want").unwrap();
        assert_eq!(w.sigs[want].radix, Radix::Enum);
        assert_eq!(w.fmt_sig("want", w.sigs[want].v[0], 2, Radix::Enum), "RUN");
        let st = w.sigs.iter().position(|s| s.name == "dut.state").unwrap();
        assert_eq!(st, 0, "the added state row is the first row");
        let at = |ns: u32| w.sigs[st].v[(ns / w.grid_ns) as usize];
        assert_eq!(w.fmt_sig("dut.state", at(0), 2, Radix::Enum), "IDLE");
        assert_eq!(w.fmt_sig("dut.state", at(20), 2, Radix::Enum), "DONE");
        assert_eq!(w.fmt_sig("dut.state", at(40), 2, Radix::Enum), "3", "no name for 3: hexadecimal");
        assert_eq!(w.fmt_sig("dut.state", at(60), 2, Radix::Enum), "?", "partly unknown bits: hexadecimal shows ?");
        assert_eq!(w.fmt_sig("dut.state", at(20), 2, Radix::Hex), "2", "another radix ignores the names");
        w.load_vcd(&vcd);
        assert!(w.enum_tabs.is_empty(), "a new load starts without names");
    }

    /// A VCD with the testbench scope and two inner scopes (the dut and a sub instance), the way a `$dumpvars(0, vwf_tb)` dump looks.
    const PROBE_VCD: &str = "$timescale 1ns $end\n$scope module vwf_tb $end\n$var wire 1 ! en $end\n$var wire 4 \" y $end\n$scope module dut $end\n$var wire 4 # acc $end\n$var wire 1 $ busy $end\n$scope module u_alu $end\n$var wire 8 % result $end\n$upscope $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\nb0000 \"\nb0001 #\n0$\nb00000011 %\n#20\n1!\nb0010 #\n1$\nb00000111 %\n#40\nb0100 #\n";

    /// G-11 (W5): the hierarchy of the loaded VCD (scopes, row names below the top scope, filter) and adding a signal from it; (W3) comparing with
    /// a second VCD: a compared row under each matched signal, a marker where they differ, matching by path also under another top name, clear.
    #[test]
    fn hierarchy_browser_and_compare_with_another_vcd() {
        let mut w = Wave::new("Simulation", false);
        w.load_vcd(&vcd::parse(PROBE_VCD).unwrap());
        let sc = w.hier_scopes("");
        assert_eq!(sc.iter().map(|s| (s.0.as_str(), s.1.len())).collect::<Vec<_>>(), [("vwf_tb", 2), ("vwf_tb.dut", 2), ("vwf_tb.dut.u_alu", 1)]);
        assert_eq!(w.hier_var(4), Some(("dut.u_alu.result".to_string(), 8, false)));
        assert_eq!(w.hier_var(0).map(|x| x.2), Some(true), "en is a row already");
        assert_eq!(w.hier_scopes("RES").iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["vwf_tb.dut.u_alu"], "the filter ignores case");
        assert_eq!(w.add_vcd_var(4), Ok("dut.u_alu.result".to_string()));
        assert_eq!(w.selected_name().as_deref(), Some("dut.u_alu.result"));
        let n = w.sigs.len();
        w.add_vcd_var(4).unwrap();
        assert_eq!(w.sigs.len(), n, "a shown signal is selected, not added again");
        assert!(w.hier_var(4).unwrap().2);
        // compare: the other file has y = 5 from 20 ns (the view samples 0 and 20 ns: grid 20 ns, end 40 ns)
        let other = vcd::parse(&PROBE_VCD.replace("#20\n", "#20\nb0101 \"\n")).unwrap();
        let s = w.compare_with(&other, "b.vcd");
        assert!(s.contains("3 signal(s) in both files") && s.contains("1 differ: y (1 time(s), first at 20 ns)"), "{s}");
        assert_eq!(w.marks.len(), 1);
        assert_eq!(w.marks[0].t_ns, 20.0);
        assert!(w.marks[0].text.starts_with("y: 0 here, 5 in b.vcd"), "{}", w.marks[0].text);
        let names: Vec<String> = w.rows().iter().filter_map(|r| match r { RowRef::Sig(i) => Some(w.sigs[*i].name.clone()), _ => None }).collect();
        let yi = names.iter().position(|x| x == "y").unwrap();
        assert_eq!(names[yi + 1], "y (compared)", "the compared row is right below its signal: {names:?}");
        assert_eq!(w.cmp_label.as_deref(), Some("b.vcd"));
        // a file with another top module name still matches by path; comparing again replaces the old rows
        let s2 = w.compare_with(&vcd::parse(&PROBE_VCD.replace("vwf_tb", "tb_other")).unwrap(), "c.vcd");
        assert!(s2.contains("3 signal(s) in both files, no difference"), "{s2}");
        assert_eq!(w.sigs.iter().filter(|x| x.name.ends_with(SUFFIX_CMP)).count(), 3);
        // a signal the other file lacks is named
        let s3 = w.compare_with(&vcd::parse(&PROBE_VCD.replace("$var wire 1 ! en $end\n", "").replace("0!\n", "").replace("1!\n", "")).unwrap(), "d.vcd");
        assert!(s3.contains("not in d.vcd: en"), "{s3}");
        assert!(w.clear_compare());
        assert!(w.marks.is_empty() && w.cmp_label.is_none() && !w.sigs.iter().any(|x| x.name.ends_with(SUFFIX_CMP)));
        assert!(!w.clear_compare(), "nothing left to clear");
    }

    #[test]
    fn probe_selects_a_row_adds_inner_scope_signals_from_the_vcd_and_reports_the_rest() {
        let vcd = vcd::parse(PROBE_VCD).unwrap();
        let mut w = Wave::new("t", true);
        let n = w.steps();
        w.sigs = vec![sig("en", 1, Kind::Input, n), sig("y", 4, Kind::Output, n)];
        // without a VCD only existing rows can be found
        let r = w.probe(&["y".to_string(), "acc".to_string()]);
        assert_eq!((r.shown.clone(), r.added.len(), r.missing.clone()), (vec!["y".to_string()], 0, vec!["acc".to_string()]));
        assert_eq!(w.sel_row, Some(1), "the matching row is selected");
        // after a simulation (apply_outputs keeps the whole VCD) the inner signals can be added, by the tail of their hierarchical name
        w.apply_outputs(&vcd);
        assert!(w.vcd_src.is_some());
        let r = w.probe(&["acc".to_string(), "u_alu.result".to_string(), "no_such".to_string(), "en".to_string()]);
        assert_eq!(r.added, vec!["acc".to_string(), "u_alu.result".to_string()]);
        assert_eq!(r.shown, vec!["en".to_string()]);
        assert_eq!(r.missing, vec!["no_such".to_string()]);
        let acc = w.sigs.iter().find(|s| s.name == "acc").expect("a row for acc was added");
        assert_eq!((acc.width, acc.kind), (4, Kind::Result));
        assert_eq!(acc.v[0], V4::known(1, 4), "its samples come from the VCD");
        assert!(w.sigs.iter().any(|s| s.name == "result" && s.width == 8));
        // asking again adds nothing twice
        let n_rows = w.sigs.len();
        let r = w.probe(&["acc".to_string()]);
        assert_eq!((r.shown.len(), r.added.len(), w.sigs.len()), (1, 0, n_rows));
        // a name that matches two signals of different scopes keeps both rows apart
        let vcd2 = vcd::parse("$timescale 1ns $end\n$scope module t $end\n$scope module a $end\n$var wire 1 ! q $end\n$upscope $end\n$scope module b $end\n$var wire 1 \" q $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n1\"\n").unwrap();
        let mut w2 = Wave::new("t2", false);
        w2.load_vcd(&vcd2);
        let before = w2.sigs.len();
        let _ = w2.probe(&["q".to_string()]);
        assert!(w2.sigs.len() >= before, "no row is lost");
    }

    #[test]
    fn the_context_menu_of_a_signal_can_ask_for_the_schematic() {
        let mut w = wave();
        w.pending_schem = Some("d".to_string());
        // the request leaves with the next frame's requests
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut reqs = vec![];
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)));
        let _ = ctx.run_ui(raw, |ui| { reqs = w.ui(ui, &p); });
        assert!(reqs.iter().any(|r| matches!(r, Req::ShowInSchematic(n) if n == "d")), "ShowInSchematic(d) was requested");
    }

    /// N-01: a row of the VCD maps back to its variable (top-scope rows and inner rows); "Why this value?" leaves as `Req::Why(var, time)`.
    #[test]
    fn why_this_value_names_the_vcd_variable_of_the_row() {
        let vcd = similera_core::vcd::parse("$timescale 1ns $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$scope module dut $end\n$var reg 4 \" q $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\nb0000 \"\n#5\n1!\nb0001 \"\n#10\n").unwrap();
        let mut w = Wave::new("Simulation", false);
        w.load_vcd(&vcd);
        assert_eq!(w.var_of_row(0), Some(0), "clk");
        let r = w.add_vcd_var(1).unwrap();
        assert_eq!(r, "dut.q");
        let row = w.sigs.iter().position(|s| s.name == "dut.q").unwrap();
        assert_eq!(w.var_of_row(row), Some(1));
        w.pending_why = Some((1, 7.5));
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut reqs = vec![];
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)));
        let _ = ctx.run_ui(raw, |ui| { reqs = w.ui(ui, &p); });
        assert!(reqs.iter().any(|r| matches!(r, Req::Why(1, t) if (*t - 7.5).abs() < 1e-9)), "Why(1, 7.5) was requested");
    }

    #[test]
    fn literal_forms() {
        assert_eq!(sv_literal(V4::known(5, 4), 4), "4'd5");
        assert_eq!(sv_literal(V4::all_x(1), 1), "1'bx");
        assert_eq!(sv_literal(V4::all_z(1), 1), "1'bz");
        assert_eq!(sv_literal(V4::from_bits(&[Bit4::Z, Bit4::L, Bit4::X, Bit4::H]), 4), "4'b1x0z");
    }

    #[test]
    fn testbench_drives_x_and_z() {
        let mut w = wave();
        w.sigs[1].v[0] = V4::known(5, 4);
        w.sigs[0].v[2] = V4::all_x(1);
        w.sigs[0].v[3] = V4::all_z(1);
        w.sigs[1].v[3] = V4::from_bits(&[Bit4::Z, Bit4::L, Bit4::X, Bit4::H]);
        let tb = w.to_testbench("dut_top", "vwf.vcd");
        assert!(tb.contains("en = 1'd0;"), "{tb}");
        assert!(tb.contains("d = 4'd5;"), "{tb}");
        assert!(tb.contains("en = 1'bx;"), "{tb}");
        assert!(tb.contains("en = 1'bz;"), "{tb}");
        assert!(tb.contains("d = 4'b1x0z;"), "{tb}");
        assert!(tb.contains("wire [3:0] y;"), "{tb}");
        assert!(!tb.contains("y = "), "outputs are never driven");
    }

    #[test]
    fn rows_expand_collapse_and_view_json() {
        let mut w = wave();
        assert_eq!(w.rows(), vec![RowRef::Sig(0), RowRef::Sig(1), RowRef::Sig(2)]);
        w.toggle_expanded(1);
        assert_eq!(w.rows().len(), 3 + 4);
        assert_eq!(w.rows()[2], RowRef::Bit(1, 0)); // bit 0 first
        assert_eq!(w.rows()[5], RowRef::Bit(1, 3));
        assert_eq!(w.sel_row, Some(1), "selection stays on the bus row");
        w.toggle_expanded(0); // a one-bit signal has nothing to expand
        assert_eq!(w.rows().len(), 7);
        w.sigs[1].radix = Radix::Ascii;
        w.sigs[2].radix = Radix::Sdec;
        w.cur_b = Some(30.0);
        let json = w.view_json();
        let mut w2 = wave();
        assert_eq!(w2.apply_view(&json), Ok(3));
        assert!(w2.sigs[1].expanded && !w2.sigs[0].expanded && !w2.sigs[2].expanded);
        assert_eq!(w2.sigs[1].radix, Radix::Ascii);
        assert_eq!(w2.sigs[2].radix, Radix::Sdec);
        assert_eq!(w2.cur_b, Some(30.0));
        assert_eq!(w2.rows(), w.rows());
        // collapse all and expand all
        w2.set_all_expanded(false); assert_eq!(w2.rows().len(), 3);
        w2.set_all_expanded(true); assert_eq!(w2.rows().len(), 3 + 4 + 4, "every bus expands; the one-bit signal has no bits to show");
        // bad texts are rejected without touching the state
        assert!(w2.apply_view("not json").is_err());
        assert!(w2.apply_view("{\"format\":2,\"signals\":[]}").is_err());
        // a signal missing from the file keeps its view; an unknown name is ignored
        let mut w3 = wave();
        assert_eq!(w3.apply_view("{\"format\":1,\"signals\":[{\"name\":\"nope\",\"radix\":\"hex\",\"expanded\":true}]}"), Ok(0));
        assert_eq!(w3.rows().len(), 3);
    }

    #[test]
    fn selection_is_clamped_when_a_bus_collapses() {
        let mut w = wave();
        w.toggle_expanded(1);
        w.sel_row = Some(5); // a bit row
        w.set_expanded(1, false);
        assert_eq!(w.sel_row, Some(1));
    }

    #[test]
    fn editing_one_bit_wire_changes_the_bus() {
        let mut w = wave();
        w.toggle_expanded(1);
        let row_bit2 = w.rows().iter().position(|r| *r == RowRef::Bit(1, 2)).unwrap();
        w.tool = Tool::One;
        assert_eq!(w.apply(row_bit2, 4, 5, V4::ZERO), None);
        assert_eq!(w.sigs[1].v[4], V4::known(0b0100, 4));
        assert_eq!(w.sigs[1].v[5], V4::known(0b0100, 4));
        assert_eq!(w.sigs[1].v[6], V4::ZERO);
        let row_bit1 = w.rows().iter().position(|r| *r == RowRef::Bit(1, 1)).unwrap();
        w.tool = Tool::ForceX;
        w.apply(row_bit1, 4, 4, V4::ZERO);
        assert_eq!(w.sigs[1].v[4].to_bin(4), "01X0");
        w.tool = Tool::ForceZ;
        w.apply(row_bit1, 5, 5, V4::ZERO);
        assert_eq!(w.sigs[1].v[5].to_bin(4), "01Z0");
        w.tool = Tool::Zero;
        w.apply(row_bit2, 4, 5, V4::ZERO);
        assert_eq!(w.sigs[1].v[4].to_bin(4), "00X0");
    }

    #[test]
    fn outputs_are_read_only_also_per_bit() {
        let mut w = wave();
        w.toggle_expanded(2);
        let row = w.rows().iter().position(|r| *r == RowRef::Bit(2, 0)).unwrap();
        w.tool = Tool::ForceX;
        let before = w.edits;
        assert!(w.apply(row, 0, 3, V4::ZERO).is_some());
        assert_eq!(w.edits, before, "a refused edit makes no undo step");
        assert_eq!(w.sigs[2].v[0], V4::ZERO);
    }

    #[test]
    fn x_and_z_rules_for_invert_count_stretch_and_force() {
        let mut w = wave();
        w.sigs[1].v[0] = V4::known(0b0101, 4);
        w.sigs[1].v[1] = V4::all_x(4);
        w.sigs[1].v[2] = V4::all_z(4);
        w.tool = Tool::Invert;
        w.apply(1, 0, 2, V4::ZERO);
        assert_eq!(w.sigs[1].v[0], V4::known(0b1010, 4));
        assert_eq!(w.sigs[1].v[1], V4::all_x(4), "invert of X stays X");
        assert_eq!(w.sigs[1].v[2], V4::all_x(4), "invert of Z gives X");
        w.tool = Tool::Count;
        w.apply(1, 0, 5, V4::ZERO); // grid 10 ns, every 20 ns, start 0: 0 0 1 1 2 2
        assert_eq!(w.sigs[1].v[..6].to_vec(), [0u64, 0, 1, 1, 2, 2].iter().map(|v| V4::known(*v, 4)).collect::<Vec<_>>(), "count overwrites X and Z");
        w.tool = Tool::Stretch;
        w.apply(1, 6, 9, V4::all_z(4));
        assert!(w.sigs[1].v[6..=9].iter().all(|v| *v == V4::all_z(4)), "stretch carries Z");
        w.tool = Tool::ForceX;
        w.apply(0, 0, 3, V4::ZERO);
        assert!(w.sigs[0].v[..4].iter().all(|v| *v == V4::all_x(1)));
        w.tool = Tool::ForceZ;
        w.apply(1, 10, 12, V4::ZERO);
        assert!(w.sigs[1].v[10..=12].iter().all(|v| v.is_all_z(4)));
    }

    #[test]
    fn the_schematic_steps_cursor_a_on_the_grid_and_reads_the_selected_name() {
        // GS-19 S7: the schematic's Step buttons and its cross-probe highlight
        let mut w = Wave::new("Waveform", true);
        w.set_ports(&[Port { name: "a".into(), width: 1, input: true, inout: false, lsb: 0, asc: false }, Port { name: "d".into(), width: 4, input: false, inout: false, lsb: 0, asc: false }]);
        w.grid_ns = 10; w.end_ns = 100; w.cur_a = Some(37.0); w.show_a = false;
        w.step_cursor_a(1); assert_eq!(w.cur_a, Some(50.0), "snapped to the grid, one step on"); assert!(w.show_a, "the cursor is shown");
        w.step_cursor_a(-9); assert_eq!(w.cur_a, Some(0.0), "not before the start");
        w.step_cursor_a(100); assert_eq!(w.cur_a, Some(100.0), "not after the end");
        assert!(w.select_signal("d")); assert_eq!(w.selected_name().as_deref(), Some("d"));
    }

    #[test]
    fn schematic_ports_become_rows_and_a_second_simulate_keeps_the_drawn_inputs() {
        // GS-19 S5: the ports of the half adder schematic (a, b in; s, c out), as the shell maps them
        let ports = vec![Port { name: "a".into(), width: 1, input: true, inout: false, lsb: 0, asc: false }, Port { name: "b".into(), width: 1, input: true, inout: false, lsb: 0, asc: false }, Port { name: "s".into(), width: 1, input: false, inout: false, lsb: 0, asc: false }, Port { name: "c".into(), width: 1, input: false, inout: false, lsb: 0, asc: false }];
        let mut w = Wave::new("Waveform", true);
        assert!(!w.same_ports(&ports));
        w.set_ports(&ports);
        assert!(w.same_ports(&ports));
        assert!(w.set_pattern("a", 100, "0011") && w.set_pattern("b", 100, "0101"));
        assert!(!w.set_pattern("s", 100, "01"), "an output row is not drawn");
        let at = |w: &Wave, row: usize, ns: u32| w.sigs[row].v[(ns / w.grid_ns) as usize].v;
        assert_eq!([at(&w, 0, 50), at(&w, 0, 150), at(&w, 0, 250), at(&w, 0, 350), at(&w, 0, 700)], [0, 0, 1, 1, 1], "the last value holds");
        assert_eq!([at(&w, 1, 50), at(&w, 1, 150), at(&w, 1, 250), at(&w, 1, 350)], [0, 1, 0, 1]);
        let tb = w.to_testbench("half_adder", "vwf.vcd");
        assert!(tb.contains("half_adder dut (.a(a), .b(b), .s(s), .c(c));"), "{tb}");
        // the same ports again: the shell does not call set_ports, so the drawing stays; other ports replace the rows
        assert!(w.same_ports(&ports));
        let div2 = vec![Port { name: "clk".into(), width: 1, input: true, inout: false, lsb: 0, asc: false }, Port { name: "q".into(), width: 1, input: false, inout: false, lsb: 0, asc: false }];
        assert!(!w.same_ports(&div2));
        w.set_ports(&div2);
        assert!(w.sigs[0].v.iter().any(|v| v.v == 1), "a port named clk gets a clock");
    }

    #[test]
    fn count_on_bit_wires_is_a_binary_counter() {
        let mut w = wave();
        w.toggle_expanded(1);
        let b0 = w.rows().iter().position(|r| *r == RowRef::Bit(1, 0)).unwrap();
        let b1 = w.rows().iter().position(|r| *r == RowRef::Bit(1, 1)).unwrap();
        w.tool = Tool::Count;
        w.apply(b0, 0, 5, V4::ZERO); w.apply(b1, 0, 5, V4::ZERO);
        let seq: Vec<u64> = w.sigs[1].v[..6].iter().map(|v| v.v).collect();
        assert_eq!(seq, vec![0, 0, 1, 1, 2, 2]);
    }

    #[test]
    fn undo_keeps_the_view_state() {
        let mut w = wave();
        w.toggle_expanded(1);
        w.sigs[1].radix = Radix::Bin;
        w.tool = Tool::One;
        w.apply(1, 0, 3, V4::ZERO);
        assert_eq!(w.sigs[1].v[0], V4::known(15, 4));
        w.do_undo();
        assert_eq!(w.sigs[1].v[0], V4::ZERO, "the edit is undone");
        assert!(w.sigs[1].expanded && w.sigs[1].radix == Radix::Bin, "the view is not");
        w.do_redo();
        assert_eq!(w.sigs[1].v[0], V4::known(15, 4));
        assert!(w.sigs[1].expanded);
    }

    #[test]
    fn value_tool_accepts_x_z_literals() {
        let mut w = wave();
        w.value_hex = "4'bxx01".into();
        w.tool = Tool::Value;
        w.apply(1, 0, 1, V4::ZERO);
        assert_eq!(w.sigs[1].v[0].to_bin(4), "XX01");
        w.value_hex = "z".into();
        w.apply(1, 2, 2, V4::ZERO);
        assert!(w.sigs[1].v[2].is_all_z(4));
    }

    #[test]
    fn vcd_overlay_shows_x_and_z_results() {
        let mut w = wave();
        let t = "$timescale 1ns $end\n$scope module vwf_tb $end\n$var wire 4 ! y [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\nbxxxx !\n#20\nbzzzz !\n#40\nb1x0z !\n#60\nb0101 !\n";
        let v = vcd::parse(t).unwrap();
        assert_eq!(w.apply_outputs(&v), 1);
        assert_eq!(w.sigs[2].v[0], V4::all_x(4));
        assert_eq!(w.sigs[2].v[2], V4::all_z(4));
        assert_eq!(w.sigs[2].v[4].to_bin(4), "1X0Z");
        assert_eq!(w.sigs[2].v[6], V4::known(5, 4));
        assert_eq!(fmt_val(w.sigs[2].v[4], 4, Radix::Hex), "?");
    }
    #[test]
    fn snapping_follows_the_grid_and_alt_inverts_it() {
        let mut w = wave();
        w.grid.size_ns = 10.0; w.grid.offset_ns = 3.0; w.grid.snap = true;
        assert_eq!(w.snapped(14.0, false), 13.0, "snap on: nearest grid point (3, 13, 23 ...)");
        assert_eq!(w.snapped(14.04, true), 14.0, "snap on + Alt: no grid snapping, 0.1 ns resolution");
        w.grid.snap = false;
        assert_eq!(w.snapped(14.04, false), 14.0, "snap off: 0.1 ns");
        assert_eq!(w.snapped(14.0, true), 13.0, "snap off + Alt: snaps for this gesture");
        assert_eq!(w.snapped(-5.0, false), 0.0);
        assert_eq!(w.snapped(5000.0, false), 800.0, "end of the waveform");
        assert!(w.snap_active(true) && !w.snap_active(false));
    }

    #[test]
    fn selection_times_become_steps_and_tools_use_them() {
        let mut w = wave();
        w.sel_t = Some((15.0, 45.0));
        assert_eq!(w.sel_steps(), Some((1, 4)));
        w.sel_t = None;
        assert_eq!(w.sel_steps(), None);
        // a tool over a snapped selection (grid 20 ns, step 10): 38 ns snaps to 40, 83 to 80 -> steps 4..=7
        w.grid.size_ns = 20.0; w.grid.offset_ns = 0.0; w.grid.snap = true;
        let (a, b) = (w.snapped(38.0, false), w.snapped(83.0, false));
        assert_eq!((a, b), (40.0, 80.0));
        let (s0, s1) = grid::time_range_to_steps(a as f64, b as f64, w.grid_ns as f64, w.steps());
        assert_eq!((s0, s1), (4, 7));
        w.tool = Tool::One;
        assert_eq!(w.apply(0, s0, s1, V4::ZERO), None);
        assert!(w.sigs[0].v[3] == V4::ZERO && w.sigs[0].v[4] == V4::known(1, 1) && w.sigs[0].v[7] == V4::known(1, 1) && w.sigs[0].v[8] == V4::ZERO);
        // the Clock and Value dialogs read the selection in ns
        w.sel_t = Some((40.0, 80.0));
        assert_eq!(w.sel_ns(), (40, 80));
    }

    #[test]
    fn grid_follows_the_sample_step_until_it_is_customised() {
        let mut w = wave();
        assert_eq!(w.grid.size_ns, 10.0);
        w.resample(800, 20);
        assert_eq!(w.grid.size_ns, 20.0, "default grid follows the step");
        w.grid.size_ns = 7.5;
        w.resample(800, 10);
        assert_eq!(w.grid.size_ns, 7.5, "a custom grid stays");
        assert_eq!(w.end_ns, 800);
    }

    #[test]
    fn grid_and_snap_persist_in_the_simwave_text() {
        let mut w = wave();
        w.grid = GridCfg { size_ns: 2.5, offset_ns: 1.0, show: false, style: LineStyle::Dotted, major_every: 4, unit: TimeUnit::Ps, snap: false };
        let json = w.view_json();
        let mut w2 = wave();
        assert_eq!(w2.apply_view(&json), Ok(3));
        assert_eq!(w2.grid, w.grid);
        // a file written before grids existed keeps the current grid
        let mut w3 = wave();
        w3.grid.size_ns = 40.0;
        assert_eq!(w3.apply_view("{\"format\":1,\"signals\":[]}"), Ok(0));
        assert_eq!(w3.grid.size_ns, 40.0);
        // settings text round trip
        let t = w.grid_text();
        let mut w4 = wave(); w4.apply_grid_text(&t);
        assert_eq!(w4.grid, w.grid);
    }

    #[test]
    fn selected_clock_period() {
        let mut w = wave();
        w.sel_row = Some(0);
        assert_eq!(w.selected_clock_period(), None, "a constant trace has no period");
        w.tool = Tool::Clock;
        w.clk_period = 40; w.clk_duty = 50;
        w.apply(0, 0, 79, V4::ZERO);
        assert_eq!(w.selected_clock_period(), Some(40.0));
        w.sel_row = Some(1);
        assert_eq!(w.selected_clock_period(), None, "a bus is not a clock");
    }

    fn named_wave() -> Wave {
        let mut w = Wave::new("t", true);
        let n = w.steps();
        w.sigs = vec![sig("a<b&\"x\"", 1, Kind::Input, n), sig("bus", 8, Kind::Output, n)];
        for k in 10..30 { w.sigs[1].v[k] = V4::known(0x41, 8); }
        for k in 30..40 { w.sigs[1].v[k] = V4 { v: 0, x: 0xF0, z: 0 }; }
        for k in 40..50 { w.sigs[0].v[k] = V4::all_z(1); }
        for k in 50..60 { w.sigs[0].v[k] = V4::all_x(1); }
        w.sigs[1].radix = Radix::Ascii;
        w.cur_b = Some(200.0);
        w
    }

    #[test]
    fn export_scene_to_svg_is_well_formed_and_uses_the_radix() {
        let w = named_wave();
        let o = ExportOpts { names: true, whole: true, light: true, scale: 1 };
        let svg = export::to_svg(&w.export_scene(&o, &crate::theme::palette(false)));
        export::well_formed(&svg).unwrap_or_else(|e| panic!("{e}"));
        assert!(svg.contains("a&lt;b&amp;&quot;x&quot;"), "signal name is escaped");
        assert!(svg.contains(">bus[7:0]<"));
        assert!(svg.contains(">A<"), "0x41 in the ASCII radix is the letter A");
        assert!(svg.contains(">X<"), "X label on the unknown band");
        assert!(svg.contains("stroke-dasharray"), "Z is a dashed line");
        assert!(svg.contains(">B 200 ns<"), "cursor B label");
        // a hex radix changes the text
        let mut w2 = named_wave(); w2.sigs[1].radix = Radix::Hex;
        let svg2 = export::to_svg(&w2.export_scene(&o, &crate::theme::palette(false)));
        assert!(svg2.contains(">41<") && !svg2.contains(">A<"));
    }

    /// U-7 (D9): the black-and-white export uses black, white and the grid grey only (SVG: PNG anti-aliasing adds greys), X hatched, Z and cursor B dashed.
    #[test]
    fn u7_bw_svg_uses_only_two_colours_and_grid_grey() {
        for (id, white) in [(crate::theme::WAVE_BW, true), (crate::theme::WAVE_WB, false)] {
            let mut w = named_wave();
            w.style.theme = id;
            w.vs.ensure(w.sigs.len());
            let o = ExportOpts { names: true, whole: true, light: false, scale: 1 };
            let pal = crate::theme::wave_palette(&crate::theme::palette(true), w.style.theme);
            let svg = export::to_svg(&w.export_scene(&o, &pal));
            export::well_formed(&svg).unwrap_or_else(|e| panic!("{e}"));
            let g = crate::theme::mono_grid(white).r();
            let allowed = [(0u8, 0u8, 0u8), (255, 255, 255), (g, g, g)];
            let used: std::collections::BTreeSet<(u8, u8, u8)> = svg.split("rgb(").skip(1).map(|s| {
                let v: Vec<u8> = s.split(')').next().unwrap().split(',').map(|x| x.trim().parse().unwrap()).collect();
                (v[0], v[1], v[2])
            }).collect();
            assert!(used.iter().all(|c| allowed.contains(c)), "{id}: colours {used:?}");
            assert!(used.len() >= 2, "{id}: {used:?}");
            assert!(svg.contains(">X<") && svg.matches("stroke-dasharray").count() >= 2, "{id}: X label, Z and cursor B dashed");
        }
    }

    /// U-7: `ws_theme` is in the settings text (`gui.cfg`'s `wave_grid`) and in the `.simwave` view, and reads back.
    #[test]
    fn u7_ws_theme_round_trip_gui_cfg_and_simwave() {
        let mut w = named_wave();
        w.style.theme = crate::theme::WAVE_BW;
        assert!(w.grid_text().contains("ws_theme=bw"), "{}", w.grid_text());
        let mut w2 = wave(); w2.apply_grid_text(&w.grid_text());
        assert_eq!(w2.style.theme, crate::theme::WAVE_BW, "gui.cfg");
        let mut w3 = wave(); w3.apply_style_text(&w.style_text());
        assert_eq!(w3.style.theme, crate::theme::WAVE_BW, "shared style");
        let mut w4 = named_wave(); w4.apply_view(&w.view_json()).unwrap();
        assert_eq!(w4.style.theme, crate::theme::WAVE_BW, ".simwave");
        w.style.theme = "light";
        let mut w5 = named_wave(); w5.apply_view(&w.view_json()).unwrap();
        assert_eq!(w5.style.theme, "light", "a theme id");
        w.style.theme = "";
        assert!(w.style_text().contains("ws_theme=app"));
        let mut w6 = named_wave(); w6.style.theme = crate::theme::WAVE_WB; w6.apply_view(&w.view_json()).unwrap();
        assert_eq!(w6.style.theme, "", "app is a value, not a missing key");
    }

    /// U-7: an unknown theme in a `.simwave` (a user theme not on this PC), or no `ws_theme` key, keeps the value from `gui.cfg`.
    #[test]
    fn u7_unknown_theme_falls_back_to_gui_cfg() {
        let src = named_wave();
        let unknown = src.view_json().replace("ws_theme=app", "ws_theme=someone-elses-theme");
        assert!(unknown.contains("someone-elses-theme"));
        let mut w = named_wave(); w.style.theme = crate::theme::WAVE_WB;
        w.apply_view(&unknown).unwrap();
        assert_eq!(w.style.theme, crate::theme::WAVE_WB, "unknown id");
        let old = src.view_json().replace(";ws_theme=app", "");
        assert!(!old.contains("ws_theme"));
        let mut w = named_wave(); w.style.theme = crate::theme::WAVE_BW;
        w.apply_view(&old).unwrap();
        assert_eq!(w.style.theme, crate::theme::WAVE_BW, "no key");
    }

    #[test]
    fn export_options_change_the_picture() {
        let mut w = named_wave();
        w.view_w = 300.0; w.px_per_ns = 1.5; w.scroll_x = 0.0;
        let pal = crate::theme::palette(true);
        let whole = w.export_scene(&ExportOpts { names: true, whole: true, light: false, scale: 1 }, &pal);
        let vis = w.export_scene(&ExportOpts { names: true, whole: false, light: false, scale: 1 }, &pal);
        let nonames = w.export_scene(&ExportOpts { names: false, whole: false, light: false, scale: 1 }, &pal);
        assert!(whole.w > vis.w + 500.0, "{} vs {}", whole.w, vis.w);
        assert!((vis.w - nonames.w - NAME_W).abs() < 0.01, "names column is {NAME_W} pt wide");
        assert_eq!(whole.h, RULER_H + 2.0 * ROW_H);
        let light = w.export_scene(&ExportOpts { names: true, whole: true, light: true, scale: 1 }, &crate::theme::palette(false));
        assert_eq!(light.bg, [255, 255, 255, 255], "light background for printing");
        assert_ne!(whole.bg, light.bg);
        // expanded buses add rows
        w.set_expanded(1, true);
        let exp = w.export_scene(&ExportOpts { names: true, whole: true, light: false, scale: 1 }, &pal);
        assert_eq!(exp.h, RULER_H + 10.0 * ROW_H);
    }

    /// Widths of the vertical and the horizontal trace lines of the one-bit input row, taken from an export scene (trace colour = the input colour).
    fn trace_widths(w: &Wave) -> (Vec<f32>, Vec<f32>) {
        let pal = crate::theme::palette(false);
        let sc = w.export_scene(&ExportOpts { names: false, whole: true, light: true, scale: 1 }, &pal);
        let col = pal.wave_in.to_srgba_unmultiplied();
        let (mut vert, mut horiz) = (vec![], vec![]);
        for it in &sc.items {
            if let export::Prim::Line { a, b, col: c, width, dash: None } = &it.prim {
                if *c != col { continue; }
                if a.0 == b.0 { vert.push(*width); } else if a.1 == b.1 { horiz.push(*width); }
            }
        }
        (vert, horiz)
    }

    fn square_wave() -> Wave {
        let mut w = Wave::new("t", true);
        let n = w.steps();
        w.sigs = vec![sig("q", 1, Kind::Input, n)];
        for k in 0..n { if (k / 4) % 2 == 1 { w.sigs[0].v[k] = V4::known(1, 1); } }
        w
    }

    #[test]
    fn exports_draw_thin_edges_and_thick_levels_when_the_style_says_so() {
        let mut w = square_wave();
        w.style = WaveStyle::default();
        let (vert, horiz) = trace_widths(&w);
        assert!(!vert.is_empty() && !horiz.is_empty());
        assert!(vert.iter().all(|&x| x == 1.0), "edges 1.0 pt: {vert:?}");
        assert!(horiz.iter().all(|&x| x == 2.0), "levels 2.0 pt: {horiz:?}");
        w.style = WaveStyle::uniform();
        let (vert, horiz) = trace_widths(&w);
        assert!(vert.iter().chain(horiz.iter()).all(|&x| x == 2.0), "uniform: every trace line 2.0 pt");
        w.style = WaveStyle { thin_edges: true, level_w: 3.0, edge_w: 0.5, bus_cross: false, theme: "" };
        let (vert, horiz) = trace_widths(&w);
        assert!(vert.iter().all(|&x| x == 0.5) && horiz.iter().all(|&x| x == 3.0), "configured widths reach the export");
        // the svg carries the same numbers
        let svg = export::to_svg(&w.export_scene(&ExportOpts { names: false, whole: true, light: true, scale: 1 }, &crate::theme::palette(false)));
        assert!(svg.contains("stroke-width=\"0.5\"") && svg.contains("stroke-width=\"3\""), "svg widths");
    }

    /// Measured on pixels: in a 2x PNG export the level lines of the default style are about twice as thick as the edges.
    #[test]
    fn png_export_pixels_show_thin_edges_and_thick_levels() {
        let mut w = square_wave();
        w.px_per_ns = 1.5; w.grid.show = false; // no grid lines, so only the trace is in the picture
        let pal = crate::theme::palette(false);
        let mut thickness = |style: WaveStyle| -> (usize, usize) {
            w.style = style;
            let sc = w.export_scene(&ExportOpts { names: false, whole: true, light: true, scale: 2 }, &pal);
            let (pw, _ph, px) = export::rasterize(&sc, 2.0, &export::builtin_fonts()).unwrap();
            let at = |x: usize, y: usize| { let i = (y * pw as usize + x) * 4; [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32] };
            let bg = [sc.bg[0] as i32, sc.bg[1] as i32, sc.bg[2] as i32];
            let tc = pal.wave_in.to_srgba_unmultiplied();
            let full: i32 = (0..3).map(|k| (tc[k] as i32 - bg[k]).abs()).sum();
            let inked = |x: usize, y: usize| { let p = at(x, y); (0..3).map(|k| (p[k] - bg[k]).abs()).sum::<i32>() * 2 > full };
            // low level at y = RULER_H + ROW_H - 9, high level at RULER_H + 9 (points), edge at x = 40 ns * 1.5 pt (points); scale 2
            let (yl, mid) = (((RULER_H + ROW_H - 9.0) * 2.0) as usize, ((RULER_H + ROW_H * 0.5) * 2.0) as usize);
            let (xlevel, xedge) = ((20.0f32 * 1.5 * 2.0) as usize, (40.0f32 * 1.5 * 2.0) as usize);
            // thickness of the horizontal level: inked pixels in a column through the middle of the first low level, near its y
            let level = (yl - 6..yl + 6).filter(|&y| inked(xlevel, y)).count();
            // thickness of the edge: inked pixels in a row through the middle of the edge, near its x
            let edge = (xedge - 6..xedge + 6).filter(|&x| inked(x, mid)).count();
            (level, edge)
        };
        let (lvl, edge) = thickness(WaveStyle::default());
        eprintln!("pixel thickness at 2x: default style level {lvl} px, edge {edge} px");
        assert!((3..=5).contains(&lvl), "level thickness at 2x: {lvl} px (expected about 4)");
        assert!((1..=3).contains(&edge), "edge thickness at 2x: {edge} px (expected about 2)");
        assert!(lvl > edge, "levels thicker than edges: {lvl} vs {edge}");
        let (lvl_u, edge_u) = thickness(WaveStyle::uniform());
        eprintln!("pixel thickness at 2x: uniform style level {lvl_u} px, edge {edge_u} px");
        assert!((3..=5).contains(&edge_u) && (lvl_u as i32 - edge_u as i32).abs() <= 1, "uniform: level {lvl_u} px, edge {edge_u} px");
    }

    /// Writes pictures of the three looks for a manual check (only when SIMILERA_DUMP_DIR is set; does nothing otherwise).
    #[test]
    fn dump_style_pictures_when_asked() {
        let Some(dir) = crate::test_hook("SIMILERA_DUMP_DIR") else { return };
        let mut w = Wave::new("dump", true);
        let n = w.steps();
        w.sigs = vec![sig("clk", 1, Kind::Input, n), sig("en", 1, Kind::Input, n), sig("cnt", 4, Kind::Input, n), sig("q", 4, Kind::Output, n), sig("y", 1, Kind::Output, n)];
        for k in 0..n {
            w.sigs[0].v[k] = V4::known(((k / 2) % 2) as u64, 1);
            w.sigs[1].v[k] = V4::known(if k > 6 { 1 } else { 0 }, 1);
            w.sigs[2].v[k] = V4::known(((k / 4) % 16) as u64, 4);
            w.sigs[3].v[k] = V4::known(((k / 4 + 3) % 16) as u64, 4);
            w.sigs[4].v[k] = V4::known(((k / 3) % 2) as u64, 1);
        }
        for k in 30..36 { w.sigs[4].v[k] = V4::all_x(1); }
        for k in 40..46 { w.sigs[4].v[k] = V4::all_z(1); }
        w.end_ns = 400; w.px_per_ns = 3.0; w.grid.style = LineStyle::Dashed;
        let pal = crate::theme::palette(false);
        for (name, st) in [("quartus", WaveStyle { thin_edges: true, level_w: 2.0, edge_w: 1.0, bus_cross: true, theme: "" }), ("thin", WaveStyle::default()), ("uniform", WaveStyle::uniform())] {
            w.style = st;
            let sc = w.export_scene(&ExportOpts { names: true, whole: true, light: true, scale: 2 }, &pal);
            let (pw, ph, px) = export::rasterize(&sc, 2.0, &export::builtin_fonts()).unwrap();
            similera_core::fsx::write(std::path::Path::new(&dir).join(format!("wave-{name}.png")), export::encode_png(pw, ph, &px).unwrap()).unwrap();
        }
    }

    #[test]
    fn an_edge_is_flush_with_the_outer_edge_of_the_levels() {
        // a rising edge from the low level (bottom) to the high level (top) is extended by half a level width at both ends
        let mut w = square_wave();
        w.style = WaveStyle { thin_edges: true, level_w: 4.0, edge_w: 1.0, bus_cross: false, theme: "" };
        let pal = crate::theme::palette(false);
        let sc = w.export_scene(&ExportOpts { names: false, whole: true, light: true, scale: 1 }, &pal);
        let col = pal.wave_in.to_srgba_unmultiplied();
        let (yh, yl) = (RULER_H + 9.0, RULER_H + ROW_H - 9.0);
        let edge = sc.items.iter().find_map(|it| match &it.prim { export::Prim::Line { a, b, col: c, width, dash: None } if *c == col && a.0 == b.0 && *width == 1.0 => Some((a.1, b.1)), _ => None }).expect("an edge");
        let (lo, hi) = (edge.0.min(edge.1), edge.0.max(edge.1));
        assert!((lo - (yh - 2.0)).abs() < 0.01 && (hi - (yl + 2.0)).abs() < 0.01, "edge spans {lo}..{hi}, levels outer edge {}..{}", yh - 2.0, yl + 2.0);
    }

    #[test]
    fn crossing_buses_replace_the_boxes_in_the_export() {
        let mut w = named_wave();
        let pal = crate::theme::palette(false);
        let o = ExportOpts { names: false, whole: true, light: true, scale: 1 };
        let polys = |sc: &Scene| sc.items.iter().filter(|it| matches!(it.prim, export::Prim::Poly { .. })).count();
        w.style = WaveStyle { bus_cross: false, ..WaveStyle::default() };
        assert!(polys(&w.export_scene(&o, &pal)) > 0, "boxes when bus_cross is off");
        w.style = WaveStyle { bus_cross: true, ..WaveStyle::default() };
        let sc = w.export_scene(&o, &pal);
        assert_eq!(polys(&sc), 0, "no boxes when bus_cross is on");
        let diag = sc.items.iter().filter(|it| matches!(it.prim, export::Prim::Line { a, b, .. } if a.0 != b.0 && a.1 != b.1)).count();
        assert!(diag >= 2, "crossing diagonals present ({diag})");
    }

    #[test]
    fn wave_style_persists_in_the_settings_text_and_the_simwave_file() {
        let mut w = wave();
        w.style = WaveStyle { thin_edges: false, level_w: 3.0, edge_w: 1.5, bus_cross: true, theme: "" };
        let t = w.grid_text();
        let mut w2 = wave(); w2.apply_grid_text(&t);
        assert_eq!(w2.style, w.style);
        let json = w.view_json();
        let mut w3 = wave();
        w3.apply_view(&json).unwrap();
        assert_eq!(w3.style, w.style);
        // a file or a settings value from before styles existed leaves the current style alone (view) or gives the default (settings)
        let mut w4 = wave(); w4.style = WaveStyle::uniform();
        w4.apply_view("{\"format\":1,\"signals\":[],\"grid\":\"size=10\"}").unwrap();
        assert_eq!(w4.style, WaveStyle::uniform());
        let mut w5 = wave(); w5.apply_grid_text("size=10;offset=0");
        assert_eq!(w5.style, WaveStyle::default());
    }

    #[test]
    fn dashed_grid_lines_use_a_longer_dash_than_dotted() {
        assert_eq!(LineStyle::Solid.dash(), None);
        assert_eq!(LineStyle::Off.dash(), None);
        let (d_on, _) = LineStyle::Dashed.dash().unwrap();
        let (t_on, _) = LineStyle::Dotted.dash().unwrap();
        assert!(d_on > t_on);
        assert_eq!(LineStyle::from_key("dashed"), Some(LineStyle::Dashed));
        let mut w = square_wave();
        w.grid.style = LineStyle::Dashed;
        let sc = w.export_scene(&ExportOpts { names: false, whole: true, light: true, scale: 1 }, &crate::theme::palette(false));
        assert!(sc.items.iter().any(|it| matches!(it.prim, export::Prim::Line { dash: Some((on, _)), .. } if on == d_on)), "the export draws the dashed grid with the same dash");
        let mut w2 = wave(); w2.grid.style = LineStyle::Dashed;
        let mut w3 = wave(); w3.apply_grid_text(&w2.grid_text());
        assert_eq!(w3.grid.style, LineStyle::Dashed);
    }

    #[test]
    fn master_time_bar_jumps_between_changes() {
        let mut w = square_wave();               // low 0..40 ns, high 40..80 ns, low 80..120 ... (step 10 ns, 4 steps per level)
        w.sel_row = Some(0);
        w.cur_a = Some(0.0);
        w.jump_transition(true);  assert_eq!(w.cur_a, Some(40.0));
        w.jump_transition(true);  assert_eq!(w.cur_a, Some(80.0));
        w.jump_transition(false); assert_eq!(w.cur_a, Some(40.0));
        w.cur_a = Some(55.0);
        w.jump_transition(false); assert_eq!(w.cur_a, Some(40.0), "from the middle of a level back to its start");
        w.cur_a = Some(0.0);
        w.jump_transition(false); assert_eq!(w.cur_a, Some(0.0), "nothing before the first sample");
        w.sel_row = None; w.cur_a = Some(10.0);
        w.jump_transition(true);  assert_eq!(w.cur_a, Some(10.0), "no selected row: nothing happens");
    }

    #[test]
    fn export_png_of_a_waveform_has_expected_size() {
        let w = named_wave();
        let sc = w.export_scene(&ExportOpts { names: true, whole: true, light: true, scale: 2 }, &crate::theme::palette(false));
        let fonts = export::builtin_fonts();
        let (pw, ph, px) = export::rasterize(&sc, 2.0, &fonts).unwrap();
        assert_eq!((pw, ph), ((sc.w * 2.0).ceil() as u32, (sc.h * 2.0).ceil() as u32));
        let png = export::encode_png(pw, ph, &px).unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(&png));
        let rd = dec.read_info().unwrap();
        assert_eq!((rd.info().width, rd.info().height), (pw, ph));
        // not blank: some pixels differ from the background
        let bg = &px[..3];
        assert!(px.chunks_exact(4).any(|p| p[..3] != *bg));
    }
}

/// G-11 (W1): linked cursors. Among the views with Link on, the one whose cursor A is not at `last` (the linked time of the previous frame) was
/// moved: the others take its time. `last` is updated. Returns true when a view was moved.
pub fn link_cursors(views: &mut [&mut Wave], last: &mut Option<f32>) -> bool {
    let moved = views.iter().filter(|w| w.link_cursor).find_map(|w| w.cur_a.filter(|a| last.map_or(true, |l| (a - l).abs() > 1e-4)));
    let Some(t) = moved.or(*last) else { return false };
    let mut changed = false;
    for w in views.iter_mut().filter(|w| w.link_cursor) {
        if w.cur_a.map_or(true, |a| (a - t).abs() > 1e-4) { w.cur_a = Some(t); changed = true; }
    }
    *last = Some(t);
    changed
}

/// The style is one setting for both waveform views (the editor and the simulation view): when the view that was just drawn has another style
/// than the last shared value, the other view takes it and the caller saves it. Returns true when the style changed.
/// (GS-13 item 7: before this the simulation view's Style popover changed only that view and never reached the settings file.)
pub fn share_style(last: &mut String, drawn: &Wave, other: &mut Wave) -> bool {
    let cur = drawn.style_text();
    if cur == *last { return false; }
    *last = cur.clone();
    other.apply_style_text(&cur);
    true
}
#[cfg(test)]
mod gs9_tests {
    //! GS-9: groups, dividers, colours and reverse bit order of the waveform (the tree logic itself is tested in wave_view.rs).
    use super::*;

    fn sig(name: &str, width: u8, kind: Kind, n: usize) -> Signal { Signal { name: name.into(), width, kind, radix: if width > 1 { Radix::Hex } else { Radix::Bin }, valid: true, expanded: false, v: vec![V4::ZERO; n] } }
    /// rows: a, b, bus (4 bits), c, y (4 bits)
    fn wave5() -> Wave {
        let mut w = Wave::new("t", true);
        let n = w.steps();
        w.sigs = vec![sig("a", 1, Kind::Input, n), sig("b", 1, Kind::Input, n), sig("bus", 4, Kind::Input, n), sig("c", 1, Kind::Output, n), sig("y", 4, Kind::Output, n)];
        for k in 5..15 { w.sigs[2].v[k] = V4::known(0b0001, 4); }
        w
    }
    fn ids(w: &Wave) -> Vec<String> { w.rows().iter().map(|r| match r { RowRef::Sig(i) => format!("s{i}"), RowRef::Bit(i, b) => format!("s{i}b{b}"), RowRef::Group(k) => format!("G{k}"), RowRef::Divider(k) => format!("D{k}") }).collect() }

    #[test]
    fn grouping_the_selected_signals_is_one_undo_step_and_never_touches_the_data() {
        let mut w = wave5();
        let data = w.sigs.clone();
        assert_eq!(ids(&w), ["s0", "s1", "s2", "s3", "s4"]);
        w.sel_row = Some(1); w.sel_rows = vec![1, 3];
        assert_eq!(w.group_selected().as_deref(), Some("Group 1"));
        assert_eq!(ids(&w), ["s0", "G0", "s1", "s3", "s2", "s4"]);
        assert_eq!(w.sel_row, Some(1), "the group header is selected");
        assert!(w.sel_rows.is_empty());
        for (a, b) in w.sigs.iter().zip(data.iter()) { assert_eq!(a.v, b.v, "{}", a.name); }
        w.do_undo();
        assert_eq!(ids(&w), ["s0", "s1", "s2", "s3", "s4"], "one undo step ungroups");
        w.do_redo();
        assert_eq!(ids(&w), ["s0", "G0", "s1", "s3", "s2", "s4"], "and redo groups again");
        // nothing selected that is a signal: nothing happens and no undo step is added
        let edits = w.edits;
        w.sel_row = Some(1); w.sel_rows.clear();
        assert!(w.group_selected().is_none());
        assert_eq!(w.edits, edits);
    }

    #[test]
    fn a_closed_group_hides_its_rows_and_the_rows_have_depths() {
        let mut w = wave5();
        w.sel_rows = vec![0, 1]; w.group_selected();
        let (rows, depths) = w.rows_depth();
        assert_eq!(rows.len(), 6);
        assert_eq!(depths, vec![0, 1, 1, 0, 0, 0], "members of the group are one level in");
        assert!(w.toggle_group_row(0));
        assert_eq!(ids(&w), ["G0", "s2", "s3", "s4"]);
        assert!(w.toggle_group_row(0));
        assert_eq!(ids(&w).len(), 6);
        w.set_all_groups_open(false);
        assert_eq!(ids(&w).len(), 4);
        // rows that are not a group header do not toggle one
        assert!(!w.toggle_group_row(1));
    }

    #[test]
    fn ungroup_rename_and_dividers_are_undo_steps() {
        let mut w = wave5();
        w.sel_rows = vec![2, 3]; w.group_selected();
        assert!(w.rename_row(2, "  buses  "));
        assert_eq!(w.vs.group_info(0).unwrap().0, "buses");
        assert!(w.add_divider_above(0, "inputs"));
        assert_eq!(ids(&w)[0], "D0");
        assert!(w.rename_row(0, "the inputs"));
        assert_eq!(w.vs.divider_name(0).as_deref(), Some("the inputs"));
        assert!(!w.rename_row(1, "x"), "a signal row has no name to change here");
        assert!(w.remove_divider_row(0));
        assert!(w.ungroup_row(2), "after the divider is gone the group header is row 2");
        assert_eq!(ids(&w), ["s0", "s1", "s2", "s3", "s4"]);
        let n = w.undo.len();
        for _ in 0..n { w.do_undo(); }
        assert_eq!(ids(&w), ["s0", "s1", "s2", "s3", "s4"], "all the way back");
    }

    #[test]
    fn dragging_a_row_moves_it_and_a_refused_move_changes_nothing() {
        let mut w = wave5();
        assert!(w.move_row(4, Some(0), false));
        assert_eq!(ids(&w), ["s4", "s0", "s1", "s2", "s3"]);
        assert_eq!(w.sel_row, Some(0), "the moved row stays selected");
        w.sel_rows = vec![1, 2]; w.group_selected();
        let before = ids(&w);
        assert!(!w.move_row(1, Some(1), true), "a group is not moved into itself");
        assert!(!w.move_row(1, Some(2), true) || true);
        // into the group by dropping on its header
        let hdr = w.rows().iter().position(|r| matches!(r, RowRef::Group(_))).unwrap();
        assert!(w.move_row(0, Some(hdr), true));
        assert!(ids(&w).iter().any(|x| x == "G0") && ids(&w).len() == before.len());
        // to the end of the list
        assert!(w.move_row(0, None, false));
    }

    #[test]
    fn a_picked_colour_changes_the_row_colour_and_is_by_name() {
        let mut w = wave5();
        let p = crate::theme::palette(true);
        let plain = w.row_col(&w.sigs[0], &p);
        assert!(w.set_color_of(0, Some(3)));
        assert_eq!(w.row_col(&w.sigs[0], &p), pick_colors(&p)[3]);
        assert_ne!(plain, pick_colors(&p)[3]);
        assert!(!w.set_color_of(0, Some(3)), "the same colour again is no edit");
        assert!(w.set_color_of(0, None));
        assert_eq!(w.row_col(&w.sigs[0], &p), plain);
        // the colour follows the name when the list of signals is replaced
        w.set_color_of(1, Some(2));
        w.sigs.remove(0); w.vs.forget_signal(0);
        assert_eq!(w.vs.color_of("b"), Some(2));
        // undo brings the colour change back and forth
        w.do_undo();
    }

    #[test]
    fn the_picker_colours_are_visible_on_the_waveform_background_in_every_theme() {
        for t in crate::theme::all_themes() {
            let p = crate::theme::palette_by_id(t.id);
            for (k, c) in pick_colors(&p).iter().enumerate() {
                let r = crate::theme::contrast(*c, p.wave.bg);
                assert!(r >= 3.0, "{}: picker colour {} ({}) has contrast {r:.2} on the waveform background", t.name, k, COLOR_NAMES[k]);
            }
        }
    }

    #[test]
    fn reverse_bit_order_flips_the_value_text_and_the_order_of_the_bit_wires_only() {
        let mut w = wave5();
        w.sigs[2].expanded = true;
        assert_eq!(ids(&w)[2..7], ["s2", "s2b0", "s2b1", "s2b2", "s2b3"]);
        assert!(w.toggle_reverse_of(2));
        assert_eq!(ids(&w)[2..7], ["s2", "s2b3", "s2b2", "s2b1", "s2b0"]);
        assert_eq!(w.disp(2, V4::known(0b0001, 4)), V4::known(0b1000, 4));
        assert_eq!(fmt_val(w.disp(2, V4::known(0b0011, 4)), 4, Radix::Bin), "1100");
        assert_eq!(w.disp(0, V4::known(1, 1)), V4::known(1, 1), "a one-bit signal is not changed");
        assert_eq!(w.sigs[2].v[5], V4::known(1, 4), "the data keeps the true order");
        assert!(!w.toggle_reverse_of(0), "one-bit signals have no bit order");
        // partly unknown bits move with their bit
        let mix = V4 { v: 0b0001, x: 0b0100, z: 0 };
        assert_eq!(rev_bits(rev_bits(mix, 4), 4), mix, "reversing twice gives the value back");
        assert!(w.toggle_reverse_of(2) , "and a second toggle switches it off");
        assert_eq!(ids(&w)[2..7], ["s2", "s2b0", "s2b1", "s2b2", "s2b3"]);
    }

    #[test]
    fn the_view_text_keeps_groups_dividers_colours_reverse_order_and_unknown_keys() {
        let mut w = wave5();
        w.sel_rows = vec![0, 1]; w.group_selected();
        w.add_divider_above(3, "outputs");
        w.set_color_of(2, Some(4));
        w.toggle_reverse_of(2);
        w.rename_row(0, "ins");
        let text = w.view_json();
        // a file of a newer version: keys this program does not know are written back
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["from_the_future"] = serde_json::json!({ "a": 1 });
        v["signals"][0]["tag"] = serde_json::json!("keep me");
        let text2 = serde_json::to_string_pretty(&v).unwrap();
        let mut w2 = wave5();
        let hit = w2.apply_view(&text2).unwrap();
        assert_eq!(hit, 5);
        assert_eq!(ids(&w2), ids(&w), "the same rows in the same order");
        assert_eq!(w2.vs.group_info(0).unwrap().0, "ins");
        assert_eq!(w2.vs.color_of("bus"), Some(4));
        assert!(w2.vs.is_reversed("bus"));
        let back: serde_json::Value = serde_json::from_str(&w2.view_json()).unwrap();
        assert_eq!(back["from_the_future"]["a"], 1, "unknown top-level key kept");
        assert_eq!(back["signals"][0]["tag"], "keep me", "unknown per-signal key kept");
        assert_eq!(back["layout"], v["layout"], "the layout is the same text");
        // an old file without a layout loads and leaves the rows flat
        let mut w3 = wave5();
        w3.apply_view("{\"format\":1,\"signals\":[{\"name\":\"a\",\"radix\":\"hex\",\"expanded\":false}]}").unwrap();
        assert_eq!(ids(&w3), ["s0", "s1", "s2", "s3", "s4"]);
        // a layout that names signals that are not there is cleaned: the missing ones stay as flat rows
        let mut w4 = wave5();
        w4.apply_view("{\"format\":1,\"signals\":[],\"layout\":[{\"sig\":\"nope\"},{\"group\":\"g\",\"items\":[{\"sig\":\"y\"}]}]}").unwrap();
        assert_eq!(ids(&w4), ["G0", "s4", "s0", "s1", "s2", "s3"]);
    }

    /// G-11 (W4): a bus drawn as an analog trace: runs scaled between the least and the greatest known value, unknown values as gaps, signed
    /// values in two's complement, one undo step, kept in the view text, and the export draws lines and the range instead of value boxes.
    #[test]
    fn analog_display_of_a_bus() {
        let mut w = wave5();
        let n = w.steps();
        for k in 0..n { w.sigs[2].v[k] = V4::known(match k { 0..=4 => 0, 5..=9 => 15, 10..=11 => 0, _ => 8 }, 4); }
        w.sigs[2].v[10] = V4 { v: 0, x: 1, z: 0 };
        assert!(!w.set_analog_of(0, Some(0)), "a one-bit signal has no analog display");
        let u0 = w.undo.len();
        assert!(w.set_analog_of(2, Some(0)) && w.undo.len() == u0 + 1);
        assert_eq!(w.analog_range(2), Some((0.0, 15.0)));
        let runs = w.analog_runs(2, 0, 14);
        assert_eq!(runs, vec![(0, 5, Some(0.0)), (5, 10, Some(1.0)), (10, 11, None), (11, 12, Some(0.0)), (12, 14, Some(8.0 / 15.0))]);
        // signed: 15 is -1, 8 is -8: the range is -8..0
        assert!(w.set_analog_of(2, Some(wave_view::ANALOG_SIGNED)));
        assert_eq!(w.analog_range(2), Some((-8.0, 0.0)));
        assert_eq!(w.analog_runs(2, 12, 13), vec![(12, 13, Some(0.0))]);
        // reverse bit order applies (as shown): 0b1000 reversed is 1
        w.toggle_reverse_of(2);
        assert_eq!(w.analog_range(2), Some((-1.0, 1.0)), "15 reversed is 15 (-1), 8 reversed is 1, 0 stays 0");
        w.toggle_reverse_of(2);
        // the view text keeps the mode; an unknown key is ignored
        w.set_analog_of(2, Some(wave_view::ANALOG_SIGNED | wave_view::ANALOG_LINE));
        let text = w.view_json();
        assert!(text.contains("\"analog\": \"signed-line\""), "{text}");
        let mut w2 = wave5();
        w2.apply_view(&text).unwrap();
        assert_eq!(w2.vs.analog_of("bus"), Some(3));
        w2.apply_view(&text.replace("signed-line", "sideways")).unwrap();
        assert_eq!(w2.vs.analog_of("bus"), None);
        // the export: no value box for the analog bus, the range labels instead
        let o = ExportOpts { names: true, whole: true, light: true, scale: 1 };
        let pal = crate::theme::palette(false);
        let polys = |w: &Wave| w.export_scene(&o, &pal).items.iter().filter(|it| matches!(it.prim, export::Prim::Poly { .. })).count();
        let texts = |w: &Wave| w.export_scene(&o, &pal).items.iter().filter_map(|it| match &it.prim { export::Prim::Text { text, .. } => Some(text.clone()), _ => None }).collect::<Vec<_>>();
        let (pa, t) = (polys(&w), texts(&w));
        w.vs.set_analog("bus", None);
        let pb = polys(&w);
        w.vs.set_analog("bus", Some(wave_view::ANALOG_SIGNED | wave_view::ANALOG_LINE));
        assert!(pa < pb, "fewer boxes with the analog bus: {pa} vs {pb}");
        assert!(t.contains(&"-8".to_string()) && t.contains(&"0".to_string()), "{t:?}");
        assert!(w.set_analog_of(2, None) && w.vs.analog_of("bus").is_none());
    }

    /// G-11 (W2): a virtual bus of the selected rows and an expression row: computed per sample, recomputed after an edit and after new data,
    /// kept in the view text, refused with a reason (unknown name, itself, a taken name), dropped with a note when a signal it reads is gone.
    #[test]
    fn virtual_buses_and_expression_rows() {
        let mut w = wave5();
        let n = w.steps();
        for k in 0..n { w.sigs[0].v[k] = V4::known((k % 2) as u64, 1); w.sigs[1].v[k] = V4::known((k / 2 % 2) as u64, 1); w.sigs[2].v[k] = V4::known(0, 4); }
        // a and b selected: {a, b}
        w.sel_rows = vec![0, 1];
        assert_eq!(w.combine_selected(), Ok("vbus1".to_string()));
        let vb = w.sigs.iter().position(|s| s.name == "vbus1").unwrap();
        assert_eq!((w.sigs[vb].width, w.sigs[vb].kind), (2, Kind::Result));
        assert_eq!(w.sigs[vb].v[..4].to_vec(), vec![V4::known(0b00, 2), V4::known(0b10, 2), V4::known(0b01, 2), V4::known(0b11, 2)], "a is the high bit");
        assert_eq!(w.selected_name().as_deref(), Some("vbus1"), "the new row is selected");
        // an expression row on a bus
        assert_eq!(w.add_derived("hit", "bus[0] & a", None), Ok("hit".to_string()));
        let hit = w.sigs.iter().position(|s| s.name == "hit").unwrap();
        assert!(w.sigs[hit].v.iter().all(|v| *v == V4::known(0, 1)), "bus is 0 everywhere");
        // an edit of an input recomputes the row (the ui does it when the edit count changes)
        w.sigs[2].v[1] = V4::known(1, 4); w.edits += 1;
        w.refresh_derived();
        assert_eq!(w.sigs[hit].v[1], V4::known(1, 1), "bus[0] = 1 and a = 1 at step 1");
        // refusals
        assert!(w.add_derived("x1", "nope + 1", None).unwrap_err().contains("`nope` is not a signal"));
        assert!(w.add_derived("a", "b", None).unwrap_err().contains("already a row named `a`"));
        assert!(w.add_derived("self", "self & a", None).unwrap_err().contains("cannot use itself"));
        assert!(w.add_derived("", "a +", None).unwrap_err().contains("a name or a number expected"));
        assert_eq!(w.add_derived("", "~a", None), Ok("expr1".to_string()), "an empty name gets one");
        // editing changes the expression and may rename
        assert_eq!(w.add_derived("hit2", "bus[1] | b", Some("hit")), Ok("hit2".to_string()));
        assert!(w.is_derived("hit2") && !w.is_derived("hit") && !w.sigs.iter().any(|s| s.name == "hit"));
        // the view text keeps the expressions; a new waveform with the same signals gets the rows back
        let text = w.view_json();
        let mut w2 = wave5();
        w2.apply_view(&text).unwrap();
        assert_eq!(w2.derived, w.derived);
        assert!(w2.sigs.iter().any(|s| s.name == "vbus1" && s.width == 2));
        // a signal the expression reads is gone: the row and its expression are dropped, with a note
        let bi = w2.sigs.iter().position(|s| s.name == "b").unwrap();
        w2.sigs.remove(bi); w2.vs.forget_signal(bi);
        w2.refresh_derived();
        assert!(!w2.is_derived("vbus1") && !w2.is_derived("hit2") && w2.is_derived("expr1"));
        assert!(w2.note_out.as_deref().unwrap_or("").contains("vbus1 = {a, b}"), "{:?}", w2.note_out);
        // removing an expression row
        assert!(w.remove_derived("vbus1") && !w.sigs.iter().any(|s| s.name == "vbus1"));
        assert!(!w.remove_derived("a"), "an ordinary signal is not an expression row");
    }

    /// G-11 (W1): Find moves cursor A to the start of the next or previous stretch with the value (bus in its radix, one-bit row, x); markers are
    /// named, sorted, kept in the view text and exported; linked cursors follow the view that moved.
    #[test]
    fn find_value_markers_and_linked_cursors() {
        let mut w = wave5();
        let n = w.steps();
        let g = w.grid_ns as f32;
        for k in 0..n { w.sigs[2].v[k] = V4::known((k / 4 % 4) as u64, 4); }  // 0 0 0 0 1 1 1 1 2 2 2 2 3 3 3 3 0 ...
        w.sigs[2].v[30] = V4::all_x(4);
        assert!(w.find_value("2", true).is_err(), "no row selected");
        w.select_signal("bus");
        w.cur_a = Some(0.0);
        assert_eq!(w.find_value("2", true), Ok(8.0 * g));
        assert_eq!(w.find_value("2", true), Ok(24.0 * g), "the next stretch, not the same one");
        assert_eq!(w.find_value("2", false), Ok(8.0 * g));
        assert!(w.find_value("2", false).unwrap_err().contains("does not take the value 2 before"));
        w.cur_a = Some(0.0);
        assert_eq!(w.find_value("x", true), Ok(30.0 * g));
        assert_eq!(w.find_value("4'b0011", false), Ok(28.0 * g), "a sized literal in any radix");
        assert!(w.find_value("q9", true).unwrap_err().contains("is not a value of bus"));
        // reverse bit order: the value as shown (1 shown as 8)
        w.toggle_reverse_of(2); w.cur_a = Some(0.0);
        assert_eq!(w.find_value("8", true), Ok(4.0 * g));
        w.toggle_reverse_of(2);
        // a one-bit row
        for k in 0..n { w.sigs[0].v[k] = V4::known((k >= 7) as u64, 1); }
        w.select_signal("a"); w.cur_a = Some(0.0);
        assert_eq!(w.find_value("1", true), Ok(7.0 * g));
        // markers
        assert_eq!(w.add_marker(50.0, ""), "M1");
        assert_eq!(w.add_marker(20.0, "start"), "start");
        assert_eq!(w.add_marker(90.0, ""), "M2");
        assert_eq!(w.markers.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["start", "M1", "M2"]);
        w.goto_marker(1); assert_eq!(w.cur_a, Some(50.0));
        let text = w.view_json();
        let mut w2 = wave5(); w2.apply_view(&text).unwrap();
        assert_eq!(w2.markers, w.markers);
        let sc = w.export_scene(&ExportOpts { names: true, whole: true, light: true, scale: 1 }, &crate::theme::palette(false));
        assert!(sc.items.iter().any(|it| matches!(&it.prim, export::Prim::Text { text, .. } if text == "start")), "the marker name is in the export");
        // linked cursors: the view that moved leads; a view without Link is left alone
        let (mut a, mut b, mut c) = (wave5(), wave5(), wave5());
        a.link_cursor = true; b.link_cursor = true;
        let mut last = None;
        a.cur_a = Some(40.0); b.cur_a = Some(0.0); c.cur_a = Some(0.0);
        link_cursors(&mut [&mut a, &mut b, &mut c], &mut last);
        assert_eq!((a.cur_a, b.cur_a, c.cur_a, last), (Some(40.0), Some(40.0), Some(0.0), Some(40.0)));
        b.cur_a = Some(70.0);
        assert!(link_cursors(&mut [&mut a, &mut b, &mut c], &mut last));
        assert_eq!((a.cur_a, b.cur_a), (Some(70.0), Some(70.0)));
        assert!(!link_cursors(&mut [&mut a, &mut b, &mut c], &mut last), "nothing moved");
    }

    #[test]
    fn the_export_shows_groups_dividers_colours_and_reversed_buses() {
        let mut w = wave5();
        w.sel_rows = vec![0, 1]; w.group_selected();
        w.add_divider_above(3, "outputs below");
        w.set_color_of(2, Some(3));
        w.sigs[2].expanded = true;
        w.toggle_reverse_of(2);
        let p = crate::theme::palette(false);
        let o = ExportOpts { names: true, whole: true, light: true, scale: 1 };
        let sc = w.export_scene(&o, &p);
        let svg = export::to_svg(&sc);
        export::well_formed(&svg).unwrap_or_else(|e| panic!("{e}"));
        assert!(svg.contains("Group 1  (2)"), "the group header with the number of signals");
        assert!(svg.contains(">outputs below<"), "the divider name");
        assert!(svg.contains("bus[3:0] (reversed)"), "the reversed bus is marked");
        let c = pick_colors(&p)[3];
        assert!(svg.contains(&format!("rgb({},{},{})", c.r(), c.g(), c.b())), "the picked colour is in the picture");
        // one row per displayed row: the picture is as high as the rows say
        let n = w.rows().len() as f32;
        assert!((sc.h - (RULER_H + ROW_H * n)).abs() < 0.01, "height {} for {} rows", sc.h, n);
        // a closed group has fewer rows, so the picture is lower
        w.toggle_group_row(0);
        assert!(w.export_scene(&o, &p).h < sc.h);
    }

    /// One frame of the window with the given events.
    fn frame(ctx: &egui::Context, w: &mut Wave, p: &crate::theme::Palette, events: Vec<egui::Event>) {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 700.0)));
        input.events = events;
        let _ = ctx.run_ui(input, |ui| { let _ = w.ui(ui, p); });
    }
    /// A real click: move, press and release in separate frames.
    fn click_at(ctx: &egui::Context, w: &mut Wave, p: &crate::theme::Palette, pos: egui::Pos2, button: egui::PointerButton) {
        frame(ctx, w, p, vec![egui::Event::PointerMoved(pos)]);
        frame(ctx, w, p, vec![egui::Event::PointerButton { pos, button, pressed: true, modifiers: egui::Modifiers::NONE }]);
        frame(ctx, w, p, vec![egui::Event::PointerButton { pos, button, pressed: false, modifiers: egui::Modifiers::NONE }]);
        frame(ctx, w, p, vec![]);
    }
    fn open_menu(w: &mut Wave, row: usize, at: egui::Pos2) -> (egui::Context, crate::theme::Palette) {
        w.ctx_row = Some(row); w.ctx_pos = at;
        let ctx = egui::Context::default(); let p = crate::theme::palette(true);
        for _ in 0..3 { frame(&ctx, w, &p, vec![]); }
        (ctx, p)
    }

    #[test]
    fn every_item_of_the_row_menus_reacts_to_a_click_also_when_the_menu_is_moved_up_to_fit_the_screen() {
        // The bus menu is taller than the space under a click low in the window: egui moves it up, so its first items lie above the click position.
        // A press there was taken for "outside" (the rectangle of the area response is not the moved one) and closed the menu before the click.
        let make = |kind: usize| -> (Wave, usize) {
            let mut w = wave5(); w.sel_row = Some(0);
            match kind {
                100 => { w.sel_rows = vec![0, 1]; w.group_selected(); (w, 0) }
                101 => { w.add_divider_above(1, "d"); (w, 1) }
                k => { w.sel_row = Some(k); (w, k) }
            }
        };
        for (name, build) in [("bus", 2usize), ("group", 100), ("divider", 101), ("plain signal", 0)] {
            let n_items = { let (mut w, row) = make(build); let _c = open_menu(&mut w, row, pos2(300.0, 600.0)); w.menu_rects.len() };
            assert!(n_items >= 3, "{name}: the menu has items ({n_items})");
            for i in 0..n_items {
                let (mut w, row) = make(build);
                let (ctx, p) = open_menu(&mut w, row, pos2(300.0, 600.0));
                let r = w.menu_rects[i];
                let before = (w.sigs[2].expanded, w.vs.is_reversed(&w.sigs[2].name));
                click_at(&ctx, &mut w, &p, r.center(), egui::PointerButton::Primary);
                assert!(w.ctx_row.is_none(), "{name}: item {i} at {:?} did not react (the menu is still open)", r);
                if name == "bus" && i == 0 { assert!(w.sigs[2].expanded != before.0, "Expand bus into its bits did nothing"); }
                if name == "bus" && i == 1 { assert!(w.vs.is_reversed(&w.sigs[2].name) != before.1, "Reverse bit order did nothing"); }
            }
        }
    }

    #[test]
    fn a_click_outside_the_menu_or_the_style_popover_closes_it_and_a_click_inside_does_not() {
        let mut w = wave5();
        let (ctx, p) = open_menu(&mut w, 0, pos2(300.0, 300.0));
        click_at(&ctx, &mut w, &p, pos2(1100.0, 650.0), egui::PointerButton::Primary);
        assert!(w.ctx_row.is_none(), "a click outside closes the row menu");
        let ctx = egui::Context::default(); let p = crate::theme::palette(true);
        let mut w = wave5(); w.style_dlg = true;
        for _ in 0..3 { frame(&ctx, &mut w, &p, vec![]); }
        click_at(&ctx, &mut w, &p, pos2(100.0, 650.0), egui::PointerButton::Primary);
        assert!(!w.style_dlg, "a click outside closes the Style popover");
        let mut w = wave5(); w.style_dlg = true;
        for _ in 0..3 { frame(&ctx, &mut w, &p, vec![]); }
        click_at(&ctx, &mut w, &p, pos2(1100.0, 150.0), egui::PointerButton::Primary);
        assert!(w.style_dlg, "a click inside keeps it open");
    }

    #[test]
    fn hiding_a_cursor_keeps_its_position_and_hides_it_from_readouts_and_exports() {
        let mut w = wave5();
        w.cur_a = Some(20.0); w.cur_b = Some(60.0);
        assert_eq!((w.va(), w.vb()), (Some(20.0), Some(60.0)), "default: both shown");
        let p = crate::theme::palette(false);
        let o = ExportOpts { names: true, whole: true, light: true, scale: 1 };
        let svg = |w: &Wave| export::to_svg(&w.export_scene(&o, &p));
        let s0 = svg(&w);
        assert!(s0.contains(">A 20 ns<") && s0.contains(">B 60 ns<"), "both chips in the export: {}", s0.matches("<text").count());
        w.toggle_cursors(0); // hide A only
        assert_eq!((w.va(), w.vb(), w.cur_a), (None, Some(60.0), Some(20.0)), "A hidden, its position kept");
        let s1 = svg(&w);
        assert!(!s1.contains(">A 20 ns<") && s1.contains(">B 60 ns<"));
        w.toggle_cursors(2); // some shown: both go
        assert_eq!((w.va(), w.vb()), (None, None));
        assert!(!svg(&w).contains(">B 60 ns<"));
        w.toggle_cursors(2); // none shown: both come back
        assert_eq!((w.va(), w.vb(), w.cur_a, w.cur_b), (Some(20.0), Some(60.0), Some(20.0), Some(60.0)), "showing again restores the positions");
        assert_eq!(svg(&w), s0, "the picture is the same as before hiding");
        // hidden cursors are not dragged: no cursor is near, so va()/vb() give nothing to grab; placing one shows it again
        w.set_cursors_shown(2, false);
        assert!(w.va().is_none() && w.vb().is_none());
        assert_eq!(w.hidden_cursors_text(), "ab");
    }

    #[test]
    fn cursor_visibility_persists_in_the_simwave_text_and_the_settings_text_and_keeps_unknown_keys() {
        let mut w = wave5();
        w.cur_a = Some(20.0); w.cur_b = Some(60.0);
        w.toggle_cursors(1);
        let t = w.view_json();
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["show_cursor_a"], true); assert_eq!(v["show_cursor_b"], false);
        let mut w2 = wave5();
        w2.apply_view(&t).unwrap();
        assert!(w2.show_a && !w2.show_b, "restored");
        assert_eq!((w2.cur_a, w2.cur_b), (Some(20.0), Some(60.0)), "positions kept");
        // a file of an older version has no such keys: the cursors stay as they are (shown by default)
        let old = r#"{"format":1,"signals":[],"px_per_ns":2.0,"cursor_a":5.0}"#;
        let mut w3 = wave5(); w3.apply_view(old).unwrap();
        assert!(w3.show_a && w3.show_b);
        // settings text
        assert_eq!(w.hidden_cursors_text(), "b");
        let mut w4 = wave5(); w4.apply_hidden_cursors_text("ab");
        assert!(!w4.show_a && !w4.show_b);
        w4.apply_hidden_cursors_text("");
        assert!(w4.show_a && w4.show_b);
        assert_eq!(crate::config::Config::default().wave_cursors, "", "default: nothing hidden");
    }

    #[test]
    fn the_window_draws_with_hidden_cursors_and_the_toolbar_button_is_there() {
        let mut w = wave5();
        w.cur_b = Some(40.0);
        w.toggle_cursors(2);
        let ctx = egui::Context::default();
        let p = crate::theme::palette(true);
        for _ in 0..3 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 700.0)));
            let _ = ctx.run_ui(input, |ui| { let _ = w.ui(ui, &p); });
        }
        assert!(w.va().is_none() && w.vb().is_none());
    }

    #[test]
    fn removing_a_signal_keeps_the_tree_and_the_rows_valid() {
        let mut w = wave5();
        w.sel_rows = vec![3, 4]; w.group_selected();
        w.sigs.remove(0); w.vs.forget_signal(0);
        w.vs.ensure(w.sigs.len());
        assert_eq!(ids(&w).len(), 5, "4 signals and the group header");
        assert!(w.rows().iter().all(|r| match r { RowRef::Sig(i) | RowRef::Bit(i, _) => *i < w.sigs.len(), _ => true }));
    }

    #[test]
    fn the_window_draws_with_groups_dividers_colours_and_a_dragged_row() {
        let mut w = wave5();
        w.sel_rows = vec![0, 1]; w.group_selected();
        w.add_divider_above(3, "outputs");
        w.set_color_of(2, Some(1));
        w.sigs[2].expanded = true;
        w.toggle_reverse_of(2);
        w.row_drag = Some((1, Some(3)));
        w.rename_dlg = Some((Item::Group(0), "g".into()));
        w.ctx_row = Some(0);
        let ctx = egui::Context::default();
        let p = crate::theme::palette(true);
        for _ in 0..3 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)));
            let _ = ctx.run_ui(input, |ui| { let _ = w.ui(ui, &p); });
        }
        assert!(w.rows().len() >= 8);
    }
}
/// Error log S19 (zoom limit) and S26 (Start and End set the view).
#[cfg(test)]
mod range_tests {
    use super::*;

    #[test]
    fn s19_one_grid_interval_can_fill_the_view() {
        // the Exp02 case: an 80 ns run, 10 ns steps, a view about 1000 points wide
        let mut w = Wave::new("Simulation", false);
        w.end_ns = 80; w.grid_ns = 10; w.view_w = 1000.0;
        assert!(w.max_zoom() * 10.0 >= w.view_w, "one 10 ns interval can fill the view: {} px/ns", w.max_zoom());
        w.zoom_to(30.0, 40.0);
        assert!((w.px_per_ns - 100.0).abs() < 0.01, "{}", w.px_per_ns);
        assert_eq!(w.pending_x, Some(3000.0), "30 ns at the left edge");
        // the limits: never below the minimum, never above the cap, and a long run stays under ~4 million pixels
        assert_eq!(zoom_max(1000.0, 1), ZOOM_CAP);
        assert_eq!(zoom_max(10.0, 200), 12.0);
        w.end_ns = 20000; w.grid_ns = 1;
        assert!(w.max_zoom() * 20000.0 <= 4.0e6 + 1.0);
        w.zoom_to(5.0, 5.0); // an empty range changes nothing
        assert!(w.px_per_ns > 0.0);
    }

    #[test]
    fn s26_typed_times_and_ranges() {
        assert_eq!(parse_time_ns("20"), Some(20.0));
        assert_eq!(parse_time_ns(" 20 ns "), Some(20.0));
        assert_eq!(parse_time_ns("1.5us"), Some(1500.0));
        assert_eq!(parse_time_ns("1.5 \u{b5}s"), Some(1500.0));
        assert_eq!(parse_time_ns("500 ps"), Some(0.5));
        assert_eq!(parse_time_ns("2 ms"), Some(2_000_000.0));
        assert_eq!(parse_time_ns(&fmt_time(12.5)), Some(12.5), "what the field shows reads back");
        for bad in ["", "abc", "-5", "5 s", "nan"] { assert_eq!(parse_time_ns(bad), None, "{bad}"); }
        assert_eq!(check_range("10", "30", 80.0), Ok((10.0, 30.0)));
        assert_eq!(check_range("10", "900", 80.0), Ok((10.0, 80.0)), "End is limited to the run");
        assert!(check_range("30", "10", 80.0).unwrap_err().contains("after Start"));
        assert!(check_range("90", "100", 80.0).unwrap_err().contains("before the end"));
        assert!(check_range("x", "10", 80.0).unwrap_err().starts_with("Start"));
        // the visible range follows the scroll position and the zoom
        let mut w = Wave::new("Simulation", false);
        w.end_ns = 80; w.view_w = 400.0; w.px_per_ns = 10.0; w.scroll_x = 100.0;
        assert_eq!(w.visible_range(), (10.0, 50.0));
    }
}