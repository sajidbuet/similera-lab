// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Schematic view (spec 43, GS-6p prototype and GS-6v full viewer): the RTL design as boxes and bus edges, over `similera_core::schem`.
// Mouse: drag the background to pan, drag a box to move it (the position is saved per project, module and level), wheel zooms around the pointer
// (Settings: the wheel can scroll instead, Ctrl+wheel then zooms), hover a box or an edge to light its net, click a box for its details, double-click
// a file or block box to open it into its blocks and lines (an instance to open it, a line box to jump to its source), click the net name at the end
// of a long wire to go to the other end, right-click for the menu. Keyboard (the canvas has the focus): arrows pan, + and - zoom, Tab and Shift+Tab
// walk through the boxes, Enter opens, Backspace goes up a level, F focuses, Esc shows all, / or Ctrl+F finds, ? shows the keys. A minimap at the
// corner shows where the view is. Long wires are two stubs with the net name at both ends ("All wires" draws them whole). Cross-probing: a box or net
// goes to the waveform, a waveform signal goes to the schematic (`Out::probe`, `State::select_net`). All colours come from the theme's `Palette`.
// The shell hooks it with one tab (see docs/research/measurements/gui-specs/gs6p/NOTES.md): `State::start` on the "Show Schematic" action,
// `State::ui` in the tab, `Out::jump` into the existing `Act::JumpKeep`, `Out::probe` into the waveform.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use similera_core::bundle::Tools;
use similera_core::schem::{self, Detail, Graph, Netlist, NodeKind, Opts, SchemJob, SvgStyle, ViewOpts, STUB_LEN};
use similera_core::schem_ext::{self, Positions, SrcCache};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use web_time::Instant;

/// What the view asks the shell to do. `probe`: net and box names to show in the waveform (cross-probing).
#[derive(Default)]
pub struct Out {
    pub jump: Option<(String, usize)>, pub toast: Option<String>, pub probe: Option<Vec<String>>,
    /// GS-18b: New schematic from this module: the module that is drawn
    pub seed: Option<String>,
    /// GS-18b: Show in drawing: a box that comes from a schematic's generated Verilog (its file, line and label)
    pub drawing: Option<(String, u32, String)>,
}

/// Focus mode (GS-6v): only the fan-in and fan-out cone of a box or net is shown. `view` is the cone, laid out again; `map` gives for every node of
/// `view` the node of the full graph; `seeds` are the nodes of the full graph the cone was made from.
pub struct FocusView { pub view: Graph, pub map: Vec<usize>, pub seeds: Vec<usize>, pub ms: f32, pub title: String }

/// The keys and the mouse, for the help window.
pub const HELP: &[(&str, &str)] = &[
    ("Arrow keys", "pan"), ("+  and  -", "zoom"), ("Wheel", "zoom around the pointer (Settings: scroll; then Ctrl+wheel zooms)"),
    ("Tab / Shift+Tab", "next / previous box (left to right, top to bottom)"), ("Enter", "open the selected box: its blocks and lines, the instance, or its source line"),
    ("Backspace", "up one level (out of an instance)"), ("F", "focus: only what feeds the selected box and what it feeds"), ("Esc", "show all (leave focus, unpin a net, close this window)"),
    ("/  or  Ctrl+F", "go to the find box"), ("?  or  F1", "this window"), ("Drag a box", "move it; the place is saved (Reset layout puts it back)"),
    ("Drag the background", "pan"), ("Click a net name at a wire end", "go to the other end of the wire"), ("Right-click", "menu: focus, open, source, show in waveform"),
    ("Minimap", "click or drag to move the view"),
];

#[derive(Default)]
pub struct State {
    pub dir: PathBuf,
    tools: Option<Tools>,
    nl: Option<Netlist>,
    top: String,
    /// the module that is drawn, and the path of modules that were opened to get there
    module: String,
    stack: Vec<String>,
    opts: Opts,
    graph: Option<Graph>,
    err: Option<String>,
    job: Option<SchemJob>,
    pan: Vec2,
    zoom: f32,
    fit: bool,
    sel: Option<usize>,
    find: String,
    reader: &'static str,
    yosys_secs: f32,
    build_ms: f32,
    pub note: String,
    started: Option<Instant>,
    hover_prev: (Option<usize>, Option<usize>),
    /// focus mode: the cone that is shown instead of the whole graph, and how deep it reaches (1 to 5 edges)
    focus: Option<FocusView>,
    depth: usize,
    /// the hierarchy of a SystemVerilog design was kept (`read_slang --keep-hierarchy`)
    keep_hier: bool,
    hier_note: Option<String>,
    /// boxes the user moved (per module and level), saved in the project folder
    positions: Positions,
    pos_dirty: bool,
    /// a text for the shell's toast (a corrupt saved layout, a save that failed)
    note_toast: Option<String>,
    /// show every wire in full instead of stubs with net names at both ends
    show_all_wires: bool,
    /// the box that is being dragged
    drag_node: Option<usize>,
    /// where the minimap was drawn last frame
    mm_rect: Option<Rect>,
    /// the target of the last right-click: a box and an edge of the shown graph
    ctx_target: (Option<usize>, Option<usize>),
    help_open: bool,
    /// the net that was reached through a wire end or a cross-probe: all edges of that name stay lit
    pin_net: Option<String>,
    /// a box to bring into view next frame
    center_req: Option<usize>,
    /// a net name to select once the graph is there (a request from the waveform before the schematic was made)
    pending_select: Option<String>,
    /// the wheel scrolls (Ctrl+wheel zooms) instead of zooming
    pub wheel_pans: bool,
    /// the find box wants the keyboard next frame
    want_find: bool,
    /// the net name chips that were drawn last frame: (rect, edge, true at the sink end)
    chips: Vec<(Rect, usize, bool)>,
    /// the canvas rectangle of the last frame (screen points)
    canvas_last: Option<Rect>,
    /// time spent in `ui` (ms): the last frame, the sum and the count (for the mean) and the slowest frame since the graph was drawn
    frame_ms: f32, frame_sum: f32, frame_n: u32, frame_max: f32,
    /// GS-18b: the generated `.v` files of the project's schematics (the host sets them): their boxes offer Show in drawing
    pub drawn: Vec<String>,
    /// N-03: the view shows the technology map of Run Synthesis (`build/<top>.json`, the chip's own cells) instead of the RTL design
    pub techmap: bool,
    /// the project's top module (the host sets it): the name of the synthesis netlist
    pub top_hint: String,
}

fn alpha(c: Color32, a: u8) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a) }

