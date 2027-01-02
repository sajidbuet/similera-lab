// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The Breadboard tab (docs/release/breadboard-plan.md, DEC-132 to DEC-134): parts and coloured wires on a breadboard, beside a small FPGA board or
// with a 5 V supply. The drawing, the checks and the levels come from `similera_core::breadboard`; this file is the hand that draws. With a board the
// switches and lamps are those of Board Simulation (its run, its cursor, its inputs); without one the circuit is worked out at each click.
// Every edit is saved at once in the project's `breadboard.json`; Undo brings back the state before it.
use crate::icons::Icon;
use crate::theme::Palette;
use crate::ui_board::{self, BoardCmd};
use crate::wave::wave_bar::icon_btn;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui};
use similera_core::board::{BoardPack, PinTable, PortBit};
use similera_core::boardlayout::Layout;
use similera_core::boardsim::{self, BoardMap};
use similera_core::breadboard::{self as bb, art::{self, Geo, Live, Pen, Prim}, checks, chips, compare::Compared, edit::{self, Item}, pins::{self, PinRow}, BoardPins, Circuit, Doc, Levels, Note, Part, Place, L};
use similera_core::messages::Sev;
use similera_core::project::Project;
use similera_core::value4::Bit4;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

const SIDE_W: f32 = 268.0;
/// How far from a hole a click still means it, and from a wire (drawing units).
const REACH: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Parts, Checks, Pins, Table }

/// What the pointer is doing between press and release.
enum Drag {
    Pan,
    /// a wire from here; `click`: the button was released on the start, the next click ends it
    Wire { from: Place, click: bool },
    /// the selection follows the pointer
    Move { orig: Doc, at: (f32, f32), moved: bool },
    /// one end of a part or of a wire
    End { orig: Doc, item: Item, k: usize },
}

/// Worked out from the drawing and the project; made again when one of them changes.
struct Derived { key: (u64, u64), pins: Option<BoardPins>, geo: Geo, circuit: Circuit, notes: Vec<Note>, rows: Vec<PinRow>, ports: Vec<PortBit>, paths: Vec<Vec<(f32, f32)>>, other_board: bool }
struct Cache { key: (i32, i32, bool, u8, String), origin: Pos2, shapes: Vec<Shape> }

pub struct State {
    dir: Option<PathBuf>,
    pub doc: Doc,
    /// why the file cannot be used; the tab then only shows this
    err: Option<String>,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    /// counts the saved changes (Board Simulation reads the file again), and every change of the shown drawing
    pub rev: u64,
    view_rev: u64,
    der: Option<Derived>,
    /// the kind of part the next click places
    pub tool: Option<String>,
    drag: Option<Drag>,
    colour: usize,
    pub sel: BTreeSet<Item>,
    pub side: Side,
    show_side: bool,
    zoom: f32,
    pan: egui::Vec2,
    cache: Option<Cache>,
    /// no board: the switches that are on, and a button that is held
    ctl: BTreeSet<(String, usize)>,
    held: Option<(String, usize)>,
    levels: Option<Levels>,
    /// places and parts a finding points at
    hot: Vec<String>,
    /// test hook: compare with the Verilog
    want_compare: bool,
    /// the finding whose explanation is open (its text)
    why: String,
    menu: Option<Item>,
    menu_text: String,
    pub status: String,
    table: Option<(u64, Result<bb::Table, String>)>,
    compared: Option<(u64, Result<Compared, String>)>,
    job: Option<(u64, Receiver<Result<Compared, String>>)>,
    /// for the state line: drawing origin and scale, lamps lit
    view: (f32, f32, f32),
    lit: Vec<String>,
}
impl Default for State {
    fn default() -> Self {
        State { dir: None, doc: Doc::new(""), err: None, undo: vec![], redo: vec![], rev: 0, view_rev: 0, der: None, tool: None, drag: None, colour: 0, sel: BTreeSet::new(), side: Side::Parts, show_side: true, zoom: 1.0, pan: egui::Vec2::ZERO, cache: None,
            ctl: BTreeSet::new(), held: None, levels: None, hot: vec![], want_compare: false, why: String::new(), menu: None, menu_text: String::new(), status: String::new(), table: None, compared: None, job: None, view: (0.0, 0.0, 1.0), lit: vec![] }
    }
}

/// What the tab asks of the shell.
#[derive(Default)]
pub struct Out {
    /// what the board simulation asks: a run, its messages, a place to go to
    pub board: ui_board::Out,
    /// ports to put on pins: (port bit, resource, with the pin's own pull-up)
    pub pins: Vec<(String, Option<String>, bool)>,
    /// compare the truth table with the project's Verilog
    pub compare: bool,
    /// open the help topic
    pub help: bool,
    /// shown in Board Simulation, and the drawing has left the board for a 5 V supply: it goes to its own tab
    pub own_tab: bool,
    /// in its own tab, and now joined to the FPGA board: it goes to Board Simulation
    pub join: bool,
    pub toast: Option<String>,
}

fn c32(k: art::Rgba) -> Color32 { Color32::from_rgba_unmultiplied(k[0], k[1], k[2], k[3]) }
/// Drawing units to points: `o` is the drawing's corner.
fn shapes(v: &[Prim], o: Pos2, s: f32, painter: &egui::Painter, ppp: f32) -> Vec<Shape> {
    let p = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let cr = |r: f32| CornerRadius::same((r * s).round().clamp(0.0, 255.0) as u8);
    let mut out = Vec::with_capacity(v.len());
    for q in v {
        match q {
            Prim::Rect { x, y, w, h, r, fill } => out.push(Shape::rect_filled(Rect::from_min_max(p(*x, *y), p(x + w, y + h)), cr(*r), c32(*fill))),
            Prim::Frame { x, y, w, h, r, col, width } => out.push(Shape::rect_stroke(Rect::from_min_max(p(*x, *y), p(x + w, y + h)), cr(*r), Stroke::new((width * s).max(0.8), c32(*col)), StrokeKind::Inside)),
            Prim::Circle { x, y, r, fill } => out.push(Shape::circle_filled(p(*x, *y), r * s, c32(*fill))),
            Prim::Ring { x, y, r, col, width } => out.push(Shape::circle_stroke(p(*x, *y), r * s, Stroke::new((width * s).max(0.8), c32(*col)))),
            Prim::Line { pts, col, width } => out.push(Shape::line(pts.iter().map(|q| p(q.0, q.1)).collect(), Stroke::new((width * s).max(0.6), c32(*col)))),
            Prim::Poly { pts, fill } => out.push(Shape::convex_polygon(pts.iter().map(|q| p(q.0, q.1)).collect(), c32(*fill), Stroke::NONE)),
            Prim::Text { x, y, t, size, col, bold } => {
                if size * s * ppp < ui_board::MIN_TEXT_PX { continue; }
                let g = painter.layout_no_wrap(t.clone(), FontId::proportional(size * s), c32(*col));
                let at = p(*x, *y) - g.size() / 2.0;
                out.push(Shape::galley(at, g.clone(), c32(*col)));
                if *bold { out.push(Shape::galley(at + vec2((size * s * 0.045).max(0.4), 0.0), g, c32(*col))); }
            }
        }
    }
    out
}
fn near_path(path: &[(f32, f32)], x: f32, y: f32) -> f32 {
    path.windows(2).map(|w| { let (a, b) = (w[0], w[1]); let (dx, dy) = (b.0 - a.0, b.1 - a.1); let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-3)).clamp(0.0, 1.0); (a.0 + dx * t - x).hypot(a.1 + dy * t - y) }).fold(f32::MAX, f32::min)
}

impl State {
    /// The breadboard of this project, read when the project changes; a project without one starts with an empty breadboard (saved with the first part).
    pub fn open(&mut self, proj: &Project, pack: Option<&BoardPack>) {
        if self.dir.as_ref() == Some(&proj.dir) { return; }
        *self = State { rev: self.rev + 1, view_rev: self.view_rev + 1, colour: self.colour, show_side: self.show_side, dir: Some(proj.dir.clone()), ..Default::default() };
        let board = pack.filter(|b| b.breadboard).map(|b| b.id.clone()).unwrap_or_default();
        match Doc::load(&proj.dir) { Some(Ok(d)) => self.doc = d, Some(Err(e)) => { self.err = Some(e); self.doc = Doc::new(&board); } None => self.doc = Doc::new(&board) }
        if self.has_parts() { self.side = Side::Checks; }
        self.start_switches();
    }
    /// Is the drawing joined to the FPGA board of the project (its simulation is the one of Board Simulation)?
    pub fn with_fpga(&self) -> bool { self.der.as_ref().map_or(false, |d| d.pins.is_some()) }
    fn has_parts(&self) -> bool { !self.doc.parts.is_empty() || !self.doc.wires.is_empty() }
    fn start_switches(&mut self) { self.ctl = self.doc.parts.iter().flat_map(|p| (0..p.switches()).filter(|b| p.on >> b & 1 == 1).map(|b| (p.id.clone(), b)).collect::<Vec<_>>()).collect(); self.levels = None; }
    fn show(&mut self, d: Doc) { self.doc = d; self.view_rev += 1; }
    /// The drawing changed from `old` to what is shown: Undo remembers `old`, the file is written.
    fn commit(&mut self, old: Doc) {
        if old == self.doc { return; }
        self.undo.push(old);
        if self.undo.len() > 200 { self.undo.remove(0); }
        self.redo.clear();
        self.save();
    }
    /// Joins the drawing to the FPGA board, or takes it off it (`None`: a 5 V supply).
    fn use_board(&mut self, to: Option<(&BoardPack, &Layout)>, proj: &Project) {
        let to = to.filter(|b| b.0.breadboard).map(|(b, l)| BoardPins::of(b, l, Some(proj)));
        let (d, gone) = bb::with_board(&self.doc, to.as_ref(), self.der.as_ref().and_then(|d| d.pins.as_ref()));
        self.sel.clear();
        self.edit(d);
        (self.zoom, self.pan) = (1.0, egui::Vec2::ZERO);
        self.status = match (&to, gone) {
            (Some(b), _) if b.pins.iter().all(|p| p.volts.map_or(true, |v| v < bb::LS_MIN_V)) && self.doc.parts.iter().any(|p| chips::def(&p.kind).is_some() && p.family() == "74LS") =>
                format!("Joined to the {}, which gives 3.3 V only: 74LS chips do not work on it. Right-click a chip, take 74HC, then Make all chips 74HC.", b.title),
            (_, 1..) => format!("{gone} wire(s) ended at pins that are not there any more and were taken out; Ctrl+Z brings them back."),
            (Some(b), _) => format!("Joined to the {}: drag wires from its {}.", b.title, if b.beside { "Pmod connectors JA to JD" } else { "pins" }),
            _ => String::new(),
        };
    }
    pub fn edit(&mut self, new: Doc) { let old = std::mem::replace(&mut self.doc, new); self.view_rev += 1; self.commit(old); }
    fn save(&mut self) {
        self.rev += 1;
        let Some(dir) = &self.dir else { return };
        if let Err(e) = similera_core::fsx::write(dir.join(bb::FILE), self.doc.text()) { self.status = format!("{} was not saved: {e}", bb::FILE); }
        crate::dlgutil::mark_saved();
    }
    pub fn undo(&mut self) -> bool { let Some(d) = self.undo.pop() else { return false }; self.redo.push(std::mem::replace(&mut self.doc, d)); self.view_rev += 1; self.sel.clear(); self.save(); true }
    pub fn redo(&mut self) -> bool { let Some(d) = self.redo.pop() else { return false }; self.undo.push(std::mem::replace(&mut self.doc, d)); self.view_rev += 1; self.sel.clear(); self.save(); true }
    fn delete_selected(&mut self) { if !self.sel.is_empty() { let d = edit::without(&self.doc, &self.sel); self.sel.clear(); self.edit(d); } }

