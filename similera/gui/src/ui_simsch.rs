// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-18 schematic editor, steps S2 and S3 (report 56 section 9): the sheet (grid, pan, zoom, fit), the primitive library, placing symbols, selection
// (click, Shift+click, box), moving (whole grid units; wire ends on a moved pin follow it), rotating, flipping, deleting, a properties strip (S2); the
// wire tool, net and bus labels, copy, cut and paste, undo and redo (S3). The project tab and menu are step S4. The workflow follows the common
// convention "place symbols, then wire" (DEC-90). The document is `similera_core::simsch::Doc`; after each finished edit it is analysed again
// (connectivity and ERC), so the status line always shows the rule check, and the state before the edit goes on the undo stack (one step per
// finished gesture, report 56 section 7). Mouse: left click selects or places, left drag on a symbol moves the selection, left drag on the background
// draws a selection box, right or middle drag pans, the wheel zooms around the pointer. Wire tool: a click starts a wire, each further click adds an
// orthogonal leg (Space swaps the corner), a click on a pin or on another wire, a second click on the same point or Enter ends it, Backspace takes
// the last point back, Esc drops it. Keys (pointer over the sheet or the sheet has the focus): W wire, L label, R rotate, F flip, Delete, arrows
// nudge, Ctrl+A select all, Ctrl+C / Ctrl+X / Ctrl+V, Ctrl+Z undo, Ctrl+Y or Ctrl+Shift+Z redo, Home fit, Esc ends the tool or clears the
// selection. Copy puts the selection on the system clipboard as `.simsch` text, so it can be pasted into another schematic window. All colours come
// from the theme's `Palette`. S7 (GS-19b): after a run the sheet shows each net's value at the waveform's cursor A (`SimView`), a click on a net
// adds it to the waveform, and the waveform's selected signal is highlighted.
use crate::simsch_symbols::{self as sym, Ink, Xf};
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use similera_core::messages::Sev;
use similera_core::simsch::{self, Analysis, Dir, Doc, Member, NetName, Part, Port, Prim};
use std::collections::{BTreeSet, HashSet};

/// Undo steps kept per document (acceptance 5 needs 50).
pub const UNDO_CAP: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item { Part(usize), Port(usize), Wire(usize), Label(usize), Note(usize) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool { Select, Place(Prim), Port(Dir), Wire, /** a bus line */ Bus, Label, /** a module of the project: index into `State::modules` */ Block(usize) }

impl Tool {
    pub fn title(self) -> &'static str { match self { Tool::Select => "Select", Tool::Place(p) => p.title(), Tool::Port(Dir::Input) => "Input port", Tool::Port(Dir::Output) => "Output port", Tool::Wire => "Wire", Tool::Bus => "Bus", Tool::Label => "Net label", Tool::Block(_) => "Module block" } }
}

/// A module of the project offered as a block: the file it is in, its name, and its pins (or why it cannot be a block).
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleEntry { pub file: String, pub module: String, pub block: Result<simsch::Block, String> }

/// The modules a schematic of module `own` may place as blocks: the other schematics of the project (`sheets`: file and drawing; their ports are the
/// pins, so they are listed before their Verilog is generated) and the modules of the Verilog design sources (a schematic's generated `.v` is
/// skipped: the drawing is the authority). Not `own`, and not a module that contains `own` directly or through others (it is listed, dim, with the
/// chain): a module cannot contain itself.
pub fn module_entries(sources: &[(String, &str)], sheets: &[(String, &Doc)], own: &str) -> Vec<ModuleEntry> {
    let mut v: Vec<ModuleEntry> = vec![];
    for (file, d) in sheets {
        if d.module == own || v.iter().any(|e| e.module == d.module) { continue; }
        v.push(ModuleEntry { file: file.clone(), module: d.module.clone(), block: simsch::schematic_block(d) });
    }
    let mut known: Vec<String> = sheets.iter().map(|(_, d)| d.module.clone()).collect();
    for (_, text) in sources { known.extend(similera_core::project::module_names(text)); }
    let mut uses: std::collections::HashMap<String, Vec<String>> = Default::default();
    for (_, d) in sheets { uses.insert(d.module.clone(), simsch::schematic_uses(d)); }
    for (file, text) in sources {
        for (m, u) in simsch::verilog_uses(text, &known) { uses.entry(m).or_insert(u); }
        for (m, b) in simsch::source_blocks(text) {
            if m == own || v.iter().any(|e| e.module == m) { continue; }
            v.push(ModuleEntry { file: file.clone(), module: m, block: b });
        }
    }
    for e in v.iter_mut().filter(|e| e.block.is_ok()) {
        if let Some(chain) = simsch::containment(&uses, &e.module, own) {
            e.block = Err(format!("it contains this schematic ({}): a module cannot contain itself", chain.join(" > ")));
        }
    }
    v.sort_by(|a, b| a.module.cmp(&b.module));
    v
}

/// What the view tells its host.
#[derive(Default, Debug)]
pub struct Out {
    pub toast: Option<String>, pub changed: bool,
    /// the Simulate button (S5): the host checks, generates and simulates
    pub simulate: bool,
    /// text of a Copy or Cut for the system clipboard: the host writes it (this eframe build has no clipboard support, so `copy_text` alone
    /// does nothing; the shell uses `export::copy_text_to_clipboard`, S6 audit finding)
    pub copied: Option<String>,
    /// GS-19b: a net was clicked while simulated values are shown: its Verilog name, for the host to add to the waveform
    pub probe: Option<String>,
    /// GS-19b: the step buttons: move the waveform's cursor A by this many grid steps
    pub cursor_step: Option<i32>,
    /// Open module was clicked for a block: the host opens the schematic or Verilog source that defines this module
    pub open_module: Option<String>,
    /// Show in RTL viewer was clicked for a part: its id (the host selects the box of its line of the generated Verilog)
    pub viewer_part: Option<String>,
}

/// GS-19b: the result of a simulation of this schematic, shown on the drawing. `doc` is the drawing that was simulated: values are shown only while the
/// sheet is that drawing (an edit hides them until the next run). The host sets `t_ns` (the waveform's cursor A) and `hi` (the waveform's selected
/// signal) every frame.
pub struct SimView {
    pub doc: Doc,
    pub vcd: std::sync::Arc<similera_core::vcd::Vcd>,
    pub vars: Vec<Option<simsch::NetVar>>,
    pub t_ns: Option<f32>,
    pub hi: Option<String>,
}

/// The scope of the schematic's module in the dump of the waveform editor's testbench (`wave::to_testbench`: module `vwf_tb`, instance `dut`).
pub const SIM_SCOPE: &str = "vwf_tb.dut";

/// A wire that is not selected but has an end on a pin of the selection: that end follows the move.
#[derive(Clone, Debug)]
struct Rubber { wire: usize, pts: Vec<(i32, i32)>, start: bool, end: bool, anchors: HashSet<(i32, i32)> }

enum Drag { Move { from: (i32, i32), orig: Vec<(Item, Vec<(i32, i32)>)>, rubber: Vec<Rubber>, moved: (i32, i32) }, Boxed { from: Pos2, to: Pos2 } }

pub const LIB_W: f32 = 236.0;
/// The library folded to its pictures: two in a row.
const LIB_W_ICONS: f32 = 92.0;

pub struct State {
    pub doc: Doc,
    pub analysis: Analysis,
    pub sel: BTreeSet<Item>,
    pub tool: Tool,
    /// rotation, flip and input count of the symbol being placed
    pub ghost_rot: u8,
    pub ghost_flip: bool,
    pub ghost_inputs: u8,
    zoom: f32,
    pan: Vec2,
    fit: bool,
    drag: Option<Drag>,
    pub filter: String,
    /// number of finished document edits; the host compares it with the count at the last save
    pub edits: u64,
    canvas: Option<Rect>,
    hover: Option<(i32, i32)>,
    prop_key: Option<Item>,
    prop_buf: String,
    toast: Option<String>,
    /// points of the wire being drawn (empty when none)
    pub wire: Vec<(i32, i32)>,
    /// the next leg goes vertical first (Space swaps)
    pub wire_vfirst: bool,
    /// name the Label tool places next (`x`, `d[2]` or `d[3:0]`)
    pub label_name: String,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    /// the document as it was after the last finished edit (what goes on the undo stack at the next one)
    last: Doc,
    clip: Option<Doc>,
    /// an item to bring to the middle of the sheet at the next frame (a click on a rule-check message, S4)
    center: Option<Item>,
    /// the host can simulate (the shell sets it; the stand-alone window has no flow)
    pub show_simulate: bool,
    /// reads the system clipboard's text for Ctrl+V when no Paste event came (the shell: `export::clipboard_text`); None: only the last copy of this view
    pub clip_read: Option<fn() -> Option<String>>,
    /// GS-19b: simulated values on the drawing (None: no run, or cleared)
    pub sim: Option<SimView>,
    /// modules of the project that can be placed as blocks (the host fills it; `modules_key` tells it when the sources changed)
    pub modules: Vec<ModuleEntry>,
    pub modules_key: u64,
    /// the library shows the Modules page instead of the symbols
    pub lib_modules: bool,
    /// give the keyboard back to the sheet at the next frame (after a toolbar button or a library pick: Ctrl+Z, R or F then act at once)
    refocus: bool,
    /// the caption of the next properties text field (its accessible name)
    prop_label: Option<egui::Id>,
    /// Open module was clicked for a block: its module, for the host (`Out::open_module`)
    open_req: Option<String>,
    /// the text of the Find net box
    pub find_text: String,
    /// A narrow pane: the row behind "More" is shown.
    more: bool,
    /// the library shows pictures only: chosen by the user, else in a narrow pane
    lib_icons: Option<bool>,
    /// where the Find net box was drawn last frame (tests)
    find_rect: Option<Rect>,
    /// a part's id for the RTL viewer (Show in RTL viewer, or a selection made here while the viewer shows this module)
    viewer_req: Option<String>,
}

/// Drops repeated points and middle points that lie on the line between their neighbours.
pub fn tidy(pts: &[(i32, i32)]) -> Vec<(i32, i32)> { tidy_with(pts, &|_| true) }

/// As `tidy`, and also cuts back a leg that turns back on itself (a spike, left when a move makes a wire straight: its turning point would show as a
/// junction) when `free` says nothing connects on the part that is cut away.
pub fn tidy_with(pts: &[(i32, i32)], free: &dyn Fn((i32, i32)) -> bool) -> Vec<(i32, i32)> {
    let mut v: Vec<(i32, i32)> = vec![];
    for p in pts { if v.last() != Some(p) { v.push(*p); } }
    let in_line = |a: (i32, i32), b: (i32, i32), c: (i32, i32)| (b.0 - a.0) as i64 * (c.1 - a.1) as i64 - (b.1 - a.1) as i64 * (c.0 - a.0) as i64 == 0;
    let mut k = 1;
    while k + 1 < v.len() {
        let (a, b, c) = (v[k - 1], v[k], v[k + 1]);
        if a == c {
            // out and straight back to the same point: the whole leg goes when nothing uses it
            let n = (b.0 - a.0).abs().max((b.1 - a.1).abs());
            let d = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
            if in_line(a, b, c) && (1..=n).all(|t| free((a.0 + d.0 * t, a.1 + d.1 * t))) { v.drain(k..k + 2); if k > 1 { k -= 1; } } else { k += 1; }
            continue;
        }
        // a corner where another wire ends (a T junction) is kept even when in line: a later stretch of this segment must not leave the T behind
        let drop = if on_seg(b, a, c) { free(b) } else if in_line(a, b, c) {
            // the grid points covered by a-b-c but not by a-c are lost: allowed only when none of them is in use
            let lost = |s: (i32, i32), e: (i32, i32)| { let n = (e.0 - s.0).abs().max((e.1 - s.1).abs()); let d = ((e.0 - s.0).signum(), (e.1 - s.1).signum()); (0..=n).map(move |t| (s.0 + d.0 * t, s.1 + d.1 * t)) };
            lost(a, b).chain(lost(b, c)).filter(|q| !on_seg(*q, a, c)).all(|q| free(q))
        } else { false };
        if drop { v.remove(k); if k > 1 { k -= 1; } } else { k += 1; }
    }
    v
}

/// Wire clean-up after a finished edit: each wire tidied, wires of fewer than two points dropped, and two wires that meet end to end at a point where
/// nothing else is (no pin, port, label or third wire) joined into one, so a joint that has become straight disappears. Connectivity is unchanged.
pub fn clean_wires(d: &Doc) -> Vec<simsch::Wire> {
    let fixed: HashSet<(i32, i32)> = d.parts.iter().flat_map(|p| p.pins().into_iter().map(|x| x.1)).chain(d.ports.iter().map(|p| p.pin())).chain(d.labels.iter().map(|l| (l.x, l.y))).collect();
    // a point is free for a wire when no pin, port, label or point of another wire is on it (a spike may only be cut back over free points)
    let tidy_in = |ws: &[simsch::Wire], i: usize, pts: &[(i32, i32)]| -> Vec<(i32, i32)> {
        let others: HashSet<(i32, i32)> = ws.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, w)| w.pts.iter().copied()).collect();
        tidy_with(pts, &|q| !fixed.contains(&q) && !others.contains(&q))
    };
    let mut ws: Vec<simsch::Wire> = d.wires.clone();
    for i in 0..ws.len() { let t = tidy_in(&ws, i, &ws[i].pts.clone()); ws[i].pts = t; }
    ws.retain(|w| w.pts.len() >= 2);
    loop {
        let mut joined = false;
        'outer: for i in 0..ws.len() {
            for end_i in [false, true] {
                let p = if end_i { *ws[i].pts.last().unwrap() } else { ws[i].pts[0] };
                if fixed.contains(&p) { continue; }
                // every other wire that touches p: exactly one, and only by an end
                let touch: Vec<usize> = (0..ws.len()).filter(|&j| j != i && ws[j].pts.windows(2).any(|s| on_seg(p, s[0], s[1]))).collect();
                if touch.len() != 1 { continue; }
                let j = touch[0];
                if ws[j].bus != ws[i].bus { continue; } // a wire and a bus never become one line
                let (a0, a1) = (ws[j].pts[0], *ws[j].pts.last().unwrap());
                if a0 != p && a1 != p { continue; }
                let mut a = ws[i].pts.clone(); if !end_i { a.reverse(); }          // a ends at p
                let mut b = ws[j].pts.clone(); if a1 == p { b.reverse(); }        // b starts at p
                a.extend(b.into_iter().skip(1));
                ws.remove(j);
                let i = if j < i { i - 1 } else { i };
                ws[i].pts = tidy_in(&ws, i, &a);
                joined = true;
                break 'outer;
            }
        }
        if !joined { break; }
    }
    ws.retain(|w| w.pts.len() >= 2);
    ws
}

/// Moves the last point of a wire by `d` and keeps the wire orthogonal: the leg into the pin keeps its direction, a corner is added if needed.
fn stretch_end(pts: &mut Vec<(i32, i32)>, d: (i32, i32)) {
    let n = pts.len();
    if n < 2 { return; }
    let (e, q) = (pts[n - 1], pts[n - 2]);
    let horizontal = q.1 == e.1;
    let e2 = (e.0 + d.0, e.1 + d.1);
    pts[n - 1] = e2;
    if q.0 != e2.0 && q.1 != e2.1 { pts.insert(n - 1, if horizontal { (q.0, e2.1) } else { (e2.0, q.1) }); }
}

fn stretch(r: &Rubber, d: (i32, i32)) -> Vec<(i32, i32)> {
    if r.start && r.end { return r.pts.iter().map(|p| (p.0 + d.0, p.1 + d.1)).collect(); }
    let mut v = r.pts.clone();
    if r.end { stretch_end(&mut v, d); }
    if r.start { v.reverse(); stretch_end(&mut v, d); v.reverse(); }
    tidy_with(&v, &|q| !r.anchors.contains(&q))
}

/// The next name after `n3` is `n4`, after `d[2]` is `d[3]`; a bus or a name without a number stays.
pub fn bump_name(s: &str) -> String {
    match simsch::parse_name(s) {
        Ok(NetName::Tap(b, k)) => format!("{b}[{}]", k + 1),
        Ok(NetName::Scalar(b)) => {
            let stem = b.trim_end_matches(|c: char| c.is_ascii_digit());
            match b[stem.len()..].parse::<u64>() { Ok(n) if !stem.is_empty() => format!("{stem}{}", n + 1), _ => b }
        }
        _ => s.trim().to_string(),
    }
}

pub fn library() -> Vec<Tool> {
    let mut v: Vec<Tool> = vec![Tool::Port(Dir::Input), Tool::Port(Dir::Output)];
    v.extend(Prim::ALL.iter().map(|p| Tool::Place(*p)));
    v
}

/// The library entries whose title or file name contains `filter` (case ignored).
pub fn library_matches(filter: &str) -> Vec<Tool> {
    let f = filter.trim().to_ascii_lowercase();
    library().into_iter().filter(|t| f.is_empty() || t.title().to_ascii_lowercase().contains(&f) || matches!(t, Tool::Place(p) if p.name().contains(&f))).collect()
}

fn dist_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
    (a + ab * t - p).length()
}

/// The text of a simulated net value on the drawing: `0`, `1`, `x`, `z` for one bit; `hA5` for a known bus, its bits (with x and z) otherwise.
pub fn val_text(v: similera_core::value4::V4, w: u8) -> String {
    if w <= 1 { return v.bit(0).ch().to_ascii_lowercase().to_string(); }
    if v.is_known() { format!("h{:X}", v.v) } else { v.to_bin(w).to_ascii_lowercase() }
}

/// Height of a library entry and the size of its symbol drawing.
const LIB_ROW_H: f32 = 28.0;
const LIB_ICON: Vec2 = vec2(34.0, 22.0);

/// A library entry: the symbol drawn small on the left, the name beside it; selectable like a label (its accessible name is the title).
fn lib_entry(ui: &mut Ui, p: &Palette, t: Tool, on: bool, w: f32, inputs: u8) -> egui::Response {
    let font = FontId::proportional(13.0);
    let gal = ui.painter().layout(t.title().to_string(), font, p.text, w - LIB_ICON.x - 10.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, LIB_ROW_H.max(gal.size().y + 6.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, t.title()));
    if !ui.is_rect_visible(rect) { return resp; }
    let pt = ui.painter();
    if on { pt.rect_filled(rect, CornerRadius::same(3), p.accent_soft); } else if resp.hovered() { pt.rect_filled(rect, CornerRadius::same(3), p.hover); }
    let icon = Rect::from_min_size(pos2(rect.min.x + 3.0, rect.center().y - LIB_ICON.y * 0.5), LIB_ICON);
    let ink = Ink { stroke: if on { p.accent } else { p.text }, fill: p.raised, text: p.dim, width: 1.2 };
    lib_icon(pt, icon, t, inputs, &ink);
    pt.galley(pos2(icon.max.x + 6.0, rect.center().y - gal.size().y * 0.5), gal, p.text);
    resp
}