fn dist_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 <= 1e-6 { return (p - a).length(); }
    let t = (((p - a).x * ab.x + (p - a).y * ab.y) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn find_id() -> egui::Id { egui::Id::new("schem_find_box") }

impl State {
    pub fn new() -> State { State { zoom: 1.0, fit: true, opts: Opts::default(), depth: 2, ..Default::default() } }

    pub fn has_graph(&self) -> bool { self.graph.is_some() }

    /// True while only the cone of a box or net is shown.
    pub fn is_focused(&self) -> bool { self.focus.is_some() }

    /// The graph that is drawn: the focus cone, or the whole graph.
    pub fn shown(&self) -> Option<&Graph> { self.focus.as_ref().map(|f| &f.view).or(self.graph.as_ref()) }

    /// Focus on the box (a node of the SHOWN graph) `sel`, or on both ends of the edge `edge` when there is no box; keeps `depth`.
    pub fn focus_here(&mut self, sel: Option<usize>, edge: Option<usize>) {
        let Some(full) = &self.graph else { return };
        let seeds: Vec<usize> = match (sel, edge, &self.focus) {
            (Some(s), _, Some(f)) => f.map.get(s).map(|&o| vec![o]).unwrap_or_default(),
            (Some(s), _, None) => vec![s],
            (None, Some(e), Some(f)) => f.view.edges.get(e).map(|ed| vec![f.map[ed.from], f.map[ed.to]]).unwrap_or_default(),
            (None, Some(e), None) => full.edges.get(e).map(|ed| vec![ed.from, ed.to]).unwrap_or_default(),
            _ => vec![],
        };
        if seeds.is_empty() { return; }
        self.focus_on(seeds);
    }

    fn focus_on(&mut self, seeds: Vec<usize>) {
        let Some(full) = &self.graph else { return };
        let t = Instant::now();
        let (view, map) = schem::focus(full, &seeds, self.depth.clamp(1, 5));
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let title = seeds.iter().filter_map(|&s| full.nodes.get(s)).map(|n| n.label.clone()).collect::<Vec<_>>().join(" + ");
        self.sel = seeds.first().and_then(|s| map.iter().position(|o| o == s));
        self.focus = Some(FocusView { view, map, seeds, ms, title });
        self.fit = true;
    }

    /// Back to the whole graph.
    pub fn show_all(&mut self) {
        if let Some(f) = self.focus.take() {
            // keep the selection on the same box
            self.sel = self.sel.and_then(|s| f.map.get(s).copied());
            self.fit = true;
        }
    }

    /// Changes the depth of the cone (1 to 5); a shown cone is made again.
    pub fn set_depth(&mut self, d: usize) {
        self.depth = d.clamp(1, 5);
        if let Some(f) = &self.focus { let seeds = f.seeds.clone(); self.focus_on(seeds); }
    }

    pub fn depth(&self) -> usize { self.depth }

    /// Presets the find box (the stand-alone viewer takes it from `SCHEM_FIND`).
    pub fn set_find(&mut self, s: &str) { self.find = s.to_string(); }

    /// Presets the level (the stand-alone viewer takes it from `SCHEM_DETAIL`); a drawn graph is made again.
    pub fn set_detail(&mut self, d: Detail) { self.opts.detail = d; self.opts.expanded.clear(); self.opts.expanded_clusters.clear(); self.rebuild(); }

    /// The level the view starts with (the Settings entry): it does not redraw a graph that is shown.
    pub fn set_default_detail(&mut self, d: Detail) { self.opts.detail = d; }

    /// The Settings entries of the schematic: the level a new graph starts at (`auto`, `modules`, `clusters`, `lines`), the wheel (scrolls when true, Ctrl+wheel then
    /// zooms), long wires drawn in full, and the box count up to which Auto shows the clusters level.
    pub fn apply_settings(&mut self, detail: &str, wheel_scrolls: bool, all_wires: bool, cluster_cap: usize) {
        self.opts.detail = match detail { "modules" => Detail::Modules, "clusters" => Detail::Clusters, "lines" => Detail::Lines, _ => Detail::Auto };
        self.wheel_pans = wheel_scrolls;
        self.show_all_wires = all_wires;
        self.opts.cluster_cap = cluster_cap.clamp(10, 300);
    }

    /// The level and the cluster cap the next graph is made with (tests).
    pub fn start_level(&self) -> (Detail, usize) { (self.opts.detail, self.opts.cluster_cap) }

    /// Draw every wire in full (true) or long wires as stubs with net names (false).
    pub fn set_all_wires(&mut self, on: bool) { self.show_all_wires = on; }

    pub fn all_wires(&self) -> bool { self.show_all_wires }

    /// Loads a netlist that is already parsed (the JSON of an earlier run, no Yosys step) and draws `module` (the top when empty).
    pub fn load(&mut self, nl: Netlist, top: String, module: &str, reader: &'static str) {
        self.reader = reader;
        self.module = if module.is_empty() { top.clone() } else { module.to_string() };
        self.top = top;
        self.stack.clear();
        self.nl = Some(nl);
        self.job = None;
        self.rebuild();
        self.apply_pending();
    }

    /// Focus on the first box whose label contains `text` (a test and viewer hook); false when there is none.
    pub fn focus_label(&mut self, text: &str) -> bool {
        let Some(g) = &self.graph else { return false };
        let Some(id) = g.nodes.iter().position(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut) && (n.label.contains(text) || n.sub.iter().any(|s| s.contains(text)))) else { return false };
        self.sel = Some(id);
        self.focus_on(vec![id]);
        true
    }

    /// The selection and the hover, as text (the stand-alone viewer shows it so that real-input checks can read the state).
    pub fn debug(&self) -> String {
        format!("tm={} sel={:?} hover={:?} zoom={:.2} pan=({:.0},{:.0}) boxes={} focus={} depth={} detail={:?} hier={} moved={} wires={} pin={} help={} find={} chips={} chip={} mm={} frame={:.1}ms mean={:.1}ms max={:.1}ms mod={} sellabel={}",
            self.techmap, self.sel, self.hover_prev, self.zoom, self.pan.x, self.pan.y, self.shown().map_or(0, |g| g.stats.boxes),
            self.focus.as_ref().map_or("-".to_string(), |f| format!("{} ({} ms)", f.title, f.ms)), self.depth, self.shown().map(|g| g.detail), self.keep_hier,
            self.positions.pos.len(), if self.show_all_wires { "all" } else { "stubs" }, self.pin_net.as_deref().unwrap_or("-"), self.help_open, self.want_find,
            self.chips.len(), self.chips.iter().find(|c| c.2).map_or("-".to_string(), |c| format!("{:.0}:{:.0}", c.0.center().x, c.0.center().y)),
            self.mm_rect.map_or("-".to_string(), |r| format!("{:.0}:{:.0}:{:.0}:{:.0}", r.min.x, r.min.y, r.max.x, r.max.y)), self.frame_ms, self.frame_times().1, self.frame_max,
            if self.module.is_empty() { "-" } else { &self.module }, self.sel.and_then(|s| self.shown().and_then(|g| g.nodes.get(s))).map_or("-".to_string(), |n| n.label.replace(' ', "_")))
    }

    /// Starts the Yosys step for the project (a thread); the view shows a "working" line until the result arrives.
    pub fn start(&mut self, dir: &Path, tools: Tools) {
        if self.dir != dir { self.opts.sources = None; }
        self.dir = dir.to_path_buf();
        self.tools = Some(tools.clone());
        // SIMILERA Web (EW-4): no Yosys in a browser; the view shows why instead of starting it (the shell's Show Schematic gives WEB-001)
        if crate::web::WEB { self.err = Some(crate::web::text(crate::web::Need::Schematic)); return; }
        self.err = None;
        self.note = "Yosys is reading the design ...".into();
        self.started = Some(Instant::now());
        self.job = Some(schem::start(dir.to_path_buf(), tools));
    }

    /// The level name of the saved layout of the graph `g`.
    fn level_of(g: &Graph) -> &'static str { schem_ext::level_name(g.detail) }

    /// The saved-layout key of the graph: the technology map keeps its own box places (`tm-` before the level).
    fn level_key(&self, g: &Graph) -> String { format!("{}{}", if self.opts.techmap { "tm-" } else { "" }, Self::level_of(g)) }

    /// N-03: the synthesis netlist of the project (`build/<top>.json`, written by Run Synthesis).
    pub fn techmap_path(&self) -> PathBuf { self.dir.join("build").join(format!("{}.json", self.top_hint)) }

    /// N-03: loads the technology map (the JSON of the last Run Synthesis) and draws it; the RTL graph is replaced.
    pub fn load_techmap(&mut self) {
        let f = self.techmap_path();
        self.techmap = true;
        self.opts.techmap = true;
        self.focus = None; self.sel = None; self.graph = None; self.nl = None; self.err = None;
        if self.top_hint.is_empty() { self.err = Some("the project has no top module".into()); return; }
        let t = Instant::now();
        let text = match schem_ext::read_json_capped(&f, schem_ext::MAX_JSON_MIB) { Ok(t) => t, Err(_) => { self.err = Some(format!("no synthesis netlist ({}): run Synthesis first (F6)", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())); return; } };
        let docs: Vec<String> = similera_core::fsx::read_dir(&self.dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        match schem::parse_netlist(&text, &docs) {
            Ok(nl) => {
                // older than a design file: the picture may not be the current design
                let made = similera_core::fsx::metadata(&f).and_then(|m| m.modified()).ok();
                let newer = docs.iter().filter(|d| d.ends_with(".sv") || d.ends_with(".v") || d.ends_with(".svh") || d.ends_with(".vh"))
                    .any(|d| similera_core::fsx::metadata(self.dir.join(d)).and_then(|m| m.modified()).ok().zip(made).map_or(false, |(a, b)| a > b));
                self.hier_note = if newer { Some("A design file is newer than this netlist: run Synthesis again to see the current design".into()) } else { None };
                self.keep_hier = false;
                let top = self.top_hint.clone();
                self.load(nl, top, "", "synthesized netlist");
                self.yosys_secs = t.elapsed().as_secs_f32();
            }
            Err(e) => self.err = Some(format!("the synthesis netlist cannot be read: {e}")),
        }
    }

    /// Back to the RTL view (the next Generate draws it).
    pub fn show_rtl(&mut self) {
        self.techmap = false;
        self.opts.techmap = false;
        self.focus = None; self.sel = None; self.graph = None; self.nl = None; self.err = None; self.hier_note = None;
    }

    /// Applies the boxes the user moved: from memory when it is the same module and level, else from the project folder (a corrupt file is ignored and told).
    fn load_saved(&mut self, g: &mut Graph) {
        let level = self.level_key(g);
        if self.positions.module != g.module || self.positions.level != level {
            self.positions = Positions { module: g.module.clone(), level: level.to_string(), pos: Default::default() };
            if !self.dir.as_os_str().is_empty() {
                match schem_ext::load_positions(&self.dir, &g.module, &level) {
                    Ok(p) => self.positions = p,
                    Err(e) => self.note_toast = Some(format!("The saved schematic layout is ignored: {e}")),
                }
            }
        }
        if !self.positions.pos.is_empty() { schem_ext::apply_positions(g, &self.positions); }
    }

    fn save_positions(&mut self) {
        if !self.pos_dirty { return; }
        self.pos_dirty = false;
        if self.dir.as_os_str().is_empty() { return; }
        if let Err(e) = schem_ext::save_positions(&self.dir, &self.positions) { self.note_toast = Some(format!("The schematic layout could not be saved: {e}")); }
    }

    /// Puts every box back where the layout put it and forgets the saved places.
    pub fn reset_layout(&mut self) {
        self.positions.pos.clear();
        self.pos_dirty = true;
        self.save_positions();
        self.rebuild();
        self.note_toast = Some("The schematic layout is back to the automatic one".into());
    }

    /// How many boxes have a place the user chose (this module and level).
    pub fn moved_boxes(&self) -> usize { self.positions.pos.len() }

    /// Moves a box of the shown graph by `d` (graph units); the place is kept for the full graph only (a focus cone is temporary).
    pub fn move_box(&mut self, id: usize, d: Vec2) {
        let focused = self.focus.is_some();
        let g = match self.focus.as_mut() { Some(f) => &mut f.view, None => match self.graph.as_mut() { Some(g) => g, None => return } };
        let Some(n) = g.nodes.get(id) else { return };
        let (x, y) = (n.x + d.x, n.y + d.y);
        schem_ext::move_node(g, id, x, y);
        if !focused {
            let (k, nx, ny) = (schem_ext::node_key(&g.nodes[id]), g.nodes[id].x, g.nodes[id].y);
            self.positions.pos.insert(k, (nx, ny));
            self.pos_dirty = true;
        }
    }

    fn rebuild(&mut self) {
        let Some(nl) = &self.nl else { return };
        if self.opts.sources.is_none() && !self.dir.as_os_str().is_empty() { self.opts.sources = Some(Arc::new(SrcCache::new(&self.dir))); }
        let t = Instant::now();
        match schem::build(nl, &self.module, &self.opts) {
            Ok(mut g) => { self.load_saved(&mut g); self.graph = Some(g); self.focus = None; self.err = None; self.fit = true; self.sel = None; self.pin_net = None; self.frame_sum = 0.0; self.frame_n = 0; self.frame_max = 0.0; }
            Err(e) => { self.err = Some(e); }
        }
        self.build_ms = t.elapsed().as_secs_f32() * 1000.0;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(j) = &self.job else { return };
        match j.rx.try_recv() {
            Ok(Ok(res)) => {
                self.reader = res.reader; self.yosys_secs = res.secs; self.keep_hier = res.keep_hierarchy; self.hier_note = res.hier_note.clone();
                self.top = res.top.clone(); self.module = res.top; self.stack.clear();
                self.nl = Some(res.netlist);
                self.job = None;
                self.note.clear();
                self.rebuild();
                self.apply_pending();
            }
            Ok(Err(e)) => { self.err = Some(e); self.job = None; self.note.clear(); }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(_) => { self.err = Some("the schematic step stopped without a result".into()); self.job = None; }
        }
    }

    fn open_module(&mut self, m: &str) {
        self.stack.push(std::mem::replace(&mut self.module, m.to_string()));
        self.opts.expanded.clear();
        self.opts.expanded_clusters.clear();
        self.rebuild();
    }

    fn up(&mut self) {
        if let Some(m) = self.stack.pop() { self.module = m; self.opts.expanded.clear(); self.opts.expanded_clusters.clear(); self.rebuild(); }
    }

    fn fit_to(&mut self, canvas: Rect) {
        if let Some((gw, gh)) = self.shown().map(|g| (g.width, g.height)) {
            let z = (canvas.width() / gw.max(1.0)).min(canvas.height() / gh.max(1.0)).clamp(0.05, 2.5);
            self.zoom = z;
            self.pan = vec2((canvas.width() - gw * z) / 2.0, (canvas.height() - gh * z) / 2.0);
        }
        self.fit = false;
    }

    /// Brings box `id` of the shown graph to the middle of the canvas (at the current zoom).
    fn center_on(&mut self, canvas: Rect, id: usize) {
        let Some(n) = self.shown().and_then(|g| g.nodes.get(id)) else { return };
        let c = vec2(n.x + n.w / 2.0, n.y + n.h / 2.0);
        self.pan = canvas.size() / 2.0 - c * self.zoom;
    }

    fn svg_style(p: &Palette) -> SvgStyle {
        let h = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        SvgStyle { bg: h(p.editor), fill: h(p.raised), stroke: h(p.dim), text: h(p.text), dim: h(p.dim), accent: h(p.accent), edge: h(p.dim), port: h(p.accent_soft) }
    }

    /// Selects and brings into view the net or box named `name` (a waveform signal name; the hierarchy and bit ranges are matched by their tail).
    /// Leaves focus mode. False when the drawn module has nothing of that name.
    pub fn select_net(&mut self, name: &str) -> bool {
        let Some(full) = &self.graph else { return false };
        let Some(hit) = schem_ext::find_net(full, name) else { return false };
        let pin = hit.edge.map(|e| full.edges[e].name.clone());
        let first = hit.nodes.first().copied();
        self.focus = None;
        self.sel = first;
        self.pin_net = pin;
        self.center_req = first;
        true
    }

    /// GS-18b cross-probe from a schematic drawing: selects and brings into view the box drawn from source line `line` of `file` (a box of that
    /// line, or the block or file box that holds it). Leaves focus mode. False when the drawn module has no such box.
    pub fn select_source(&mut self, file: &str, line: u32) -> bool {
        let Some(full) = &self.graph else { return false };
        let hit = full.nodes.iter().filter(|n| n.file == file && n.line > 0 && n.line <= line && line <= n.end.max(n.line)).min_by_key(|n| n.end.max(n.line) - n.line)
            .or_else(|| full.nodes.iter().find(|n| n.file == file && n.expandable.is_some()))
            .map(|n| n.id);
        let Some(id) = hit else { return false };
        self.focus = None;
        self.sel = Some(id);
        self.pin_net = None;
        self.center_req = Some(id);
        true
    }

    /// The module that is drawn and its netlist (GS-18b: a schematic is seeded from it).
    pub fn drawn_module(&self) -> Option<&schem::Module> { self.nl.as_ref().and_then(|nl| nl.module(&self.module)) }

    /// The name of the module that is drawn ("" before the first Generate).
    pub fn module_name(&self) -> &str { &self.module }

    /// Opens module `m` of the netlist (as Open on an instance), when it is there and not already drawn; a SystemVerilog design names an
    /// elaborated module `m$top.inst` (the first such is opened). False when it is not in the netlist.
    pub fn show_module(&mut self, m: &str) -> bool {
        let is_m = |n: &str| n == m || n.strip_prefix(m).map_or(false, |r| r.starts_with('$'));
        if is_m(&self.module) { return true; }
        let Some(found) = self.nl.as_ref().and_then(|nl| nl.modules.iter().find(|x| is_m(&x.name)).map(|x| x.name.clone())) else { return false };
        self.open_module(&found);
        true
    }

    /// Asks for the selection of a net once the graph exists (the waveform asked before the schematic was made).
    pub fn select_later(&mut self, name: &str) { self.pending_select = Some(name.to_string()); }

    pub fn has_pending_select(&self) -> bool { self.pending_select.is_some() }

    fn apply_pending(&mut self) {
        if let Some(n) = self.pending_select.take() { if !self.select_net(&n) { self.note_toast = Some(format!("`{n}` is not in the drawn module")); } }
    }

    /// The names to show in a waveform for the selected box (none when no box is selected).
    pub fn selected_probe(&self) -> Vec<String> { self.sel.map(|s| self.probe_of(s)).unwrap_or_default() }

    /// The names to show in a waveform for box `id` of the shown graph.
    pub fn probe_of(&self, id: usize) -> Vec<String> { self.shown().map(|g| schem_ext::probe_names(g, id)).unwrap_or_default() }

    /// What a double-click or Enter does with box `id` of the shown graph: opens a file into its blocks, a block into its lines, an instance into its
    /// module, or asks the editor for the source line.
    fn activate(&mut self, id: usize, out: &mut Out) {
        let Some(n) = self.shown().and_then(|g| g.nodes.get(id)).cloned() else { return };
        if let Some(f) = n.expandable { self.opts.expanded.insert(f); self.rebuild(); }
        else if let Some(c) = n.expand_cluster { self.opts.expanded_clusters.insert(c); self.rebuild(); }
        else if let Some(m) = n.descend { self.open_module(&m); }
        else if n.line > 0 { out.jump = Some((n.file, n.line as usize)); }
    }

    /// The tab. `p` is the theme palette. The time of the frame is kept (`frame_times`).
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Out {
        let t = Instant::now();
        let out = self.ui_inner(ui, p);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        self.frame_ms = ms; self.frame_sum += ms; self.frame_n += 1; self.frame_max = self.frame_max.max(ms);
        out
    }

    /// Frame times of the view in ms: (last, mean, slowest, frames) since the graph was last made.
    pub fn frame_times(&self) -> (f32, f32, f32, u32) { (self.frame_ms, if self.frame_n == 0 { 0.0 } else { self.frame_sum / self.frame_n as f32 }, self.frame_max, self.frame_n) }

    fn ui_inner(&mut self, ui: &mut Ui, p: &Palette) -> Out {
        let mut out = Out::default();
        self.poll(ui.ctx());
        if let Some(t) = self.note_toast.take() { out.toast = Some(t); }
        // ---- toolbar
        ui.horizontal_wrapped(|ui| {
            let busy = self.job.is_some();
            // N-03: RTL (Yosys after proc) or the technology map of Run Synthesis
            for (tm, name, tip) in [(false, "RTL", "the design as written: operators, multiplexers and registers grouped by source line"), (true, "Synthesized", "the technology map of the last Run Synthesis: LUTs, flip-flops, carry chains and buffers of the FPGA, grouped by instance")] {
                let r = ui.selectable_label(self.techmap == tm, name).on_hover_text(tip);
                let on = self.techmap == tm; r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
                if r.clicked() && self.techmap != tm && !busy { if tm { self.load_techmap(); } else { self.show_rtl(); } }
            }
            ui.separator();
            if self.techmap {
                if ui.add_enabled(!busy, egui::Button::new("Reload")).on_hover_text("read the netlist of the last Run Synthesis again").clicked() { self.load_techmap(); }
            } else if ui.add_enabled(!busy && self.tools.is_some(), egui::Button::new("Generate")).on_hover_text("Run Yosys on the project's design files and draw the result").clicked() {
                if let Some(t) = self.tools.clone() { let d = self.dir.clone(); self.start(&d, t); }
            }
            if busy { if ui.button("Stop").on_hover_text("stop the Yosys step").clicked() { if let Some(j) = &self.job { j.cancel.store(true, Ordering::Relaxed); } } }
            let before = self.opts.detail;
            egui::ComboBox::from_id_salt("schem_detail").width(110.0).selected_text(match (self.techmap, self.opts.detail) { (_, Detail::Auto) => "Auto", (false, Detail::Modules) => "Modules", (false, Detail::Clusters) => "Clusters", (false, Detail::Lines) => "Lines", (true, Detail::Modules) => "Instances", (true, Detail::Clusters) => "Instance paths", (true, Detail::Lines) => "Primitives" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.opts.detail, Detail::Auto, "Auto");
                if self.techmap {
                    ui.selectable_value(&mut self.opts.detail, Detail::Modules, "Instances (one box per instance of the top module)");
                    ui.selectable_value(&mut self.opts.detail, Detail::Clusters, "Instance paths (one box per instance at any depth)");
                    ui.selectable_value(&mut self.opts.detail, Detail::Lines, "Primitives (one box per LUT, flip-flop, buffer ...)");
                } else {
                    ui.selectable_value(&mut self.opts.detail, Detail::Modules, "Modules (one box per file)");
                    ui.selectable_value(&mut self.opts.detail, Detail::Clusters, "Clusters (one box per always block, case or run of statements)");
                    ui.selectable_value(&mut self.opts.detail, Detail::Lines, "Lines (one box per source line)");
                }
            });
            if self.opts.detail != before { self.opts.expanded.clear(); self.opts.expanded_clusters.clear(); self.rebuild(); }
            if ui.add_enabled(self.graph.is_some(), egui::Button::new("Fit")).on_hover_text("fit the whole graph into the window").clicked() { self.fit = true; }
            // focus mode: the cone of the selected box (or of the edge under the pointer) to `depth` levels
            let has_sel = self.sel.is_some() && self.graph.is_some();
            if ui.add_enabled(has_sel, egui::Button::new("Focus")).on_hover_text("Show only the selected box with what feeds it and what it feeds, to the chosen depth (key F; Esc shows all)").clicked() { let s = self.sel; self.focus_here(s, None); }
            let mut d = self.depth;
            ui.label(RichText::new("depth").color(p.dim));
            if ui.add(egui::DragValue::new(&mut d).range(1..=5).speed(0.05)).on_hover_text("how many edges the cone reaches in and out (1 to 5)").changed() { self.set_depth(d); }
            if self.focus.is_some() && ui.button("Show all").on_hover_text("back to the whole graph (Esc)").clicked() { self.show_all(); }
            let mut all = self.show_all_wires;
            if ui.add_enabled(self.graph.is_some(), egui::Checkbox::new(&mut all, "All wires")).on_hover_text("draw long wires in full; off: two short stubs with the net name at both ends (click a name to go to the other end)").changed() { self.show_all_wires = all; }
            if ui.add_enabled(self.drawn_module().is_some() && !self.techmap, egui::Button::new("New schematic from this")).on_hover_text("GS-18b: make a schematic drawing of the module that is shown: its instances as blocks, one-bit gates, multiplexers and flip-flops as symbols; what it cannot draw is listed on the sheet").clicked() { out.seed = Some(self.module.clone()); }
            if ui.add_enabled(self.graph.is_some() && !self.positions.pos.is_empty(), egui::Button::new("Reset layout")).on_hover_text("put the boxes you moved back where the automatic layout put them").clicked() { self.reset_layout(); }
            if ui.add_enabled(self.graph.is_some(), egui::Button::new("Export SVG...")).on_hover_text("save what the view shows as an SVG picture").clicked() {
                if let Some(g) = self.shown() {
                    if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name("schematic.svg").save_file() {
                        match similera_core::fsx::write(&f, schem::to_svg_view(g, &Self::svg_style(p), &ViewOpts { show_all_wires: self.show_all_wires })) { Ok(_) => out.toast = Some(format!("Saved {}", f.display())), Err(e) => out.toast = Some(format!("Cannot write {}: {e}", f.display())) }
                    }
                }
            }
            let fr = ui.add(egui::TextEdit::singleline(&mut self.find).id(find_id()).desired_width(160.0).hint_text("find a box or net  ( / )"));
            if self.want_find { fr.request_focus(); self.want_find = false; }
            if ui.button("?").on_hover_text("keys and mouse (? or F1)").clicked() { self.help_open = !self.help_open; }
            if !self.stack.is_empty() {
                if ui.button("Up").on_hover_text("back to the module above (Backspace)").clicked() { self.up(); }
                let path: Vec<String> = self.stack.iter().map(|m| schem::short_type(m)).collect();
                ui.label(RichText::new(format!("{} > {}", path.join(" > "), schem::short_type(&self.module))).color(p.dim));
            }
        });
        ui.add_space(2.0);
        // ---- status
        if let Some(e) = self.err.clone() {
            ui.colored_label(p.err, &e);
            if e.contains("more than the limit") { ui.label(RichText::new("Choose the Modules level and open one file at a time (double-click a file's box).").color(p.dim)); }
            else if e.contains("the schematic step failed") || e.contains("yosys") { ui.label(RichText::new("The Yosys output is in the Build Log (Consoles > Build Log, step schem).").color(p.dim)); }
        } else if self.job.is_some() {
            let s = self.started.map_or(0.0, |t| t.elapsed().as_secs_f32());
            ui.label(RichText::new(format!("{} ({s:.1} s; Stop cancels)", self.note)).color(p.dim));
        } else if let Some(g) = self.shown() {
            let s = &g.stats;
            let total = self.graph.as_ref().map_or(0, |f| f.stats.boxes);
            let head = match &self.focus {
                Some(f) => format!("focus on {}, depth {}: {} of {} boxes ({:.1} ms)", f.title, self.depth, s.boxes, total, f.ms),
                None => format!("{} ({:?} level)", schem::short_type(&g.module), g.detail),
            };
            let reader = if self.keep_hier { format!("{} --keep-hierarchy", self.reader) } else { self.reader.to_string() };
            let moved = if self.positions.pos.is_empty() { String::new() } else { format!("; {} box(es) moved by you", self.positions.pos.len()) };
            ui.label(RichText::new(format!(
                "{head}: {} cells in {} boxes, {} ports, {} bus edges ({} long), {} global net(s) as tags; {} layers, {} crossings; {} {:.2} s ({reader}), layout {:.1} ms{moved}; ? shows the keys",
                s.cells, s.boxes, s.ports, s.edges, s.long_edges, s.global_nets, s.layers, s.crossings, if self.techmap { "read" } else { "Yosys" }, self.yosys_secs, s.layout_ms)).size(12.0).color(p.dim));
            if let Some(n) = &self.hier_note { ui.label(RichText::new(n).size(12.0).color(p.warn)); }
        } else {
            ui.label(RichText::new(if self.techmap { "Run Synthesis (F6), then Reload: the technology map is the netlist of the last synthesis." } else { "Press Generate to draw the design (Flow > Show Schematic)." }).color(p.dim));
        }
        // ---- canvas
        let rect = ui.available_rect_before_wrap();
        let detail_h = if self.sel.is_some() { 64.0 } else { 0.0 };
        let canvas = Rect::from_min_max(rect.min, pos2(rect.max.x, (rect.max.y - detail_h).max(rect.min.y + 40.0)));
        let (resp, painter) = ui.allocate_painter(canvas.size(), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Schematic canvas"));
        let painter = painter.with_clip_rect(canvas);
        self.canvas_last = Some(canvas);
        painter.rect_filled(canvas, CornerRadius::ZERO, p.editor);
        if self.graph.is_none() { self.help_window(ui.ctx(), canvas, p); return out; }
        // the canvas takes the keyboard when it is clicked, and when the pointer is over it and nothing else has it (so that Tab and the arrows work without a click)
        let typing = ui.ctx().text_edit_focused();
        if resp.clicked() || resp.drag_started() || (resp.hovered() && !typing && !resp.has_focus()) { resp.request_focus(); }
        // (a canvas that is still tiny is the first, unsized frame of a tab: fit when it has its size)
        if self.fit && canvas.width() > 120.0 && canvas.height() > 80.0 { self.fit_to(canvas); }
        if let Some(id) = self.center_req.take() { self.center_on(canvas, id); }
        // the canvas keeps Tab and the arrows while it has the focus (otherwise egui moves the focus to the next widget)
        if resp.has_focus() || resp.hovered() { ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })); }
        // wheel: zoom around the pointer (Shift+wheel pans sideways); with `wheel_pans` the wheel scrolls and Ctrl+wheel zooms
        if resp.hovered() {
            let (zd, sd, shift, ptr) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers.shift, i.pointer.hover_pos()));
            let zoom_by = |s: &mut State, f: f32| {
                if (f - 1.0).abs() > 1e-4 {
                    let nz = (s.zoom * f).clamp(0.05, 4.0);
                    let c = ptr.map_or(canvas.center(), |q| q) - canvas.min;
                    // keep the point under the pointer fixed
                    s.pan = c - (c - s.pan) * (nz / s.zoom);
                    s.zoom = nz;
                }
            };
            if self.wheel_pans {
                if shift && sd.y != 0.0 { self.pan.x += sd.y; } else if sd.y != 0.0 || sd.x != 0.0 { self.pan += vec2(sd.x, sd.y); }
                zoom_by(self, zd);
            } else if shift && sd.y != 0.0 { self.pan.x += sd.y; }
            else { zoom_by(self, zd * (sd.y * 0.0020).exp()); }
        }
        // a drag on a box moves it, a drag on the background pans (the minimap takes its own drags)
        let press = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.drag_node = None;
            let in_mm = self.mm_rect.map_or(false, |r| press.map_or(false, |q| r.contains(q)));
            if let (false, Some(pp)) = (in_mm, press) {
                let (z0, o0) = (self.zoom, canvas.min.to_vec2() + self.pan);
                self.drag_node = self.shown().and_then(|g| g.nodes.iter().rev().find(|n| Rect::from_min_size(pos2(n.x * z0 + o0.x, n.y * z0 + o0.y), vec2(n.w * z0, n.h * z0)).contains(pp)).map(|n| n.id));
                if let Some(id) = self.drag_node { self.sel = Some(id); }
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            match self.drag_node { Some(id) => { let d = resp.drag_delta() / self.zoom; self.move_box(id, d); } None => self.pan += resp.drag_delta() }
        }
        if resp.drag_stopped() && self.drag_node.take().is_some() { self.save_positions(); }
        // ---- keys on the canvas (not while a text box has the keyboard)
        let kb_ok = !ui.ctx().text_edit_focused() && (resp.hovered() || resp.has_focus());
        // Tab and the arrows belong to the canvas while it has the focus: without this egui moves the keyboard focus to the next or previous widget
        // with the same Tab press (Shift+Tab: the previous one), and the box selection and the widget focus then walk independently
        if resp.has_focus() { ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false })); }
        let keys = if kb_ok { ui.input(|i| {
            let k = |key: egui::Key| i.key_pressed(key);
            let plain = !i.modifiers.any();
            // the direction of Tab: Shift of the key event itself, or the Shift state of the window (an event whose modifiers arrive in another
            // frame than the key must still count as Shift+Tab: the real window moved forward on Shift+Tab where the headless test did not)
            let tab_dir = i.events.iter().find_map(|e| match e {
                egui::Event::Key { key: egui::Key::Tab, pressed: true, modifiers, .. } => Some(if modifiers.shift || i.modifiers.shift { -1 } else { 1 }),
                _ => None,
            }).unwrap_or(0);
            Keys {
                pan: vec2((k(egui::Key::ArrowLeft) as i32 - k(egui::Key::ArrowRight) as i32) as f32, (k(egui::Key::ArrowUp) as i32 - k(egui::Key::ArrowDown) as i32) as f32) * 80.0 * (plain || i.modifiers.shift) as i32 as f32,
                zoom: if plain && (k(egui::Key::Plus) || k(egui::Key::Equals)) { 1.2 } else if plain && k(egui::Key::Minus) { 1.0 / 1.2 } else { 1.0 },
                tab: tab_dir,
                enter: plain && k(egui::Key::Enter), back: plain && k(egui::Key::Backspace),
                focus: plain && k(egui::Key::F), esc: k(egui::Key::Escape),
                find: (plain && k(egui::Key::Slash)) || (i.modifiers.command && k(egui::Key::F)),
                help: k(egui::Key::F1) || (i.modifiers.shift && k(egui::Key::Slash)) || k(egui::Key::Questionmark),
            }
        }) } else { Keys::default() };
        if keys.pan != Vec2::ZERO { self.pan += keys.pan; }
        if keys.zoom != 1.0 {
            let nz = (self.zoom * keys.zoom).clamp(0.05, 4.0);
            let c = canvas.size() / 2.0;
            self.pan = c - (c - self.pan) * (nz / self.zoom);
            self.zoom = nz;
        }
        let z = self.zoom;
        let o = canvas.min.to_vec2() + self.pan;
        let tr = |x: f32, y: f32| pos2(x * z + o.x, y * z + o.y);
        let g = self.shown().unwrap();
        let ptr = resp.hover_pos();
        let mut hover_node: Option<usize> = None;
        let mut hover_edge: Option<usize> = None;
        let node_at = |pp: Pos2| -> Option<usize> { g.nodes.iter().find(|n| Rect::from_min_size(tr(n.x, n.y), vec2(n.w * z, n.h * z)).contains(pp)).map(|n| n.id) };
        // a click carries its own pointer position: use it (the hover of the frame can be one frame behind a fast click)
        let click_node = resp.interact_pointer_pos().filter(|pp| canvas.contains(*pp)).and_then(|pp| node_at(pp));
        let find = self.find.trim().to_lowercase();
        let found = |n: &schem::Node| !find.is_empty() && (n.label.to_lowercase().contains(&find) || n.sub.iter().any(|s| s.to_lowercase().contains(&find)) || n.tags.iter().any(|t| t.to_lowercase().contains(&find)));
        let pinned = self.pin_net.clone();
        // lit for a reason other than the pointer: the selected box, the pinned net, the find text
        let hot_static = |ei: usize| -> bool {
            let e = &g.edges[ei];
            self.sel.map_or(false, |s| e.from == s || e.to == s) || pinned.as_deref().map_or(false, |n| !n.is_empty() && e.name == n) || (!find.is_empty() && e.name.to_lowercase().contains(&find))
        };
        // a long wire is drawn whole when lit, when all wires are asked for, and while the pointer is on it (so that it does not flicker)
        let whole = |ei: usize| -> bool { let e = &g.edges[ei]; !e.long || self.show_all_wires || hot_static(ei) || self.hover_prev.1 == Some(ei) };
        if let Some(pp) = ptr {
            if canvas.contains(pp) && !self.mm_rect.map_or(false, |r| r.contains(pp)) {
                hover_node = node_at(pp);
                if hover_node.is_none() {
                    let gp = (pp - o) / z;
                    'e: for (ei, e) in g.edges.iter().enumerate() {
                        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                        for q in &e.pts { x0 = x0.min(q.0); y0 = y0.min(q.1); x1 = x1.max(q.0); y1 = y1.max(q.1); }
                        let m = 6.0 / z;
                        if gp.x < x0 - m || gp.x > x1 + m || gp.y < y0 - m || gp.y > y1 + m { continue; }
                        let polys: Vec<Vec<(f32, f32)>> = if whole(ei) { vec![e.pts.clone()] } else { let (a, b) = schem::stub_pts(&e.pts, STUB_LEN); vec![a, b] };
                        for pl in polys { for w in pl.windows(2) { if dist_seg(pp, tr(w[0].0, w[0].1), tr(w[1].0, w[1].1)) < 4.0 { hover_edge = Some(ei); break 'e; } } }
                    }
                }
            }
        }
        if hover_node.is_some() || hover_edge.is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        let net_hot = hover_edge.map(|ei| g.edges[ei].name.clone()).or_else(|| pinned.clone());
        let edge_hot = |ei: usize| -> bool {
            let e = &g.edges[ei];
            hover_edge == Some(ei) || net_hot.as_deref().map_or(false, |n| !n.is_empty() && e.name == n) || hover_node.map_or(false, |h| e.from == h || e.to == h) || hot_static(ei)
        };
        let any_hot = hover_node.is_some() || hover_edge.is_some() || self.sel.is_some() || !find.is_empty() || pinned.is_some();
        // ---- edges
        let edge_col = p.dim;
        let on_screen = |a: Pos2, b: Pos2| Rect::from_two_pos(a, b).intersects(canvas);
        let text_ok = z >= 0.3;
        // the name chips at the ends of long wires: (rect, edge, true when the chip is at the sink end)
        let mut chips: Vec<(Rect, usize, bool)> = vec![];
        for (ei, e) in g.edges.iter().enumerate() {
            let hot = edge_hot(ei);
            let col = if hot { p.accent } else if any_hot { alpha(edge_col, 70) } else { edge_col };
            let w = (if e.bits > 1 { 2.4 } else { 1.3 } * z.sqrt()).clamp(0.8, 4.0) * if hot { 1.35 } else { 1.0 };
            let stubbed = e.long && !whole(ei) && hover_edge != Some(ei);
            let arrow = |painter: &egui::Painter, pts: &[Pos2]| {
                if pts.len() < 2 { return; }
                let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
                let d = (b - a).normalized();
                if d.length() > 0.5 && on_screen(a, b) {
                    let n = vec2(-d.y, d.x) * (3.2 * z.sqrt().max(0.7));
                    let base = b - d * (6.5 * z.sqrt().max(0.7));
                    painter.add(Shape::convex_polygon(vec![b, base + n, base - n], col, Stroke::NONE));
                }
            };
            if stubbed {
                let (head, tail) = schem::stub_pts(&e.pts, STUB_LEN);
                let (hp, tp): (Vec<Pos2>, Vec<Pos2>) = (head.iter().map(|q| tr(q.0, q.1)).collect(), tail.iter().map(|q| tr(q.0, q.1)).collect());
                let bb = hp.iter().chain(tp.iter()).fold(Rect::NOTHING, |r, q| r.union(Rect::from_min_max(*q, *q)));
                if !bb.expand(120.0).intersects(canvas) { continue; }
                painter.add(Shape::line(hp.clone(), Stroke::new(w, col)));
                painter.add(Shape::line(tp.clone(), Stroke::new(w, col)));
                arrow(&painter, &tp);
                if z >= 0.15 && hp.len() >= 2 && tp.len() >= 2 {
                    let name = if e.name.is_empty() { "net".to_string() } else { e.name.clone() };
                    let txt_col = if hot { p.text } else { alpha(p.text, if any_hot { 120 } else { 255 }) };
                    for (is_sink, at, text) in [(false, *hp.last().unwrap(), format!("{name} >")), (true, tp[0], format!("> {name}"))] {
                        let gl = painter.layout_no_wrap(text, FontId::proportional((10.5 * z).clamp(8.0, 14.0)), txt_col);
                        let sz = gl.size() + vec2(8.0, 4.0);
                        let r = if is_sink { Rect::from_min_size(pos2(at.x - 3.0 - sz.x, at.y - sz.y / 2.0), sz) } else { Rect::from_min_size(pos2(at.x + 3.0, at.y - sz.y / 2.0), sz) };
                        painter.rect_filled(r, CornerRadius::same(6), alpha(p.accent, if hot { 110 } else { 60 }));
                        painter.galley(r.min + vec2(4.0, 2.0), gl, txt_col);
                        chips.push((r, ei, is_sink));
                    }
                }
                continue;
            }
            let pts: Vec<Pos2> = e.pts.iter().map(|q| tr(q.0, q.1)).collect();
            if pts.len() < 2 { continue; }
            let bb = pts.iter().fold(Rect::NOTHING, |r, q| r.union(Rect::from_min_max(*q, *q)));
            if !bb.intersects(canvas) { continue; }
            painter.add(Shape::line(pts.clone(), Stroke::new(w, col)));
            // arrowhead at the sink
            let ends: Vec<Pos2> = if e.rev { vec![pts[1], pts[0]] } else { pts[pts.len() - 2..].to_vec() };
            arrow(&painter, &ends);
            // width badge on the longest horizontal piece
            if e.bits > 1 && z >= 0.45 {
                let mut best = (0.0f32, pos2(0.0, 0.0));
                for w2 in e.pts.windows(2) { let l = (w2[1].0 - w2[0].0).abs(); if (w2[1].1 - w2[0].1).abs() < 0.5 && l > best.0 { best = (l, pos2((w2[0].0 + w2[1].0) / 2.0, w2[0].1)); } }
                if best.0 > 20.0 { painter.text(tr(best.1.x, best.1.y) + vec2(0.0, -2.0), Align2::CENTER_BOTTOM, format!("{}", e.bits), FontId::proportional((10.0 * z).clamp(8.0, 13.0)), if hot { p.accent } else { p.dim }); }
            }
        }
        // ---- nodes
        let fs = |s: f32| FontId::proportional((s * z).clamp(5.0, 20.0));
        for n in &g.nodes {
            let r = Rect::from_min_size(tr(n.x, n.y), vec2(n.w * z, n.h * z));
            if !r.intersects(canvas) { continue; }
            let hot = hover_node == Some(n.id) || self.sel == Some(n.id);
            let hit = found(n);
            let dim = any_hot && !hot && !hit && !g.edges.iter().enumerate().any(|(ei, e)| (e.from == n.id || e.to == n.id) && edge_hot(ei));
            let fill = match n.kind { NodeKind::PortIn | NodeKind::PortOut => p.accent_soft, _ => p.raised };
            let stroke_col = if hit { p.warn } else if hot { p.accent } else { p.dim };
            let sw = if hot || hit { 2.2 } else { 1.3 };
            let (fill, stroke_col, txt, sub) = if dim { (alpha(fill, 110), alpha(stroke_col, 110), alpha(p.text, 120), alpha(p.dim, 120)) } else { (fill, stroke_col, p.text, p.dim) };
            let st = Stroke::new(sw, stroke_col);
            match &n.kind {
                NodeKind::PortIn | NodeKind::PortOut => {
                    let k = (10.0 * z).min(r.width() / 2.0);
                    let pts = if n.kind == NodeKind::PortIn { vec![r.left_top(), pos2(r.right() - k, r.top()), pos2(r.right(), r.center().y), pos2(r.right() - k, r.bottom()), r.left_bottom()] }
                              else { vec![pos2(r.left() + k, r.top()), r.right_top(), r.right_bottom(), pos2(r.left() + k, r.bottom()), pos2(r.left(), r.center().y)] };
                    painter.add(Shape::convex_polygon(pts, fill, st));
                    if text_ok { painter.text(r.center(), Align2::CENTER_CENTER, &n.label, fs(12.0), txt); }
                }
                NodeKind::Mux => {
                    painter.add(Shape::convex_polygon(vec![r.left_top(), pos2(r.right(), r.top() + 10.0 * z), pos2(r.right(), r.bottom() - 10.0 * z), r.left_bottom()], fill, st));
                    if text_ok { painter.text(r.center(), Align2::CENTER_CENTER, "mux", fs(12.0), txt); painter.text(pos2(r.center().x, r.bottom() + 1.0), Align2::CENTER_TOP, &n.label, fs(10.0), sub); }
                }
                _ => {
                    let round = matches!(n.kind, NodeKind::Group | NodeKind::Instance(_));
                    painter.rect_filled(r, CornerRadius::same(if round { (8.0 * z) as u8 } else { (3.0 * z) as u8 }), fill);
                    painter.rect_stroke(r, CornerRadius::same(if round { (8.0 * z) as u8 } else { (3.0 * z) as u8 }), st, StrokeKind::Inside);
                    let sym = match &n.kind { NodeKind::Gate(s) => Some(s.clone()), NodeKind::Reg => Some("reg".to_string()), NodeKind::Mem => Some("mem".to_string()), _ => None };
                    if text_ok {
                        if let Some(sy) = sym {
                            painter.text(r.center(), Align2::CENTER_CENTER, sy, FontId::proportional((15.0 * z).clamp(6.0, 22.0)), txt);
                            painter.text(pos2(r.center().x, r.bottom() + 1.0), Align2::CENTER_TOP, &n.label, fs(10.0), sub);
                        } else {
                            painter.text(r.min + vec2(10.0 * z, 5.0 * z), Align2::LEFT_TOP, &n.label, fs(12.5), txt);
                            for (i, l) in n.sub.iter().enumerate() { painter.text(r.min + vec2(10.0 * z, (22.0 + 15.0 * i as f32) * z), Align2::LEFT_TOP, l, fs(11.0), sub); }
                        }
                    }
                    if n.has_reg || n.kind == NodeKind::Reg { let c = pos2(r.left(), r.bottom() - 10.0 * z); painter.add(Shape::convex_polygon(vec![c + vec2(0.0, -5.0 * z), c + vec2(8.0 * z, 0.0), c + vec2(0.0, 5.0 * z)], stroke_col, Stroke::NONE)); }
                    if text_ok && z >= 0.5 && !n.tags.is_empty() {
                        let mut tx = r.left() + 8.0 * z;
                        for t in &n.tags {
                            let wv = (t.chars().count() as f32 * 6.2 + 10.0) * z;
                            if tx + wv > r.right() { break; }
                            let tr_ = Rect::from_min_size(pos2(tx, r.bottom() - 19.0 * z), vec2(wv, 14.0 * z));
                            painter.rect_filled(tr_, CornerRadius::same((7.0 * z) as u8), alpha(p.accent, 60));
                            painter.text(tr_.center(), Align2::CENTER_CENTER, t, fs(10.0), txt);
                            tx += wv + 4.0 * z;
                        }
                    }
                }
            }
        }
        // ---- the pointer over a chip: pointing hand
        let chip_at = |pp: Pos2| chips.iter().find(|c| c.0.contains(pp)).map(|c| (c.1, c.2));
        if let Some(pp) = ptr { if chip_at(pp).is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } }
        // ---- tooltip of an edge
        if let (Some(ei), Some(pp)) = (hover_edge, ptr) {
            let e = &g.edges[ei];
            let (a, b) = (&g.nodes[e.from].label, &g.nodes[e.to].label);
            egui::Area::new(egui::Id::new("schem_tip")).order(egui::Order::Tooltip).fixed_pos(pp + vec2(14.0, 14.0)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| { ui.label(format!("{}  ({} bit{})", if e.name.is_empty() { "net" } else { &e.name }, e.bits, if e.bits == 1 { "" } else { "s" })); ui.label(RichText::new(format!("{a}  ->  {b}")).color(p.dim)); });
            });
        }
        // ---- the minimap: the whole graph in a corner, the view as a rectangle; a click or a drag moves the view
        let (gw, gh) = (g.width.max(1.0), g.height.max(1.0));
        let ms = (170.0 / gw).min(110.0 / gh);
        let mm = Rect::from_min_size(pos2(canvas.right() - gw * ms - 10.0, canvas.bottom() - gh * ms - 10.0), vec2(gw * ms, gh * ms));
        let mm_resp = ui.interact(mm.expand(2.0), ui.id().with("schem_minimap"), Sense::click_and_drag());
        mm_resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Schematic minimap: click or drag to move the view"));
        painter.rect_filled(mm.expand(3.0), CornerRadius::same(4), alpha(p.panel, 235));
        painter.rect_stroke(mm.expand(3.0), CornerRadius::same(4), Stroke::new(1.0, p.dim), StrokeKind::Inside);
        for n in &g.nodes { painter.rect_filled(Rect::from_min_size(mm.min + vec2(n.x, n.y) * ms, vec2((n.w * ms).max(1.5), (n.h * ms).max(1.5))), CornerRadius::ZERO, if self.sel == Some(n.id) { p.accent } else { p.dim }); }
        let view_in_graph = Rect::from_min_max(pos2(-self.pan.x / z, -self.pan.y / z), pos2((canvas.width() - self.pan.x) / z, (canvas.height() - self.pan.y) / z));
        let vr = Rect::from_min_max(mm.min + view_in_graph.min.to_vec2() * ms, mm.min + view_in_graph.max.to_vec2() * ms).intersect(mm.expand(3.0));
        painter.rect_stroke(vr, CornerRadius::ZERO, Stroke::new(1.5, p.accent), StrokeKind::Inside);
        self.mm_rect = Some(mm.expand(3.0));
        self.chips = chips.clone();
        let mut mm_pan: Option<Vec2> = None;
        if mm_resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if mm_resp.clicked() || mm_resp.dragged() {
            if let Some(q) = mm_resp.interact_pointer_pos() { let gp = (q - mm.min) / ms; mm_pan = Some(canvas.size() / 2.0 - gp * z); }
        }
        // ---- clicks: the name chip of a long wire, double-click, click, the right-click target
        let chip_hit = resp.clicked().then(|| resp.interact_pointer_pos().and_then(|pp| chip_at(pp))).flatten();
        let mut act: Option<usize> = None;
        let mut chip_go: Option<(usize, bool)> = None;
        if resp.secondary_clicked() { self.ctx_target = (click_node.or(hover_node), hover_edge); }
        let dbl = resp.double_clicked();
        if dbl { act = click_node.or(hover_node); ui.ctx().request_repaint(); }
        else if let Some(c) = chip_hit { chip_go = Some(c); }
        // (a focused widget also "clicks" on Enter and Space: only a click with a pointer selects)
        else if resp.clicked() && resp.interact_pointer_pos().is_some() { self.sel = click_node.or(hover_node); if self.sel.is_none() { self.pin_net = None; } ui.ctx().request_repaint(); }
        // ---- the state changes that need `&mut self`
        if let Some(d) = mm_pan { self.pan = d; }
        if let Some(id) = act { self.activate(id, &mut out); }
        if let Some((ei, sink_end)) = chip_go {
            if let Some(e) = self.shown().and_then(|g| g.edges.get(ei)).cloned() {
                // the chip at the sink end leads back to the source and the other way round
                let target = if sink_end { e.from } else { e.to };
                self.sel = Some(target);
                self.pin_net = Some(e.name.clone());
                self.center_req = Some(target);
                ui.ctx().request_repaint();
            }
        }
        if keys.focus {
            let s = self.sel.or(click_node).or(hover_node);
            self.focus_here(s, if s.is_none() { hover_edge } else { None });
            ui.ctx().request_repaint();
        }
        if keys.esc {
            if self.help_open { self.help_open = false; }
            else if self.focus.is_some() { self.show_all(); }
            else if self.pin_net.is_some() { self.pin_net = None; }
            ui.ctx().request_repaint();
        }
        if keys.tab != 0 {
            if let Some(g) = self.shown() {
                let order = schem_ext::layout_order(g);
                if !order.is_empty() {
                    let cur = self.sel.and_then(|s| order.iter().position(|&x| x == s));
                    let next = match cur { None => if keys.tab > 0 { 0 } else { order.len() - 1 }, Some(i) => (i as i32 + keys.tab).rem_euclid(order.len() as i32) as usize };
                    let id = order[next];
                    let n = &g.nodes[id];
                    let r = Rect::from_min_size(pos2(n.x * self.zoom + o.x, n.y * self.zoom + o.y), vec2(n.w * self.zoom, n.h * self.zoom));
                    self.sel = Some(id);
                    if !canvas.shrink(10.0).contains_rect(r) { self.center_req = Some(id); }
                }
            }
            ui.ctx().request_repaint();
        }
        if keys.enter { if let Some(s) = self.sel { self.activate(s, &mut out); } ui.ctx().request_repaint(); }
        if keys.back && !self.stack.is_empty() { self.up(); ui.ctx().request_repaint(); }
        if keys.find { self.want_find = true; ui.ctx().request_repaint(); }
        if keys.help { self.help_open = !self.help_open; ui.ctx().request_repaint(); }
        // the pointer moved over another box or edge: the highlight needs a new frame
        if hover_node != self.hover_prev.0 || hover_edge != self.hover_prev.1 { self.hover_prev = (hover_node, hover_edge); ui.ctx().request_repaint(); }
        // ---- the right-click menu of a box or a wire
        let target = self.ctx_target;
        let mut menu: Option<&'static str> = None;
        resp.context_menu(|ui| {
            let (bn, be) = target;
            let sel_box = bn;
            if ui.add_enabled(bn.is_some() || be.is_some(), egui::Button::new("Focus here")).on_hover_text("only this box or wire with what feeds it and what it feeds").clicked() { menu = Some("focus"); ui.close(); }
            if ui.add_enabled(sel_box.map_or(false, |b| self.shown().map_or(false, |g| g.nodes.get(b).map_or(false, |n| n.line > 0))), egui::Button::new("Go to source")).clicked() { menu = Some("source"); ui.close(); }
            if ui.add_enabled(sel_box.map_or(false, |b| self.shown().map_or(false, |g| g.nodes.get(b).map_or(false, |n| n.expandable.is_some() || n.expand_cluster.is_some() || n.descend.is_some()))), egui::Button::new("Open")).on_hover_text("a file into its blocks, a block into its lines, an instance into its module").clicked() { menu = Some("open"); ui.close(); }
            if ui.add_enabled(bn.is_some() || be.is_some(), egui::Button::new("Show in waveform")).on_hover_text("add the signals of this box or wire to the waveform (needs a simulation)").clicked() { menu = Some("probe"); ui.close(); }
            if ui.button("Show all wires").clicked() { menu = Some("wires"); ui.close(); }
        });
        match menu {
            Some("focus") => self.focus_here(target.0, if target.0.is_none() { target.1 } else { None }),
            Some("source") => { if let Some(n) = target.0.and_then(|b| self.shown().and_then(|g| g.nodes.get(b))) { out.jump = Some((n.file.clone(), n.line as usize)); } }
            Some("open") => { if let Some(b) = target.0 { self.activate(b, &mut out); } }
            Some("probe") => { out.probe = Some(self.probe_names_of(target)); }
            Some("wires") => self.show_all_wires = !self.show_all_wires,
            _ => {}
        }
        // ---- details strip
        if let Some(sid) = self.sel {
            if let Some(g) = self.shown() {
                if let Some(n) = g.nodes.get(sid) {
                    let strip = Rect::from_min_max(pos2(rect.min.x, canvas.max.y), rect.max);
                    let ins: Vec<String> = g.edges.iter().filter(|e| e.to == sid).map(|e| format!("{}[{}]", if e.name.is_empty() { "?" } else { &e.name }, e.bits)).collect();
                    let outs: Vec<String> = g.edges.iter().filter(|e| e.from == sid).map(|e| format!("{}[{}]", if e.name.is_empty() { "?" } else { &e.name }, e.bits)).collect();
                    let n = n.clone();
                    ui.scope_builder(egui::UiBuilder::new().max_rect(strip), |ui| {
                        egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&n.label).strong());
                                let kind = match &n.kind { NodeKind::Group => format!("{} cell(s)", n.cells), NodeKind::Gate(s) => format!("gate {s}"), NodeKind::Mux => "multiplexer".into(), NodeKind::Reg => "register".into(), NodeKind::Mem => "memory".into(), NodeKind::Instance(t) => format!("instance of {t}"), NodeKind::PortIn => "input port".into(), NodeKind::PortOut => "output port".into() };
                                ui.label(RichText::new(kind).color(p.dim));
                                if !n.sub.is_empty() { ui.label(RichText::new(n.sub.join("; ")).color(p.dim)); }
                                if n.line > 0 && ui.button(format!("Go to source ({}:{})", n.file, n.line)).clicked() { out.jump = Some((n.file.clone(), n.line as usize)); }
                                if let Some(f) = &n.expandable { if ui.button("Show clusters").on_hover_text("open this file into its blocks").clicked() { self.opts.expanded.insert(f.clone()); self.rebuild(); } }
                                if let Some(c) = &n.expand_cluster { if ui.button("Show lines").on_hover_text("open this block into its source lines").clicked() { self.opts.expanded_clusters.insert(c.clone()); self.rebuild(); } }
                                if ui.button("Focus").on_hover_text("only this box with what feeds it and what it feeds (key F)").clicked() { self.focus_here(Some(sid), None); }
                                if ui.button("Show in waveform").on_hover_text("add the signals of this box to the waveform (needs a simulation)").clicked() { out.probe = Some(self.probe_of(sid)); }
                                if let Some(m) = &n.descend { if ui.button(format!("Open {m}")).clicked() { self.open_module(m); } }
                                if n.line > 0 && self.drawn.iter().any(|f| *f == n.file) && ui.button("Show in drawing").on_hover_text("select this part in the schematic drawing that generated this Verilog").clicked() {
                                    out.drawing = Some((n.file.clone(), n.line, n.label.clone()));
                                }
                            });
                            ui.label(RichText::new(format!("in: {}    out: {}", if ins.is_empty() { "-".into() } else { ins.join(", ") }, if outs.is_empty() { "-".into() } else { outs.join(", ") })).size(12.0).color(p.dim));
                        });
                    });
                }
            }
        }
        self.help_window(ui.ctx(), canvas, p);
        out
    }

    /// The names a right-click on a box or a wire stands for.
    fn probe_names_of(&self, target: (Option<usize>, Option<usize>)) -> Vec<String> {
        match (target.0, target.1, self.shown()) {
            (Some(b), _, Some(_)) => self.probe_of(b),
            (None, Some(e), Some(g)) => g.edges.get(e).map(|e| vec![schem_ext::net_base(&e.name).to_string()]).unwrap_or_default().into_iter().filter(|s| !s.is_empty()).collect(),
            _ => vec![],
        }
    }

    /// The keys window (bounded to the canvas; Esc closes it).
    fn help_window(&mut self, ctx: &egui::Context, canvas: Rect, p: &Palette) {
        if !self.help_open { return; }
        let mut open = true;
        egui::Window::new("Schematic: keys and mouse").id(egui::Id::new("schem_help")).open(&mut open).constrain_to(canvas.shrink(6.0)).default_pos(canvas.min + vec2(20.0, 20.0)).resizable(false).collapsible(false).show(ctx, |ui| {
            egui::Grid::new("schem_help_grid").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                for (k, v) in HELP { ui.label(RichText::new(*k).strong().color(p.accent)); ui.label(*v); ui.end_row(); }
            });
        });
        if !open { self.help_open = false; }
    }
}