    fn derive(&mut self, proj: &Project, board: Option<(&BoardPack, &Layout)>, map_key: u64) {
        let key = (self.view_rev, map_key);
        if self.der.as_ref().map_or(false, |d| d.key == key) { return; }
        let here = board.filter(|b| b.0.breadboard && b.0.id == self.doc.board);
        let pins = here.map(|(b, l)| BoardPins::of(b, l, Some(proj)));
        let geo = Geo::new(&self.doc, pins.as_ref());
        let circuit = Circuit::new(&self.doc, pins.as_ref());
        let notes = checks::check(&self.doc, &circuit, pins.as_ref());
        let (mut rows, mut ports) = (vec![], vec![]);
        if let (Some((b, _)), Some(q)) = (here, &pins) { let t = PinTable::from_project(proj, b); rows = pins::rows(&self.doc, &circuit, q, &t.bits, &t.assign); ports = t.bits; }
        let paths = (0..self.doc.wires.len()).map(|i| art::wire_path(&geo, &self.doc, i).unwrap_or_default()).collect();
        self.levels = None;
        self.der = Some(Derived { key, other_board: !self.doc.board.is_empty() && here.is_none(), pins, geo, circuit, notes, rows, ports, paths });
    }

    /// Starts the comparison with the project's Verilog (the shell saved the project's files before).
    pub fn start_compare(&mut self, ctx: &egui::Context, tools: similera_core::bundle::Tools) {
        let Some(dir) = self.dir.clone() else { return };
        let (tx, rx) = channel();
        self.job = Some((self.view_rev, rx));
        let ctx = ctx.clone();
        // in the browser the simulation Worker does it, on the project's files as they are stored
        #[cfg(target_arch = "wasm32")]
        { let _ = tools; similera_core::webclient::start_compare(std::sync::Arc::new(move || ctx.request_repaint()), &dir, Box::new(move |r| { let _ = tx.send(r); })); }
        #[cfg(not(target_arch = "wasm32"))]
        let d = self.doc.clone();
        #[cfg(not(target_arch = "wasm32"))]
        similera_core::task::spawn(move || { let r = Project::load(&dir).and_then(|p| bb::compare::compare(&d, &p, &tools)); let _ = tx.send(r); ctx.request_repaint(); });
    }

    /// One line for the state file of the window checks.
    pub fn state_line(&self) -> String {
        let n = |s: Sev| self.der.as_ref().map_or(0, |d| d.notes.iter().filter(|n| n.sev == s).count());
        format!("bb[parts={} wires={} errors={} warnings={} sel={} undo={} view={:.1},{:.1},{:.4} lit={} status={}]", self.doc.parts.len(), self.doc.wires.len(), n(Sev::Error), n(Sev::Warning), self.sel.len(), self.undo.len(), self.view.0, self.view.1, self.view.2,
            if self.lit.is_empty() { "-".into() } else { self.lit.join(",") }, self.status.replace(' ', "_"))
    }
    /// Test hook, `bb:<command>`: `tool <kind>`, `wire <from> <to> <colour>`, `del <id>`, `undo`, `redo`, `side parts|checks|pins|table`, `switch <id> [n]`, `colour <name>`, `compare`, `hot <finding>`.
    pub fn test_cmd(&mut self, cmd: &str) -> bool {
        let w: Vec<&str> = cmd.split_whitespace().collect();
        match w.as_slice() {
            ["tool", k] => self.tool = (*k != "none").then(|| k.to_string()),
            ["wire", a, b, c] => match (Place::parse(a), Place::parse(b)) { (Ok(a), Ok(b)) => match edit::new_wire(&self.doc, &a, &b, c) { Ok(x) => { let mut d = self.doc.clone(); d.wires.push(x); self.edit(d); } Err(e) => self.status = e }, _ => return false },
            ["del", id] => { let d = edit::without(&self.doc, &BTreeSet::from([Item::Part(id.to_string())])); self.edit(d); }
            ["undo"] => { self.undo(); }
            ["compare"] => self.want_compare = true,
            ["hot", n] => { let n = n.parse().unwrap_or(0); let t = self.der.as_ref().and_then(|d| d.notes.get(n)); if let Some(t) = t { self.hot = t.at.clone(); self.why = t.text.clone(); } }
            ["redo"] => { self.redo(); }
            ["side", s] => self.side = match *s { "checks" => Side::Checks, "pins" => Side::Pins, "table" => Side::Table, _ => Side::Parts },
            ["switch", id, n @ ..] => { let k = (id.to_string(), n.first().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).saturating_sub(1)); if !self.ctl.remove(&k) { self.ctl.insert(k); } self.levels = None; }
            ["colour", c] => if let Some(i) = bb::COLOURS.iter().position(|x| x.0 == *c) { self.colour = i; },
            _ => return false,
        }
        true
    }
}

// ------------------------------------------------------------------------------------------------------------------------- panel
/// Is the switch on at the time shown? With a board: from the inputs of Board Simulation; without: from the clicks here.
fn switch_on(st: &State, board: &ui_board::State, map: Option<&BoardMap>, p: &Part, bit: usize) -> bool {
    match map.and_then(|m| m.by_res(&bb::verilog::res_id(&format!("{}_sw", p.id), bit)).map(|b| (m, b))) {
        Some((m, b)) => board.sim.timeline.level_at(&b.bit, board.sim.input_time(), boardsim::idle_level(m, &b.res)),
        None => st.ctl.contains(&(p.id.clone(), bit)) || st.held.as_ref() == Some(&(p.id.clone(), bit)),
    }
}

/// `inside`: shown in Board Simulation, whose control row is then above the breadboard's own; else the Breadboard tab.
pub fn panel(ui: &mut Ui, p: &Palette, st: &mut State, board: &mut ui_board::State, proj: &Project, inside: bool) -> Out {
    let mut out = Out::default();
    board.load_for_part(&proj.part);
    let (pack, layout) = board.parts();
    let (pack, layout) = (pack.cloned(), layout.cloned());
    st.open(proj, pack.as_ref());
    out.compare = std::mem::take(&mut st.want_compare);
    board.bb_rev = st.rev;
    let map = ui_board::begin(board, ui.ctx(), proj, &mut out.board);
    ui_board::advance(&mut board.sim, ui.ctx());
    let items = ui_board::checks(board, proj, map.as_ref());
    board.sim.blocked = items.iter().any(|c| c.error);
    let both = pack.as_ref().zip(layout.as_ref());
    st.derive(proj, both, ui_board::map_key(proj));
    if let Some((rev, rx)) = &st.job { if let Ok(r) = rx.try_recv() { st.compared = Some((*rev, r)); st.job = None; } }
    let with_fpga = st.der.as_ref().map_or(false, |d| d.pins.is_some());
    if !with_fpga && st.side == Side::Pins || with_fpga && st.side == Side::Table { st.side = Side::Checks; }

    if inside && !ui_board::head(ui, p, board, map.as_ref(), proj, &mut out.board) { return out; }
    toolbar(ui, p, st, board, proj, map.as_ref(), both, with_fpga && !inside, inside, &mut out);
    out.own_tab = inside && st.doc.board.is_empty();
    if with_fpga && st.has_parts() { ui_board::check_row(ui, p, &items, &mut board.sim, &mut out.board); }
    if let Some(e) = st.err.clone() {
        ui.label(RichText::new(&e).color(p.err));
        ui.label("Correct the file in the project folder, or start again with an empty breadboard. The file is kept until you place the first part.");
        if ui.button("Start with an empty breadboard").clicked() { st.err = None; }
        if ui.button("Read the file again").clicked() { st.dir = None; }
        return out;
    }
    if st.der.as_ref().map_or(false, |d| d.other_board) {
        ui.horizontal_wrapped(|ui| {
            let to = pack.as_ref().filter(|b| b.breadboard);
            ui.label(RichText::new(format!("This breadboard is drawn beside another board ({}).", st.doc.board)).color(p.warn));
            if ui.button(match to { Some(b) => format!("Use it with the {}", b.title), None => "Use it with a 5 V supply".to_string() }).clicked() { st.use_board(both, proj); }
        });
    }
    // a pending click on the drawing needs what the drawing is now
    st.derive(proj, both, ui_board::map_key(proj));

    let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let avail = ui.available_size();
    let (whole, _) = ui.allocate_exact_size(vec2(avail.x, (avail.y - row_h).max(120.0)), Sense::hover());
    let side = st.show_side && whole.width() > SIDE_W + 260.0;
    let rect = if side { Rect::from_min_max(whole.min, pos2(whole.right() - SIDE_W - 6.0, whole.bottom())) } else { whole };
    drawing(ui, p, st, board, map.as_ref(), both, rect);
    if !st.has_parts() && st.tool.is_none() && st.drag.is_none() { if first_steps(ui, p, st, rect, with_fpga, side) { st.use_board(None, proj); } }
    if side {
        let sr = Rect::from_min_max(pos2(whole.right() - SIDE_W, whole.top()), whole.max);
        ui.painter().rect_filled(sr, CornerRadius::same(4), p.panel);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink(8.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        side_panel(&mut cui, p, st, with_fpga, &mut out);
    }
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        let run = if with_fpga && st.tool.is_none() { ui_board::run_text(ui.ctx(), &board.sim, p) } else { None };
        let t = if !st.status.is_empty() { st.status.clone() } else if let Some(r) = run { r.0 } else if let Some(k) = &st.tool { format!("Click on the breadboard to place: {}. Esc ends.", bb::title_of(k)) } else if !st.has_parts() { "Choose a part on the right and click on the breadboard. Drag from hole to hole for a wire.".into() } else { "Drag from hole to hole for a wire. Logic levels only: no currents or voltages are calculated.".into() };
        ui.add(egui::Label::new(RichText::new(t).small().color(p.dim)).truncate());
    });
    out
}