/// The symbol of a library entry, scaled into `r` (gates with the input count chosen now).
pub fn lib_icon(pt: &egui::Painter, r: Rect, t: Tool, inputs: u8, ink: &Ink) {
    let n = if matches!(t, Tool::Place(pr) if pr.multi_input()) { inputs.clamp(simsch::MIN_INPUTS, simsch::MAX_INPUTS) } else { 2 };
    // extent in grid units: the body and every pin
    let part = match t { Tool::Place(prim) => { let mut part = Part::new("", prim, 0, 0); part.inputs = n; Some(part) } _ => None };
    lib_icon_of(pt, r, part, if let Tool::Port(d) = t { Some(d) } else { None }, ink);
}

/// A part or a port drawn into `r`, scaled to fit (a module block too).
fn lib_icon_of(pt: &egui::Painter, r: Rect, part: Option<Part>, port: Option<Dir>, ink: &Ink) {
    let (x0, y0, x1, y1, part, port) = match (part, port) {
        (Some(part), _) => {
            let prim = part.prim;
            let (a, b, c, d) = part.body();
            let (mut x0, mut y0, mut x1, mut y1) = (a as f32, b as f32, c as f32, d as f32);
            for (_, q) in part.pins() { x0 = x0.min(q.0 as f32); y0 = y0.min(q.1 as f32); x1 = x1.max(q.0 as f32); y1 = y1.max(q.1 as f32); }
            if matches!(prim, Prim::Vcc | Prim::Gnd) { x0 -= 0.5; x1 += 0.5; }
            (x0, y0, x1, y1, Some(part), None)
        }
        (None, Some(dir)) => (0.0, -0.6, 3.0, 0.6, None, Some(Port::new("", "", dir, 0, 0))),
        _ => return,
    };
    let px = ((r.width() - 2.0) / (x1 - x0).max(1.0)).min((r.height() - 2.0) / (y1 - y0).max(1.0)).min(5.0);
    let c = r.center();
    let xf = Xf { origin: pos2(c.x - (x0 + x1) * 0.5 * px, c.y - (y0 + y1) * 0.5 * px), px };
    let pt = pt.with_clip_rect(r);
    if let Some(part) = part { sym::draw_part(&pt, &xf, &part, ink); }
    if let Some(port) = port { sym::draw_port(&pt, &xf, &port, ink); }
}

/// The button that folds the library to its pictures, or unfolds it.
fn fold_button(ui: &mut Ui, p: &Palette, folded: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    // drawn and named here: the program simsch_view uses this file without the modules a11y and docks
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if folded { "Show the names of the symbols" } else { "Show pictures only" }));
    if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
    let d = if folded { 2.0 } else { -2.0 };
    for dx in [-3.0, 3.0] { let c = r.center() + vec2(dx, 0.0); for y in [-4.0, 4.0] { ui.painter().line_segment([c + vec2(-d, y), c + vec2(d, 0.0)], Stroke::new(1.6, p.dim)); } }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if folded { "Show the names of the symbols, the search and the project's modules" } else { "Show pictures only: more room for the drawing" })
}

/// A library entry for a module: its block drawn small and the module name (dim when it cannot be a block); the accessible name is "Module <name>".
fn block_entry(ui: &mut Ui, p: &Palette, e: &ModuleEntry, on: bool, w: f32) -> egui::Response {
    let font = FontId::proportional(13.0);
    let col = if e.block.is_ok() { p.text } else { p.dim };
    let gal = ui.painter().layout(e.module.clone(), font, col, w - LIB_ICON.x - 10.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, LIB_ROW_H.max(gal.size().y + 6.0)), if e.block.is_ok() { Sense::click() } else { Sense::hover() });
    let name = format!("Module {}", e.module);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, e.block.is_ok(), on, &name));
    if !ui.is_rect_visible(rect) { return resp; }
    let pt = ui.painter();
    if on { pt.rect_filled(rect, CornerRadius::same(3), p.accent_soft); } else if resp.hovered() && e.block.is_ok() { pt.rect_filled(rect, CornerRadius::same(3), p.hover); }
    let icon = Rect::from_min_size(pos2(rect.min.x + 3.0, rect.center().y - LIB_ICON.y * 0.5), LIB_ICON);
    match &e.block {
        Ok(b) => {
            // the box alone (no pin names: they are unreadable at this size)
            let ink = Ink { stroke: if on { p.accent } else { p.text }, fill: p.raised, text: Color32::TRANSPARENT, width: 1.2 };
            let mut shape = b.clone(); shape.module.clear(); for q in &mut shape.pins { q.name = "x".into(); q.width = 1; }
            lib_icon_of(pt, icon, Some(Part::new_block("", shape, 0, 0)), None, &ink);
        }
        Err(_) => crate::icons::paint(pt, icon.center(), 8.0, crate::icons::Icon::Block, p.dim),
    }
    pt.galley(pos2(icon.max.x + 6.0, rect.center().y - gal.size().y * 0.5), gal, col);
    resp
}

/// A toolbar button with an own icon before its text (the accessible name is the text).
fn icon_button(ui: &mut Ui, icon: crate::icons::Icon, icon_col: Option<Color32>, label: &str, enabled: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let pad = ui.spacing().button_padding;
    let gal = ui.painter().layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let isz = 14.0;
    let size = vec2(pad.x * 2.0 + isz + 5.0 + gal.size().x, gal.size().y.max(isz) + pad.y * 2.0).max(ui.spacing().interact_size);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let vis = if enabled { *ui.style().interact(&resp) } else { ui.visuals().widgets.noninteractive };
        let txt = if enabled { vis.text_color() } else { ui.visuals().weak_text_color() };
        ui.painter().rect(rect.expand(vis.expansion), vis.corner_radius, vis.weak_bg_fill, vis.bg_stroke, StrokeKind::Inside);
        let ic = pos2(rect.min.x + pad.x + isz * 0.5, rect.center().y);
        crate::icons::paint(ui.painter(), ic, isz * 0.45, icon, if enabled { icon_col.unwrap_or(txt) } else { txt });
        ui.painter().galley_with_override_text_color(pos2(ic.x + isz * 0.5 + 5.0, rect.center().y - gal.size().y * 0.5), gal, txt);
    }
    resp
}

/// The colour of a simulated value (the waveform's colours): 1 the output trace, 0 dim, X and Z as the waveform draws them, a known bus the bus colour.
pub fn value_col(p: &Palette, v: similera_core::value4::V4, w: u8) -> Color32 {
    use similera_core::value4::Bit4;
    if w > 1 { return if v.is_known() { p.wave.bus_stroke } else if v.x != 0 { p.wave.x_stroke } else { p.wave.z_line }; }
    match v.bit(0) { Bit4::H => p.wave.trace_output, Bit4::L => p.wave.dim_text, Bit4::X => p.wave.x_stroke, Bit4::Z => p.wave.z_line }
}

/// The direction (one grid step) in which pin `k` of `part` points away from its body, on the sheet (rotation and flip applied).
pub fn pin_outward(part: &Part, k: usize) -> (i32, i32) {
    let Some(pd) = part.pin_defs().into_iter().nth(k) else { return (1, 0) };
    let (x0, y0, x1, y1) = part.body();
    let local = if pd.dx >= x1 { (1, 0) } else if pd.dx <= x0 { (-1, 0) } else if pd.dy >= y1 { (0, 1) } else if pd.dy <= y0 { (0, -1) } else { (1, 0) };
    simsch::xform(local.0, local.1, part.rot, part.flip)
}

fn alpha(c: Color32, a: u8) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a) }

impl State {
    pub fn new(mut doc: Doc) -> State {
        // a drawing saved before the wire clean-up may hold spikes and straight joints: shown clean, written at the next edit (connectivity is unchanged)
        doc.wires = clean_wires(&doc);
        let analysis = simsch::analyse(&doc);
        let last = doc.clone();
        State {
            doc, analysis, sel: BTreeSet::new(), tool: Tool::Select, ghost_rot: 0, ghost_flip: false, ghost_inputs: 2, zoom: 1.6, pan: vec2(40.0, 40.0), fit: true, drag: None,
            filter: String::new(), edits: 0, canvas: None, hover: None, prop_key: None, prop_buf: String::new(), toast: None,
            wire: vec![], wire_vfirst: false, label_name: "n1".into(), undo: vec![], redo: vec![], last, clip: None, center: None, show_simulate: false, clip_read: None, sim: None,
            modules: vec![], modules_key: 0, lib_modules: false, refocus: false, prop_label: None, open_req: None, more: false, lib_icons: None, find_text: String::new(), find_rect: None, viewer_req: None,
        }
    }

    /// GS-19b: attaches a run of `doc` (the drawing that was simulated) and its dump.
    pub fn set_sim(&mut self, mut doc: Doc, vcd: std::sync::Arc<similera_core::vcd::Vcd>) {
        doc.wires = clean_wires(&doc); // as the sheet shows a loaded drawing (same nets)
        // the saved text is written with sorted lists: when it is the sheet's drawing, keep the sheet's own order so that the groups match
        let doc = if simsch::to_text(&self.doc) == simsch::to_text(&doc) { self.doc.clone() } else { doc };
        let vars = simsch::net_vars(&simsch::analyse(&doc), &vcd, SIM_SCOPE);
        let (t_ns, hi) = self.sim.as_ref().map_or((None, None), |s| (s.t_ns, s.hi.clone()));
        self.sim = Some(SimView { doc, vcd, vars, t_ns, hi });
    }

    /// Whether the values of the run belong to the drawing as it is now.
    pub fn sim_current(&self) -> bool { self.sim.as_ref().map_or(false, |s| s.doc == self.doc) }

    /// GS-19b: the value (and width) of every net at the cursor, by group; None when no values are shown (no run, the drawing changed, no cursor).
    pub fn sim_values(&self) -> Option<Vec<Option<(similera_core::value4::V4, u8)>>> {
        let s = self.sim.as_ref()?;
        if s.doc != self.doc { return None; }
        let t = s.t_ns? as f64;
        Some(s.vars.iter().map(|v| v.map(|nv| (simsch::net_value(&s.vcd, nv, t), nv.width))).collect())
    }

    /// The nets (groups) the waveform's selected signal names: the cross-probe highlight.
    pub fn sim_highlight(&self) -> Vec<usize> {
        let Some(h) = self.sim.as_ref().filter(|_| self.sim_current()).and_then(|s| s.hi.clone()) else { return vec![] };
        let tail = h.rsplit('.').next().unwrap_or(&h).to_string();
        self.analysis.net_expr.iter().enumerate().filter(|(_, e)| !e.is_empty() && (**e == tail || (!tail.contains('[') && simsch::parse_name(e).map(|n| n.base() == tail).unwrap_or(false)))).map(|(g, _)| g).collect()
    }

    /// The net (group) of an item on the sheet: a wire's, a port's, a label's.
    pub fn group_of_item(&self, it: Item) -> Option<usize> {
        let c = &self.analysis.conn;
        match it { Item::Wire(i) => c.wire_group.get(i).copied().flatten(), Item::Port(i) => c.group_of.get(&Member::Port(i)).copied(), Item::Label(i) => c.group_of.get(&Member::Label(i)).copied(), _ => None }
    }

    /// Selects the part, port or label an ERC finding names and brings it to the middle of the sheet (S4: a click on the message). False when it is
    /// no longer in the drawing.
    pub fn select_ref(&mut self, r: &simsch::Ref) -> bool {
        let it = match r {
            simsch::Ref::Part(id) => self.doc.parts.iter().position(|p| &p.id == id).map(Item::Part),
            simsch::Ref::Port(id) => self.doc.ports.iter().position(|p| &p.id == id).map(Item::Port),
            simsch::Ref::Label(k) => (*k < self.doc.labels.len()).then_some(Item::Label(*k)),
        };
        let Some(it) = it else { return false };
        self.set_tool_keep_sel();
        self.sel.clear();
        self.sel.insert(it);
        self.center = Some(it);
        true
    }

    /// Find net: selects every wire, port and label of the nets named `q` and brings the first into view. A net matches by its Verilog name
    /// (`d[3:0]`, `n2`), by its bus name (`d` finds the taps and branches of `d` too), or by a label on it; case is ignored; with no exact match, a
    /// name that contains `q`. Returns the names found (empty: nothing found, the selection is kept).
    pub fn find_net(&mut self, q: &str) -> Vec<String> {
        let q = q.trim().to_ascii_lowercase();
        if q.is_empty() { return vec![]; }
        let a = &self.analysis;
        let names = |g: usize| -> Vec<String> {
            let mut v = vec![a.net_expr[g].to_ascii_lowercase()];
            if let Ok(n) = simsch::parse_name(&a.net_expr[g]) { v.push(n.base().to_ascii_lowercase()); }
            for m in &a.conn.groups[g] { if let Member::Label(i) = m { let t = self.doc.labels[*i].net.to_ascii_lowercase(); if let Ok(n) = simsch::parse_name(&t) { v.push(n.base().to_ascii_lowercase()); } v.push(t); } }
            v
        };
        let n = a.conn.groups.len().min(a.net_expr.len());
        let mut hit: Vec<usize> = (0..n).filter(|&g| names(g).iter().any(|x| *x == q)).collect();
        if hit.is_empty() { hit = (0..n).filter(|&g| names(g).iter().any(|x| x.contains(&q))).collect(); }
        if hit.is_empty() { return vec![]; }
        let mut items: Vec<Item> = vec![];
        for &g in &hit {
            for (i, wg) in a.conn.wire_group.iter().enumerate() { if *wg == Some(g) { items.push(Item::Wire(i)); } }
            for m in &a.conn.groups[g] { match m { Member::Port(i) => items.push(Item::Port(*i)), Member::Label(i) => items.push(Item::Label(*i)), Member::Pin(..) => {} } }
        }
        let found: Vec<String> = hit.iter().map(|&g| a.net_expr[g].clone()).collect();
        self.set_tool_keep_sel();
        self.sel = items.iter().copied().collect();
        self.center = items.first().copied();
        found
    }

    pub fn px(&self) -> f32 { self.doc.grid as f32 * self.zoom }
    pub fn xf(&self) -> Xf { Xf { origin: self.canvas.map_or(Pos2::ZERO, |c| c.min) + self.pan, px: self.px() } }
    /// Screen position of a grid point (valid after the first frame).
    pub fn to_screen(&self, x: i32, y: i32) -> Pos2 { self.xf().pt(x as f32, y as f32) }
    fn to_grid(&self, p: Pos2) -> (i32, i32) { let xf = self.xf(); (((p.x - xf.origin.x) / xf.px).round() as i32, ((p.y - xf.origin.y) / xf.px).round() as i32) }
    pub fn set_tool(&mut self, t: Tool) { self.tool = t; self.ghost_rot = 0; self.ghost_flip = false; self.wire.clear(); if t != Tool::Select { self.sel.clear(); } }
    pub fn debug(&self) -> String {
        // org and px: grid point (x, y) is at org + (x, y) * px in window points (for the real-input audit, S6)
        let xf = self.xf();
        // GS-19b: simt = the cursor time of the shown values ("-" when none are shown), vals = net:value, hi = highlighted nets
        let simt = match (&self.sim, self.sim_current()) { (None, _) => "none".to_string(), (Some(_), false) => "stale".to_string(), (Some(s), true) => s.t_ns.map_or("-".into(), |t| format!("{t}")) };
        let vals = self.sim_values().map(|v| v.iter().enumerate().filter_map(|(g, x)| x.map(|(val, w)| format!("{}:{}", self.analysis.net_expr[g], val_text(val, w)))).collect::<Vec<_>>().join(",")).unwrap_or_default();
        let hi = self.sim_highlight().iter().map(|g| self.analysis.net_expr[*g].clone()).collect::<Vec<_>>().join(",");
        format!("simt={simt} vals={vals} hi={hi} buses={} npins={} parts={} ports={} wires={} labels={} sel={} tool={} zoom={:.2} edits={} erc={}/{} undo={} redo={} org={:.1},{:.1} px={:.3} wirepts={} pp={} lnames={} mod={} selid={} findtxt={}", self.doc.wires.iter().filter(|w| w.bus).count(), self.doc.parts.iter().map(|p| p.pins().len()).sum::<usize>(), self.doc.parts.len(), self.doc.ports.len(), self.doc.wires.len(), self.doc.labels.len(), self.sel.len(), self.tool.title(), self.zoom, self.edits, self.analysis.errors(), self.analysis.erc.len(), self.undo.len(), self.redo.len(), xf.origin.x, xf.origin.y, xf.px, self.doc.wires.iter().map(|w| w.pts.iter().map(|(x, y)| format!("{x}:{y}")).collect::<Vec<_>>().join("/")).collect::<Vec<_>>().join("|"), self.doc.parts.iter().map(|p| format!("{}:{}:{}:{}", p.id, p.x, p.y, p.rot)).collect::<Vec<_>>().join("/"), self.doc.labels.iter().map(|l| l.net.as_str()).collect::<Vec<_>>().join("/"), self.doc.module,
            self.sel.iter().filter_map(|it| if let Item::Part(i) = it { self.doc.parts.get(*i).map(|p| p.id.as_str()) } else { None }).collect::<Vec<_>>().join("/"),
            if self.find_text.is_empty() { "-".to_string() } else { self.find_text.replace([' ', ';'], "_") })
    }

    /// After a finished edit: the state before it goes on the undo stack, the redo stack is cleared, the edit is counted and connectivity and the
    /// ERC run again. Called once per finished gesture (a drag counts once, at its end).
    fn changed(&mut self) {
        let cleaned = clean_wires(&self.doc);
        if cleaned != self.doc.wires {
            // wire indices may have moved: keep the selection of parts, ports, labels and notes only
            if cleaned.len() != self.doc.wires.len() { self.sel.retain(|it| !matches!(it, Item::Wire(_))); }
            self.doc.wires = cleaned;
        }
        let before = std::mem::replace(&mut self.last, self.doc.clone());
        if before != self.doc {
            self.undo.push(before);
            if self.undo.len() > UNDO_CAP { self.undo.remove(0); }
            self.redo.clear();
        }
        self.edits += 1;
        self.analysis = simsch::analyse(&self.doc);
    }

    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    fn restored(&mut self) {
        self.last = self.doc.clone();
        self.sel.clear(); self.wire.clear(); self.drag = None; self.prop_key = None;
        self.edits += 1;
        self.analysis = simsch::analyse(&self.doc);
    }