/// The keys of a frame that the canvas reacts to.
struct Keys { pan: Vec2, zoom: f32, tab: i32, enter: bool, back: bool, focus: bool, esc: bool, find: bool, help: bool }

impl Default for Keys {
    /// No key: a zoom factor of 1 (a zero factor would collapse the view).
    fn default() -> Keys { Keys { pan: Vec2::ZERO, zoom: 1.0, tab: 0, enter: false, back: false, focus: false, esc: false, find: false, help: false } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    /// `fg` (premultiplied, as egui stores it) painted over the opaque `bg`.
    fn over(fg: Color32, bg: Color32) -> Color32 {
        let k = |f: u8, b: u8| (f as u32 + b as u32 * (255 - fg.a() as u32) / 255).min(255) as u8;
        Color32::from_rgb(k(fg.r(), bg.r()), k(fg.g(), bg.g()), k(fg.b(), bg.b()))
    }

    /// Contrast rules of the app (THEMES.md): text 4.5:1, graphics 3:1, for every built-in theme and the colours this view really uses.
    #[test]
    fn colours_of_every_builtin_theme_pass_the_contrast_rules() {
        let mut rows = vec![];
        for (id, _) in theme::BUILTIN {
            let p = theme::builtin_palette(id);
            let c = |a: Color32, b: Color32| theme::contrast(a, b);
            let chip_bg = over(alpha(p.accent, 60), p.editor);
            let chip_hot = over(alpha(p.accent, 110), p.editor);
            let mm_bg = over(alpha(p.panel, 235), p.editor);
            let checks = [
                ("edge/box outline (dim) on the canvas", c(p.dim, p.editor), 3.0),
                ("net highlight (accent) on the canvas", c(p.accent, p.editor), 3.0),
                ("find hit (warn) on the canvas", c(p.warn, p.editor), 3.0),
                ("box title (text) on the box (raised)", c(p.text, p.raised), 4.5),
                ("box sub text (dim) on the box (raised)", c(p.dim, p.raised), 4.5),
                ("port name (text) on the port (accent_soft over the canvas)", c(p.text, over(p.accent_soft, p.editor)), 4.5),
                ("width badge (dim) on the canvas", c(p.dim, p.editor), 3.0),
                ("net name chip (text) on the chip (accent 60 over the canvas)", c(p.text, chip_bg), 4.5),
                ("net name chip of a lit wire (text) on the chip (accent 110)", c(p.text, chip_hot), 4.5),
                ("minimap box (dim) on the minimap", c(p.dim, mm_bg), 3.0),
                ("minimap view rectangle (accent) on the minimap", c(p.accent, mm_bg), 3.0),
                ("minimap frame (dim) on the canvas", c(p.dim, p.editor), 3.0),
                ("key window key (accent) on the window", c(p.accent, p.window), 3.0),
            ];
            for (what, v, need) in checks { rows.push(format!("{id:15} {what:62} {v:5.2} (need {need})")); assert!(v >= need, "{id}: {what}: {v:.2} < {need}"); }
        }
        eprintln!("{}", rows.join("\n"));
    }

    const MINI: &str = include_str!("../../core/tests/fixtures/schem/mini-cpu.json");

    fn docs() -> Vec<String> { ["mini_alu.sv", "mini_board_top.sv", "mini_ce_gen.sv", "mini_cpu.sv", "mini_ctrl.sv", "mini_debounce.sv", "mini_ram.sv", "mini_rom.sv", "mini_sync.sv"].iter().map(|s| s.to_string()).collect() }

    fn loaded(detail: Detail) -> State {
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        let mut st = State::new();
        st.opts.split_instances = false;
        st.load(nl, "mini_board_top".into(), "", "read_slang");
        st.set_detail(detail);
        st
    }

    fn tmp(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("similera-schem-ui-{tag}-{}", std::process::id())); let _ = similera_core::fsx::remove_dir_all(&d); similera_core::fsx::create_dir_all(&d).unwrap(); d }