fn toolbar(ui: &mut Ui, p: &Palette, st: &mut State, board: &mut ui_board::State, proj: &Project, map: Option<&BoardMap>, both: Option<(&BoardPack, &Layout)>, runs: bool, inside: bool, out: &mut Out) {
    let pack = both.map(|b| b.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        if inside { if ui_board::bread_button(ui, p, true) { out.board.bread = true; } ui.separator(); }
        else if let Some(b) = pack.filter(|b| b.breadboard && st.doc.board.is_empty()) {
            if ui_board::icon_button(ui, p, Icon::Board, p.accent, "Join to the board", None, true, &format!("Put the breadboard beside the {} in Board Simulation: its pins take the place of the 5 V supply, and your design runs together with the parts.", b.title)) { st.use_board(both, proj); out.join = true; }
            ui.separator();
        }
        if icon_btn(ui, p, Icon::Undo, false, !st.undo.is_empty(), false, "Undo", "Undo the last change of the breadboard (Ctrl+Z)").clicked() { st.undo(); }
        if icon_btn(ui, p, Icon::Redo, false, !st.redo.is_empty(), false, "Redo", "Do it again (Ctrl+Y)").clicked() { st.redo(); }
        ui.separator();
        for (i, (name, k)) in bb::COLOURS.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            crate::a11y::name(&resp, &format!("Wire colour {name}"), true);
            let on = i == st.colour;
            ui.painter().rect(r.shrink(if on { 1.0 } else { 3.0 }), CornerRadius::same(4), Color32::from_rgb(k[0], k[1], k[2]), Stroke::new(if on { 2.0 } else { 1.0 }, if on { p.accent } else { p.dim }), StrokeKind::Inside);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name}: the next wires are {name}{}", if st.sel.iter().any(|i| matches!(i, Item::Wire(_))) { ", and the selected ones become it" } else { "" })).clicked() {
                st.colour = i;
                recolour(st, name);
            }
        }
        ui.separator();
        if runs {
            let v = ui_board::sim_cmds(&board.sim, pack.is_some(), map.is_some(), false);
            let mut cmd = None;
            for (c, ic, col) in [if ui_board::needs_build(&board.sim) { (BoardCmd::Build, Icon::Gear, p.accent) } else { (BoardCmd::Simulate, Icon::Play, p.ok) }, (BoardCmd::Live, Icon::Live, p.accent)] {
                let k = ui_board::cmd_of(&v, c);
                if ui_board::icon_button(ui, p, ic, col, &k.label, None, k.enabled, &k.tip) { cmd = Some(c); }
            }
            let k = ui_board::cmd_of(&v, BoardCmd::Stop);
            if icon_btn(ui, p, Icon::Stop, false, k.enabled, false, "Stop", &k.tip).clicked() { cmd = Some(BoardCmd::Stop); }
            if let Some(c) = cmd { st.status.clear(); let o = ui_board::board_cmd(board, c); out.board.run |= o.run; }
            let set = icon_btn(ui, p, Icon::Sliders, board.sim.sped_up(), true, false, "Simulation settings", "How long to simulate, faster counters for the simulation, the length of a button press. The other settings are in Board Simulation.");
            egui::Popup::menu(&set).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| { ui.set_max_width(420.0); ui_board::speed_up_toggle(ui, &mut board.sim, proj); ui_board::settings_panel(ui, p, &mut board.sim, map, proj, false); });
            ui_board::cursor_items(ui, p, &mut board.sim);
            ui.separator();
        }
        let moved = (st.zoom - 1.0).abs() > 1e-3 || st.pan != egui::Vec2::ZERO;
        if icon_btn(ui, p, Icon::Fit, false, moved, false, "Fit", "Show the whole drawing (a double-click on an empty place does the same). Wheel: zoom; drag an empty place: move the drawing.").clicked() { st.zoom = 1.0; st.pan = egui::Vec2::ZERO; }
        let more = icon_btn(ui, p, Icon::More, false, true, false, "More", "Size of the breadboard, FPGA board or 5 V supply, wiring list, picture, clear");
        egui::Popup::menu(&more).show(|ui| {
            for n in [30u8, 63] { if ui.radio(st.doc.columns == n, format!("Breadboard with {n} columns")).clicked() && st.doc.columns != n { let mut d = st.doc.clone(); d.columns = n; st.edit(d); ui.close(); } }
            if let Some(b) = pack.filter(|b| b.breadboard) {
                ui.separator();
                for (id, t) in [(b.id.clone(), format!("Beside the {}", b.title)), (String::new(), "With a 5 V supply, no FPGA board".to_string())] { if ui.radio(st.doc.board == id, t).clicked() && st.doc.board != id { st.use_board(both.filter(|_| !id.is_empty()), proj); out.join = !inside && !id.is_empty(); ui.close(); } }
            }
            ui.separator();
            if ui.button("Copy the wiring list").on_hover_text("Every part and wire with its holes, in the order to build them on the desk").clicked() { crate::export::copy_text(ui.ctx(), bb::wiring_list(&st.doc).iter().enumerate().map(|(i, l)| format!("{}. {l}", i + 1)).collect::<Vec<_>>().join("\n")); st.status = "The wiring list is on the clipboard.".into(); ui.close(); }
            if ui.button("Save the drawing as SVG").on_hover_text("breadboard.svg in the project folder: for a lab sheet or a print").clicked() {
                let (g, v) = Pen::sheet(&st.doc, st.der.as_ref().and_then(|d| d.pins.as_ref()), &Live::default());
                if let Some(dir) = &st.dir { let f = dir.join("breadboard.svg"); st.status = match crate::dlgutil::write_file(&f, art::svg(g.size, &v)) { Ok(()) => format!("Saved {}", f.display()), Err(e) => format!("Could not save {}: {e}", f.display()) }; }
                ui.close();
            }
            if ui.button("Help").on_hover_text("How to use the breadboard").clicked() { out.help = true; ui.close(); }
            ui.separator();
            if ui.add_enabled(st.has_parts(), egui::Button::new("Clear the breadboard")).on_hover_text("Remove every part and wire (Undo brings them back)").clicked() { let mut d = st.doc.clone(); d.parts.clear(); d.wires.clear(); st.sel.clear(); st.edit(d); ui.close(); }
        });
        if icon_btn(ui, p, Icon::Split, st.show_side, true, false, "Side panel", "Show or hide the parts, checks and pins beside the drawing").clicked() { st.show_side = !st.show_side; }
    });
}
fn recolour(st: &mut State, name: &str) {
    let mut d = st.doc.clone();
    for i in &st.sel { if let Item::Wire(k) = i { if let Some(w) = d.wires.get_mut(*k) { w.color = name.into(); } } }
    if d != st.doc { st.edit(d); }
}

fn side_panel(ui: &mut Ui, p: &Palette, st: &mut State, with_fpga: bool, out: &mut Out) {
    let (e, w) = st.der.as_ref().map_or((0, 0), |d| (d.notes.iter().filter(|n| n.sev == Sev::Error).count(), d.notes.iter().filter(|n| n.sev == Sev::Warning).count()));
    ui.horizontal(|ui| {
        let n = e + w;
        let mut tab = |ui: &mut Ui, s: Side, t: RichText, tip: &str| { if ui.selectable_label(st.side == s, t).on_hover_text(tip).clicked() { st.side = s; } };
        tab(ui, Side::Parts, "Parts".into(), "The parts to place");
        tab(ui, Side::Checks, if n == 0 { RichText::new("Checks") } else { RichText::new(format!("Checks ({n})")).color(if e > 0 { p.err } else { p.warn }) }, "What to correct before you wire the real parts");
        if with_fpga { tab(ui, Side::Pins, "Pins".into(), "Which port of the design each wired pin of the board belongs to"); } else { tab(ui, Side::Table, "Truth table".into(), "The LEDs for every position of the switches, and the same from the project's Verilog"); }
    });
    ui.separator();
    egui::ScrollArea::vertical().id_salt("bb_side").auto_shrink([false, false]).show(ui, |ui| match st.side { Side::Parts => parts_list(ui, p, st), Side::Checks => checks_list(ui, p, st), Side::Pins => pins_list(ui, p, st, out), Side::Table => table_view(ui, p, st, out) });
}

/// The example of the first-use hint: a slide switch, an inverter of a 7404 and an LED at a 5 V supply. The LED is on while the switch is off.
const EXAMPLE: &str = r#"{"format":1,"board":"","columns":63,"parts":[
 {"id":"U1","kind":"7404","pins":["e20"]},{"id":"SW1","kind":"slide","pins":["a10"],"label":"A"},{"id":"R1","kind":"resistor","pins":["b32","b36"],"ohm":330},{"id":"LED1","kind":"led","pins":["c36","c37"],"color":"red","label":"Y"}],
 "wires":[{"from":"supply.5V","to":"T+1","color":"red"},{"from":"supply.GND","to":"B-1","color":"black"},{"from":"T+20","to":"j20","color":"red"},{"from":"B-26","to":"a26","color":"black"},{"from":"b10","to":"B-10","color":"black"},
 {"from":"b12","to":"T+13","color":"red"},{"from":"b11","to":"a20","color":"blue"},{"from":"a21","to":"a32","color":"green"},{"from":"a37","to":"B-37","color":"black"}]}"#;

/// The empty breadboard: how it is used, in three steps, and an example to start from (undo takes it away again). Beside an FPGA board: true when it
/// is to be used without that board.
fn first_steps(ui: &mut Ui, p: &Palette, st: &mut State, rect: Rect, with_fpga: bool, side: bool) -> bool {
    let example = !with_fpga && st.doc.columns == 63;
    let size = vec2(330.0f32.min(rect.width() - 16.0), if example || with_fpga { 128.0 } else { 90.0 });
    if size.x < 200.0 || rect.height() < size.y + 16.0 { return false; }
    // beside a large board: under the breadboard, so that the board's switches stay free
    let mid = st.der.as_ref().filter(|d| d.geo.beside).map_or(rect.center().x, |d| st.view.0 + (d.geo.bb.0 + d.geo.size.0) * 0.5 * st.view.2);
    let x = (mid - size.x * 0.5).clamp(rect.left() + 8.0, (rect.right() - size.x - 8.0).max(rect.left() + 8.0));
    let r = Rect::from_min_size(pos2(x, rect.bottom() - size.y - 10.0), size);
    let pt = ui.painter_at(rect);
    pt.rect(r, CornerRadius::same(8), p.panel, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let steps = [if side { "Choose a part on the right" } else { "Choose a part (the button Parts)" }, "Click on the breadboard to place it", if with_fpga { "Drag from a board pin to a hole for a wire" } else { "Drag from hole to hole for a wire" }];
    for (i, t) in steps.iter().enumerate() {
        let y = r.top() + 20.0 + i as f32 * 25.0;
        pt.circle_filled(pos2(r.left() + 22.0, y), 9.0, p.accent_soft);
        pt.text(pos2(r.left() + 22.0, y), egui::Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(12.0), p.accent);
        pt.text(pos2(r.left() + 42.0, y), egui::Align2::LEFT_CENTER, *t, FontId::proportional(13.5), p.text);
    }
    if example {
        let b = Rect::from_min_size(pos2(r.left() + 12.0, r.bottom() - 38.0), vec2(size.x - 24.0, 28.0));
        if ui.put(b, egui::Button::new("Start with an example: switch, inverter, LED")).on_hover_text("Places four parts and nine wires; Ctrl+Z takes them away again").clicked() {
            if let Ok(d) = serde_json::from_str::<Doc>(EXAMPLE) { st.edit(d); st.sel.clear(); st.status = "Click the switch: the LED shows the opposite of A.".into(); }
        }
    }
    let b = Rect::from_min_size(pos2(r.left() + 12.0, r.bottom() - 38.0), vec2(size.x - 24.0, 28.0));
    with_fpga && ui.put(b, egui::Button::new("Only chips: 5 V supply, no FPGA board")).on_hover_text("For a circuit of 74-series chips without your design. It opens in the Breadboard tab; Join to the board brings it back here.").clicked()
}

/// The parts to choose from, each with a small picture of itself.
fn parts_list(ui: &mut Ui, p: &Palette, st: &mut State) {
    let basic: Vec<&str> = bb::KINDS.iter().map(|k| k.id).collect();
    let chip: Vec<&str> = chips::CHIPS.iter().map(|c| c.name).collect();
    for (title, list) in [("Lights, switches, displays", basic), ("74-series chips", chip)] {
        ui.label(RichText::new(title).strong());
        for k in list {
            let on = st.tool.as_deref() == Some(k);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            let name = bb::title_of(k);
            crate::a11y::selected(&resp, &name, on);
            if ui.is_rect_visible(r) {
                let pt = ui.painter();
                if on || resp.hovered() { pt.rect_filled(r, CornerRadius::same(4), if on { p.accent_soft } else { p.hover }); }
                let ir = Rect::from_min_size(r.min + vec2(3.0, 2.0), vec2(56.0, 30.0));
                pt.rect_filled(ir, CornerRadius::same(3), Color32::from_rgb(238, 237, 231));
                icon_of(&pt.with_clip_rect(ir), ir, k, ui.ctx().pixels_per_point());
                let g = pt.layout(name.clone(), FontId::proportional(13.0), p.text, r.width() - 72.0);
                pt.galley(pos2(r.left() + 66.0, r.center().y - g.size().y / 2.0), g, p.text);
            }
            let tip = chips::def(k).map_or(String::new(), |c| format!("{} {}\npins: {}", c.name, c.title, chips::logic(k).map_or(String::new(), |l| l.pins.iter().enumerate().map(|(i, n)| format!("{} {n}", i + 1)).collect::<Vec<_>>().join(", "))));
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
            if resp.clicked() { st.tool = if on { None } else { Some(k.to_string()) }; st.sel.clear(); st.drag = None; st.status.clear(); }
        }
        ui.add_space(6.0);
    }
}
fn icon_of(pt: &egui::Painter, r: Rect, kind: &str, ppp: f32) {
    let mut d = Doc::new("");
    let g0 = Geo::new(&d, None);
    let (x, y) = g0.text_at(if matches!(kind, "led" | "resistor" | "slide") { "c30" } else { "e30" }).unwrap_or_default();
    let Some(q) = edit::new_part(&d, &g0, 5.0, kind, x, y) else { return };
    d.parts.push(Part { id: String::new(), ..q });
    let g = Geo::new(&d, None);
    let mut pen = Pen::default();
    pen.part(&g, &d, 0, &Live::default());
    let Some((bx, by, bw, bh)) = g.part_box(&d.parts[0]) else { return };
    let s = ((r.width() - 6.0) / bw).min((r.height() - 4.0) / bh);
    let o = r.center() - vec2(bx + bw / 2.0, by + bh / 2.0) * s;
    pt.extend(shapes(&pen.out, o, s, pt, ppp));
}

fn checks_list(ui: &mut Ui, p: &Palette, st: &mut State) {
    let notes = st.der.as_ref().map(|d| d.notes.clone()).unwrap_or_default();
    if notes.iter().all(|n| n.sev == Sev::Info) { ui.label(RichText::new(if st.has_parts() { "Nothing to correct." } else { "Place parts and wires; what to correct appears here." }).color(if st.has_parts() { p.ok } else { p.dim })); }
    let mut why = None;
    for n in &notes {
        let (mark, col) = match n.sev { Sev::Error => ("Error", p.err), Sev::Warning => ("Warning", p.warn), _ => ("Hint", p.info) };
        let on = !n.at.is_empty() && st.hot == n.at;
        let r = egui::Frame::new().fill(if on { p.accent_soft } else { p.raised }).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{mark}  [{}]", n.id)).small().color(col));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if ui.add(egui::Label::new(RichText::new(if st.why == n.text { "Less" } else { "Why?" }).small().color(p.accent)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { why = Some(n.text.clone()); } });
            });
            ui.add(egui::Label::new(&n.text).wrap());
            if let (true, Some(e)) = (st.why == n.text, similera_core::explain::explain(n.id)) {
                for (h, t) in [("Why", &e.why), ("What to do", &e.fix)] { ui.add_space(4.0); ui.label(RichText::new(h).small().strong()); ui.add(egui::Label::new(RichText::new(t).small()).wrap()); }
            }
        }).response.interact(Sense::click());
        crate::a11y::name(&r, &n.text, true);
        if r.on_hover_text("Click: show it on the drawing").clicked() { st.hot = if on { vec![] } else { n.at.clone() }; }
        ui.add_space(4.0);
    }
    if let Some(t) = why { st.why = if st.why == t { String::new() } else { t }; }
    if st.has_parts() { ui.add_space(6.0); ui.add(egui::Label::new(RichText::new("These are rules on the wiring, not an electrical calculation. Check the real wiring before you switch on.").small().color(p.dim)).wrap()); }
}