    pub fn undo(&mut self) -> bool {
        let Some(d) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.doc, d));
        self.restored();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(d) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.doc, d));
        self.restored();
        true
    }

    // ---- wires

    /// Pin points of parts and ports, and every point on a wire: where a wire being drawn ends.
    pub fn is_target(&self, g: (i32, i32)) -> bool {
        self.doc.parts.iter().any(|p| p.pins().iter().any(|(_, q)| *q == g))
            || self.doc.ports.iter().any(|p| p.pin() == g)
            || self.doc.wires.iter().any(|w| w.pts.windows(2).any(|s| on_seg(g, s[0], s[1])))
    }

    /// The orthogonal leg (one or two segments) from `a` to `b`, without `a`.
    pub fn route(&self, a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
        if a.0 == b.0 || a.1 == b.1 { return vec![b]; }
        vec![if self.wire_vfirst { (a.0, b.1) } else { (b.0, a.1) }, b]
    }

    /// One click of the wire tool at grid point `g`.
    pub fn wire_click(&mut self, g: (i32, i32)) {
        let Some(&last) = self.wire.last() else { self.wire.push(g); return };
        if g == last { self.wire_finish(); return; }
        let leg = self.route(last, g);
        self.wire.extend(leg);
        if self.is_target(g) { self.wire_finish(); }
    }

    /// Ends the wire being drawn; a wire shorter than one segment is dropped.
    pub fn wire_finish(&mut self) {
        let pts = tidy(&std::mem::take(&mut self.wire));
        if pts.len() < 2 { return; }
        let bus = self.tool == Tool::Bus;
        let n = pts.len();
        // an end on another bus line (not at its own corner) is a tap (a wire: one line) or a branch (a bus: some lines); it does not join the bus
        let tap = [(pts[0], pts[1]), (pts[n - 1], pts[n - 2])].into_iter().find_map(|(e, nx)| {
            let j = self.doc.wires.iter().position(|w| w.bus && !w.pts.contains(&e) && w.pts.windows(2).any(|s| on_seg(e, s[0], s[1])))?;
            Some((e, nx, j))
        });
        self.doc.wires.push(simsch::Wire { pts: pts.clone(), bus, extra: vec![] });
        self.toast = Some(format!("{} {} drawn ({} points)", if bus { "Bus" } else { "Wire" }, self.doc.wires.len(), pts.len()));
        if let Some((e, nx, j)) = tap {
            // a label one grid step along the new line, naming the next free line(s) of the bus; selected so that its name can be changed at once
            match self.bus_lines(j) {
                Some((b, lo, hi)) => {
                    let name = self.free_lines(&b, lo, hi, bus);
                    let at = (e.0 + (nx.0 - e.0).signum(), e.1 + (nx.1 - e.1).signum());
                    self.doc.label(&name, at.0, at.1);
                    self.sel.clear();
                    self.sel.insert(Item::Label(self.doc.labels.len() - 1));
                    self.toast = Some(format!("{} of {b}: labelled {name}. Select the label to name other lines ({b}[k] for one line, {b}[h:l] for several)", if bus { "Branch" } else { "Tap" }));
                }
                None => self.toast = Some("This bus has no name yet, so the new line carries none of its lines: name the bus (a label such as D[7:0], or a bus port), then label this line D[k]".into()),
            }
        }
        self.changed();
    }

    /// The name and lines (base, lowest, highest) of bus line `j`, when its net is named by a port or a label.
    fn bus_lines(&self, j: usize) -> Option<(String, u32, u32)> {
        let g = self.analysis.conn.wire_group.get(j).copied().flatten()?;
        let named = self.analysis.conn.groups.get(g)?.iter().any(|m| matches!(m, Member::Port(_) | Member::Label(_)));
        if !named { return None; }
        let w = *self.analysis.net_width.get(g)?;
        match simsch::parse_name(self.analysis.net_expr.get(g)?).ok()? {
            NetName::Slice(b, h, l) => Some((b, l, h)),
            n if w > 1 => Some((n.base().to_string(), 0, w - 1)),
            _ => None,
        }
    }

    /// The first line of `b` between `lo` and `hi` that no tap or branch label names yet (`b[k]`), or two lines from there for a branch.
    fn free_lines(&self, b: &str, lo: u32, hi: u32, two: bool) -> String {
        // names read against the bus widths: `D[0:3]` on an 8-bit D is a sub-bus (lines 0 to 3), not the whole bus
        let widths = simsch::bus_widths(&self.doc);
        let used: HashSet<u32> = self.doc.labels.iter().filter_map(|l| simsch::parse_name(&l.net).ok()).map(|n| simsch::norm_name(n, &widths)).filter(|n| n.base() == b && matches!(n, NetName::Tap(..) | NetName::Slice(..)))
            .flat_map(|n| { let (l, h) = n.bits().unwrap_or((0, 0)); l..=h }).collect();
        if !two { return format!("{b}[{}]", (lo..=hi).find(|k| !used.contains(k)).unwrap_or(lo)); }
        let k = (lo..hi).find(|k| !used.contains(k) && !used.contains(&(k + 1))).unwrap_or(lo);
        format!("{b}[{}:{k}]", k + 1)
    }

    /// Points where three or more line ends, corners, passages or pins meet on lines of one kind (drawn as a dot). A wire and a bus never make a
    /// dot together, and a bus passing a point joins it only at a pin or port there (as `simsch::connect` reads it); `taps` gives the ends on a bus.
    pub fn junctions(&self) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = vec![];
        let pin_at = |q: (i32, i32)| self.doc.parts.iter().any(|p| p.pins().iter().any(|x| x.1 == q)) || self.doc.ports.iter().any(|p| p.pin() == q);
        for bus in [false, true] {
            let ws: Vec<&simsch::Wire> = self.doc.wires.iter().filter(|w| w.bus == bus).collect();
            let mut deg: std::collections::HashMap<(i32, i32), u32> = std::collections::HashMap::new();
            for wr in &ws { for (k, q) in wr.pts.iter().enumerate() { *deg.entry(*q).or_insert(0) += if k == 0 || k + 1 == wr.pts.len() { 1 } else { 2 }; } }
            for part in &self.doc.parts { for (_, q) in part.pins() { if let Some(e) = deg.get_mut(&q) { *e += 1; } } }
            for port in &self.doc.ports { if let Some(e) = deg.get_mut(&port.pin()) { *e += 1; } }
            let keys: Vec<(i32, i32)> = deg.keys().copied().collect();
            for wr in &ws { for s in wr.pts.windows(2) { for q in &keys { if *q != s[0] && *q != s[1] && on_seg(*q, s[0], s[1]) && (!bus || pin_at(*q)) { *deg.get_mut(q).unwrap() += 2; } } } }
            v.extend(deg.into_iter().filter(|(_, d)| *d >= 3).map(|(q, _)| q));
        }
        v.sort();
        v.dedup();
        v
    }

    /// Ends of lines that sit on a bus line without joining it (taps and branches), with the direction the line leaves in.
    pub fn taps(&self) -> Vec<((i32, i32), (i32, i32))> {
        let mut v = vec![];
        for w in self.doc.wires.iter().filter(|w| w.pts.len() >= 2) {
            let n = w.pts.len();
            for (e, nx) in [(w.pts[0], w.pts[1]), (w.pts[n - 1], w.pts[n - 2])] {
                if self.doc.wires.iter().any(|b| b.bus && !b.pts.contains(&e) && b.pts.windows(2).any(|s| on_seg(e, s[0], s[1]))) { v.push((e, ((nx.0 - e.0).signum(), (nx.1 - e.1).signum()))); }
            }
        }
        v
    }

    /// Unselected wires with an end on a pin of a selected part or port.
    fn rubber(&self) -> Vec<Rubber> {
        let mut pins: HashSet<(i32, i32)> = HashSet::new();
        for it in &self.sel {
            match *it {
                Item::Part(i) if i < self.doc.parts.len() => pins.extend(self.doc.parts[i].pins().into_iter().map(|(_, q)| q)),
                Item::Port(i) if i < self.doc.ports.len() => { pins.insert(self.doc.ports[i].pin()); }
                _ => {}
            }
        }
        self.doc.wires.iter().enumerate().filter(|(i, _)| !self.sel.contains(&Item::Wire(*i))).filter_map(|(i, w)| {
            let (start, end) = (pins.contains(&w.pts[0]), pins.contains(w.pts.last().unwrap()));
            // points where other wires end, and pins, ports and labels: kept as corners and never cut away while stretching
            let anchors: HashSet<(i32, i32)> = self.doc.wires.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, o)| [o.pts[0], *o.pts.last().unwrap()]).filter(|q| !pins.contains(q))
                .chain(self.doc.parts.iter().flat_map(|p| p.pins().into_iter().map(|x| x.1))).chain(self.doc.ports.iter().map(|p| p.pin())).chain(self.doc.labels.iter().map(|l| (l.x, l.y))).filter(|q| !pins.contains(q)).collect();
            (start || end).then(|| Rubber { wire: i, pts: w.pts.clone(), start, end, anchors })
        }).collect()
    }

    // ---- labels

    /// Places a label with the Label tool's name at `g`; the next name is counted up (`n1`, `n2`; `d[0]`, `d[1]`).
    pub fn place_label(&mut self, g: (i32, i32)) -> bool {
        let name = self.label_name.trim().to_string();
        if let Err(e) = simsch::parse_name(&name) { self.toast = Some(format!("Label not placed: {e}")); return false; }
        self.doc.label(&name, g.0, g.1);
        self.changed();
        self.toast = Some(format!("Placed label {name}"));
        self.label_name = bump_name(&name);
        true
    }

    // ---- clipboard

    /// The selection as a schematic document of its own (ids and names as they are).
    pub fn selection_doc(&self) -> Option<Doc> {
        if self.sel.is_empty() { return None; }
        let mut c = Doc::new("clipboard");
        c.grid = self.doc.grid;
        for it in &self.sel {
            if !self.valid(*it) { continue; }
            match *it {
                Item::Part(i) => c.parts.push(self.doc.parts[i].clone()),
                Item::Port(i) => c.ports.push(self.doc.ports[i].clone()),
                Item::Wire(i) => c.wires.push(self.doc.wires[i].clone()),
                Item::Label(i) => c.labels.push(self.doc.labels[i].clone()),
                Item::Note(i) => c.notes.push(self.doc.notes[i].clone()),
            }
        }
        Some(c)
    }

    /// Copies the selection; returns the `.simsch` text that goes on the system clipboard.
    pub fn copy_selected(&mut self) -> Option<String> {
        let c = self.selection_doc()?;
        let text = simsch::to_text(&c);
        self.toast = Some(format!("Copied {} item(s)", self.sel.len()));
        self.clip = Some(c);
        Some(text)
    }

    pub fn cut_selected(&mut self) -> Option<String> {
        let t = self.copy_selected()?;
        let n = self.sel.len();
        self.delete_selected();
        self.toast = Some(format!("Cut {n} item(s)"));
        Some(t)
    }

    /// Pastes `clip` with its top-left point at `at` (or 2 grid units below and right of where it was). Parts and ports get new ids, a port name
    /// already in use gets a new number; label names stay (a pasted label joins the net of that name). The pasted items become the selection.
    pub fn paste(&mut self, clip: &Doc, at: Option<(i32, i32)>) {
        let mut pts: Vec<(i32, i32)> = vec![];
        pts.extend(clip.parts.iter().map(|p| (p.x, p.y)));
        pts.extend(clip.ports.iter().map(|p| (p.x, p.y)));
        for w in &clip.wires { pts.extend(w.pts.iter().copied()); }
        pts.extend(clip.labels.iter().map(|l| (l.x, l.y)));
        pts.extend(clip.notes.iter().map(|n| (n.x, n.y)));
        if pts.is_empty() { return; }
        let min = (pts.iter().map(|p| p.0).min().unwrap(), pts.iter().map(|p| p.1).min().unwrap());
        let d = match at { Some(g) => (g.0 - min.0, g.1 - min.1), None => (2, 2) };
        let mv = |p: (i32, i32)| (p.0 + d.0, p.1 + d.1);
        self.sel.clear();
        for p in &clip.parts {
            let mut q = p.clone();
            q.id = self.next_id("U", &self.doc.parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>());
            (q.x, q.y) = mv((p.x, p.y));
            self.doc.parts.push(q);
            self.sel.insert(Item::Part(self.doc.parts.len() - 1));
        }
        for p in &clip.ports {
            let mut q = p.clone();
            q.id = self.next_id("P", &self.doc.ports.iter().map(|p| p.id.as_str()).collect::<Vec<_>>());
            if self.doc.ports.iter().any(|o| o.name == q.name) {
                let stem = q.name.trim_end_matches(|c: char| c.is_ascii_digit());
                let stem = if !stem.is_empty() && simsch::is_ident(&format!("{stem}1")) { stem.to_string() } else { "p".to_string() };
                q.name = self.next_id(&stem, &self.doc.ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>());
            }
            (q.x, q.y) = mv((p.x, p.y));
            self.doc.ports.push(q);
            self.sel.insert(Item::Port(self.doc.ports.len() - 1));
        }
        for w in &clip.wires { let mut q = w.clone(); q.pts = w.pts.iter().map(|p| mv(*p)).collect(); self.doc.wires.push(q); self.sel.insert(Item::Wire(self.doc.wires.len() - 1)); }
        for l in &clip.labels { let mut q = l.clone(); (q.x, q.y) = mv((l.x, l.y)); self.doc.labels.push(q); self.sel.insert(Item::Label(self.doc.labels.len() - 1)); }
        for n in &clip.notes { let mut q = n.clone(); (q.x, q.y) = mv((n.x, n.y)); self.doc.notes.push(q); self.sel.insert(Item::Note(self.doc.notes.len() - 1)); }
        self.set_tool_keep_sel();
        self.changed();
        self.toast = Some(format!("Pasted {} item(s)", self.sel.len()));
    }

    fn set_tool_keep_sel(&mut self) { self.tool = Tool::Select; self.wire.clear(); }

    /// Paste from clipboard text: a `.simsch` document if the text is one, else the last copy made in this view.
    pub fn paste_text(&mut self, text: Option<&str>, at: Option<(i32, i32)>) {
        let from_text = text.and_then(|t| simsch::parse(t).ok());
        match from_text.or_else(|| self.clip.clone()) {
            Some(c) => self.paste(&c, at),
            None => self.toast = Some("Nothing to paste".into()),
        }
    }

    // ---- items

    fn positions(&self, it: Item) -> Vec<(i32, i32)> {
        match it {
            Item::Part(i) => vec![(self.doc.parts[i].x, self.doc.parts[i].y)],
            Item::Port(i) => vec![(self.doc.ports[i].x, self.doc.ports[i].y)],
            Item::Wire(i) => self.doc.wires[i].pts.clone(),
            Item::Label(i) => vec![(self.doc.labels[i].x, self.doc.labels[i].y)],
            Item::Note(i) => vec![(self.doc.notes[i].x, self.doc.notes[i].y)],
        }
    }

    fn set_positions(&mut self, it: Item, v: &[(i32, i32)], d: (i32, i32)) {
        let m = |p: &(i32, i32)| (p.0 + d.0, p.1 + d.1);
        match it {
            Item::Part(i) => { let p = m(&v[0]); self.doc.parts[i].x = p.0; self.doc.parts[i].y = p.1; }
            Item::Port(i) => { let p = m(&v[0]); self.doc.ports[i].x = p.0; self.doc.ports[i].y = p.1; }
            Item::Wire(i) => self.doc.wires[i].pts = v.iter().map(m).collect(),
            Item::Label(i) => { let p = m(&v[0]); self.doc.labels[i].x = p.0; self.doc.labels[i].y = p.1; }
            Item::Note(i) => { let p = m(&v[0]); self.doc.notes[i].x = p.0; self.doc.notes[i].y = p.1; }
        }
    }

    fn text_rect(&self, x: i32, y: i32, text: &str, above: bool) -> Rect {
        let xf = self.xf();
        let h = (1.0 * xf.px).clamp(7.0, 24.0);
        let w = text.chars().count().max(1) as f32 * h * 0.6;
        let a = xf.pt(x as f32, y as f32);
        if above && self.text_left(x, y) { Rect::from_min_max(pos2(a.x - w, a.y - h), pos2(a.x, a.y)) }
        else if above { Rect::from_min_max(pos2(a.x, a.y - h), pos2(a.x + w, a.y)) } else { Rect::from_min_size(a, vec2(w, h)) }
    }

    /// A label at (x, y) on a part pin that points to the left (an input of a block, a gate input), or at the left end of a horizontal wire that
    /// leaves to the right (a stub into an input pin): its text goes left of the point, off the part and off the wire. Not where a pin there
    /// points to the right.
    fn text_left(&self, x: i32, y: i32) -> bool {
        let mut right_pin = false;
        for p in &self.doc.parts {
            for (k, (_, q)) in p.pins().iter().enumerate() {
                if *q != (x, y) { continue; }
                match pin_outward(p, k) { (-1, 0) => return true, (1, 0) => right_pin = true, _ => {} }
            }
        }
        !right_pin && self.doc.wires.iter().any(|w| {
            let n = w.pts.len();
            n >= 2 && ((w.pts[0] == (x, y) && w.pts[1].1 == y && w.pts[1].0 > x) || (w.pts[n - 1] == (x, y) && w.pts[n - 2].1 == y && w.pts[n - 2].0 > x))
        })
    }

    fn item_rect(&self, it: Item) -> Rect {
        let xf = self.xf();
        match it {
            Item::Part(i) => sym::part_rect(&xf, &self.doc.parts[i]),
            Item::Port(i) => sym::port_rect(&xf, &self.doc.ports[i]),
            Item::Wire(i) => Rect::from_points(&self.doc.wires[i].pts.iter().map(|(x, y)| xf.pt(*x as f32, *y as f32)).collect::<Vec<_>>()).expand(2.0),
            Item::Label(i) => { let l = &self.doc.labels[i]; self.text_rect(l.x, l.y, &l.net, true) }
            Item::Note(i) => { let n = &self.doc.notes[i]; self.text_rect(n.x, n.y, &n.text, false) }
        }
    }

    pub fn all_items(&self) -> Vec<Item> {
        let d = &self.doc;
        (0..d.labels.len()).map(Item::Label).chain((0..d.ports.len()).map(Item::Port)).chain((0..d.parts.len()).map(Item::Part)).chain((0..d.wires.len()).map(Item::Wire)).chain((0..d.notes.len()).map(Item::Note)).collect()
    }

    /// The item under a screen point: labels, ports and parts before wires and notes.
    pub fn hit(&self, p: Pos2) -> Option<Item> {
        let xf = self.xf();
        for it in self.all_items() {
            let hit = match it {
                Item::Wire(i) => self.doc.wires[i].pts.windows(2).any(|s| dist_seg(p, xf.pt(s[0].0 as f32, s[0].1 as f32), xf.pt(s[1].0 as f32, s[1].1 as f32)) <= 0.35 * xf.px + 2.0),
                _ => self.item_rect(it).contains(p),
            };
            if hit { return Some(it); }
        }
        None
    }

    fn next_id(&self, stem: &str, used: &[&str]) -> String {
        let n = used.iter().filter_map(|s| s.strip_prefix(stem).and_then(|r| r.parse::<u32>().ok())).max().unwrap_or(0);
        format!("{stem}{}", n + 1)
    }

    /// Places the current tool's symbol with its top-left place at grid point `at`; returns the new item.
    pub fn place_at(&mut self, at: (i32, i32)) -> Option<Item> {
        let it = match self.tool {
            Tool::Select | Tool::Wire | Tool::Bus | Tool::Label => return None,
            Tool::Place(prim) => {
                let id = self.next_id("U", &self.doc.parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>());
                let mut p = Part::new(&id, prim, at.0, at.1);
                p.rot = self.ghost_rot; p.flip = self.ghost_flip; p.inputs = self.ghost_inputs;
                self.doc.parts.push(p);
                Item::Part(self.doc.parts.len() - 1)
            }
            Tool::Block(k) => {
                let Some(b) = self.modules.get(k).and_then(|e| e.block.clone().ok()) else { return None };
                let id = self.next_id("U", &self.doc.parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>());
                let mut p = Part::new_block(&id, b, at.0, at.1);
                p.rot = self.ghost_rot; p.flip = self.ghost_flip;
                self.doc.parts.push(p);
                Item::Part(self.doc.parts.len() - 1)
            }
            Tool::Port(dir) => {
                let id = self.next_id("P", &self.doc.ports.iter().map(|p| p.id.as_str()).collect::<Vec<_>>());
                let stem = if dir == Dir::Input { "in" } else { "out" };
                let name = self.next_id(stem, &self.doc.ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>());
                let mut p = Port::new(&id, &name, dir, at.0, at.1);
                p.rot = self.ghost_rot;
                self.doc.ports.push(p);
                Item::Port(self.doc.ports.len() - 1)
            }
        };
        self.changed();
        Some(it)
    }

    pub fn delete_selected(&mut self) {
        if self.sel.is_empty() { return; }
        let sel: Vec<Item> = self.sel.iter().rev().copied().collect();
        for it in sel {
            match it {
                Item::Part(i) => { self.doc.parts.remove(i); }
                Item::Port(i) => { self.doc.ports.remove(i); }
                Item::Wire(i) => { self.doc.wires.remove(i); }
                Item::Label(i) => { self.doc.labels.remove(i); }
                Item::Note(i) => { self.doc.notes.remove(i); }
            }
        }
        self.sel.clear();
        self.changed();
    }

    /// Turns each selected part and port a quarter turn clockwise about its own place.
    pub fn rotate_selected(&mut self) {
        let mut any = false;
        for it in self.sel.clone() { match it { Item::Part(i) => { self.doc.parts[i].rot = (self.doc.parts[i].rot + 1) % 4; any = true; } Item::Port(i) => { self.doc.ports[i].rot = (self.doc.ports[i].rot + 1) % 4; any = true; } _ => {} } }
        if any { self.changed(); }
    }

    pub fn flip_selected(&mut self) {
        let mut any = false;
        for it in self.sel.clone() { if let Item::Part(i) = it { self.doc.parts[i].flip = !self.doc.parts[i].flip; any = true; } }
        if any { self.changed(); }
    }

    pub fn nudge_selected(&mut self, d: (i32, i32)) {
        if self.sel.is_empty() { return; }
        let rubber = self.rubber();
        for it in self.sel.clone() { let v = self.positions(it); self.set_positions(it, &v, d); }
        for r in &rubber { self.doc.wires[r.wire].pts = stretch(r, d); }
        self.changed();
    }

    /// Grid rectangle of everything on the sheet.
    fn extent(&self) -> Option<(f32, f32, f32, f32)> {
        let mut pts: Vec<(f32, f32)> = vec![];
        let unit = Xf { origin: Pos2::ZERO, px: 1.0 };
        for p in &self.doc.parts { let r = sym::part_rect(&unit, p); pts.push((r.min.x, r.min.y)); pts.push((r.max.x, r.max.y)); }
        for p in &self.doc.ports { let r = sym::port_rect(&unit, p); pts.push((r.min.x - 4.0, r.min.y)); pts.push((r.max.x + 4.0, r.max.y)); }
        for w in &self.doc.wires { pts.extend(w.pts.iter().map(|(x, y)| (*x as f32, *y as f32))); }
        for l in &self.doc.labels { pts.push((l.x as f32, l.y as f32 - 1.0)); pts.push((l.x as f32 + l.net.len() as f32 * 0.6, l.y as f32)); }
        for n in &self.doc.notes { pts.push((n.x as f32, n.y as f32)); pts.push((n.x as f32 + n.text.len() as f32 * 0.6, n.y as f32 + 1.0)); }
        if pts.is_empty() { return None; }
        Some(pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1))))
    }

    fn fit_to(&mut self, canvas: Rect) {
        self.fit = false;
        let Some((x0, y0, x1, y1)) = self.extent() else { self.zoom = 1.6; self.pan = vec2(40.0, 40.0); return };
        let g = self.doc.grid as f32;
        let (w, h) = ((x1 - x0 + 4.0) * g, (y1 - y0 + 4.0) * g);
        self.zoom = (canvas.width() / w).min(canvas.height() / h).clamp(0.05, 4.0);
        let px = self.px();
        self.pan = vec2((canvas.width() - (x1 - x0) * px) / 2.0 - x0 * px, (canvas.height() - (y1 - y0) * px) / 2.0 - y0 * px);
    }

    // ---- the view

    /// Rotate, Flip and Delete for the selection, and Find net.
    fn edit_items(&mut self, ui: &mut Ui) {
        use crate::icons::Icon;
        let some = !self.sel.is_empty();
        if icon_button(ui, Icon::Rotate, None, "Rotate", some).on_hover_text("a quarter turn clockwise (R)").clicked() { self.rotate_selected(); self.refocus = true; }
        if icon_button(ui, Icon::Flip, None, "Flip", some).on_hover_text("mirror left to right (F)").clicked() { self.flip_selected(); self.refocus = true; }
        if ui.add_enabled(some, egui::Button::new("Delete")).on_hover_text("remove the selection (Delete)").clicked() { self.delete_selected(); self.refocus = true; }
        ui.separator();
        // Find net (GS-18b): Enter selects the net's wires, ports and labels and brings them into view
        let cap = ui.label("Find net");
        let te = ui.add(egui::TextEdit::singleline(&mut self.find_text).id(egui::Id::new(("simsch_find_net", self.doc.module.as_str()))).desired_width(110.0).hint_text("name, d or d[3:0]")).labelled_by(cap.id);
        self.find_rect = Some(te.rect);
        let te = te.on_hover_text("select a net by name (a bus name finds its taps and branches too) and show it");
        if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = self.find_text.clone();
            let f = self.find_net(&q);
            self.toast = Some(if f.is_empty() { format!("no net named `{}`", q.trim()) } else { format!("net {} selected", f.join(", ")) });
            self.refocus = true;
        }
    }

    /// The library as pictures, two in a row; the name is in the tooltip. The input counts of a chosen gate are under it.
    fn icon_library(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if fold_button(ui, p, true).clicked() { self.lib_icons = Some(false); }
            if !self.modules.is_empty() && ui.small_button("Mod.").on_hover_text("The project's modules, placed as blocks").clicked() { self.lib_icons = Some(false); self.lib_modules = true; }
        });
        if self.tool == Tool::Label {
            ui.label(RichText::new("Net name").size(12.0));
            ui.add(egui::TextEdit::singleline(&mut self.label_name).desired_width(LIB_W_ICONS - 12.0).hint_text("d[7:0]"));
        }
        if matches!(self.tool, Tool::Place(pr) if pr.multi_input()) {
            let name = self.tool.title();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space(4.0);
                for n in simsch::MIN_INPUTS..=simsch::MAX_INPUTS {
                    let b = ui.add(egui::Button::new(n.to_string()).selected(self.ghost_inputs == n).min_size(vec2(24.0, 22.0)));
                    b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name} with {n} inputs")));
                    if b.on_hover_text(format!("{name} with {n} inputs")).clicked() { self.ghost_inputs = n; self.refocus = true; }
                }
            });
        }
        egui::ScrollArea::vertical().id_salt("simsch_icons").show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for pair in library().chunks(2) {
                ui.horizontal(|ui| {
                    ui.add_space(3.0);
                    for t in pair {
                        let on = self.tool == *t;
                        let (r, resp) = ui.allocate_exact_size(vec2(38.0, 30.0), Sense::click());
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, t.title()));
                        if on { ui.painter().rect_filled(r, CornerRadius::same(4), p.accent_soft); } else if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
                        lib_icon(ui.painter(), Rect::from_center_size(r.center(), LIB_ICON), *t, self.ghost_inputs, &Ink { stroke: if on { p.accent } else { p.text }, fill: p.raised, text: p.dim, width: 1.2 });
                        if resp.on_hover_text(t.title()).clicked() { self.set_tool(if on { Tool::Select } else { *t }); self.refocus = true; }
                    }
                });
            }
        });
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Out {
        let mut out = Out::default();
        let edits0 = self.edits;
        // ---- toolbar
        let compact = ui.available_width() < 700.0;
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.tool == Tool::Select, "Select").on_hover_text("select, move and box-select (Esc)").clicked() { self.set_tool(Tool::Select); }
            if ui.selectable_label(self.tool == Tool::Wire, "Wire").on_hover_text("draw a wire: click, click for each corner, end on a pin or wire, Enter or a second click (W). A wire that ends on a bus takes one line of it: its label says which (D[1])").clicked() { self.set_tool(Tool::Wire); self.refocus = true; }
            if ui.selectable_label(self.tool == Tool::Bus, "Bus").on_hover_text("draw a bus line (B), drawn thick with its width. Name it with a label such as D[7:0] or with a bus port; a bus that ends on another bus is a branch of some of its lines (D[3:0], D[0:3] is the same)").clicked() { self.set_tool(Tool::Bus); self.refocus = true; }
            if ui.selectable_label(self.tool == Tool::Label, "Label").on_hover_text("name a net: click on a wire or a pin; d[3:0] names a bus, d[2] one bit of it (L)").clicked() { self.set_tool(Tool::Label); }
            ui.separator();
            use crate::icons::Icon;
            let (cu, cr) = (self.can_undo(), self.can_redo());
            if icon_button(ui, Icon::Undo, None, "Undo", cu).on_hover_text("Ctrl+Z").clicked() { self.undo(); self.refocus = true; }
            if icon_button(ui, Icon::Redo, None, "Redo", cr).on_hover_text("Ctrl+Y").clicked() { self.redo(); self.refocus = true; }
            if icon_button(ui, Icon::Fit, None, "Fit", true).on_hover_text("show the whole sheet (Home)").clicked() { self.fit = true; self.refocus = true; }
            if self.show_simulate && icon_button(ui, Icon::Play, Some(p.ok), "Simulate", true).on_hover_text("check the drawing, write its Verilog and simulate it in the waveform editor (the ports become its rows)").clicked() { out.simulate = true; }
            // GS-19b: the values of the last run at the waveform's cursor A
            if self.sim.is_some() {
                ui.separator();
                if self.sim_current() {
                    if ui.button("< Step").on_hover_text("move the waveform's cursor A one grid step earlier").clicked() { out.cursor_step = Some(-1); }
                    let t = self.sim.as_ref().and_then(|s| s.t_ns);
                    ui.label(RichText::new(t.map_or("Values: show cursor A in the waveform".to_string(), |t| format!("Values at {} ns (cursor A)", (t * 1000.0).round() / 1000.0))).color(p.info))
                        .on_hover_text("simulated values of the nets at the waveform's cursor A; click a wire to add its net to the waveform");
                    if ui.button("Step >").on_hover_text("move the waveform's cursor A one grid step later").clicked() { out.cursor_step = Some(1); }
                } else {
                    ui.label(RichText::new("Drawing changed since the run: Simulate again for values").color(p.warn));
                }
                if ui.button("Hide values").on_hover_text("stop showing simulated values on the drawing").clicked() { self.sim = None; }
            }
            let (e, w) = (self.analysis.errors(), self.analysis.erc.len() - self.analysis.errors());
            let col = if e > 0 { p.err } else if w > 0 { p.warn } else { p.ok };
            let txt = if e + w == 0 { "Rule check: OK".to_string() } else { format!("Rule check: {e} error(s), {w} warning(s)") };
            let r = ui.add(egui::Label::new(RichText::new(txt).color(col)).wrap_mode(egui::TextWrapMode::Extend));
            if !self.analysis.erc.is_empty() {
                r.on_hover_ui(|ui| { for m in &self.analysis.erc { ui.label(RichText::new(format!("{} [{}] {}", m.sev.label(), m.id, m.text)).color(if m.sev == Sev::Error { p.err } else { p.warn })); } });
            }
            // a narrow pane keeps one row: the changes of a selection (all have keys) and Find net are behind "..." (review 2026-12-31)
            if compact {
                let more = self.more;
                if icon_button(ui, Icon::More, more.then_some(p.accent), "More", true).on_hover_text("Rotate, Flip, Delete and Find net").clicked() { self.more = !more; }
            } else { ui.separator(); self.edit_items(ui); }
        });
        if compact && self.more { ui.horizontal_wrapped(|ui| self.edit_items(ui)); }
        ui.add_space(2.0);
        let area = ui.available_rect_before_wrap();
        let single = if self.sel.len() == 1 { self.sel.iter().next().copied() } else { None };
        let props_h = if single.is_some() { 34.0 } else { 0.0 };
        let folded = self.lib_icons.unwrap_or(compact);
        let lib_w = if folded { LIB_W_ICONS } else { LIB_W };
        let lib = Rect::from_min_max(area.min, pos2(area.min.x + lib_w, area.max.y - props_h));
        let canvas = Rect::from_min_max(pos2(lib.max.x + 4.0, area.min.y), pos2(area.max.x, (area.max.y - props_h).max(area.min.y + 40.0)));
        // ---- library
        ui.scope_builder(egui::UiBuilder::new().max_rect(lib), |ui| {
            ui.painter().rect_filled(lib, CornerRadius::same(3), p.panel);
            ui.add_space(4.0);
            if folded { self.icon_library(ui, p); return; }
            ui.horizontal(|ui| {
                if fold_button(ui, p, false).clicked() { self.lib_icons = Some(true); }
                let lab = ui.label("Find");
                ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(LIB_W - 44.0 - lab.rect.width()).hint_text("symbols and modules")).labelled_by(lab.id);
            });
            // the project's modules are a second page of the list (one click away instead of below the symbols); a search shows both
            let searching = !self.filter.trim().is_empty();
            if !self.modules.is_empty() && !searching {
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("Symbols").selected(!self.lib_modules)).clicked() { self.lib_modules = false; }
                    if ui.add(egui::Button::new(format!("Modules ({})", self.modules.len())).selected(self.lib_modules)).on_hover_text("the project's other schematics and the modules of its Verilog sources, placed as blocks").clicked() { self.lib_modules = true; }
                });
            }
            let show_symbols = searching || !self.lib_modules || self.modules.is_empty();
            let show_modules = searching || self.lib_modules;
            egui::ScrollArea::vertical().id_salt("simsch_lib").show(ui, |ui| {
                for t in if show_symbols { library_matches(&self.filter) } else { vec![] } {
                    // each entry: a small drawing of the symbol and its name; the gates with 2 to 4 inputs carry the input count buttons on the right
                    let multi = matches!(t, Tool::Place(pr) if pr.multi_input());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let nb = if multi { 3.0 * 20.0 + 2.0 * 2.0 } else { 0.0 };
                        // from the list's fixed width (the scroll area's own width grows with its widest row)
                        let w = (LIB_W - 16.0 - nb - 2.0).max(60.0);
                        let on = self.tool == t;
                        if lib_entry(ui, p, t, on, w, self.ghost_inputs).clicked() { self.set_tool(if on { Tool::Select } else { t }); self.refocus = true; }
                        if multi {
                            for n in simsch::MIN_INPUTS..=simsch::MAX_INPUTS {
                                let sel = on && self.ghost_inputs == n;
                                let b = ui.add(egui::Button::new(RichText::new(n.to_string()).size(12.0)).selected(sel).min_size(vec2(20.0, 22.0)));
                                b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} with {n} inputs", t.title())));
                                if b.on_hover_text(format!("{} with {n} inputs", t.title())).clicked() { self.set_tool(t); self.ghost_inputs = n; self.refocus = true; }
                            }
                        }
                    });
                }
                // the project's own modules as blocks (in the shell; the stand-alone window has no project)
                let f = self.filter.trim().to_ascii_lowercase();
                let shown: Vec<usize> = if show_modules { (0..self.modules.len()).filter(|k| f.is_empty() || self.modules[*k].module.to_ascii_lowercase().contains(&f) || "module block".contains(&f)).collect() } else { vec![] };
                if !shown.is_empty() {
                    if searching { ui.add_space(4.0); ui.label(RichText::new("Modules of the project").size(12.0).color(p.dim)); }
                    for k in shown {
                        let e = self.modules[k].clone();
                        let on = self.tool == Tool::Block(k);
                        let r = block_entry(ui, p, &e, on, LIB_W - 16.0);
                        let r = match &e.block {
                            Ok(b) => r.on_hover_text(format!("{} in {}: {} input(s), {} output(s); click, then click on the sheet", e.module, e.file, b.pins.iter().filter(|q| !q.out).count(), b.pins.iter().filter(|q| q.out).count())),
                            Err(why) => r.on_hover_text(format!("{} in {} cannot be a block: {why}", e.module, e.file)),
                        };
                        if r.clicked() && e.block.is_ok() { self.set_tool(if on { Tool::Select } else { Tool::Block(k) }); self.refocus = true; }
                    }
                }
                if self.tool == Tool::Label {
                    ui.add_space(4.0);
                    ui.label("Net name");
                    ui.add(egui::TextEdit::singleline(&mut self.label_name).desired_width(LIB_W - 8.0).hint_text("x, d[7:0], d[2] or d[3:2]"));
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Pick a symbol, click on the sheet to place it (R rotates, F flips, Esc ends). Then wire (W): click at a pin, click for each corner, end on a pin or a wire (Space swaps the corner).").size(11.0).color(p.dim));
            });
        });
        // ---- canvas
        let resp = ui.allocate_rect(canvas, Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Schematic sheet"));
        let painter = ui.painter_at(canvas);
        self.canvas = Some(canvas);
        if self.fit && canvas.width() > 120.0 && canvas.height() > 80.0 { self.fit_to(canvas); }
        if let Some(it) = self.center.take() { if self.valid(it) { let c = self.item_rect(it).center(); self.pan += canvas.center() - c; } }
        let typing = ui.ctx().text_edit_focused();
        if resp.clicked() || resp.drag_started() || (resp.hovered() && !typing && !resp.has_focus()) || std::mem::take(&mut self.refocus) { resp.request_focus(); }
        let ptr = resp.hover_pos();
        self.hover = ptr.map(|q| self.to_grid(q));
        // wheel zoom around the pointer
        if resp.hovered() {
            let (zd, sd) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            let f = zd * (sd.y * 0.0020).exp();
            if (f - 1.0).abs() > 1e-4 {
                let nz = (self.zoom * f).clamp(0.05, 6.0);
                let c = ptr.unwrap_or(canvas.center()) - canvas.min;
                self.pan = c - (c - self.pan) * (nz / self.zoom);
                self.zoom = nz;
            }
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) { self.pan += resp.drag_delta(); }
        let shift = ui.input(|i| i.modifiers.shift);
        // a real pointer click only: egui also reports Space and Enter on the focused sheet as a click, and those keys belong to the wire tool
        let pclick = resp.clicked_by(egui::PointerButton::Primary);
        match self.tool {
            Tool::Select => {
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(canvas.center());
                    match self.hit(origin) {
                        Some(it) => {
                            if !self.sel.contains(&it) { if !shift { self.sel.clear(); } self.sel.insert(it); }
                            let orig = self.sel.iter().map(|s| (*s, self.positions(*s))).collect();
                            let rubber = self.rubber();
                            self.drag = Some(Drag::Move { from: self.to_grid(origin), orig, rubber, moved: (0, 0) });
                        }
                        None => { if !shift { self.sel.clear(); } self.drag = Some(Drag::Boxed { from: origin, to: origin }); }
                    }
                }
                if resp.dragged_by(egui::PointerButton::Primary) {
                    if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
                        let g = self.to_grid(q);
                        match self.drag.take() {
                            Some(Drag::Move { from, orig, rubber, .. }) => {
                                let d = (g.0 - from.0, g.1 - from.1);
                                for (it, v) in &orig { self.set_positions(*it, v, d); }
                                for r in &rubber { self.doc.wires[r.wire].pts = stretch(r, d); }
                                self.drag = Some(Drag::Move { from, orig, rubber, moved: d });
                            }
                            Some(Drag::Boxed { from, .. }) => self.drag = Some(Drag::Boxed { from, to: q }),
                            None => {}
                        }
                    }
                }
                if resp.drag_stopped_by(egui::PointerButton::Primary) {
                    match self.drag.take() {
                        Some(Drag::Move { moved, .. }) if moved != (0, 0) => self.changed(),
                        Some(Drag::Boxed { from, to }) => {
                            let r = Rect::from_two_pos(from, to);
                            for it in self.all_items() { if r.intersects(self.item_rect(it)) { self.sel.insert(it); } }
                        }
                        _ => {}
                    }
                }
                if pclick {
                    match ptr.and_then(|q| self.hit(q)) {
                        Some(it) if shift => { if !self.sel.remove(&it) { self.sel.insert(it); } }
                        Some(it) => {
                            self.sel.clear(); self.sel.insert(it);
                            // GS-19b: with simulated values shown, a click on a wire, port or label adds its net to the waveform
                            if self.sim_current() {
                                if let Some(e) = self.group_of_item(it).map(|g| self.analysis.net_expr[g].clone()).filter(|e| !e.is_empty()) { out.probe = Some(e); }
                            }
                        }
                        None => if !shift { self.sel.clear(); },
                    }
                }
            }
            Tool::Wire | Tool::Bus => { if pclick { if let Some(g) = self.hover { self.wire_click(g); } } }
            Tool::Label => { if pclick { if let Some(g) = self.hover { self.place_label(g); } } }
            Tool::Place(_) | Tool::Port(_) | Tool::Block(_) => {
                if pclick { if let Some(g) = self.hover { if let Some(it) = self.place_at(g) { self.toast = Some(format!("Placed {}", self.item_name(it))); } } }
            }
        }
        // ---- keys and clipboard events
        let kb_ok = !typing && (resp.hovered() || resp.has_focus());
        if kb_ok {
            struct Keys { esc: bool, r: bool, f: bool, del: bool, back: bool, a: bool, home: bool, arrows: (i32, i32), w: bool, b: bool, l: bool, space: bool, enter: bool, undo: bool, redo: bool, copy: bool, cut: bool, paste: Option<Option<String>> }
            let k = ui.input(|i| {
                // the modifiers are those carried by each key event, not the frame's current state: a chord pressed and released within one
                // frame (fast typing, scripted input) has Ctrl already released at the end of the frame (S6 audit finding)
                let ev = |key: egui::Key, cmd: bool, shift: Option<bool>| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: kk, pressed: true, modifiers: m, .. } if *kk == key && m.command == cmd && shift.map_or(true, |s| m.shift == s)));
                let k = |key| ev(key, false, None);
                let c = |key| ev(key, true, None);
                let mut d = (0, 0);
                if k(egui::Key::ArrowLeft) { d.0 -= 1; } if k(egui::Key::ArrowRight) { d.0 += 1; } if k(egui::Key::ArrowUp) { d.1 -= 1; } if k(egui::Key::ArrowDown) { d.1 += 1; }
                // egui-winit turns Ctrl+C, Ctrl+X and Ctrl+V into Copy, Cut and Paste events (Paste only when the system clipboard holds text);
                // the key form is read too, for back ends and tests that send keys
                let (mut copy, mut cut, mut paste) = (c(egui::Key::C), c(egui::Key::X), c(egui::Key::V).then_some(None));
                for e in &i.events {
                    match e { egui::Event::Copy => copy = true, egui::Event::Cut => cut = true, egui::Event::Paste(t) => paste = Some(Some(t.clone())), _ => {} }
                }
                Keys {
                    esc: k(egui::Key::Escape), r: k(egui::Key::R), f: k(egui::Key::F), del: k(egui::Key::Delete), back: k(egui::Key::Backspace),
                    a: c(egui::Key::A), home: k(egui::Key::Home), arrows: d, w: k(egui::Key::W), b: k(egui::Key::B), l: k(egui::Key::L),
                    space: k(egui::Key::Space), enter: k(egui::Key::Enter),
                    undo: ev(egui::Key::Z, true, Some(false)), redo: c(egui::Key::Y) || ev(egui::Key::Z, true, Some(true)),
                    copy, cut, paste,
                }
            });
            if resp.has_focus() { ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true })); }
            let placing = matches!(self.tool, Tool::Place(_) | Tool::Port(_) | Tool::Block(_));
            if k.esc {
                if !self.wire.is_empty() { self.wire.clear(); } else if self.tool != Tool::Select { self.set_tool(Tool::Select); } else { self.sel.clear(); }
            }
            if k.w { self.set_tool(Tool::Wire); }
            if k.b { self.set_tool(Tool::Bus); }
            if k.l { self.set_tool(Tool::Label); }
            if k.r { if self.tool == Tool::Select { self.rotate_selected(); } else if placing { self.ghost_rot = (self.ghost_rot + 1) % 4; } }
            if k.f { if self.tool == Tool::Select { self.flip_selected(); } else if placing { self.ghost_flip = !self.ghost_flip; } }
            if matches!(self.tool, Tool::Wire | Tool::Bus) {
                if k.space { self.wire_vfirst = !self.wire_vfirst; }
                if k.enter { self.wire_finish(); }
                if k.back { self.wire.pop(); }
            }
            if (k.del || k.back) && self.tool == Tool::Select { self.delete_selected(); }
            if k.a { self.set_tool_keep_sel(); self.sel = self.all_items().into_iter().collect(); }
            if k.home { self.fit = true; }
            if k.arrows != (0, 0) && self.tool == Tool::Select { self.nudge_selected(k.arrows); }
            if k.undo { self.undo(); }
            if k.redo { self.redo(); }
            let copied = if k.cut { self.cut_selected() } else if k.copy { self.copy_selected() } else { None };
            if let Some(t) = copied { ui.ctx().copy_text(t.clone()); out.copied = Some(t); }
            if let Some(t) = k.paste {
                let text = t.or_else(|| self.clip_read.and_then(|f| f()));
                let at = self.hover;
                self.paste_text(text.as_deref(), at);
            }
        }
        self.paint(&painter, canvas, p);
        // the pointer's grid point and the zoom, in the sheet's lower right corner (in the toolbar it made the toolbar wrap and the sheet jump)
        if let Some((x, y)) = self.hover {
            let t = format!("({x}, {y})  {:.0} %", self.zoom * 100.0 / 1.6);
            let gal = painter.layout_no_wrap(t, FontId::proportional(12.0), p.dim);
            let r = Rect::from_min_size(canvas.max - gal.size() - vec2(10.0, 6.0), gal.size() + vec2(6.0, 2.0));
            painter.rect_filled(r, CornerRadius::same(3), alpha(p.editor, 220));
            painter.galley(r.min + vec2(3.0, 1.0), gal, p.dim);
        }
        // ---- properties of a single selection
        if let Some(it) = single.filter(|it| self.valid(*it)) {
            let strip = Rect::from_min_max(pos2(area.min.x, area.max.y - props_h + 4.0), area.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(strip), |ui| { ui.horizontal(|ui| self.properties(ui, p, it)); });
        }
        if let Some(t) = self.toast.take() { out.toast = Some(t); }
        out.open_module = self.open_req.take();
        out.viewer_part = self.viewer_req.take();
        out.changed = self.edits != edits0;
        out
    }

    fn valid(&self, it: Item) -> bool {
        match it { Item::Part(i) => i < self.doc.parts.len(), Item::Port(i) => i < self.doc.ports.len(), Item::Wire(i) => i < self.doc.wires.len(), Item::Label(i) => i < self.doc.labels.len(), Item::Note(i) => i < self.doc.notes.len() }
    }

    fn item_name(&self, it: Item) -> String {
        match it {
            Item::Part(i) => format!("{} ({})", self.doc.parts[i].id, self.doc.parts[i].prim.title()),
            Item::Port(i) => format!("port {}", self.doc.ports[i].name),
            Item::Wire(i) => format!("wire {}", i + 1),
            Item::Label(i) => format!("label {}", self.doc.labels[i].net),
            Item::Note(i) => format!("note {}", i + 1),
        }
    }

    /// The text field of the properties strip, committed on Enter or when it loses the keyboard.
    fn text_prop(&mut self, ui: &mut Ui, it: Item, current: &str, width: f32) -> Option<String> {
        if self.prop_key != Some(it) { self.prop_key = Some(it); self.prop_buf = current.to_string(); }
        let mut r = ui.add(egui::TextEdit::singleline(&mut self.prop_buf).desired_width(width));
        // the caption before the field is its accessible name (where the caller gave one)
        if let Some(id) = self.prop_label.take() { r = r.labelled_by(id); }
        let commit = r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if commit && self.prop_buf.trim() != current { return Some(self.prop_buf.trim().to_string()); }
        if !r.has_focus() && !commit { self.prop_buf = current.to_string(); }
        None
    }

    fn properties(&mut self, ui: &mut Ui, p: &Palette, it: Item) {
        match it {
            Item::Part(i) => {
                ui.label(RichText::new(self.doc.parts[i].prim.title()).color(p.dim));
                ui.label("Id");
                let cur = self.doc.parts[i].id.clone();
                if let Some(v) = self.text_prop(ui, it, &cur, 70.0) {
                    if !simsch::is_ident(&v) { self.toast = Some(format!("`{v}` is not a legal Verilog name")); }
                    else if self.doc.parts.iter().any(|q| q.id == v) { self.toast = Some(format!("{v} is already used")); }
                    else { self.doc.parts[i].id = v; self.prop_key = None; self.changed(); }
                }
                if self.doc.parts[i].prim.multi_input() {
                    let mut n = self.doc.parts[i].inputs;
                    ui.label("Inputs");
                    if ui.add(egui::DragValue::new(&mut n).range(simsch::MIN_INPUTS..=simsch::MAX_INPUTS).speed(0.05)).changed() { self.doc.parts[i].inputs = n; self.changed(); }
                }
                if let Some(b) = self.doc.parts[i].block.clone() {
                    // a block keeps the pins it was placed with; when the module's source has other pins now, offer to take them
                    ui.label(RichText::new(format!("module {}", b.module)).color(p.dim));
                    if let Some(e) = self.modules.iter().find(|e| e.module == b.module) {
                        if ui.button("Open module").on_hover_text(format!("open {}, where {} is defined", e.file, b.module)).clicked() { self.open_req = Some(b.module.clone()); }
                    }
                    match self.modules.iter().find(|e| e.module == b.module).map(|e| e.block.clone()) {
                        None => { ui.label(RichText::new("not found in the project").color(p.warn)); }
                        Some(Err(why)) => { ui.label(RichText::new(format!("its source cannot be a block: {why}")).color(p.warn)); }
                        Some(Ok(nb)) if nb.pins != b.pins => {
                            ui.label(RichText::new("the module's pins have changed").color(p.warn));
                            if ui.button("Update pins").on_hover_text("take the module's pins as its source has them now (wires stay where they are: check the connections)").clicked() {
                                self.doc.parts[i].block = Some(nb); self.changed();
                            }
                        }
                        Some(Ok(_)) => {}
                    }
                }
                if self.doc.parts[i].prim.is_ff() {
                    let mut one = self.doc.parts[i].init != 0;
                    if ui.checkbox(&mut one, "starts at 1").on_hover_text("power-up and reset value of the flip-flop (default 0)").changed() { self.doc.parts[i].init = one as u8; self.changed(); }
                }
                if self.show_simulate && ui.button("Show in RTL viewer").on_hover_text("select this part's box in the RTL viewer (from the saved drawing's Verilog)").clicked() { self.viewer_req = Some(self.doc.parts[i].id.clone()); }
                ui.label(RichText::new(format!("turned {} deg{}", self.doc.parts[i].rot as u32 * 90, if self.doc.parts[i].flip { ", flipped" } else { "" })).color(p.dim));
            }
            Item::Port(i) => {
                ui.label(RichText::new(if self.doc.ports[i].dir == Dir::Input { "Input port" } else { "Output port" }).color(p.dim));
                ui.label("Name");
                let cur = self.doc.ports[i].name.clone();
                if let Some(v) = self.text_prop(ui, it, &cur, 90.0) {
                    if !simsch::is_ident(&v) { self.toast = Some(format!("`{v}` is not a legal Verilog name")); } else { self.doc.ports[i].name = v; self.prop_key = None; self.changed(); }
                }
                let mut w = self.doc.ports[i].width;
                ui.label("Width");
                if ui.add(egui::DragValue::new(&mut w).range(1..=64).speed(0.05)).changed() { self.doc.ports[i].width = w; self.changed(); }
                let mut out_dir = self.doc.ports[i].dir == Dir::Output;
                if ui.checkbox(&mut out_dir, "output").changed() { self.doc.ports[i].dir = if out_dir { Dir::Output } else { Dir::Input }; self.changed(); }
            }
            Item::Label(i) => {
                self.prop_label = Some(ui.label(RichText::new("Net label").color(p.dim)).id);
                let cur = self.doc.labels[i].net.clone();
                if let Some(v) = self.text_prop(ui, it, &cur, 120.0) { self.doc.labels[i].net = v; self.prop_key = None; self.changed(); }
                ui.label(RichText::new("x, d[7:0] (a bus), d[2] (one line of d) or d[3:2] (some lines; d[2:3] is the same)").color(p.dim));
            }
            Item::Note(i) => {
                ui.label(RichText::new("Note").color(p.dim));
                let cur = self.doc.notes[i].text.clone();
                if let Some(v) = self.text_prop(ui, it, &cur, 240.0) { self.doc.notes[i].text = v; self.prop_key = None; self.changed(); }
            }
            Item::Wire(i) => { ui.label(RichText::new(format!("Wire with {} points", self.doc.wires[i].pts.len())).color(p.dim)); }
        }
    }

    // ---- drawing

    fn paint(&self, pt: &egui::Painter, canvas: Rect, p: &Palette) {
        pt.rect_filled(canvas, CornerRadius::ZERO, p.editor);
        let xf = self.xf();
        // grid dots: every point when they are far enough apart, else every fifth
        let step = if xf.px >= 7.0 { 1 } else { 5 };
        let (g0, g1) = (self.to_grid(canvas.min), self.to_grid(canvas.max));
        let dot = alpha(p.grid_major, 110);
        let (mut gx, gy0) = (g0.0 - g0.0.rem_euclid(step), g0.1 - g0.1.rem_euclid(step));
        let mut n = if xf.px * step as f32 >= 6.0 { 0 } else { 40_000 }; // no dots when they would be too dense to see
        while gx <= g1.0 && n < 40_000 {
            let mut gy = gy0;
            while gy <= g1.1 && n < 40_000 { let major = gx % 5 == 0 && gy % 5 == 0; pt.circle_filled(xf.pt(gx as f32, gy as f32), if major { 1.1 } else { 0.8 }, if major { dot } else { p.grid }); gy += step; n += 1; }
            gx += step;
        }
        let w = (0.14 * xf.px).clamp(1.0, 3.0);
        let wire = Stroke::new(w, p.wave_in);
        let selc = p.accent;
        // GS-19b: simulated values colour the wires (waveform colours: 1 thicker in the output-trace colour, 0 dim, X and Z as in the waveform,
        // a bus in the bus colour) and the nets of the waveform's selected signal get a halo
        let vals = self.sim_values();
        let hi: HashSet<usize> = self.sim_highlight().into_iter().collect();
        let val_of = |g: Option<usize>| vals.as_ref().and_then(|v| g.and_then(|g| v.get(g).copied().flatten()));
        let wire_g = |i: usize| self.analysis.conn.wire_group.get(i).copied().flatten();
        for (i, wr) in self.doc.wires.iter().enumerate() {
            if wire_g(i).map_or(false, |g| hi.contains(&g)) {
                pt.add(Shape::line(wr.pts.iter().map(|(x, y)| xf.pt(*x as f32, *y as f32)).collect(), Stroke::new(w + 6.0, alpha(selc, 90))));
            }
        }
        // a bus line, or a wire on a net of more than one line, is drawn thick
        let lines_of = |i: usize| wire_g(i).and_then(|g| self.analysis.net_width.get(g).copied()).unwrap_or(1);
        let bw = w * 2.4;
        for (i, wr) in self.doc.wires.iter().enumerate() {
            let pts: Vec<Pos2> = wr.pts.iter().map(|(x, y)| xf.pt(*x as f32, *y as f32)).collect();
            let base = if wr.bus || lines_of(i) > 1 { bw } else { w };
            let stroke = if self.sel.contains(&Item::Wire(i)) { Stroke::new(base + 1.5, selc) } else if let Some((v, vw)) = val_of(wire_g(i)) {
                let one = vw == 1 && v.bit(0) == similera_core::value4::Bit4::H;
                Stroke::new(if one { base + 1.2 } else { base }, value_col(p, v, vw))
            } else { Stroke::new(base, wire.color) };
            pt.add(Shape::line(pts, stroke));
        }
        // the width of each net of more than one line: a slash across its longest segment and the number of lines beside it
        let small = FontId::proportional((0.8 * xf.px).clamp(7.0, 18.0));
        let seg_len = |s: &[(i32, i32)]| (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs();
        let mut best: std::collections::HashMap<usize, ((i32, i32), (i32, i32))> = std::collections::HashMap::new();
        for (i, wr) in self.doc.wires.iter().enumerate() {
            let Some(g) = wire_g(i) else { continue };
            if lines_of(i) <= 1 { continue; }
            for s in wr.pts.windows(2) { if best.get(&g).map_or(true, |b| seg_len(&[b.0, b.1]) < seg_len(s)) { best.insert(g, (s[0], s[1])); } }
        }
        for (g, (a, b)) in &best {
            let lw = self.analysis.net_width.get(*g).copied().unwrap_or(1);
            // the first place along the segment that is clear of labels (their text runs right of and above the point), of line ends on it (taps,
            // pins) and of the middle (where a value tag of the net goes)
            let ends: Vec<(i32, i32)> = self.taps().into_iter().map(|t| t.0).chain(self.doc.parts.iter().flat_map(|p| p.pins().into_iter().map(|x| x.1))).collect();
            let clear = |x: f32, y: f32| self.doc.labels.iter().all(|l| { let (lx, ly) = (l.x as f32, l.y as f32); let tw = l.net.chars().count() as f32 * 0.6 + 0.5; !(x > lx - 0.8 && x < lx + tw && y > ly - 1.6 && y < ly + 0.8) })
                && ends.iter().all(|e| (e.0 as f32 - x).abs() + (e.1 as f32 - y).abs() > 1.2);
            let at = |k: f32| (a.0 as f32 + (b.0 - a.0) as f32 * k, a.1 as f32 + (b.1 - a.1) as f32 * k);
            let (mx, my) = [0.75, 0.3, 0.85, 0.2, 0.65, 0.4].iter().map(|k| at(*k)).find(|(x, y)| clear(*x, *y)).unwrap_or(at(0.75));
            let c = xf.pt(mx, my);
            let d = 0.35 * xf.px;
            pt.line_segment([c + vec2(-d, d), c + vec2(d, -d)], Stroke::new(w.max(1.2), p.text));
            if a.1 == b.1 { pt.text(c + vec2(0.0, -d - 2.0), Align2::CENTER_BOTTOM, lw.to_string(), small.clone(), p.text); } else { pt.text(c + vec2(d + 3.0, 0.0), Align2::LEFT_CENTER, lw.to_string(), small.clone(), p.text); }
        }
        // junctions: three or more line ends or pins meet on lines of one kind
        for q in self.junctions() { pt.circle_filled(xf.pt(q.0 as f32, q.1 as f32), (0.28 * xf.px).clamp(2.5, 6.0), p.wave_in); }
        // taps and branches: a short slanted entry where a line leaves a bus (no dot: it is not joined to the bus, its label names its lines)
        for (q, dir) in self.taps() {
            let c = xf.pt(q.0 as f32, q.1 as f32);
            let along = vec2(dir.0 as f32, dir.1 as f32) * 0.6 * xf.px;
            let side = vec2(-dir.1 as f32, dir.0 as f32) * 0.35 * xf.px;
            pt.line_segment([c - side, c + along + side], Stroke::new(w + 0.6, p.wave_in));
        }
        let ink = Ink { stroke: p.text, fill: p.raised, text: p.text, width: (0.13 * xf.px).clamp(1.0, 3.0) };
        let ink_sel = Ink { stroke: selc, fill: p.raised, text: p.text, width: ink.width + 1.0 };
        for (i, part) in self.doc.parts.iter().enumerate() { sym::draw_part(pt, &xf, part, if self.sel.contains(&Item::Part(i)) { &ink_sel } else { &ink }); }
        for (i, port) in self.doc.ports.iter().enumerate() { sym::draw_port(pt, &xf, port, if self.sel.contains(&Item::Port(i)) { &ink_sel } else { &ink }); }
        let font = FontId::proportional((1.0 * xf.px).clamp(7.0, 24.0));
        for (i, l) in self.doc.labels.iter().enumerate() {
            let c = if self.sel.contains(&Item::Label(i)) { selc } else if self.analysis.conn.unattached.contains(&i) { p.warn } else { p.text };
            if self.text_left(l.x, l.y) { pt.text(xf.pt(l.x as f32, l.y as f32) + vec2(-2.0, -1.0), Align2::RIGHT_BOTTOM, &l.net, font.clone(), c); }
            else { pt.text(xf.pt(l.x as f32, l.y as f32) + vec2(2.0, -1.0), Align2::LEFT_BOTTOM, &l.net, font.clone(), c); }
            pt.circle_filled(xf.pt(l.x as f32, l.y as f32), 1.8, c);
        }
        for (i, nt) in self.doc.notes.iter().enumerate() { pt.text(xf.pt(nt.x as f32, nt.y as f32), Align2::LEFT_TOP, &nt.text, font.clone(), if self.sel.contains(&Item::Note(i)) { selc } else { p.dim }); }
        // open pins: a small square in the warning colour (an open required input is an ERC error)
        let sq = (0.25 * xf.px).clamp(2.0, 5.0);
        for (gi, g) in self.analysis.conn.groups.iter().enumerate() {
            if g.len() != 1 { continue; }
            let at = match g[0] {
                Member::Pin(i, k) if i < self.doc.parts.len() => { let pins = self.doc.parts[i].pins(); if pins[k].0.optional { continue; } pins[k].1 }
                Member::Port(i) if i < self.doc.ports.len() => self.doc.ports[i].pin(),
                _ => continue,
            };
            let _ = gi;
            pt.rect_stroke(Rect::from_center_size(xf.pt(at.0 as f32, at.1 as f32), vec2(sq * 2.0, sq * 2.0)), CornerRadius::ZERO, Stroke::new(1.2, p.warn), StrokeKind::Middle);
        }
        // GS-19b: one value tag per net, beside its driver (an input port's pin or a part's output pin: nets that cross or run side by side keep
        // their tags apart); a net without a driver gets it above the middle of its longest wire segment, else at its first pin
        if let Some(vals) = &vals {
            let tf = FontId::monospace((0.85 * xf.px).clamp(9.0, 16.0));
            for (g, v) in vals.iter().enumerate() {
                let Some((v, vw)) = v else { continue };
                // the driver and the way out of it when no wire leaves it: an input port's own flag (back from its pin), a part pin's outward side
                let driver = self.analysis.conn.groups.get(g).and_then(|ms| ms.iter().find_map(|m| match m {
                    Member::Port(i) if *i < self.doc.ports.len() && self.doc.ports[*i].dir == Dir::Input => { let pt0 = &self.doc.ports[*i]; Some((pt0.pin(), simsch::xform(-1, 0, pt0.rot, false))) }
                    Member::Pin(i, k) if *i < self.doc.parts.len() => { let pins = self.doc.parts[*i].pins(); pins.get(*k).filter(|pd| pd.0.out).map(|pd| (pd.1, pin_outward(&self.doc.parts[*i], *k))) }
                    _ => None,
                }));
                if let Some((q, out_dir)) = driver {
                    // along the wire that leaves the driver (else its own way out, never into a part it feeds), a grid unit and a half out, above the wire
                    let dir = self.doc.wires.iter().find_map(|w| {
                        let n = w.pts.len();
                        if n < 2 { None } else if w.pts[0] == q { Some(w.pts[1]) } else if w.pts[n - 1] == q { Some(w.pts[n - 2]) } else { None }
                    }).map_or((out_dir.0 as f32, out_dir.1 as f32), |o| (((o.0 - q.0).signum()) as f32, ((o.1 - q.1).signum()) as f32));
                    let c = xf.pt(q.0 as f32 + dir.0 * 1.5, q.1 as f32 + dir.1 * 1.5);
                    let col = value_col(p, *v, *vw);
                    let gal = pt.layout_no_wrap(val_text(*v, *vw), tf.clone(), p.text);
                    let sz = gal.size() + vec2(8.0, 2.0);
                    let r = if dir.1 == 0.0 { Rect::from_center_size(pos2(c.x, c.y - sz.y * 0.5 - 3.0), sz) } else { Rect::from_center_size(pos2(c.x + sz.x * 0.5 + 3.0, c.y), sz) };
                    pt.rect(r, CornerRadius::same(3), p.raised, Stroke::new(1.2, col), StrokeKind::Inside);
                    pt.galley(r.center() - gal.size() * 0.5, gal, p.text);
                    continue;
                }
                let mut best: Option<(i32, (i32, i32), (i32, i32))> = None;
                for (i, wr) in self.doc.wires.iter().enumerate() {
                    if wire_g(i) != Some(g) { continue; }
                    for s in wr.pts.windows(2) { let l = (s[1].0 - s[0].0).abs() + (s[1].1 - s[0].1).abs(); if best.map_or(true, |b| l > b.0) { best = Some((l, s[0], s[1])); } }
                }
                let at = match best {
                    Some((_, a, b)) => pos2((a.0 + b.0) as f32 / 2.0, (a.1 + b.1) as f32 / 2.0),
                    None => match self.analysis.conn.groups.get(g).and_then(|m| m.first()) {
                        Some(Member::Pin(i, k)) if *i < self.doc.parts.len() => { let q = self.doc.parts[*i].pins()[*k].1; pos2(q.0 as f32, q.1 as f32) }
                        Some(Member::Port(i)) if *i < self.doc.ports.len() => { let q = self.doc.ports[*i].pin(); pos2(q.0 as f32, q.1 as f32) }
                        _ => continue,
                    },
                };
                let c = xf.pt(at.x, at.y) - vec2(0.0, 3.0);
                let col = value_col(p, *v, *vw);
                let gal = pt.layout_no_wrap(val_text(*v, *vw), tf.clone(), p.text);
                let r = Rect::from_center_size(c - vec2(0.0, gal.size().y * 0.5 + 2.0), gal.size() + vec2(8.0, 2.0));
                pt.rect(r, CornerRadius::same(3), p.raised, Stroke::new(1.2, col), StrokeKind::Inside);
                pt.galley(r.center() - gal.size() * 0.5, gal, p.text);
            }
        }
        // selection outlines and the selection box
        for it in &self.sel { if self.valid(*it) && !matches!(it, Item::Wire(_)) { pt.rect_stroke(self.item_rect(*it), CornerRadius::same(2), Stroke::new(1.0, alpha(selc, 160)), StrokeKind::Outside); } }
        if let Some(Drag::Boxed { from, to }) = &self.drag {
            let r = Rect::from_two_pos(*from, *to);
            pt.rect_filled(r, CornerRadius::ZERO, alpha(selc, 30));
            pt.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, selc), StrokeKind::Middle);
        }
        // the symbol being placed follows the pointer
        if let (Some(g), true) = (self.hover, self.tool != Tool::Select) {
            let ghost = Ink { stroke: alpha(selc, 200), fill: alpha(p.raised, 120), text: alpha(p.text, 160), width: ink.width };
            match self.tool {
                Tool::Place(prim) => { let mut part = Part::new("", prim, g.0, g.1); part.rot = self.ghost_rot; part.flip = self.ghost_flip; part.inputs = self.ghost_inputs; sym::draw_part(pt, &xf, &part, &ghost); }
                Tool::Block(k) => if let Some(Ok(b)) = self.modules.get(k).map(|e| &e.block) { let mut part = Part::new_block("", b.clone(), g.0, g.1); part.rot = self.ghost_rot; part.flip = self.ghost_flip; sym::draw_part(pt, &xf, &part, &ghost); },
                Tool::Port(dir) => { let mut port = Port::new("", if dir == Dir::Input { "in" } else { "out" }, dir, g.0, g.1); port.rot = self.ghost_rot; sym::draw_port(pt, &xf, &port, &ghost); }
                Tool::Wire | Tool::Bus => {
                    // the wire so far, the leg to the pointer, and a ring where a click would end the wire
                    let mut pts = self.wire.clone();
                    if let Some(&l) = pts.last() { if l != g { let leg = self.route(l, g); pts.extend(leg); } }
                    if pts.len() >= 2 { pt.add(Shape::line(pts.iter().map(|(x, y)| xf.pt(*x as f32, *y as f32)).collect(), Stroke::new(if self.tool == Tool::Bus { w * 2.4 } else { w }, alpha(selc, 220)))); }
                    let c = xf.pt(g.0 as f32, g.1 as f32);
                    if self.is_target(g) { pt.circle_stroke(c, (0.4 * xf.px).clamp(3.0, 8.0), Stroke::new(1.5, selc)); } else { pt.circle_filled(c, 2.0, alpha(selc, 200)); }
                }
                Tool::Label => {
                    let c = xf.pt(g.0 as f32, g.1 as f32);
                    pt.text(c + vec2(2.0, -1.0), Align2::LEFT_BOTTOM, self.label_name.trim(), font.clone(), alpha(selc, 200));
                    pt.circle_filled(c, 1.8, alpha(selc, 200));
                }
                Tool::Select => {}
            }
        }
    }
}