    #[test]
    fn focus_shows_a_cone_that_grows_with_the_depth_and_show_all_comes_back() {
        let mut st = loaded(Detail::Clusters);
        let all = st.shown().unwrap().stats.boxes;
        assert!(all > 10 && !st.is_focused());
        assert!(st.focus_label("mini_ctrl.sv"), "a box of the controller exists");
        let d2 = st.shown().unwrap().stats.boxes;
        assert!(st.is_focused() && d2 < all && d2 >= 2, "depth 2: {d2} of {all}");
        st.set_depth(1);
        let d1 = st.shown().unwrap().stats.boxes;
        st.set_depth(5);
        let d5 = st.shown().unwrap().stats.boxes;
        assert!(d1 <= d2 && d2 <= d5, "{d1} <= {d2} <= {d5}");
        assert_eq!(st.depth(), 5);
        st.set_depth(9);
        assert_eq!(st.depth(), 5, "clamped to 1..5");
        // the selection follows the box into the cone and back
        let sel = st.sel.expect("the focused box is selected");
        let label = st.shown().unwrap().nodes[sel].label.clone();
        st.show_all();
        assert!(!st.is_focused());
        assert_eq!(st.shown().unwrap().nodes[st.sel.unwrap()].label, label, "the same box is still selected in the whole graph");
        // a new graph (another level) leaves focus mode
        assert!(st.focus_label("mini_ctrl.sv") && st.is_focused());
        st.set_detail(Detail::Lines);
        assert!(!st.is_focused());
    }