fn pins_list(ui: &mut Ui, p: &Palette, st: &mut State, out: &mut Out) {
    let Some(d) = &st.der else { return };
    if d.rows.is_empty() { ui.add(egui::Label::new(RichText::new("No signal pin of the board is wired yet. Drag a wire from a pin of the board to the breadboard.").color(p.dim)).wrap()); return; }
    ui.add(egui::Label::new(RichText::new("The port of the design on each wired pin. A choice is written into the project's pin file.").small().color(p.dim)).wrap());
    let pull = |r: &PinRow| r.out == Some(false) && d.circuit.net_at(&Place::Board(r.key.clone())).map_or(false, |n| pins::wants_pull(&d.circuit, n));
    let open: Vec<&PinRow> = d.rows.iter().filter(|r| r.port.is_none() && r.propose.is_some()).collect();
    if !open.is_empty() && ui.button(format!("Write {} proposal{} into the pin file", open.len(), if open.len() == 1 { "" } else { "s" })).on_hover_text(open.iter().map(|r| format!("pin {}: {}", r.key, r.propose.as_deref().unwrap_or(""))).collect::<Vec<_>>().join("\n")).clicked() {
        out.pins = open.iter().map(|r| (r.propose.clone().unwrap_or_default(), Some(r.res.clone()), pull(r))).collect();
    }
    ui.add_space(4.0);
    egui::Grid::new("bb_pins").num_columns(3).striped(true).spacing([8.0, 6.0]).show(ui, |ui| {
        for t in ["Pin", "Breadboard", "Port"] { ui.label(RichText::new(t).small().color(p.dim)); }
        ui.end_row();
        for r in &d.rows {
            ui.label(RichText::new(&r.key).strong());
            ui.add(egui::Label::new(if r.to.is_empty() { "-".to_string() } else { r.to.clone() }).truncate());
            let text = match (&r.port, &r.propose) { (Some(x), _) => RichText::new(x), (_, Some(x)) => RichText::new(format!("{x} ?")).color(p.warn), _ => RichText::new("choose").color(p.warn) };
            egui::ComboBox::from_id_salt(("bb_port", &r.key)).width(84.0).selected_text(text).show_ui(ui, |ui| {
                for q in &d.ports {
                    let dir = if q.inout { "both ways" } else if q.input { "input" } else { "output" };
                    if ui.selectable_label(r.port.as_ref() == Some(&q.name), format!("{}  ({dir})", q.name)).clicked() { out.pins = vec![(q.name.clone(), Some(r.res.clone()), pull(r))]; }
                }
                if r.port.is_some() && ui.selectable_label(false, "no port").clicked() { out.pins = vec![(r.port.clone().unwrap_or_default(), None, false)]; }
            });
            ui.end_row();
        }
    });
}

fn table_view(ui: &mut Ui, p: &Palette, st: &mut State, out: &mut Out) {
    if st.table.as_ref().map_or(true, |t| t.0 != st.view_rev) { st.table = Some((st.view_rev, bb::truth_table(&st.doc))); }
    let t = match &st.table { Some((_, Ok(t))) => t, Some((_, Err(e))) => { ui.add(egui::Label::new(RichText::new(format!("No truth table yet: {e}.")).color(p.dim)).wrap()); return } None => return };
    let cmp = st.compared.as_ref().filter(|c| c.0 == st.view_rev).map(|c| &c.1);
    ui.horizontal_wrapped(|ui| {
        let busy = st.job.is_some();
        let tip = "Simulate the project's top module for every row; its ports are found by the names of the switches and LEDs";
        if ui.add_enabled(!busy, egui::Button::new(if busy { "Comparing ..." } else { "Compare with the Verilog" })).on_hover_text(tip).on_disabled_hover_text(tip).clicked() { out.compare = true; }
        if ui.small_button("Copy").on_hover_text("The table as text").clicked() { crate::export::copy_text(ui.ctx(), t.text()); }
    });
    match cmp {
        Some(Ok(r)) => {
            let n = r.wrong().len();
            ui.add(egui::Label::new(if n == 0 { RichText::new(format!("The chips and `{}` give the same in all {} rows.", r.module, t.rows.len())).color(p.ok) } else { RichText::new(format!("The chips and `{}` differ in {n} of {} rows.", r.module, t.rows.len())).color(p.err) }).wrap());
            for x in &r.notes { ui.add(egui::Label::new(RichText::new(x).small().color(p.dim)).wrap()); }
        }
        Some(Err(e)) => { ui.add(egui::Label::new(RichText::new(e).color(p.warn)).wrap()); }
        None => {}
    }
    ui.add_space(4.0);
    let v = cmp.and_then(|c| c.as_ref().ok());
    let wrong = v.map(|c| c.wrong()).unwrap_or_default();
    egui::ScrollArea::horizontal().id_salt("bb_table").show(ui, |ui| egui::Grid::new("bb_truth").striped(true).min_col_width(12.0).spacing([10.0, 3.0]).show(ui, |ui| {
        let mono = |t: String| RichText::new(t).monospace();
        for n in &t.inputs { ui.label(mono(n.clone()).strong()); }
        ui.label("");
        for n in &t.outputs { ui.label(mono(n.clone()).strong().color(p.accent)); }
        if v.is_some() { ui.label(RichText::new("Verilog").small().color(p.dim)); }
        ui.end_row();
        for (i, (a, b)) in t.rows.iter().enumerate() {
            for l in a { ui.label(mono(bb::level_char(*l).to_string())); }
            ui.label("");
            for l in b { ui.label(mono(bb::level_char(*l).to_string()).color(if *l == L::X { p.warn } else { p.text })); }
            if let Some(c) = v { ui.label(mono(c.verilog[i].iter().map(|l| l.map_or('-', bb::level_char)).collect::<String>()).color(if wrong.contains(&i) { p.err } else { p.ok })); }
            ui.end_row();
        }
    }));
}

// ------------------------------------------------------------------------------------------------------------------------- drawing
/// The topmost thing under a point: a part's body or legs, else a wire.
fn item_at(st: &State, der: &Derived, x: f32, y: f32) -> Option<Item> {
    let inside = |r: (f32, f32, f32, f32)| x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3;
    for k in art::order(&st.doc).into_iter().rev() {
        let q = &st.doc.parts[k];
        let hit = if q.kind == "resistor" { q.pins.len() == 2 && der.geo.text_at(&q.pins[0]).zip(der.geo.text_at(&q.pins[1])).map_or(false, |(a, b)| near_path(&[a, b], x, y) < 24.0) }
                  else { der.geo.part_box(q).map_or(false, inside) };
        if hit { return Some(Item::Part(q.id.clone())); }
    }
    der.paths.iter().enumerate().filter(|(_, v)| v.len() > 1).map(|(i, v)| (near_path(v, x, y), i)).filter(|x| x.0 < 16.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| Item::Wire(x.1))
}
/// An end that can be dragged to another hole: of a selected LED or resistor, or of any wire.
fn end_at(st: &State, der: &Derived, x: f32, y: f32) -> Option<(Item, usize)> {
    let close = |s: &str| der.geo.text_at(s).map_or(false, |q| (q.0 - x).hypot(q.1 - y) < 20.0);
    for q in &st.doc.parts { if matches!(q.kind.as_str(), "led" | "resistor") && st.sel.contains(&Item::Part(q.id.clone())) { if let Some(k) = q.pins.iter().position(|s| close(s)) { return Some((Item::Part(q.id.clone()), k)); } } }
    st.doc.wires.iter().enumerate().rev().find_map(|(i, w)| [&w.from, &w.to].iter().position(|s| close(s)).map(|k| (Item::Wire(i), k)))
}
fn net_words(der: &Derived, st: &State, q: &Place, lv: Option<&Levels>) -> String {
    let Some(n) = der.circuit.net_at(q) else { return String::new() };
    let mut v: Vec<String> = der.circuit.legs_on(n).iter().map(|(k, leg)| { let p = &st.doc.parts[*k]; format!("{} {leg}", p.id) }).collect();
    v.extend(der.circuit.nets[n].iter().filter(|x| matches!(x, Place::Board(_) | Place::Supply(_)) && *x != q).map(Place::words));
    let level = match (der.circuit.supply[n], lv.map(|l| (l.net[n], l.open[n]))) { (Some(v), _) => if v > 0.0 { format!("+{v} V") } else { "ground".into() }, (_, Some((L::Hi, _))) => "level 1".into(), (_, Some((L::Lo, _))) => "level 0".into(), (_, Some((_, true))) => "open".into(), (_, Some(_)) => "level not known".into(), _ => String::new() };
    format!("{}{}{}", if v.is_empty() { String::new() } else { format!("\njoined to: {}", v.join(", ")) }, if level.is_empty() { "" } else { "\n" }, level)
}