fn on_seg(q: (i32, i32), a: (i32, i32), b: (i32, i32)) -> bool {
    let cross = (b.0 - a.0) as i64 * (q.1 - a.1) as i64 - (b.1 - a.1) as i64 * (q.0 - a.0) as i64;
    cross == 0 && q.0 >= a.0.min(b.0) && q.0 <= a.0.max(b.0) && q.1 >= a.1.min(b.1) && q.1 <= a.1.max(b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    struct Rig { ctx: egui::Context, st: State, p: Palette, t: f64 }

    impl Rig {
        fn new(st: State) -> Rig { let mut r = Rig { ctx: egui::Context::default(), st, p: theme::palette_by_id("dark"), t: 0.0 }; r.frame(vec![]); r.frame(vec![]); r }
        fn frame(&mut self, events: Vec<egui::Event>) -> Out {
            self.t += 0.05;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 800.0)));
            raw.time = Some(self.t);
            raw.focused = true;
            raw.events = events;
            let (st, p) = (&mut self.st, &self.p);
            let mut out = Out::default();
            let _ = self.ctx.run_ui(raw, |ui| { out = st.ui(ui, p); });
            out
        }
        fn key_with(&mut self, k: egui::Key, m: egui::Modifiers) {
            for pressed in [true, false] {
                let mut ev = vec![];
                if pressed { ev.push(egui::Event::ModifiersChanged(m)); }
                ev.push(egui::Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: m });
                if !pressed { ev.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE)); }
                self.frame(ev);
            }
        }
        fn key(&mut self, k: egui::Key) { self.key_with(k, egui::Modifiers::NONE) }
        fn hover(&mut self, p: Pos2) { self.frame(vec![egui::Event::PointerMoved(p)]); self.frame(vec![]); }
        fn click_mod(&mut self, p: Pos2, m: egui::Modifiers) {
            self.hover(p);
            if m != egui::Modifiers::NONE { self.frame(vec![egui::Event::ModifiersChanged(m)]); }
            for pressed in [true, false] { self.frame(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: m }]); }
            if m != egui::Modifiers::NONE { self.frame(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]); }
            self.frame(vec![]);
        }
        fn click(&mut self, p: Pos2) { self.click_mod(p, egui::Modifiers::NONE) }
        fn drag_with(&mut self, from: Pos2, to: Pos2, b: egui::PointerButton) {
            self.hover(from);
            self.frame(vec![egui::Event::PointerButton { pos: from, button: b, pressed: true, modifiers: egui::Modifiers::NONE }]);
            for i in 1..=8 { let q = from + (to - from) * (i as f32 / 8.0); self.frame(vec![egui::Event::PointerMoved(q)]); }
            self.frame(vec![egui::Event::PointerButton { pos: to, button: b, pressed: false, modifiers: egui::Modifiers::NONE }]);
            self.frame(vec![]);
        }
        fn drag(&mut self, from: Pos2, to: Pos2) { self.drag_with(from, to, egui::PointerButton::Primary) }
        /// Centre of a part's body on screen.
        fn part_at(&self, i: usize) -> Pos2 { sym::part_rect(&self.st.xf(), &self.st.doc.parts[i]).center() }
    }

    fn sheet() -> State {
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::And, 10, 10));
        d.parts.push(Part::new("U2", Prim::Or, 30, 10));
        let mut s = State::new(d);
        s.fit = false; // fixed zoom 1.6 and pan (40, 40) so that grid positions are predictable
        s
    }

    #[test]
    fn library_search_finds_by_title_and_name() {
        assert_eq!(library().len(), 17);
        assert_eq!(library_matches("flip"), vec![Tool::Place(Prim::Dff), Tool::Place(Prim::Tff)]);
        assert_eq!(library_matches("tristate"), vec![Tool::Place(Prim::Tbuf)]);
        assert_eq!(library_matches("bufif1"), vec![Tool::Place(Prim::Tbuf)]);
        assert_eq!(library_matches("MUX"), vec![Tool::Place(Prim::Mux2), Tool::Place(Prim::Mux4)]);
        assert_eq!(library_matches("port"), vec![Tool::Port(Dir::Input), Tool::Port(Dir::Output)]);
        assert!(library_matches("and").contains(&Tool::Place(Prim::Nand)));
        assert_eq!(library_matches("").len(), 17);
    }

    /// The library folded to pictures: every symbol keeps its name for a screen reader, a click chooses it, and the names come back.
    #[test]
    fn the_library_folds_to_pictures() {
        let mut r = Rig::new(sheet());
        r.ctx.enable_accesskit();
        fn named(r: &mut Rig) -> Vec<(String, Rect)> {
            let mut v = vec![];
            for _ in 0..3 {
                r.t += 0.05;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 800.0))), time: Some(r.t), focused: true, ..Default::default() };
                let (st, p) = (&mut r.st, &r.p);
                let o = r.ctx.run_ui(raw, |ui| { st.ui(ui, p); });
                if let Some(u) = o.platform_output.accesskit_update { v = u.nodes.iter().filter_map(|(_, n)| { let b = n.bounds()?; n.label().map(|l| (l.to_string(), Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))) }).collect(); }
            }
            v
        }
        let at = |v: &[(String, Rect)], n: &str| v.iter().find(|x| x.0 == n).unwrap_or_else(|| panic!("{n}: {:?}", v.iter().map(|x| &x.0).collect::<Vec<_>>())).1.center();
        let v = named(&mut r);
        r.click(at(&v, "Show pictures only"));
        let v = named(&mut r);
        for t in library() { at(&v, t.title()); }
        r.click(at(&v, Tool::Place(Prim::Xor).title()));
        assert!(r.st.tool == Tool::Place(Prim::Xor));
        let v = named(&mut r);
        r.click(at(&v, &format!("{} with 3 inputs", Tool::Place(Prim::Xor).title())));
        assert_eq!(r.st.ghost_inputs, 3);
        r.click(at(&v, "Show the names of the symbols"));
        at(&named(&mut r), "Show pictures only");
    }

    #[test]
    fn placing_symbols_snaps_to_the_grid_and_numbers_them() {
        let mut r = Rig::new(sheet());
        r.st.set_tool(Tool::Place(Prim::Xor));
        let at = r.st.to_screen(50, 20) + vec2(3.0, -4.0); // a little off the grid point
        r.click(at);
        assert_eq!(r.st.doc.parts.len(), 3);
        let u = &r.st.doc.parts[2];
        assert_eq!((u.id.as_str(), u.prim, u.x, u.y), ("U3", Prim::Xor, 50, 20));
        // R turns the symbol being placed; the tool stays until Esc
        r.key(egui::Key::R);
        r.click(r.st.to_screen(60, 20));
        assert_eq!((r.st.doc.parts[3].id.as_str(), r.st.doc.parts[3].rot), ("U4", 1));
        r.key(egui::Key::Escape);
        assert_eq!(r.st.tool, Tool::Select);
        // ports get P<n> ids and in<n> names
        r.st.set_tool(Tool::Port(Dir::Input));
        r.click(r.st.to_screen(0, 5));
        assert_eq!((r.st.doc.ports[0].id.as_str(), r.st.doc.ports[0].name.as_str()), ("P1", "in1"));
        assert_eq!(r.st.edits, 3);
    }

    #[test]
    fn click_selects_shift_click_adds_and_delete_removes() {
        let mut r = Rig::new(sheet());
        let (a, b) = (r.part_at(0), r.part_at(1));
        r.click(a);
        assert_eq!(r.st.sel.iter().copied().collect::<Vec<_>>(), vec![Item::Part(0)]);
        r.click_mod(b, egui::Modifiers::SHIFT);
        assert_eq!(r.st.sel.len(), 2);
        r.click_mod(b, egui::Modifiers::SHIFT);
        assert_eq!(r.st.sel.len(), 1, "a second Shift+click takes it out again");
        r.hover(a);
        r.key(egui::Key::Delete);
        assert_eq!(r.st.doc.parts.len(), 1);
        assert_eq!(r.st.doc.parts[0].id, "U2");
        assert!(r.st.sel.is_empty());
        // a click on the empty sheet clears the selection
        r.click(r.part_at(0));
        r.click(r.st.to_screen(50, 30));
        assert!(r.st.sel.is_empty());
    }

    #[test]
    fn dragging_a_symbol_moves_it_by_whole_grid_units_and_counts_one_edit() {
        let mut r = Rig::new(sheet());
        let from = r.part_at(0);
        let px = r.st.px();
        r.drag(from, from + vec2(3.0 * px + 2.0, 2.0 * px - 3.0));
        assert_eq!((r.st.doc.parts[0].x, r.st.doc.parts[0].y), (13, 12));
        assert_eq!((r.st.doc.parts[1].x, r.st.doc.parts[1].y), (30, 10), "the other part stays");
        assert_eq!(r.st.edits, 1);
    }

    #[test]
    fn dragging_the_background_draws_a_selection_box_and_right_drag_pans() {
        let mut r = Rig::new(sheet());
        let (a, b) = (r.st.to_screen(5, 5), r.st.to_screen(45, 25));
        r.drag(a, b);
        assert_eq!(r.st.sel.len(), 2);
        assert_eq!(r.st.edits, 0);
        let before = r.st.to_screen(0, 0);
        r.drag_with(r.st.to_screen(60, 40), r.st.to_screen(60, 40) + vec2(50.0, 20.0), egui::PointerButton::Secondary);
        let after = r.st.to_screen(0, 0);
        assert!((after - before - vec2(50.0, 20.0)).length() < 8.0, "{before:?} -> {after:?}");
        assert_eq!(r.st.doc.parts[0].x, 10, "panning moves nothing");
    }

    #[test]
    fn keys_rotate_flip_nudge_and_select_all() {
        let mut r = Rig::new(sheet());
        r.click(r.part_at(0));
        r.key(egui::Key::R);
        r.key(egui::Key::F);
        r.key(egui::Key::ArrowRight);
        let u = &r.st.doc.parts[0];
        assert_eq!((u.rot, u.flip, u.x, u.y), (1, true, 11, 10));
        r.key_with(egui::Key::A, egui::Modifiers::COMMAND);
        assert_eq!(r.st.sel.len(), 2);
        r.key(egui::Key::Escape);
        assert!(r.st.sel.is_empty());
        assert_eq!(r.st.edits, 3);
    }

    #[test]
    fn the_rule_check_follows_each_edit() {
        let mut r = Rig::new(sheet());
        // two gates with nothing wired: their outputs are unconnected (warnings) and their inputs floating (errors)
        assert_eq!(r.st.analysis.errors(), 4);
        r.click(r.part_at(1));
        r.key(egui::Key::Delete);
        assert_eq!(r.st.analysis.errors(), 2);
    }

    fn same_net(st: &State, a: Member, b: Member) -> bool {
        let g = &st.analysis.conn.group_of;
        g.get(&a).is_some() && g.get(&a) == g.get(&b)
    }

    #[test]
    fn wire_tool_draws_an_orthogonal_wire_that_ends_on_a_pin() {
        let mut r = Rig::new(sheet());
        r.hover(r.st.to_screen(50, 30));
        r.key(egui::Key::W);
        assert_eq!(r.st.tool, Tool::Wire);
        // from U1's output (16, 12) to U2's input a (30, 11): horizontal first, then down into the pin; the click on the pin ends the wire
        r.click(r.st.to_screen(16, 12));
        assert_eq!(r.st.wire, vec![(16, 12)]);
        r.click(r.st.to_screen(30, 11));
        assert!(r.st.wire.is_empty());
        assert_eq!(r.st.doc.wires.len(), 1);
        assert_eq!(r.st.doc.wires[0].pts, vec![(16, 12), (30, 12), (30, 11)]);
        assert_eq!(r.st.edits, 1);
        assert!(same_net(&r.st, Member::Pin(0, 0), Member::Pin(1, 1)), "U1.y and U2.a are one net");
        assert_eq!(r.st.analysis.errors(), 3, "one floating input fewer than the four of the bare sheet");
    }

    #[test]
    fn space_swaps_the_corner_and_a_second_click_enter_backspace_and_esc_work() {
        let mut r = Rig::new(sheet());
        r.hover(r.st.to_screen(50, 30));
        r.key(egui::Key::W);
        r.click(r.st.to_screen(40, 30));
        r.key(egui::Key::Space);
        assert!(r.st.wire_vfirst);
        r.click(r.st.to_screen(50, 35));
        assert_eq!(r.st.wire, vec![(40, 30), (40, 35), (50, 35)], "vertical leg first after Space");
        r.click(r.st.to_screen(50, 35));
        assert_eq!(r.st.doc.wires[0].pts, vec![(40, 30), (40, 35), (50, 35)], "a second click on the last point ends the wire");
        r.click(r.st.to_screen(45, 20));
        r.click(r.st.to_screen(55, 20));
        r.key(egui::Key::Enter);
        assert_eq!(r.st.doc.wires[1].pts, vec![(45, 20), (55, 20)]);
        r.click(r.st.to_screen(45, 25));
        r.click(r.st.to_screen(50, 25));
        r.key(egui::Key::Backspace);
        assert_eq!(r.st.wire, vec![(45, 25)]);
        r.key(egui::Key::Escape);
        assert!(r.st.wire.is_empty());
        assert_eq!(r.st.tool, Tool::Wire, "the first Esc drops the wire, the tool stays");
        r.key(egui::Key::Escape);
        assert_eq!(r.st.tool, Tool::Select);
        assert_eq!((r.st.doc.wires.len(), r.st.edits), (2, 2));
    }

    #[test]
    fn a_wire_ending_on_another_wire_makes_a_junction_and_a_crossing_does_not() {
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::Not, -4, -1)); // y at (0, 0)
        d.parts.push(Part::new("U2", Prim::Not, 10, -1)); // a at (10, 0)
        d.parts.push(Part::new("U3", Prim::Not, 5, 5)); // a at (5, 6)
        d.wire(&[(0, 0), (10, 0)]);
        d.wire(&[(2, -3), (2, 3)]); // crosses at (2, 0) without connecting
        let mut s = State::new(d);
        s.fit = false;
        let mut r = Rig::new(s);
        r.st.set_tool(Tool::Wire);
        r.click(r.st.to_screen(5, 6));
        r.click(r.st.to_screen(5, 0)); // on the first wire: ends there
        assert_eq!(r.st.doc.wires[2].pts, vec![(5, 6), (5, 0)]);
        assert_eq!(r.st.junctions(), vec![(5, 0)]);
        assert!(same_net(&r.st, Member::Pin(0, 0), Member::Pin(2, 1)));
        assert!(same_net(&r.st, Member::Pin(1, 1), Member::Pin(2, 1)));
    }

    #[test]
    fn tidy_and_name_counting() {
        assert_eq!(tidy(&[(0, 0), (0, 0), (5, 0), (9, 0), (9, 4)]), vec![(0, 0), (9, 0), (9, 4)]);
        assert_eq!(bump_name("n1"), "n2");
        assert_eq!(bump_name("sum9"), "sum10");
        assert_eq!(bump_name("d[2]"), "d[3]");
        assert_eq!(bump_name("d[7:0]"), "d[7:0]");
        assert_eq!(bump_name("carry"), "carry");
    }

    #[test]
    fn label_tool_places_net_and_bus_labels_and_refuses_bad_names() {
        let mut r = Rig::new(sheet());
        r.st.set_tool(Tool::Wire);
        r.click(r.st.to_screen(16, 12));
        r.click(r.st.to_screen(22, 12));
        r.key(egui::Key::Enter);
        r.hover(r.st.to_screen(50, 30));
        r.key(egui::Key::L);
        assert_eq!(r.st.tool, Tool::Label);
        r.click(r.st.to_screen(18, 12));
        assert_eq!((r.st.doc.labels[0].net.as_str(), r.st.doc.labels[0].x, r.st.doc.labels[0].y), ("n1", 18, 12));
        assert!(r.st.analysis.conn.unattached.is_empty(), "the label sits on the wire");
        assert_eq!(r.st.label_name, "n2");
        r.st.label_name = "3x".into();
        r.click(r.st.to_screen(40, 40));
        assert_eq!(r.st.doc.labels.len(), 1, "an illegal name is not placed");
        r.st.label_name = "d[2]".into();
        r.click(r.st.to_screen(40, 40));
        assert_eq!(r.st.label_name, "d[3]", "a bit label counts up");
        r.st.label_name = "d[7:0]".into();
        r.click(r.st.to_screen(40, 44));
        assert_eq!(r.st.doc.labels.iter().map(|l| l.net.as_str()).collect::<Vec<_>>(), vec!["n1", "d[2]", "d[7:0]"]);
        assert_eq!(r.st.analysis.conn.unattached, vec![1, 2], "labels off any wire are reported");
        assert_eq!(r.st.edits, 4);
    }

    #[test]
    fn copy_cut_and_paste_with_keys_and_clipboard_text() {
        let mut r = Rig::new(sheet());
        r.click(r.part_at(0));
        r.hover(r.st.to_screen(50, 30));
        r.key_with(egui::Key::C, egui::Modifiers::COMMAND);
        r.key_with(egui::Key::V, egui::Modifiers::COMMAND);
        assert_eq!(r.st.doc.parts.len(), 3);
        let u = &r.st.doc.parts[2];
        assert_eq!((u.id.as_str(), u.prim, u.x, u.y), ("U3", Prim::And, 50, 30), "pasted at the pointer with a new id");
        assert_eq!(r.st.sel.iter().copied().collect::<Vec<_>>(), vec![Item::Part(2)]);
        // clipboard text from another window: a port whose name is taken gets a new number
        let mut other = Doc::new("other");
        other.ports.push(Port::new("P1", "in1", Dir::Input, 0, 0));
        other.parts.push(Part::new("U7", Prim::Not, 4, -1));
        other.wire(&[(3, 0), (4, 0)]);
        r.st.doc.ports.push(Port::new("P1", "in1", Dir::Input, 0, 40));
        r.hover(r.st.to_screen(45, 35));
        r.frame(vec![egui::Event::Paste(simsch::to_text(&other))]);
        assert_eq!(r.st.doc.ports.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(), vec![("P1", "in1"), ("P2", "in2")]);
        assert_eq!(r.st.doc.parts[3].id, "U4");
        assert_eq!(r.st.doc.wires[0].pts, vec![(48, 36), (49, 36)]);
        assert_eq!(r.st.sel.len(), 3);
        // cut removes the selection and keeps it for the next paste
        r.key_with(egui::Key::X, egui::Modifiers::COMMAND);
        assert_eq!((r.st.doc.ports.len(), r.st.doc.parts.len(), r.st.doc.wires.len()), (1, 3, 0));
        r.key_with(egui::Key::V, egui::Modifiers::COMMAND);
        assert_eq!((r.st.doc.ports.len(), r.st.doc.parts.len(), r.st.doc.wires.len()), (2, 4, 1));
    }

    #[test]
    fn moving_a_part_drags_the_wire_ends_on_its_pins() {
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::And, 10, 10));
        d.parts.push(Part::new("U2", Prim::Or, 30, 10));
        d.wire(&[(16, 12), (30, 12), (30, 11)]);
        let mut s = State::new(d);
        s.fit = false;
        let mut r = Rig::new(s);
        let from = r.part_at(0);
        let px = r.st.px();
        r.drag(from, from + vec2(1.0, 3.0 * px - 2.0));
        assert_eq!((r.st.doc.parts[0].x, r.st.doc.parts[0].y), (10, 13));
        assert_eq!(r.st.doc.wires[0].pts, vec![(16, 15), (30, 15), (30, 11)], "the end follows the pin and the wire stays orthogonal");
        assert!(same_net(&r.st, Member::Pin(0, 0), Member::Pin(1, 1)));
        assert_eq!(r.st.edits, 1);
        r.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(r.st.doc.wires[0].pts, vec![(16, 12), (30, 12), (30, 11)]);
        assert_eq!(r.st.doc.parts[0].y, 10);
        // an arrow nudge drags it too
        r.click(r.part_at(0));
        r.key(egui::Key::ArrowRight);
        assert_eq!(r.st.doc.wires[0].pts, vec![(17, 12), (30, 12), (30, 11)]);
    }

    /// GS-18 acceptance 5: undo and redo restore 50 operations (each state compared as saved text).
    #[test]
    fn undo_and_redo_restore_50_operations() {
        let mut r = Rig::new(sheet());
        let mut seen = vec![simsch::to_text(&r.st.doc)];
        for c in 0..10 {
            let x = c * 8;
            r.st.set_tool(Tool::Place(Prim::Nand));
            let it = r.st.place_at((x, 40)).unwrap();
            seen.push(simsch::to_text(&r.st.doc));
            r.st.set_tool(Tool::Select);
            r.st.sel.insert(it);
            r.st.nudge_selected((1, 0));
            seen.push(simsch::to_text(&r.st.doc));
            r.st.rotate_selected();
            seen.push(simsch::to_text(&r.st.doc));
            r.st.set_tool(Tool::Wire);
            r.st.wire_click((x, 60));
            r.st.wire_click((x + 3, 60));
            r.st.wire_finish();
            seen.push(simsch::to_text(&r.st.doc));
            r.st.place_label((x + 1, 60));
            seen.push(simsch::to_text(&r.st.doc));
            assert_eq!(r.st.undo.len(), seen.len() - 1, "one undo step per operation");
        }
        assert_eq!(seen.len(), 51);
        r.st.set_tool(Tool::Select);
        r.hover(r.st.to_screen(40, 30));
        for k in (0..50).rev() {
            r.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
            assert_eq!(simsch::to_text(&r.st.doc), seen[k], "after undo back to state {k}");
        }
        assert!(!r.st.can_undo());
        for k in 1..=50 {
            r.key_with(egui::Key::Y, egui::Modifiers::COMMAND);
            assert_eq!(simsch::to_text(&r.st.doc), seen[k], "after redo to state {k}");
        }
        assert!(!r.st.can_redo());
        // Ctrl+Shift+Z is redo too, and a new edit after an undo drops the redo history
        r.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
        r.key_with(egui::Key::Z, egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND });
        assert_eq!(simsch::to_text(&r.st.doc), seen[50]);
        r.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
        r.st.sel.insert(Item::Part(0));
        r.st.nudge_selected((0, 1));
        assert!(!r.st.can_redo());
    }

    /// S6 audit finding: a chord pressed and released within one frame carries Ctrl only in its key event; the frame's modifier state is
    /// already back to none. Undo, redo and copy must still work.
    #[test]
    fn a_chord_inside_one_frame_still_counts() {
        let mut r = Rig::new(sheet());
        r.click(r.part_at(0));
        r.st.nudge_selected((1, 0));
        let chord = |k: egui::Key, m: egui::Modifiers| vec![
            egui::Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: m },
            egui::Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: m },
        ];
        r.hover(r.part_at(0));
        r.frame(chord(egui::Key::Z, egui::Modifiers::COMMAND));
        assert_eq!(r.st.doc.parts[0].x, 10, "Ctrl+Z in one frame undoes");
        r.frame(chord(egui::Key::Y, egui::Modifiers::COMMAND));
        assert_eq!(r.st.doc.parts[0].x, 11, "Ctrl+Y in one frame redoes");
        r.frame(chord(egui::Key::Z, egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND }));
        assert_eq!(r.st.doc.parts[0].x, 11, "Ctrl+Shift+Z is redo, not undo");
        r.frame(chord(egui::Key::R, egui::Modifiers::COMMAND));
        assert_eq!(r.st.doc.parts[0].rot, 0, "Ctrl+R is not R");
    }

    #[test]
    fn the_undo_history_is_capped() {
        let mut st = sheet();
        st.sel.insert(Item::Part(0));
        for _ in 0..(UNDO_CAP + 10) { st.nudge_selected((1, 0)); }
        assert_eq!(st.undo.len(), UNDO_CAP);
        while st.undo() {}
        assert_eq!(st.doc.parts[0].x, 10 + 10, "the oldest ten steps are gone");
    }

    #[test]
    fn fit_shows_every_symbol() {
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::Dff, -200, -100));
        d.parts.push(Part::new("U2", Prim::Mux2, 300, 250));
        let mut r = Rig::new(State::new(d));
        let c = r.st.canvas.unwrap();
        for i in 0..2 { assert!(c.contains(r.part_at(i)), "part {i} is outside the sheet after Fit"); }
        r.key(egui::Key::Home);
        for i in 0..2 { assert!(c.contains(r.part_at(i))); }
    }

    #[test]
    fn a_move_that_makes_a_wire_straight_leaves_no_stray_node() {
        // the clean-up rules
        assert_eq!(tidy_with(&[(0, 0), (5, 0), (3, 0)], &|_| true), vec![(0, 0), (3, 0)], "a spike is cut back");
        assert_eq!(tidy_with(&[(0, 0), (5, 0), (3, 0)], &|q| q != (4, 0)), vec![(0, 0), (5, 0), (3, 0)], "not over a point in use");
        assert_eq!(tidy_with(&[(9, 0), (2, 0), (2, 4), (2, 0), (0, 0)], &|_| true), vec![(9, 0), (0, 0)], "out and back, then straight");
        let mut d = Doc::new("t");
        d.wire(&[(0, 0), (5, 0)]); d.wire(&[(9, 0), (5, 0)]);
        assert_eq!(clean_wires(&d).iter().map(|w| w.pts.clone()).collect::<Vec<_>>(), vec![vec![(0, 0), (9, 0)]], "two wires meeting end to end in line become one");
        d.wire(&[(5, 0), (5, 4)]);
        assert_eq!(clean_wires(&d).len(), 3, "a third wire at the joint is a real junction");
        let mut d2 = Doc::new("t"); d2.wire(&[(0, 0), (5, 0)]); d2.wire(&[(5, 0), (9, 0)]); d2.label("x", 5, 0);
        assert_eq!(clean_wires(&d2).len(), 2, "a label at the joint keeps it");
        // the gesture: U1's output (16,12) has an L-shaped wire; dragging U1 down by 4 makes it straight: one segment, no junction dot
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::And, 10, 10));
        d.ports.push(Port::new("P1", "y", Dir::Output, 25, 16));
        d.wire(&[(16, 12), (19, 12), (19, 16), (25, 16)]);
        let mut st = State::new(d); st.fit = false;
        let mut r = Rig::new(st);
        let from = r.part_at(0);
        let px = r.st.px();
        r.drag(from, from + vec2(0.0, 4.0 * px));
        assert_eq!((r.st.doc.parts[0].x, r.st.doc.parts[0].y), (10, 14));
        let w = &r.st.doc.wires;
        assert_eq!(w.len(), 1);
        let mut pts = w[0].pts.clone(); pts.sort();
        assert_eq!(pts, vec![(16, 16), (25, 16)], "straight, no corner left: {:?}", w[0].pts);
        assert!(r.st.junctions().is_empty());
        // a T stays connected: the half adder's wire from `a` carries the T at (6,2) where the wire to U2 starts; moving U1 twice must keep it
        let mut ha = State::new(simsch::parse(include_str!("../../core/tests/fixtures/simsch/half_adder.simsch")).unwrap());
        ha.sel.insert(Item::Part(0));
        ha.nudge_selected((0, 1)); ha.nudge_selected((0, 1));
        assert_eq!(ha.analysis.errors(), 0, "{:?} wires {:?}", ha.analysis.erc, ha.doc.wires.iter().map(|w| w.pts.clone()).collect::<Vec<_>>());
        assert!(ha.doc.wires[0].pts.contains(&(6, 2)), "the T corner is kept: {:?}", ha.doc.wires[0].pts);
        // one undo step brings the L back
        assert!(r.st.undo());
        assert_eq!(r.st.doc.wires[0].pts, vec![(16, 12), (19, 12), (19, 16), (25, 16)]);
    }

    #[test]
    fn the_library_offers_input_counts_and_the_four_input_multiplexer() {
        let mut r = Rig::new(sheet());
        // the state the "3" button beside the AND gate sets (its click is checked in the real window); the next sheet click places a 3-input AND
        r.st.set_tool(Tool::Place(Prim::And)); r.st.ghost_inputs = 3;
        r.click(r.st.to_screen(50, 20));
        assert_eq!((r.st.doc.parts[2].prim, r.st.doc.parts[2].inputs), (Prim::And, 3));
        r.st.set_tool(Tool::Place(Prim::Mux4));
        r.click(r.st.to_screen(60, 20));
        assert_eq!(r.st.doc.parts[3].prim, Prim::Mux4);
        assert_eq!(r.st.doc.parts[3].pins().len(), 7);
    }

    const ADD4: &str = "module add4 (\n    input  wire [3:0] a, b,\n    input  wire cin,\n    output wire [3:0] s,\n    output wire cout\n);\n    assign {cout, s} = a + b + cin;\nendmodule\n";

    #[test]
    fn the_bus_tool_draws_buses_and_lines_that_end_on_a_bus_are_labelled_taps() {
        let mut d = Doc::new("t");
        let mut pd = Port::new("P1", "D", Dir::Input, -3, 0); pd.width = 8;
        d.ports.push(pd);
        d.parts.push(Part::new("U1", Prim::Not, 6, 3)); // a (6,4)
        d.parts.push(Part::new("U2", Prim::Not, 6, 7)); // a (6,8)
        let mut st = State::new(d);
        st.fit = false;
        let mut r = Rig::new(st);
        // B (the pointer on the sheet), then a bus line from the port down
        r.hover(r.st.to_screen(3, 2));
        r.key(egui::Key::B);
        assert_eq!(r.st.tool, Tool::Bus);
        r.click(r.st.to_screen(0, 0)); r.click(r.st.to_screen(0, 20)); r.key(egui::Key::Enter);
        assert_eq!((r.st.doc.wires.len(), r.st.doc.wires[0].bus), (1, true));
        // two wires from the bus to the inverters: labelled D[0] and D[1], the new label selected each time
        r.key(egui::Key::W);
        r.click(r.st.to_screen(0, 4)); r.click(r.st.to_screen(6, 4));
        assert_eq!((r.st.doc.labels[0].net.as_str(), r.st.doc.labels[0].x, r.st.doc.labels[0].y), ("D[0]", 1, 4));
        assert!(r.st.sel.contains(&Item::Label(0)));
        r.click(r.st.to_screen(0, 8)); r.click(r.st.to_screen(6, 8));
        assert_eq!(r.st.doc.labels[1].net, "D[1]");
        // a bus branch takes the next two free lines
        r.key(egui::Key::B);
        r.click(r.st.to_screen(0, 12)); r.click(r.st.to_screen(10, 12)); r.key(egui::Key::Enter);
        assert_eq!(r.st.doc.labels[2].net, "D[3:2]");
        assert!(r.st.doc.wires[3].bus);
        // a range written from bit 0 on a wider bus counts as its lines: after D[0:3] the next free pair is D[5:4] (the real-window check found this)
        r.st.doc.labels[2].net = "D[0:3]".into();
        assert_eq!(r.st.free_lines("D", 0, 7, true), "D[5:4]");
        assert_eq!(r.st.free_lines("D", 0, 7, false), "D[4]");
        r.st.doc.labels[2].net = "D[3:2]".into();
        let v = simsch::render(&r.st.analysis.netlist);
        assert!(v.contains(", D[0]);") && v.contains(", D[1]);"), "{v}");
        // the tap points are tap marks, not junction dots; the bus net is 8 lines, a tap 1, the branch 2
        assert!(!r.st.junctions().contains(&(0, 4)));
        assert!(r.st.taps().contains(&((0, 4), (1, 0))));
        let gw = |i: usize| r.st.analysis.conn.wire_group[i].map(|g| r.st.analysis.net_width[g]);
        assert_eq!((gw(0), gw(1), gw(3)), (Some(8), Some(1), Some(2)));
        // the clean-up never joins a wire and a bus end to end
        let mut e = Doc::new("e");
        e.bus(&[(0, 0), (5, 0)]); e.wire(&[(5, 0), (9, 0)]);
        assert_eq!(clean_wires(&e).len(), 2);
        // a tap of a bus without a name gets no label, and says why
        let mut u = State::new(Doc::new("u"));
        u.doc.bus(&[(0, 0), (0, 9)]); u.changed();
        u.set_tool(Tool::Wire); u.wire_click((0, 3)); u.wire_click((5, 3)); u.wire_finish();
        assert!(u.doc.labels.is_empty());
        assert!(u.toast.as_deref().unwrap_or("").contains("no name yet"));
    }

    #[test]
    fn pins_point_out_of_their_parts_and_labels_on_left_pins_read_to_the_left() {
        let mut g = Part::new("U1", Prim::And, 0, 0);
        assert_eq!((pin_outward(&g, 0), pin_outward(&g, 1)), ((1, 0), (-1, 0)), "output right, input left");
        g.rot = 1;
        assert_eq!((pin_outward(&g, 0), pin_outward(&g, 1)), ((0, 1), (0, -1)), "turned a quarter clockwise");
        g.rot = 0; g.flip = true;
        assert_eq!(pin_outward(&g, 0), (-1, 0), "flipped");
        let m = Part::new("U2", Prim::Mux4, 0, 0);
        assert_eq!(pin_outward(&m, 5), (0, 1), "a select pin points down");
        let mut d = Doc::new("t");
        d.parts.push(Part::new("U1", Prim::And, 0, 0));
        d.label("x", 0, 1);
        d.label("y", 6, 2);
        // a stub into the input at (0, 3): its free left end reads to the left; a stub out of the output (6, 2) reads to the right
        d.wire(&[(-2, 3), (0, 3)]);
        d.wire(&[(6, 2), (8, 2)]);
        d.label("long_name", -2, 3);
        d.label("q", 8, 2);
        let st = State::new(d);
        assert!(st.text_left(0, 1) && !st.text_left(6, 2));
        assert!(st.text_left(-2, 3), "the free end of a stub into an input");
        assert!(!st.text_left(8, 2), "the free end of a stub out of an output");
        assert!(!st.text_left(6, 2), "an output pin at the left end of its stub");
    }

    #[test]
    fn project_modules_become_blocks_that_place_wire_rotate_and_save() {
        // the list: sorted, without the schematic's own module, with the reason for a module that cannot be a block
        let srcs = vec![("add4.v".to_string(), ADD4), ("io.v".to_string(), "module pad (inout x);\nendmodule\nmodule sheet1 (input a);\nendmodule\n")];
        let m = module_entries(&srcs, &[], "sheet1");
        assert_eq!(m.iter().map(|e| (e.module.as_str(), e.block.is_ok())).collect::<Vec<_>>(), vec![("add4", true), ("pad", false)]);
        assert_eq!(m[0].file, "add4.v");

        let mut st = State::new(Doc::new("sheet1"));
        st.fit = false;
        st.modules = m;
        let mut r = Rig::new(st);
        r.st.set_tool(Tool::Block(1));
        r.click(r.st.to_screen(10, 10));
        assert!(r.st.doc.parts.is_empty(), "a module that cannot be a block is not placed");
        r.st.set_tool(Tool::Block(0));
        r.click(r.st.to_screen(10, 10));
        assert_eq!(r.st.doc.parts.len(), 1);
        let part = r.st.doc.parts[0].clone();
        assert_eq!((part.id.as_str(), part.prim, part.block.as_ref().unwrap().module.as_str()), ("U1", Prim::Inst, "add4"));
        // a one-bit port on cin, an input port A[3:0] on a, an output S[3:0] from s: no error; cout stays open
        let pins = part.pins();
        let at = |n: &str| pins.iter().find(|p| p.0.name == n).unwrap().1;
        let mut a = Port::new("P1", "A", Dir::Input, at("a").0 - 3, at("a").1); a.width = 4;
        let mut s = Port::new("P3", "S", Dir::Output, at("s").0, at("s").1); s.width = 4;
        r.st.doc.ports.extend([a, Port::new("P2", "cin", Dir::Input, at("cin").0 - 3, at("cin").1), s]);
        r.st.doc.label("A[3:0]", at("b").0, at("b").1);
        r.st.changed();
        assert_eq!(r.st.analysis.erc, vec![]);
        let v = simsch::render(&r.st.analysis.netlist);
        assert!(v.contains("    add4 U1 (.a(A), .b(A), .cin(cin), .s(S));\n"), "{v}");
        // rotating the block turns its pins with it (the hit box follows), and the text round-trips
        r.st.sel.insert(Item::Part(0));
        r.st.rotate_selected();
        assert_eq!(r.st.doc.parts[0].rot, 1);
        let c = r.part_at(0);
        r.st.set_tool(Tool::Select);
        r.click(c);
        assert_eq!(r.st.doc.parts.len(), 1);
        assert!(r.st.sel.contains(&Item::Part(0)), "a click inside the turned box selects it");
        let t = simsch::to_text(&r.st.doc);
        assert_eq!(simsch::parse(&t).unwrap().parts[0], r.st.doc.parts[0]);
        r.frame(vec![]); // the properties strip and the drawing of a selected block run without a panic
    }

    #[test]
    fn find_net_selects_a_net_its_taps_and_branches_and_keeps_the_selection_when_nothing_matches() {
        let d = simsch::parse(include_str!("../../core/tests/fixtures/simsch/mini_sch_top.simsch")).unwrap();
        let mut st = State::new(d);
        // `led`: the 16-bit port and its five slices (port, its stub, five labels and five stubs)
        let f = st.find_net("led");
        assert_eq!(f.len(), 6, "{f:?}");
        let parts_of = |st: &State| st.sel.iter().filter(|it| matches!(it, Item::Port(_))).count();
        assert_eq!(parts_of(&st), 1);
        assert_eq!(st.sel.iter().filter(|it| matches!(it, Item::Label(_))).count(), 5);
        assert!(st.sel.iter().filter(|it| matches!(it, Item::Wire(_))).count() >= 6);
        assert!(st.center.is_some());
        // one slice, any case; a one-bit net; the selection stays when nothing matches; a part of a name matches when nothing else does
        assert_eq!(st.find_net("LED[7:0]"), vec!["led[7:0]".to_string()]);
        let one = st.find_net("btn_press");
        assert_eq!(one, vec!["btn_press".to_string()]);
        let before = st.sel.clone();
        assert!(st.find_net("zzz").is_empty());
        assert_eq!(st.sel, before);
        assert_eq!(st.find_net("manual"), vec!["manual_s".to_string()]);
        // in the window: a click in the box, Ctrl+A, Delete, typing and Enter go to the box, not to the sheet (which would select all and delete)
        st.sel.clear();
        let mut r = Rig::new(st);
        let n0 = (r.st.doc.parts.len(), r.st.doc.wires.len());
        r.hover(r.st.to_screen(40, 10));
        let b = r.st.find_rect.expect("the box is drawn").center();
        r.click(b);
        r.key_with(egui::Key::A, egui::Modifiers::COMMAND);
        r.key(egui::Key::Delete);
        r.frame(vec![egui::Event::Text("led".into())]);
        assert_eq!(r.st.find_text, "led", "the typed text is in the box");
        assert_eq!((r.st.doc.parts.len(), r.st.doc.wires.len()), n0, "the keys did not reach the sheet");
        assert_eq!(r.st.tool, Tool::Select, "L did not pick the Label tool");
        r.key(egui::Key::Enter);
        assert!(r.st.sel.len() >= 12, "Enter found the net: {}", r.st.sel.len());
        assert!(r.st.toast.is_none(), "the toast went to the host");
    }

    #[test]
    fn other_schematics_are_blocks_and_a_module_that_contains_this_one_is_refused() {
        // ha: a schematic (its ports are the pins, no generated .v needed); its stale generated ha.v is ignored
        let ha = simsch::parse(include_str!("../../core/tests/fixtures/simsch/half_adder.simsch")).unwrap();
        let mut top = Doc::new("top");
        top.parts.push(Part::new_block("U1", simsch::schematic_block(&ha).unwrap(), 0, 0));
        top.ports.extend([Port::new("P1", "a", Dir::Input, -3, 1), Port::new("P2", "y", Dir::Output, 12, 1)]);
        // wrap.v instantiates top (Verilog, through a comment-free instance), deep.v instantiates wrap
        let srcs = vec![
            ("half_adder.v".to_string(), "module half_adder (input x, output z);\nendmodule\n"),
            ("wrap.v".to_string(), "module wrap (input p, output q);\n  // ha nope (q);\n  top #(.N(1)) t0 (.a(p), .y(q));\nendmodule\n"),
            ("deep.v".to_string(), "module deep (input p, output q);\n  wrap w (p, q);\nendmodule\n"),
        ];
        let sheets = vec![("half_adder.simsch".to_string(), &ha), ("top.simsch".to_string(), &top)];
        // seen from ha's sheet: top contains ha (directly), so do wrap and deep (through top)
        let m = module_entries(&srcs, &sheets, &ha.module);
        let get = |m: &[ModuleEntry], n: &str| m.iter().find(|e| e.module == n).cloned().unwrap();
        assert!(m.iter().all(|e| e.module != ha.module), "not its own module");
        let e = get(&m, "deep").block.unwrap_err();
        assert!(e.contains(&format!("deep > wrap > top > {}", ha.module)), "{e}");
        assert!(get(&m, "top").block.is_err() && get(&m, "wrap").block.is_err());
        // seen from a new sheet: everything can be placed; ha comes from its drawing (pins a, b, s, c), not from the stale ha.v
        let m = module_entries(&srcs, &sheets, "fresh");
        assert!(m.iter().all(|e| e.block.is_ok()), "{m:?}");
        let hb = get(&m, &ha.module);
        assert_eq!(hb.file, "half_adder.simsch");
        assert_eq!(hb.block.unwrap().pins.iter().map(|p| (p.name.as_str(), p.out)).collect::<Vec<_>>(), ha.ports.iter().map(|p| (p.name.as_str(), p.dir == Dir::Output)).collect::<Vec<_>>());
        // a schematic with no input port cannot be a block
        assert!(simsch::schematic_block(&Doc::new("empty")).is_err());
    }

    /// GS-19 acceptance 3 (headless): the values on the drawing follow the cursor; cross-probing both ways; an edit hides the values, undo shows them.
    #[test]
    fn simulated_values_follow_the_cursor_and_cross_probe() {
        let d = simsch::parse(include_str!("../../core/tests/fixtures/simsch/half_adder.simsch")).unwrap();
        let mut st = State::new(d);
        st.fit = false;
        // the dump of the waveform editor's testbench: a rises at 10 ns, b at 20 ns
        let vcd = similera_core::vcd::parse("$timescale 1ps $end\n$scope module vwf_tb $end\n$var reg 1 ! a $end\n$scope module dut $end\n$var wire 1 \" a $end\n$var wire 1 # b $end\n$var wire 1 $ s $end\n$var wire 1 % c $end\n$upscope $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n0\"\n0#\n0$\n0%\n#10000\n1!\n1\"\n1$\n#20000\n1#\n0$\n1%\n#30000\n").unwrap();
        let mut r = Rig::new(st);
        assert!(r.st.debug().starts_with("simt=none "));
        let doc = r.st.doc.clone();
        r.st.set_sim(doc, std::sync::Arc::new(vcd));
        assert!(r.st.debug().starts_with("simt=- vals= "), "no cursor: no values: {}", r.st.debug());
        let vals_at = |r: &mut Rig, t: f32| { r.st.sim.as_mut().unwrap().t_ns = Some(t); r.frame(vec![]); r.st.debug().split(' ').nth(1).unwrap().to_string() };
        assert_eq!(vals_at(&mut r, 5.0), "vals=a:0,s:0,b:0,c:0");
        assert_eq!(vals_at(&mut r, 15.0), "vals=a:1,s:1,b:0,c:0", "moving the cursor changes the shown values");
        assert_eq!(vals_at(&mut r, 25.0), "vals=a:1,s:0,b:1,c:1");
        assert_eq!(vals_at(&mut r, 20.0), "vals=a:1,s:0,b:1,c:1", "a change at the cursor time is shown");
        // waveform -> schematic: the selected signal's net is highlighted (a name from an inner scope too)
        r.st.sim.as_mut().unwrap().hi = Some("c".into());
        assert!(r.st.debug().contains(" hi=c "));
        r.st.sim.as_mut().unwrap().hi = Some("vwf_tb.dut.s".into());
        assert!(r.st.debug().contains(" hi=s "));
        // schematic -> waveform: a click on a wire of net `a` asks the host to add it
        let click = |r: &mut Rig, q: Pos2| -> Option<String> {
            r.hover(q);
            let mut got = None;
            for pressed in [true, false] { let o = r.frame(vec![egui::Event::PointerButton { pos: q, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]); if o.probe.is_some() { got = o.probe; } }
            r.frame(vec![]);
            got
        };
        let on_a = r.st.to_screen(8, 1);
        let got = click(&mut r, on_a);
        assert_eq!(got, Some("a".to_string()), "sel={:?} dbg={}", r.st.sel, r.st.debug());
        assert_eq!(r.st.sel.iter().next(), Some(&Item::Wire(0)));
        // an edit hides the values (they belong to the drawing that ran); a click then probes nothing; undo brings them back
        r.st.sel.clear(); r.st.sel.insert(Item::Part(0)); r.st.nudge_selected((0, -5));
        assert!(r.st.debug().starts_with("simt=stale vals= "));
        assert!(r.st.sim_values().is_none() && r.st.sim_highlight().is_empty());
        assert_eq!(click(&mut r, on_a), None);
        assert!(r.st.undo());
        assert_eq!(vals_at(&mut r, 15.0), "vals=a:1,s:1,b:0,c:0");
        // a net that is not in the dump has no value; hiding drops the run
        assert_eq!(val_text(similera_core::value4::V4 { v: 0xA5, x: 0, z: 0 }, 8), "hA5");
        assert_eq!(val_text(similera_core::value4::V4::all_x(1), 1), "x");
        r.st.sim = None;
        assert!(r.st.debug().starts_with("simt=none "));
    }
}