    struct Rig { ctx: egui::Context, st: State, p: Palette, t: f64 }

    impl Rig {
        fn new(st: State) -> Rig { Rig { ctx: egui::Context::default(), st, p: theme::palette_by_id("dark"), t: 0.0 } }
        fn frame(&mut self, events: Vec<egui::Event>) -> Out {
            self.t += 0.05;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)));
            raw.time = Some(self.t);
            raw.focused = true;
            raw.events = events;
            let (st, p) = (&mut self.st, &self.p);
            let mut out = Out::default();
            let _ = self.ctx.run_ui(raw, |ui| { out = st.ui(ui, p); });
            out
        }
        /// Presses and releases a key; what the view asked for in either frame is returned.
        fn key_with(&mut self, k: egui::Key, m: egui::Modifiers) -> Out {
            let mut all = Out::default();
            for pressed in [true, false] {
                // egui 0.38 takes the modifiers from `ModifiersChanged` events
                let mut ev = vec![];
                if pressed { ev.push(egui::Event::ModifiersChanged(m)); }
                ev.push(egui::Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: m });
                if !pressed { ev.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE)); }
                let o = self.frame(ev);
                if o.jump.is_some() { all.jump = o.jump; }
                if o.probe.is_some() { all.probe = o.probe; }
                if o.toast.is_some() { all.toast = o.toast; }
            }
            all
        }
        fn key(&mut self, k: egui::Key) -> Out { self.key_with(k, egui::Modifiers::NONE) }
        fn hover(&mut self, p: Pos2) { self.frame(vec![egui::Event::PointerMoved(p)]); self.frame(vec![]); }
        fn click(&mut self, p: Pos2) { self.click_with(p, egui::PointerButton::Primary); }
        fn click_with(&mut self, p: Pos2, b: egui::PointerButton) {
            self.hover(p);
            for pressed in [true, false] { self.frame(vec![egui::Event::PointerButton { pos: p, button: b, pressed, modifiers: egui::Modifiers::NONE }]); }
            self.frame(vec![]);
        }
        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.hover(from);
            self.frame(vec![egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
            for i in 1..=8 { let q = from + (to - from) * (i as f32 / 8.0); self.frame(vec![egui::Event::PointerMoved(q)]); }
            self.frame(vec![egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
            self.frame(vec![]);
        }
    }
    #[test]
    fn the_f_key_focuses_the_selected_box_and_escape_shows_all_headlessly() {
        let mut st = loaded(Detail::Clusters);
        let all = st.shown().unwrap().stats.boxes;
        let id = st.shown().unwrap().nodes.iter().position(|n| n.label.starts_with("mini_ctrl.sv")).unwrap();
        st.sel = Some(id);
        let mut r = Rig::new(st);
        r.frame(vec![]);
        // the pointer must be over the canvas for the keys to count; the canvas fills the area below the toolbar
        r.frame(vec![egui::Event::PointerMoved(pos2(600.0, 500.0))]);
        r.frame(vec![]);
        r.key(egui::Key::F);
        assert!(r.st.is_focused(), "F focused the selected box");
        assert!(r.st.shown().unwrap().stats.boxes < all);
        r.key(egui::Key::Escape);
        assert!(!r.st.is_focused(), "Esc shows all");
        assert_eq!(r.st.shown().unwrap().stats.boxes, all);
        // while the find box has the keyboard, F is a letter, not focus mode
        r.ctx.memory_mut(|m| m.request_focus(find_id()));
        r.frame(vec![]);
        r.key(egui::Key::F);
        assert!(!r.st.is_focused());
    }

    #[test]
    fn distance_to_a_segment() {
        assert!((dist_seg(pos2(5.0, 3.0), pos2(0.0, 0.0), pos2(10.0, 0.0)) - 3.0).abs() < 1e-5);
        assert!((dist_seg(pos2(-4.0, 3.0), pos2(0.0, 0.0), pos2(10.0, 0.0)) - 5.0).abs() < 1e-5, "beyond the end: distance to the end point");
        assert!(dist_seg(pos2(1.0, 1.0), pos2(2.0, 2.0), pos2(2.0, 2.0)) > 1.4, "a zero-length segment is a point");
    }

    // ---- GS-6v: keyboard navigation, minimap, saved positions, labels, cross-probing (headless)

    #[test]
    fn tab_and_shift_tab_walk_through_the_boxes_in_reading_order_and_wrap() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        let order = schem_ext::layout_order(r.st.shown().unwrap());
        assert!(r.st.sel.is_none());
        r.key(egui::Key::Tab);
        assert_eq!(r.st.sel, Some(order[0]), "the first Tab selects the first box");
        r.key(egui::Key::Tab);
        assert_eq!(r.st.sel, Some(order[1]));
        r.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(r.st.sel, Some(order[0]), "Shift+Tab goes back");
        r.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(r.st.sel, Some(*order.last().unwrap()), "and wraps to the last box");
        r.key(egui::Key::Tab);
        assert_eq!(r.st.sel, Some(order[0]), "forward wraps to the first");
    }

    /// Known issue of 2026-12-04: Shift+Tab moved forward in the real window while the headless test (which sends a `ModifiersChanged` event first)
    /// passed. A Tab key event that carries Shift itself must go backwards even when the window's modifier state has not been updated.
    #[test]
    fn shift_tab_from_the_key_event_alone_goes_backwards() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        let order = schem_ext::layout_order(r.st.shown().unwrap());
        let tab = |shift: bool| egui::Event::Key { key: egui::Key::Tab, physical_key: Some(egui::Key::Tab), pressed: true, repeat: false, modifiers: if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE } };
        let release = || egui::Event::Key { key: egui::Key::Tab, physical_key: Some(egui::Key::Tab), pressed: false, repeat: false, modifiers: egui::Modifiers::NONE };
        // no ModifiersChanged event anywhere: only the key events carry the modifiers
        r.frame(vec![tab(false)]); r.frame(vec![release()]);
        assert_eq!(r.st.sel, Some(order[0]));
        r.frame(vec![tab(false)]); r.frame(vec![release()]);
        assert_eq!(r.st.sel, Some(order[1]));
        r.frame(vec![tab(true)]); r.frame(vec![release()]);
        assert_eq!(r.st.sel, Some(order[0]), "Shift+Tab (key event modifiers only) goes back");
        r.frame(vec![tab(true)]); r.frame(vec![release()]);
        assert_eq!(r.st.sel, Some(*order.last().unwrap()), "and wraps to the last box");
    }

    /// With the canvas focused, Tab and Shift+Tab are the canvas's: egui's own focus navigation must leave the focus where it is.
    #[test]
    fn tab_does_not_move_the_widget_focus_away_from_the_focused_canvas() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        r.click(pos2(600.0, 500.0)); // a click on the canvas gives it the keyboard focus
        let f0 = r.ctx.memory(|m| m.focused());
        assert!(f0.is_some(), "the click focused the canvas");
        r.key(egui::Key::Tab);
        r.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(r.ctx.memory(|m| m.focused()), f0, "Tab and Shift+Tab kept the focus on the canvas");
    }

    #[test]
    fn arrows_pan_plus_and_minus_zoom_and_text_boxes_keep_their_keys() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        let (p0, z0) = (r.st.pan, r.st.zoom);
        r.key(egui::Key::ArrowRight);
        assert!(r.st.pan.x < p0.x, "Right moves the view right (the content left): {:?} -> {:?}", p0, r.st.pan);
        r.key(egui::Key::ArrowDown);
        assert!(r.st.pan.y < p0.y);
        r.key(egui::Key::Plus);
        assert!(r.st.zoom > z0 * 1.1, "{} -> {}", z0, r.st.zoom);
        let z1 = r.st.zoom;
        r.key(egui::Key::Minus);
        assert!(r.st.zoom < z1);
        // while the find box has the keyboard the keys are its own: the view does not move
        let (p1, z2) = (r.st.pan, r.st.zoom);
        r.ctx.memory_mut(|m| m.request_focus(find_id()));
        r.frame(vec![]);
        r.key(egui::Key::ArrowLeft);
        r.key(egui::Key::Plus);
        assert_eq!((r.st.pan, r.st.zoom), (p1, z2), "a text box keeps its keys");
    }

    #[test]
    fn enter_opens_the_selected_box_backspace_goes_up_and_slash_goes_to_the_find_box() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        let before = r.st.shown().unwrap().stats.boxes;
        let file_box = r.st.shown().unwrap().nodes.iter().position(|n| n.expandable.is_some()).expect("a file box");
        r.st.sel = Some(file_box);
        r.key(egui::Key::Enter);
        assert!(r.st.shown().unwrap().stats.boxes > before, "Enter opened the file into its blocks");
        // a line box asks the editor for its source line
        r.st.set_detail(Detail::Lines);
        let line_box = r.st.shown().unwrap().nodes.iter().position(|n| n.line > 0 && n.expandable.is_none() && n.descend.is_none() && n.expand_cluster.is_none()).unwrap();
        r.st.sel = Some(line_box);
        let out = r.key(egui::Key::Enter);
        let n = r.st.shown().unwrap().nodes[line_box].clone();
        assert_eq!(out.jump, Some((n.file.clone(), n.line as usize)));
        // / goes to the find box
        assert!(!r.st.want_find);
        r.frame(vec![egui::Event::Key { key: egui::Key::Slash, physical_key: Some(egui::Key::Slash), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        assert!(r.st.want_find || r.ctx.memory(|m| m.focused()) == Some(find_id()), "the find box gets the keyboard");
        r.frame(vec![]);
        assert_eq!(r.ctx.memory(|m| m.focused()), Some(find_id()));
        // while the find box has the keyboard, F is text, not focus mode
        r.st.sel = Some(line_box);
        r.key(egui::Key::F);
        assert!(!r.st.is_focused());
    }

    #[test]
    fn help_opens_with_question_mark_and_closes_with_escape_before_it_leaves_focus_mode() {
        let mut r = Rig::new(loaded(Detail::Clusters));
        r.hover(pos2(600.0, 500.0));
        r.st.sel = r.st.shown().unwrap().nodes.iter().position(|n| n.label.starts_with("mini_ctrl.sv"));
        r.key(egui::Key::F);
        assert!(r.st.is_focused());
        r.key(egui::Key::F1);
        assert!(r.st.help_open);
        r.key(egui::Key::Escape);
        assert!(!r.st.help_open && r.st.is_focused(), "the first Esc closes the window only");
        r.key(egui::Key::Escape);
        assert!(!r.st.is_focused());
    }

    #[test]
    fn moving_a_box_keeps_its_place_in_the_project_folder_and_reset_layout_puts_it_back() {
        let d = tmp("pos");
        let mut st = loaded(Detail::Modules);
        st.dir = d.clone();
        st.rebuild();
        let id = st.shown().unwrap().nodes.iter().position(|n| n.expandable.is_some()).unwrap();
        let (x0, y0) = { let n = &st.shown().unwrap().nodes[id]; (n.x, n.y) };
        st.move_box(id, vec2(120.0, 60.0));
        st.save_positions();
        assert_eq!(st.moved_boxes(), 1);
        let n = &st.shown().unwrap().nodes[id];
        assert_eq!((n.x, n.y), (x0 + 120.0, y0 + 60.0));
        // a new view of the same project finds the place
        let mut st2 = State::new();
        st2.dir = d.clone();
        st2.opts.split_instances = false;
        st2.load(schem::parse_netlist(MINI, &docs()).unwrap(), "mini_board_top".into(), "", "read_slang");
        st2.set_detail(Detail::Modules);
        let n2 = &st2.shown().unwrap().nodes[id];
        assert!((n2.x - (x0 + 120.0)).abs() < 0.11 && (n2.y - (y0 + 60.0)).abs() < 0.11, "the saved place (kept to 0.1) is applied on the next run: ({}, {})", n2.x, n2.y);
        assert_eq!(st2.moved_boxes(), 1);
        // another level has its own file
        st2.set_detail(Detail::Clusters);
        assert_eq!(st2.moved_boxes(), 0);
        // reset puts the box back and removes the file
        st2.set_detail(Detail::Modules);
        st2.reset_layout();
        let n3 = &st2.shown().unwrap().nodes[id];
        assert_eq!((n3.x, n3.y), (x0, y0));
        assert_eq!(st2.moved_boxes(), 0);
        assert!(!schem_ext::pos_path(&d, &st2.shown().unwrap().module, "modules").fs_exists());
        assert!(st2.note_toast.is_some());
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn a_corrupt_saved_layout_is_ignored_with_a_message() {
        let d = tmp("corrupt");
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        let g0 = schem::build(&nl, "mini_board_top", &Opts { detail: Detail::Modules, split_instances: false, ..Opts::default() }).unwrap();
        let path = schem_ext::pos_path(&d, &g0.module, "modules");
        similera_core::fsx::create_dir_all(path.parent().unwrap()).unwrap();
        similera_core::fsx::write(&path, "{ this is not json").unwrap();
        let mut st = State::new();
        st.dir = d.clone();
        st.opts.split_instances = false;
        st.load(nl, "mini_board_top".into(), "", "read_slang");
        st.set_detail(Detail::Modules);
        assert!(st.shown().is_some(), "the graph is drawn anyway");
        assert_eq!(st.moved_boxes(), 0);
        assert!(st.note_toast.as_deref().unwrap_or("").contains("ignored"), "{:?}", st.note_toast);
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn dragging_a_box_with_the_pointer_moves_it_and_dragging_the_background_pans() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.frame(vec![]);
        r.frame(vec![]);
        // find a box on screen by scanning the canvas for a position where a press selects a box (the layout origin depends on the toolbar height)
        let mut found = None;
        'scan: for y in (60..780).step_by(14) { for x in (20..1180).step_by(14) {
            let p = pos2(x as f32, y as f32);
            r.click(p);
            if r.st.sel.is_some() { found = Some((p, r.st.sel.unwrap())); break 'scan; }
        } }
        let (p, id) = found.expect("a box can be clicked");
        let (x0, y0) = { let n = &r.st.shown().unwrap().nodes[id]; (n.x, n.y) };
        let zoom = r.st.zoom;
        r.drag(p, p + vec2(60.0, 30.0));
        let n = &r.st.shown().unwrap().nodes[id];
        assert!((n.x - x0 - 60.0 / zoom).abs() < 6.0 / zoom + 1.0 && (n.y - y0 - 30.0 / zoom).abs() < 6.0 / zoom + 1.0, "the box followed the pointer: ({x0},{y0}) -> ({},{}) at zoom {zoom}", n.x, n.y);
        assert_eq!(r.st.moved_boxes(), 1);
        // the background pans: a spot that selects nothing
        let pan0 = r.st.pan;
        let mut bg = None;
        for y in (60..780).step_by(14) { let q = pos2(1190.0, y as f32); r.click(q); if r.st.sel.is_none() { bg = Some(q); break; } }
        let q = bg.expect("an empty spot");
        r.drag(q, q - vec2(0.0, 40.0));
        assert!(r.st.pan != pan0, "the background drag panned");
        assert_eq!(r.st.moved_boxes(), 1, "and moved no box");
    }

    #[test]
    fn long_wires_are_stubs_with_chips_and_a_chip_click_goes_to_the_other_end() {
        // the clusters level of the mini cpu has long wires
        let mut st = loaded(Detail::Clusters);
        if !st.shown().unwrap().edges.iter().any(|e| e.long) { st.set_detail(Detail::Lines); }
        assert!(st.shown().unwrap().edges.iter().any(|e| e.long), "the mini cpu has long wires at the cluster or line level");
        let mut r = Rig::new(st);
        r.frame(vec![]);
        r.frame(vec![]);
        r.frame(vec![]);
        // every long wire that is on screen has two chips: one at the source end (leads to the sink) and one at the sink end (leads back to the source)
        assert!(!r.st.chips.is_empty(), "chips were drawn for the long wires (canvas {:?}, zoom {}, graph {}x{}, {} long edges)", r.st.canvas_last, r.st.zoom, r.st.shown().unwrap().width, r.st.shown().unwrap().height, r.st.shown().unwrap().stats.long_edges);
        let (rect, ei, sink_end) = r.st.chips.iter().find(|c| c.2).copied().expect("a chip at a sink end");
        let e = r.st.shown().unwrap().edges[ei].clone();
        assert!(e.long);
        r.st.pin_net = None;
        r.st.sel = None;
        r.click(rect.center());
        assert!(sink_end);
        assert_eq!(r.st.sel, Some(e.from), "the chip at the sink end leads back to the source box");
        assert_eq!(r.st.pin_net.as_deref(), Some(e.name.as_str()), "the net is pinned (all its edges stay lit)");
        assert!(r.st.center_req.is_some() || r.st.sel.is_some());
        // the chip at the source end leads to the sink
        r.frame(vec![]);
        if let Some((rect2, ei2, _)) = r.st.chips.iter().find(|c| !c.2).copied() {
            let e2 = r.st.shown().unwrap().edges[ei2].clone();
            r.click(rect2.center());
            assert_eq!(r.st.sel, Some(e2.to), "the chip at the source end leads to the sink box");
        }
        // Esc unpins the net
        r.hover(pos2(600.0, 500.0));
        r.key(egui::Key::Escape);
        assert!(r.st.pin_net.is_none());
        // all wires: no stubs, no chips
        r.st.set_all_wires(true);
        r.frame(vec![]);
        r.frame(vec![]);
        assert!(r.st.all_wires() && r.st.chips.is_empty(), "with all wires shown nothing is a stub");
    }
    #[test]
    fn select_net_finds_a_net_by_the_tail_of_a_hierarchical_name_and_leaves_focus() {
        let mut st = loaded(Detail::Modules);
        let nm = { let g = st.shown().unwrap(); g.edges.iter().map(|e| schem_ext::net_base(&e.name).to_string()).find(|s| !s.is_empty() && !s.starts_with('n')).expect("a named net") };
        st.focus_label("mini_");
        assert!(st.is_focused());
        assert!(st.select_net(&format!("vwf_tb.dut.{nm}")));
        assert!(!st.is_focused() && st.sel.is_some() && st.pin_net.is_some() && st.center_req.is_some());
        assert!(!st.select_net("no_such_signal_at_all"));
        // before the graph exists the request waits
        let mut late = State::new();
        late.select_later(&nm);
        assert!(late.has_pending_select());
        late.load(schem::parse_netlist(MINI, &docs()).unwrap(), "mini_board_top".into(), "", "read_slang");
        assert!(!late.has_pending_select() && late.sel.is_some(), "the request was applied when the graph arrived");
    }

    #[test]
    fn show_in_waveform_gives_the_names_of_the_selected_box() {
        let mut st = loaded(Detail::Modules);
        let id = st.shown().unwrap().nodes.iter().position(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut) && st.shown().unwrap().edges.iter().any(|e| e.from == n.id)).unwrap();
        let names = st.probe_of(id);
        assert!(!names.is_empty() && names.iter().all(|s| !s.contains('[')), "{names:?}");
        // the right-click target of a wire gives the net, of a box the box's names
        let e = st.shown().unwrap().edges.iter().position(|e| !schem_ext::net_base(&e.name).is_empty()).unwrap();
        assert_eq!(st.probe_names_of((None, Some(e))), vec![schem_ext::net_base(&st.shown().unwrap().edges[e].name).to_string()]);
        assert_eq!(st.probe_names_of((Some(id), None)), names);
        assert!(st.probe_names_of((None, None)).is_empty());
    }

    #[test]
    fn the_wheel_zooms_by_default_and_scrolls_when_the_setting_says_so() {
        let mut r = Rig::new(loaded(Detail::Modules));
        r.hover(pos2(600.0, 500.0));
        let (z0, p0) = (r.st.zoom, r.st.pan);
        r.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 60.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        r.frame(vec![]);
        assert!(r.st.zoom > z0, "the wheel zooms: {z0} -> {}", r.st.zoom);
        let (z1, p1) = (r.st.zoom, r.st.pan);
        r.st.wheel_pans = true;
        r.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 60.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        r.frame(vec![]);
        r.frame(vec![]);
        assert!((r.st.zoom - z1).abs() < 1e-3, "the wheel does not zoom when it scrolls");
        assert!(r.st.pan.y != p1.y, "the wheel scrolls: {:?} -> {:?}", p1, r.st.pan);
        let _ = (p0, p1);
    }

    #[test]
    fn the_settings_set_the_start_level_the_wheel_the_wires_and_the_cluster_cap() {
        let mut st = State::new();
        st.apply_settings("lines", true, true, 90);
        assert_eq!(st.start_level(), (Detail::Lines, 90));
        assert!(st.wheel_pans && st.all_wires());
        st.apply_settings("sideways", false, false, 5);
        assert_eq!(st.start_level(), (Detail::Auto, 10), "an unknown level is Auto; the cap is at least 10");
        assert!(!st.wheel_pans && !st.all_wires());
        // the cap decides what Auto shows: with a cap below the number of boxes the clusters level gives way to the files
        let mut a = loaded(Detail::Auto);
        a.apply_settings("auto", false, false, 10);
        a.opts.auto_lines = 5;
        a.rebuild();
        let level_small_cap = a.shown().unwrap().detail;
        a.apply_settings("auto", false, false, 300);
        a.rebuild();
        let level_big_cap = a.shown().unwrap().detail;
        assert!(level_small_cap == Detail::Modules && level_big_cap == Detail::Clusters, "{level_small_cap:?} then {level_big_cap:?}");
    }}