#[allow(clippy::too_many_arguments)]
fn drawing(ui: &mut Ui, p: &Palette, st: &mut State, board: &mut ui_board::State, map: Option<&BoardMap>, fpga: Option<(&BoardPack, &Layout)>, rect: Rect) {
    let Some(der) = st.der.take() else { return };
    let with_fpga = der.pins.is_some();
    let resp = ui.interact(rect, ui.scope_id().with("bb_drawing"), Sense::click_and_drag());
    let g = &der.geo;
    let fit = (rect.width() / g.size.0).min(rect.height() / g.size.1).max(0.01);
    let notches = if resp.hovered() { ui.input(|i| (ui_board::wheel_notches(i), i.zoom_delta())) } else { (0.0, 1.0) };
    let f = 1.2f32.powf(notches.0) * notches.1;
    if (f - 1.0).abs() > 1e-4 { let old = st.zoom; st.zoom = (st.zoom * f).clamp(0.5, 10.0); if let Some(q) = resp.hover_pos() { let c = rect.center() + st.pan; st.pan += (q - c) * (1.0 - st.zoom / old); } }
    if resp.dragged_by(egui::PointerButton::Middle) || matches!(st.drag, Some(Drag::Pan)) { st.pan += resp.drag_delta(); }
    let s = fit * st.zoom;
    let o = rect.center() + st.pan - vec2(g.size.0, g.size.1) * s / 2.0;
    st.view = (o.x, o.y, s);
    let ppp = ui.ctx().pixels_per_point();
    let to = |q: Pos2| ((q.x - o.x) / s, (q.y - o.y) / s);
    let ptr = resp.hover_pos().or_else(|| ui.input(|i| i.pointer.interact_pos()).filter(|_| st.drag.is_some()));
    let at = ptr.map(to);

    // ---- the levels: from the run at the cursor, or worked out here
    let on: BTreeSet<(usize, usize)> = st.doc.parts.iter().enumerate().flat_map(|(k, q)| (0..q.switches()).filter(|b| switch_on(st, board, map.filter(|_| with_fpga), q, *b)).map(|b| (k, b)).collect::<Vec<_>>()).collect();
    let ctl: Vec<bool> = der.circuit.controls.iter().map(|c| on.contains(&(c.part, c.bit))).collect();
    let static_lv = der.circuit.settle(&ctl, &|_| L::X, &st.doc, if with_fpga { None } else { st.levels.as_ref() });
    let mut live = Live { on, ..Default::default() };
    let run = board.sim.replay.as_ref().filter(|_| with_fpga);
    for (k, q) in st.doc.parts.iter().enumerate() {
        for b in 0..q.lamps() {
            match run.and_then(|r| r.map.by_res(&bb::verilog::res_id(&q.id, b)).map(|m| (r, m))) {
                Some((r, m)) => match r.pwm_duty(m, true, board.sim.cursor_ns, board.sim.window_ns) {
                    // a digit that is lit one part in four of the time looks as bright as the others
                    Some(d) => { let d = d * if q.kind == "digit4" { 4.0 } else { 1.0 }; if d > 0.03 { live.lit.insert((k, b), d.min(1.0) as f32); } }
                    None => match r.bit_at(m, board.sim.cursor_ns) { Bit4::H => { live.lit.insert((k, b), 1.0); } Bit4::X | Bit4::Z => { live.unknown.insert((k, b)); } _ => {} },
                },
                None if run.is_none() => if let Some(i) = der.circuit.lamps.iter().position(|l| l.part == k && l.bit == b) { match static_lv.lamp[i] { L::Hi => { live.lit.insert((k, b), 1.0); } L::X if !with_fpga && !static_lv.open[der.circuit.lamps[i].anode] && !static_lv.open[der.circuit.lamps[i].cathode] => { live.unknown.insert((k, b)); } _ => {} } },
                None => {}
            }
        }
    }
    st.lit = live.lit.keys().map(|(k, b)| if st.doc.parts[*k].lamps() == 1 { st.doc.parts[*k].id.clone() } else { format!("{}.{b}", st.doc.parts[*k].id) }).collect();
    if !with_fpga { st.levels = Some(static_lv.clone()); }

    // ---- the pointer
    let mut held = None;
    let volts = if with_fpga { 3.3 } else { 5.0 };
    let ghost = st.tool.as_ref().zip(at).filter(|_| resp.hovered()).and_then(|(k, (x, y))| edit::new_part(&st.doc, g, volts, k, x, y));
    let (pressed, down, ctrl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.command || i.modifiers.shift));
    if pressed && resp.hovered() {
        ui.memory_mut(|m| m.request_focus(resp.id));
        st.status.clear();
        // where the button went down: on a slow PC the first movement of a quick drag comes in the same frame
        if let Some((x, y)) = ui.input(|i| i.pointer.press_origin()).map(to).or(at) {
            if st.tool.is_some() {
                if let Some(q) = &ghost {
                    let mut d = st.doc.clone();
                    d.parts.push(q.clone());
                    match edit::fits(&d, &Geo::new(&d, der.pins.as_ref()), &q.id) { Ok(()) => { st.edit(d); st.status = format!("{} placed. Click again for another one, Esc ends.", q.id); } Err(e) => st.status = format!("It does not fit here: {e}.") }
                }
            } else if let Some(Drag::Wire { from, click: true }) = st.drag.take() { end_wire(st, g, from, x, y); }
            else if let Some((item, k)) = end_at(st, &der, x, y).filter(|_| !ctrl) { st.sel = BTreeSet::from([item.clone()]); st.drag = Some(Drag::End { orig: st.doc.clone(), item, k }); }
            else {
                let item = item_at(st, &der, x, y);
                let hole = g.near(x, y, REACH).filter(|q| !matches!(q, Place::Hole(..) | Place::Rail(..)) || edit::free(&st.doc, q));
                match (item, hole) {
                    (Some(Item::Part(id)), _) => {
                        let i = Item::Part(id.clone());
                        if ctrl { if !st.sel.remove(&i) { st.sel.insert(i); } } else {
                            if !st.sel.contains(&i) { st.sel = BTreeSet::from([i]); }
                            if let Some(q) = st.doc.part(&id).cloned() { if let Some(b) = g.switch_at(&q, x, y) { held = Some((q, b)); } }
                            st.drag = Some(Drag::Move { orig: st.doc.clone(), at: (x, y), moved: false });
                        }
                    }
                    (_, Some(q)) => { st.sel.clear(); st.drag = Some(Drag::Wire { from: q, click: false }); }
                    (Some(w), None) => { if ctrl { if !st.sel.remove(&w) { st.sel.insert(w); } } else { st.sel = BTreeSet::from([w]); } }
                    // the board's own buttons
                    (None, None) if own_button(g, fpga, x, y).is_some() => { if let Some(b) = own_button(g, fpga, x, y) { st.status = ui_board::press_button(board, b, map); } }
                    (None, None) => { st.sel.clear(); st.hot.clear(); st.drag = Some(Drag::Pan); }
                }
            }
        }
    }
    if let Some((q, b)) = held { press(st, board, map.filter(|_| with_fpga), &q, b); }
    if let (true, Some((x, y))) = (down, at) {
        match &mut st.drag {
            Some(Drag::Move { orig, at, moved }) => {
                let (dx, dy) = (x - at.0, y - at.1);
                if *moved || dx.hypot(dy) > 20.0 {
                    if !*moved { *moved = true; st.held = None; }
                    let g0 = Geo::new(orig, der.pins.as_ref());
                    if let Some(d) = edit::moved(orig, &g0, &st.sel, dx, dy) { if d != st.doc { st.show(d); } }
                }
            }
            Some(Drag::End { orig, item, k }) => if let Some(q) = g.near(x, y, 34.0) {
                let mut d = orig.clone();
                match item { Item::Part(id) => if let Some(e) = d.parts.iter_mut().find(|p| p.id == *id).and_then(|p| p.pins.get_mut(*k)) { *e = q.text(); }, Item::Wire(i) => if let Some(w) = d.wires.get_mut(*i) { *(if *k == 0 { &mut w.from } else { &mut w.to }) = q.text(); } }
                if d != st.doc { st.show(d); }
            },
            _ => {}
        }
    }
    if !down {
        st.held = None;
        match st.drag.take() {
            Some(Drag::Wire { from, click }) => match at { Some((x, y)) if !click => { if g.near(x, y, REACH) == Some(from.clone()) { st.status = format!("Wire from {}: click where it ends (Esc: no wire).", from.words()); st.drag = Some(Drag::Wire { from, click: true }); } else { end_wire(st, g, from, x, y); } } _ => if click { st.drag = Some(Drag::Wire { from, click }); } },
            Some(Drag::Move { orig, moved: true, .. }) => {
                let g1 = Geo::new(&st.doc, der.pins.as_ref());
                let bad = st.sel.iter().find_map(|i| match i { Item::Part(id) => edit::fits(&st.doc, &g1, id).err().map(|e| format!("{id} stays where it was: {e}.")), Item::Wire(_) => clash(&st.doc) });
                match bad { Some(e) => { st.show(orig); st.status = e; } None => st.commit(orig) }
            }
            Some(Drag::End { orig, item, .. }) => {
                let bad = match &item { Item::Part(id) => edit::fits(&st.doc, &Geo::new(&st.doc, der.pins.as_ref()), id).err(), Item::Wire(i) => { let w = st.doc.wires.get(*i).cloned(); let rest = edit::without(&st.doc, &BTreeSet::from([item.clone()])); w.and_then(|w| match (Place::parse(&w.from), Place::parse(&w.to)) { (Ok(a), Ok(b)) => edit::new_wire(&rest, &a, &b, &w.color).err(), _ => None }) } };
                match bad { Some(e) => { st.show(orig); st.status = format!("Not moved: {e}."); } None => st.commit(orig) }
            }
            _ => {}
        }
    }
    if resp.double_clicked() && st.tool.is_none() && at.map_or(false, |(x, y)| item_at(st, &der, x, y).is_none() && g.near(x, y, REACH).is_none()) { st.zoom = 1.0; st.pan = egui::Vec2::ZERO; }
    keys(ui, st, resp.hovered() || resp.has_focus());

    // ---- the picture
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, p.editor);
    let key = ((s * 20000.0) as i32, (ppp * 100.0) as i32, p.dark, st.doc.columns, format!("{}{:?}", st.doc.board, g.board.is_some()) + &format!("{:.0},{:.0}", g.bb.0, g.bb.1));
    if st.cache.as_ref().map_or(true, |c| c.key != key) {
        let mut pen = Pen::default();
        if der.pins.is_none() { pen.supply(g); }
        pen.breadboard(g);
        let mut v = shapes(&pen.out, o, s, &painter, ppp);
        if let (Some((x, y, w, h)), Some((_, l))) = (g.board, fpga) {
            let q = o + vec2(x, y) * s;
            v.push(Shape::rect_filled(Rect::from_min_size(q + vec2(7.0, 10.0) * s, vec2(w, h) * s), CornerRadius::same((12.0 * s) as u8), Color32::from_black_alpha(60)));
            v.extend(ui_board::board_shapes(&painter, l, q, s * g.scale, ppp, p.editor));
            if let Some(b) = &der.pins { let mut pen = Pen::default(); pen.pmods(g, b); v.extend(shapes(&pen.out, o, s, &painter, ppp)); }
        }
        st.cache = Some(Cache { key, origin: o, shapes: v });
    }
    if let Some(c) = &mut st.cache {
        let d = o - c.origin;
        if d.length_sq() > 0.0 { for sh in c.shapes.iter_mut() { sh.translate(d); } c.origin = o; }
        painter.extend(c.shapes.iter().cloned());
    }
    if let (Some((x, y, ..)), Some((_, l))) = (g.board, fpga) { painter.extend(ui_board::board_lights(&painter, board, l, map, o + vec2(x, y) * s, s * g.scale, ppp, p)); }

    let mut pen = Pen::default();
    // the document may have changed since `der` was made (a part was placed or moved in this frame): the next frame draws it
    let doc = &st.doc;
    let g1 = Geo::new(doc, der.pins.as_ref());
    let live = if der.key.0 == st.view_rev { live } else { ui.ctx().request_repaint(); Live::default() };
    for k in art::order(doc) { pen.part(&g1, doc, k, &live); }
    let paths: Vec<Vec<(f32, f32)>> = if der.key.0 == st.view_rev { der.paths.clone() } else { (0..doc.wires.len()).map(|i| art::wire_path(&g1, doc, i).unwrap_or_default()).collect() };
    for (i, v) in paths.iter().enumerate() { if v.len() > 1 { pen.wire(v, &doc.wires[i].color); } }
    painter.extend(shapes(&pen.out, o, s, &painter, ppp));

    // ---- selection, findings, what the pointer is on
    let pt = |q: (f32, f32)| o + vec2(q.0, q.1) * s;
    let frame = |r: (f32, f32, f32, f32), col: Color32, w: f32| painter.rect_stroke(Rect::from_min_size(pt((r.0 - 6.0, r.1 - 6.0)), vec2(r.2 + 12.0, r.3 + 12.0) * s), CornerRadius::same(4), Stroke::new(w, col), StrokeKind::Outside);
    let along = |v: &[(f32, f32)], col: Color32, w: f32| { painter.add(Shape::line(v.iter().map(|q| pt(*q)).collect(), Stroke::new((w * s).max(2.0), col))); };
    for i in &st.sel {
        match i {
            Item::Part(id) => if let Some(q) = doc.part(id) { if let Some(r) = g1.part_box(q) { frame(r, p.accent, 2.0); } if matches!(q.kind.as_str(), "led" | "resistor") { for e in &q.pins { if let Some(c) = g1.text_at(e) { painter.circle(pt(c), (11.0 * s).max(3.5), Color32::WHITE, Stroke::new(2.0, p.accent)); } } } },
            Item::Wire(k) => if let Some(v) = paths.get(*k).filter(|v| v.len() > 1) { along(v, p.accent.gamma_multiply(0.65), 34.0); for e in [v[0], v[v.len() - 1]] { painter.circle(pt(e), (12.0 * s).max(3.5), Color32::WHITE, Stroke::new(2.0, p.accent)); } },
        }
    }
    for h in &st.hot {
        if let Some(r) = doc.part(h).and_then(|q| g1.part_box(q)) { frame(r, p.err, 3.0); }
        else if let Some(c) = g1.text_at(h) { painter.circle_stroke(pt(c), (24.0 * s).max(5.0), Stroke::new(3.0, p.err)); }
    }
    if let (Some(q), Some(_)) = (&ghost, &st.tool) {
        let mut d = doc.clone();
        d.parts.push(q.clone());
        let g2 = Geo::new(&d, der.pins.as_ref());
        let ok = edit::fits(&d, &g2, &q.id).is_ok();
        if q.kind != "tm1638" {
            let mut pen = Pen::default();
            pen.part(&g2, &d, d.parts.len() - 1, &Live::default());
            painter.extend(shapes(&pen.out, o, s, &painter, ppp));
            if let Some(r) = g2.part_box(q) { frame(r, if ok { p.ok } else { p.err }, 2.0); }
        }
        ui.ctx().set_cursor_icon(if ok { egui::CursorIcon::Crosshair } else { egui::CursorIcon::NotAllowed });
    } else if let (Some(Drag::Wire { from, .. }), Some((x, y))) = (&st.drag, at) {
        if let Some(a) = g.at(from) {
            let end = g.near(x, y, REACH).filter(|q| edit::free(doc, q) && q != from);
            let b = end.as_ref().and_then(|q| g.at(q)).unwrap_or((x, y));
            let mut pen = Pen::default();
            pen.wire(&[a, b], bb::COLOURS[st.colour].0);
            painter.extend(shapes(&pen.out, o, s, &painter, ppp));
            if end.is_some() { painter.circle_stroke(pt(b), (22.0 * s).max(5.0), Stroke::new(2.0, p.ok)); }
        }
    } else if let (Some((x, y)), true) = (at, resp.hovered() && st.drag.is_none()) {
        let place = g.near(x, y, REACH);
        let item = item_at(st, &der, x, y);
        // everything on the same net lights up
        let net = match (&place, &item) { (Some(q), None) => der.circuit.net_at(q), (_, Some(Item::Wire(k))) => doc.wires.get(*k).and_then(|w| Place::parse(&w.from).ok()).and_then(|q| der.circuit.net_at(&q)), _ => None };
        if let Some(n) = net.filter(|_| der.key.0 == st.view_rev) {
            for q in &der.circuit.nets[n] { if let Some(c) = g.at(q) { painter.circle_stroke(pt(c), (18.0 * s).max(4.0), Stroke::new(2.0, p.accent)); } }
            for (k, w) in doc.wires.iter().enumerate() { if Place::parse(&w.from).ok().and_then(|q| der.circuit.net_at(&q)) == Some(n) { if let Some(v) = paths.get(k).filter(|v| v.len() > 1) { along(v, p.accent.gamma_multiply(0.4), 30.0); } } }
        }
        let lv = if with_fpga { None } else { Some(&static_lv) };
        let tip = match (&item, &place) {
            (Some(Item::Part(id)), _) => doc.part(id).map(|q| { let sw = g.switch_at(q, x, y).is_some(); format!("{}: {}{}{}", q.name(), bb::title_of(&q.kind), if q.kind == "resistor" { format!(", {}", bb::ohm_text(q.ohm)) } else { String::new() }, if sw { "\nclick: press it or flip the switch" } else { "" }) }),
            (Some(Item::Wire(k)), _) => doc.wires.get(*k).map(|w| format!("{} wire: {}", w.color, [&w.from, &w.to].map(|s| Place::parse(s).map_or(s.to_string(), |q| q.words())).join(" to ")) + &Place::parse(&w.from).map(|q| net_words(&der, st, &q, lv)).unwrap_or_default()),
            (None, Some(q)) => { painter.circle_stroke(pt(g.at(q).unwrap_or((x, y))), (22.0 * s).max(5.0), Stroke::new(2.0, p.accent));
                let b = if let (Place::Board(k), Some(b)) = (q, &der.pins) { b.pin(k) } else { None };
                Some(q.words() + &b.map_or(String::new(), |b| format!("{}{}{}{}", b.io.map_or(String::new(), |v| format!(", {v} V")), b.port.as_ref().map_or(String::new(), |u| format!("\nport `{}`", u.bit)), b.on_board.as_ref().map_or(String::new(), |t| format!("\nalso on the board: {t}")), b.reserved.as_ref().map_or(String::new(), |t| format!("\nnot for a design: {t}")))) + &net_words(&der, st, q, lv)) }
            _ => own_button(g, fpga, x, y).map(|b| if b.kind == "switch" { format!("{}: a switch of the board\nclick: flip it", b.label) } else { format!("{}: a button of the board\nclick: press it", b.label) }),
        };
        if item.is_none() && place.is_none() && own_button(g, fpga, x, y).is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if item.as_ref().map_or(false, |i| matches!(i, Item::Part(id) if doc.part(id).map_or(false, |q| g.switch_at(q, x, y).is_some()))) { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if let Some(t) = tip { resp.clone().on_hover_ui_at_pointer(|ui| { ui.label(t); }); }
    }

    // ---- right-click
    if resp.secondary_clicked() {
        if st.tool.take().is_some() || st.drag.take().is_some() { st.menu = None; }
        else {
            st.menu = at.and_then(|(x, y)| item_at(st, &der, x, y));
            if let Some(i) = &st.menu { if !st.sel.contains(i) { st.sel = BTreeSet::from([i.clone()]); } }
            if let Some(Item::Part(id)) = &st.menu { st.menu_text = st.doc.part(id).map(|q| q.label.clone()).unwrap_or_default(); }
        }
    }
    let menu = st.menu.clone();
    if menu.is_some() { resp.context_menu(|ui| match menu { Some(Item::Part(id)) => part_menu(ui, p, st, &id), Some(Item::Wire(_)) => wire_menu(ui, st), None => ui.close() }); }
    st.der = Some(der);
}

/// The FPGA board's own button at a place of the drawing.
fn own_button<'a>(g: &Geo, fpga: Option<(&BoardPack, &'a Layout)>, x: f32, y: f32) -> Option<&'a similera_core::boardlayout::Shape> {
    let ((bx, by, ..), (_, l)) = (g.board?, fpga?);
    ui_board::button_at(l, (x - bx) / g.scale, (y - by) / g.scale)
}

/// Two wire ends or legs in one hole, in words.
fn clash(d: &Doc) -> Option<String> { Circuit::new(d, None).errors.iter().find(|n| n.id == "BB-003").map(|n| n.text.clone()).or_else(|| checks::check(d, &Circuit::new(d, None), None).into_iter().find(|n| n.id == "BB-003").map(|n| format!("Not moved: {}.", n.text))) }

fn end_wire(st: &mut State, g: &Geo, from: Place, x: f32, y: f32) {
    let Some(q) = g.near(x, y, 34.0) else { st.status = "The wire ended beside the breadboard, so it was not made.".into(); return };
    match edit::new_wire(&st.doc, &from, &q, bb::COLOURS[st.colour].0) {
        Ok(w) => { let mut d = st.doc.clone(); d.wires.push(w); st.edit(d); st.sel.clear(); }
        Err(e) => st.status = format!("No wire: {e}."),
    }
}

/// A click on a switch: with a board an input of Board Simulation at the time shown, without one it takes effect at once.
fn press(st: &mut State, board: &mut ui_board::State, map: Option<&BoardMap>, q: &Part, bit: usize) {
    let momentary = matches!(q.kind.as_str(), "button" | "tm1638");
    let Some(m) = map else {
        let k = (q.id.clone(), bit);
        if momentary { st.held = Some(k); } else if !st.ctl.remove(&k) { st.ctl.insert(k); }
        return;
    };
    let res = bb::verilog::res_id(&format!("{}_sw", q.id), bit);
    let Some(b) = m.by_res(&res).map(|b| b.bit.clone()) else { st.status = format!("{}: the simulation does not know it yet", q.id); return };
    let (t, idle) = (board.sim.input_time(), boardsim::idle_level(m, &res));
    let r = if momentary { let w = board.sim.press_ns(); board.sim.timeline.press(m, &res, t, w, idle) } else { let cur = board.sim.timeline.level_at(&b, t, idle); board.sim.timeline.set(m, &res, t, !cur) };
    st.status = match r { Ok(()) if board.sim.live() => format!("{} at {}", q.name(), ui_board::fmt_ns(t)), Ok(()) => format!("{} at {}: noted as an input. Simulate shows what it does; Live lets you press while it runs.", q.name(), ui_board::fmt_ns(t)), Err(e) => e };
}

fn keys(ui: &mut Ui, st: &mut State, here: bool) {
    if !here || ui.memory(|m| m.focused()).map_or(false, |_| ui.ctx().text_edit_focused()) { return; }
    use egui::{Key, Modifiers as M};
    let (esc, del, undo, redo, flip) = ui.input_mut(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
        i.consume_key(M::COMMAND, Key::Z), i.consume_key(M::COMMAND, Key::Y) || i.consume_key(M::COMMAND | M::SHIFT, Key::Z), i.modifiers.is_none() && i.key_pressed(Key::R)));
    if esc { st.tool = None; st.status.clear(); st.hot.clear(); if let Some(Drag::Move { orig, .. } | Drag::End { orig, .. }) = st.drag.take() { st.show(orig); } st.sel.clear(); }
    if del { st.delete_selected(); }
    if redo { st.redo(); } else if undo { st.undo(); }
    if flip { turn(st); }
}
/// The two ends of the selected LEDs and resistors change places.
fn turn(st: &mut State) {
    let mut d = st.doc.clone();
    for q in d.parts.iter_mut() { if st.sel.contains(&Item::Part(q.id.clone())) && q.pins.len() == 2 { q.pins.swap(0, 1); } }
    if d != st.doc { st.edit(d); }
}

fn part_menu(ui: &mut Ui, p: &Palette, st: &mut State, id: &str) {
    let Some(q) = st.doc.part(id).cloned() else { ui.close(); return };
    let mut new = q.clone();
    ui.label(RichText::new(format!("{}  {}", q.id, bb::title_of(&q.kind))).strong());
    ui.horizontal(|ui| {
        ui.label("Name");
        let r = ui.add(egui::TextEdit::singleline(&mut st.menu_text).desired_width(150.0).hint_text(match q.kind.as_str() { "dip4" | "dip8" => "one, or one for each switch", _ => "" }));
        if r.lost_focus() || r.changed() { new.label = st.menu_text.trim().to_string(); }
    });
    match q.kind.as_str() {
        "led" => { ui.horizontal(|ui| for c in bb::LED_COLOURS { if ui.selectable_label(q.color == *c, *c).clicked() { new.color = c.to_string(); } }); }
        "resistor" => { ui.horizontal_wrapped(|ui| { ui.set_max_width(260.0); for o in [220u32, 330, 470, 1000, 2200, 4700, 10_000, 47_000, 100_000] { if ui.selectable_label(q.ohm == o, bb::ohm_text(o)).clicked() { new.ohm = o; } } }); }
        "button" => { ui.checkbox(&mut new.bounce, "The contact bounces").on_hover_text("As a real button does: the level changes several times in the first 2 ms after each press. For designs with a debouncer; needs the board's clock."); }
        "digit1" | "digit4" => { ui.horizontal(|ui| { ui.radio_value(&mut new.anode, false, "common cathode"); ui.radio_value(&mut new.anode, true, "common anode"); }); }
        k if chips::def(k).is_some() => {
            let mut f = q.family().to_string();
            ui.horizontal(|ui| { ui.radio_value(&mut f, "74LS".to_string(), "74LS (5 V)"); ui.radio_value(&mut f, "74HC".to_string(), "74HC (2 to 6 V)"); });
            if f != q.family() { new.family = if f == "74LS" { String::new() } else { f }; }
            else if st.doc.parts.iter().any(|x| chips::def(&x.kind).is_some() && x.family() != f) && ui.button(format!("Make all chips {f}")).clicked() {
                let mut d = st.doc.clone();
                for x in d.parts.iter_mut().filter(|x| chips::def(&x.kind).is_some()) { x.family = q.family.clone(); }
                st.edit(d); ui.close();
            }
        }
        _ => {}
    }
    if q.switches() > 0 && q.kind != "tm1638" && q.kind != "button" {
        let on: u32 = (0..q.switches()).filter(|b| st.ctl.contains(&(q.id.clone(), *b))).fold(0, |a, b| a | 1 << b);
        if st.doc.board.is_empty() && on != q.on && ui.button("Start with the switches as they are now").clicked() { new.on = on; ui.close(); }
    }
    if let Some(l) = chips::logic(&q.kind) { ui.add(egui::Label::new(RichText::new(l.pins.iter().enumerate().map(|(i, n)| format!("{} {n}", i + 1)).collect::<Vec<_>>().join("  ")).small().color(p.dim)).wrap()); }
    ui.separator();
    if q.pins.len() == 2 && ui.button("Turn round (R)").clicked() { turn(st); ui.close(); return; }
    if ui.button("Delete (Del)").clicked() { st.delete_selected(); ui.close(); return; }
    if new != q { let mut d = st.doc.clone(); if let Some(x) = d.parts.iter_mut().find(|x| x.id == q.id) { *x = new; } st.edit(d); }
}
fn wire_menu(ui: &mut Ui, st: &mut State) {
    let n = st.sel.iter().filter(|i| matches!(i, Item::Wire(_))).count();
    ui.label(RichText::new(if n == 1 { "Wire colour".to_string() } else { format!("Colour of {n} wires") }).strong());
    for (i, (name, k)) in bb::COLOURS.iter().enumerate() {
        if ui.add(egui::Button::new(RichText::new(*name)).left_text(RichText::new("\u{25A0}").color(Color32::from_rgb(k[0], k[1], k[2])))).clicked() { st.colour = i; recolour(st, name); ui.close(); }
    }
    ui.separator();
    if ui.button("Delete (Del)").clicked() { st.delete_selected(); ui.close(); }
}

/// The pin file with the choices of the Pins list written in; the project is saved.
pub fn write_pins(proj: &mut Project, pack: &BoardPack, v: &[(String, Option<String>, bool)]) -> Result<String, String> {
    let (name, mut text) = pins::file_of(proj);
    for (bit, res, pull) in v {
        // a pin takes one port: the one it had goes
        if let Some(r) = res { let t = PinTable::from_project(proj, pack); for (b, _) in t.assign.iter().filter(|x| x.1 == r && x.0 != bit) { text = pins::set_pin(&name, &text, b, None, false); } }
        text = pins::set_pin(&name, &text, bit, res.as_ref().and_then(|r| pack.by_id(r)), *pull);
    }
    similera_core::board::apply_xdc(proj, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proj(tag: &str, part: &str) -> Project {
        let d = std::env::temp_dir().join(format!("similera-gui-bb-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("t.v"), "module t(input clk, input btn, output [2:0] led);\n assign led = {3{btn}};\nendmodule\n").unwrap();
        std::fs::write(d.join("similera.proj"), format!("format=1\nname=t\ntop=t\npart={part}\n")).unwrap();
        Project::load(&d).unwrap()
    }
    struct Rig { ctx: egui::Context, st: State, board: ui_board::State, proj: Project, t: f64, inside: bool }
    impl Rig {
        fn new(tag: &str, part: &str) -> Rig { let mut r = Rig { ctx: egui::Context::default(), st: State::default(), board: ui_board::State::default(), proj: proj(tag, part), t: 0.0, inside: false }; r.frame(vec![]); r.frame(vec![]); r }
        fn frame(&mut self, events: Vec<egui::Event>) -> Out {
            self.t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))), events, time: Some(self.t), focused: true, ..Default::default() };
            let mut out = Out::default();
            let p = crate::theme::palette(false);
            let _ = self.ctx.clone().run_ui(raw, |ui| { egui::CentralPanel::default().show(ui, |ui| out = panel(ui, &p, &mut self.st, &mut self.board, &self.proj, self.inside)); });
            out
        }
        fn at(&self, s: &str) -> Pos2 { let (x, y) = self.st.der.as_ref().unwrap().geo.text_at(s).unwrap(); self.pos(x, y) }
        fn pos(&self, x: f32, y: f32) -> Pos2 { pos2(self.st.view.0 + x * self.st.view.2, self.st.view.1 + y * self.st.view.2) }
        fn button(&mut self, q: Pos2, pressed: bool) { self.frame(vec![egui::Event::PointerMoved(q), egui::Event::PointerButton { pos: q, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]); }
        fn click(&mut self, q: Pos2) { self.frame(vec![egui::Event::PointerMoved(q)]); self.button(q, true); self.button(q, false); self.t += 1.0; self.frame(vec![]); }
        fn drag(&mut self, a: Pos2, b: Pos2) { self.frame(vec![egui::Event::PointerMoved(a)]); self.button(a, true); for k in 1..=4 { self.frame(vec![egui::Event::PointerMoved(a + (b - a) * k as f32 / 4.0)]); } self.button(b, false); self.t += 1.0; self.frame(vec![]); }
        fn key(&mut self, k: egui::Key, m: egui::Modifiers) { self.frame(vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }]); self.frame(vec![]); }
        fn place(&mut self, kind: &str, s: &str) { self.st.tool = Some(kind.into()); let q = self.at(s); self.click(q); self.st.tool = None; self.frame(vec![]); }
        fn saved(&self) -> Doc { Doc::load(&self.proj.dir).unwrap().unwrap() }
        fn end(self) { let _ = std::fs::remove_dir_all(&self.proj.dir); }
    }

    /// With the mouse only: an inverter made of a 7404, a slide switch and an LED, beside a 5 V supply; the LED follows the switch at once.
    #[test]
    fn an_inverter_is_built_with_the_mouse_and_works() {
        let mut r = Rig::new("inv", "xc7a100tcsg324-1");
        assert!(r.st.doc.board == "nexys_a7_100" && !r.proj.dir.join(bb::FILE).exists(), "nothing is written before the first part");
        r.st.show(Doc::new("")); r.frame(vec![]); r.frame(vec![]);
        r.place("7404", "e23"); r.place("slide", "a11"); r.place("resistor", "b32"); r.place("led", "c36");
        assert_eq!(r.st.doc.parts.iter().map(|p| p.pins[0].as_str()).collect::<Vec<_>>(), ["e20", "a10", "b32", "c36"]);
        for (a, b, c) in [("supply.5V", "T+1", "red"), ("supply.GND", "B-1", "black"), ("T+20", "j20", "red"), ("B-26", "a26", "black"), ("b10", "B-10", "black"), ("b12", "T+13", "red"), ("b11", "a20", "blue"), ("a21", "a32", "green"), ("a37", "B-37", "black")] {
            r.st.test_cmd(&format!("colour {c}"));
            let (x, y) = (r.at(a), r.at(b));
            r.drag(x, y);
            let w = r.st.doc.wires.last().unwrap_or_else(|| panic!("{a} {b}: {}", r.st.status));
            assert_eq!((w.from.as_str(), w.to.as_str(), w.color.as_str()), (a, b, c), "{}", r.st.status);
        }
        assert_eq!(r.saved(), r.st.doc, "saved at each change");
        assert_eq!(r.st.lit, ["LED1"], "0 in, 1 out");
        let sw = r.at("a11");
        r.click(sw);
        assert!(r.st.lit.is_empty(), "the switch is on: {:?}", r.st.lit);
        r.click(sw);
        assert_eq!(r.st.lit, ["LED1"]);
        // move the LED away and back, delete a wire, undo
        let n = r.st.doc.clone();
        let (x, y) = r.st.der.as_ref().unwrap().geo.part_box(r.st.doc.part("LED1").unwrap()).map(|b| (b.0 + b.2 / 2.0, b.1 + 40.0)).unwrap();
        let (a, b) = (r.pos(x, y), r.pos(x + 3.0 * bb::PITCH, y));
        r.drag(a, b);
        assert_eq!(r.st.doc.part("LED1").unwrap().pins, ["c39", "c40"]);
        r.key(egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(r.st.doc, n);
        r.key(egui::Key::Y, egui::Modifiers::COMMAND);
        assert_eq!(r.st.doc.part("LED1").unwrap().pins, ["c39", "c40"]);
        r.key(egui::Key::Z, egui::Modifiers::COMMAND);
        let (x, y) = r.st.der.as_ref().unwrap().paths[6][9];
        let q = r.pos(x, y);
        r.click(q);
        assert_eq!(r.st.sel, BTreeSet::from([Item::Wire(6)]));
        r.key(egui::Key::Delete, Default::default());
        assert_eq!(r.st.doc.wires.len(), 8);
        assert_eq!(r.saved(), r.st.doc);
        // a part on a taken hole is refused, with the reason
        r.place("led", "a10");
        assert!(r.st.doc.parts.len() == 4 && r.st.status.contains("SW1"), "{}", r.st.status);
        r.st.side = Side::Table; r.frame(vec![]);
        r.st.side = Side::Checks; r.frame(vec![]);
        r.end();
    }

    /// In Board Simulation: the button S1 on the board itself presses the port that is on it, and the breadboard stays as it is.
    #[test]
    fn the_boards_own_buttons_work_beside_the_breadboard() {
        let dir = std::env::temp_dir().join(format!("similera-bread-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut n = similera_core::newproject::NewSpec::new(dir.join("blink"), "blink");
        n.starter = similera_core::newproject::Starter::Example("blink".into());
        let proj = similera_core::newproject::create(&n).unwrap().project;
        let mut r = Rig { ctx: egui::Context::default(), st: State::default(), board: ui_board::State::default(), proj, t: 0.0, inside: true };
        r.board.bread = true;
        for _ in 0..4 { r.frame(vec![]); }
        assert!(r.st.with_fpga() && r.board.bread_shown());
        let (bx, by, ..) = r.st.der.as_ref().unwrap().geo.board.unwrap();
        let buttons: Vec<(String, (f32, f32, f32, f32))> = r.board.parts().1.unwrap().shapes.iter().filter(|s| s.kind == "button" && !s.res.is_empty()).map(|s| (s.label.clone(), ui_board::touch_box(s).unwrap())).collect();
        assert!(buttons.len() >= 2, "{buttons:?}");
        for (k, (name, (x, y, w, h))) in buttons.iter().enumerate() {
            let q = r.pos(bx + x + w / 2.0, by + y + h / 2.0);
            let before = r.board.sim.timeline.changes.len();
            r.click(q);
            assert!(r.st.status.starts_with(&format!("{name} at ")), "{name}: {}", r.st.status);
            assert!(r.board.sim.timeline.changes.len() > before, "{k}: {name} is an input of the run");
        }
        assert!(!r.st.has_parts() && !r.proj.dir.join(bb::FILE).exists());
        // the choice "5 V supply, no FPGA board" asks for the tab of its own
        let mut d = r.st.doc.clone(); d.board = String::new(); r.st.edit(d);
        assert!(r.frame(vec![]).own_tab);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Beside the Nexys A7: a wire is drawn from a Pmod pin to a hole, its port goes into the .xdc, the board's own switches and buttons work, and the
    /// drawing goes to the 5 V supply and back.
    #[test]
    fn the_nexys_takes_the_breadboard_at_its_pmods() {
        let mut r = Rig::new("pmod", "xc7a100tcsg324-1");
        r.inside = true; r.board.bread = true;
        for _ in 0..3 { r.frame(vec![]); }
        assert!(r.st.with_fpga() && r.st.doc.board == "nexys_a7_100");
        let (x0, y0, w, _) = r.st.der.as_ref().unwrap().geo.board.unwrap();
        assert!(r.st.der.as_ref().unwrap().geo.bb.0 > x0 + w, "the breadboard is on the right of the board");
        let (a, b) = (r.at("board.JA1"), r.at("a10"));
        r.click(a); r.click(b);
        assert_eq!(r.st.doc.wires.iter().map(|w| (w.from.as_str(), w.to.as_str())).collect::<Vec<_>>(), [("board.JA1", "a10")], "{}", r.st.status);
        // a quick drag whose press and first movement come in one frame starts at the pin all the same
        let (a, b) = (r.at("board.JB1"), r.at("a20"));
        let press = |q: Pos2, pressed: bool| egui::Event::PointerButton { pos: q, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        r.frame(vec![egui::Event::PointerMoved(a), press(a, true), egui::Event::PointerMoved(a + (b - a) * 0.3)]);
        r.frame(vec![egui::Event::PointerMoved(b)]); r.frame(vec![press(b, false)]); r.t += 1.0; r.frame(vec![]);
        assert_eq!(r.st.doc.wires.last().map(|w| (w.from.as_str(), w.to.as_str())), Some(("board.JB1", "a20")), "{}", r.st.status);
        assert!(r.st.undo()); r.frame(vec![]);
        let pack = BoardPack::builtin("nexys_a7_100").unwrap();
        let v: Vec<(String, Option<String>, bool)> = [("led[0]", "ja1", false), ("btn", "btnc", false), ("clk", "sw3", false)].iter().map(|x| (x.0.to_string(), Some(x.1.to_string()), x.2)).collect();
        assert_eq!(write_pins(&mut r.proj, &pack, &v).unwrap(), "t.xdc");
        let pin = |id: &str| pack.by_id(id).unwrap().pin.clone();
        let text = r.proj.docs.iter().find(|d| d.name == "t.xdc").unwrap().text.clone();
        for id in ["ja1", "btnc", "sw3"] { assert!(text.contains(&format!("PACKAGE_PIN {} ", pin(id))), "{text}"); }
        for _ in 0..3 { r.frame(vec![]); }
        // the board is drawn larger than in its own pane: the places of its switches and buttons follow
        let s = r.st.der.as_ref().unwrap().geo.scale;
        let mid = |r: &Rig, id: &str| { let l = r.board.parts().1.unwrap(); let (x, y, w, h) = ui_board::touch_box(l.shapes.iter().find(|s| s.res.iter().any(|q| q == id) && matches!(s.kind.as_str(), "button" | "switch")).unwrap()).unwrap(); r.pos(x0 + (x + w / 2.0) * s, y0 + (y + h / 2.0) * s) };
        for (id, n) in [("sw3", 1), ("btnc", 3)] {
            let q = mid(&r, id); r.click(q);
            assert_eq!(r.board.sim.timeline.changes.len(), n, "{id}: {}", r.st.status);
        }
        // flipped again it goes down (the press of btnc is two changes)
        r.board.sim.cursor_ns += 1_000;
        let q = mid(&r, "sw3"); r.click(q);
        assert!(r.st.status.contains(" down at ") && r.board.sim.timeline.changes.len() == 4, "{}", r.st.status);
        let q = mid(&r, "sw5"); r.click(q);
        assert!(r.st.status.contains("no port of the design is on this switch"), "{}", r.st.status);
        // the 5 V supply: the wire on the signal pin goes, its own tab is asked for; joined again it goes back
        let (board, layout) = (pack.clone(), r.board.parts().1.unwrap().clone());
        r.st.use_board(None, &r.proj);
        assert!(r.st.doc.board.is_empty() && r.st.doc.wires.is_empty() && r.st.status.starts_with("1 wire(s)"), "{}", r.st.status);
        assert!(r.frame(vec![]).own_tab);
        r.st.use_board(Some((&board, &layout)), &r.proj);
        r.frame(vec![]);
        assert!(r.st.with_fpga() && r.st.undo() && r.st.undo() && r.st.doc.wires.len() == 1);
        r.end();
    }

    /// The example of the first-use hint is a circuit without a finding: the LED shows the opposite of the switch, and undo empties the breadboard.
    #[test]
    fn the_example_of_the_empty_breadboard_works() {
        let mut r = Rig::new("example", "xc7a100tcsg324-1");
        let d: Doc = serde_json::from_str(EXAMPLE).unwrap();
        r.st.edit(d); r.frame(vec![]); r.frame(vec![]);
        assert!(r.st.err.is_none() && r.st.doc.parts.len() == 4 && r.st.doc.wires.len() == 9);
        for q in &r.st.doc.parts { assert!(edit::fits(&r.st.doc, &r.st.der.as_ref().unwrap().geo, &q.id).is_ok(), "{}", q.id); }
        let bad: Vec<String> = r.st.der.as_ref().unwrap().notes.iter().filter(|n| n.id != "BB-008").map(|n| format!("{} {}", n.id, n.text)).collect();
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(r.st.lit, ["LED1"]);
        let sw = r.at("a11"); r.click(sw);
        assert!(r.st.lit.is_empty(), "{:?}", r.st.lit);
        assert!(r.st.undo()); r.frame(vec![]);
        assert!(!r.st.has_parts());
        r.end();
    }

    /// Beside a Tang Nano 4K: the wired pins get ports by proposal, the pin file is written, Board Simulation knows the parts.
    #[test]
    fn wired_pins_get_their_ports() {
        let mut r = Rig::new("pins", "GW1NSR-LV4CQN48PC6/I5");
        assert_eq!((r.st.doc.board.as_str(), r.st.doc.columns), ("tang_nano_4k", 30));
        r.place("led", "c10"); r.place("resistor", "b6"); r.place("button", "e20");
        for (a, b) in [("board.41", "a6"), ("a11", "B-11"), ("board.GND", "B-1"), ("board.44", "a19"), ("a21", "B-21")] { let (x, y) = (r.at(a), r.at(b)); r.drag(x, y); }
        assert_eq!((r.st.doc.wires.len(), r.st.status.as_str()), (5, ""));
        let rows: Vec<(String, Option<String>)> = r.st.der.as_ref().unwrap().rows.iter().map(|x| (x.key.clone(), x.propose.clone())).collect();
        assert_eq!(rows, [("44".to_string(), Some("btn".to_string())), ("41".into(), Some("led[0]".into()))]);
        r.st.side = Side::Pins; r.frame(vec![]);
        let v: Vec<_> = r.st.der.as_ref().unwrap().rows.iter().map(|x| (x.propose.clone().unwrap(), Some(x.res.clone()), x.out == Some(false))).collect();
        let pack = BoardPack::builtin("tang_nano_4k").unwrap();
        assert_eq!(write_pins(&mut r.proj, &pack, &v).unwrap(), "t.cst");
        r.frame(vec![]);
        let d = r.st.der.as_ref().unwrap();
        assert!(d.rows.iter().all(|x| x.port.is_some()) && !d.notes.iter().any(|n| n.id == "BB-015" || n.id == "BB-009"), "{:?}", d.notes);
        assert!(r.proj.docs.iter().any(|d| d.name == "t.cst" && d.text.contains("IO_LOC \"btn\" 44;") && d.text.contains("PULL_MODE=UP")));
        let m = r.board.map_of(&r.proj).unwrap();
        assert!(m.by_res("bb:LED1.0").is_some() && m.by_res("bb:S1_sw.0").is_some_and(|b| b.input), "the parts of the breadboard are in the simulation's map");
        // the button on the drawing is an input of the board simulation at the cursor
        let q = r.at("e20") - vec2(0.0, 1.5 * bb::PITCH * r.st.view.2);
        r.click(q);
        assert_eq!(r.board.sim.timeline.changes.len(), 2, "{}", r.st.status);
        r.end();
    }
}
