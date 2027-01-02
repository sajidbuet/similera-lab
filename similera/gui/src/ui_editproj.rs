// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Edit Project wizard (U-5, P6): the structure of an existing project (display name; which files of the folder are in it; top and simulation
// top; board, part and device pack; the constraints file, its board clock and its clock period). Drawn like the New Project wizard; any page
// can be reached from the page list and a changed page is marked. Nothing is written until Apply: it copies the files added on the Sources page,
// writes the chosen constraints file (an open one through `Project::save_doc`, the write path the Timing Constraints tab also uses) and
// `similera.proj`, and the shell then reads the project again. Cancel, Esc or the window's close button discard, and ask first when
// something changed. Settings > Project keeps the tuning values (the limits).
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::icons::{self, Icon};
use crate::theme::Palette;
use crate::ui_wizard::{button, caps, field, note};
use eframe::egui::{self, pos2, vec2, CornerRadius, FontId, RichText, Sense, Stroke, StrokeKind, Ui};
use similera_core::board::{self, BoardPack, PinTable};
use similera_core::clockcfg::{self, Unit};
use similera_core::newproject as np;
use similera_core::pack::Registry;
use similera_core::project::{self, Kind, Project};
use std::path::{Path, PathBuf};

pub const PAGES: [&str; 5] = ["Name", "Sources", "Board", "Constraints", "Summary"];

/// The choices of the wizard: what the project holds when the wizard opens (`State::base`) and what the author chose (`State::cur`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Draft {
    pub name: String,
    pub top: String,
    /// `sim_top=` (empty: the flow's guess)
    pub sim_top: String,
    pub part: String,
    pub board: String,
    /// `pack=` (empty: automatic)
    pub pack: String,
    /// `constraints=` (empty: the first constraints file)
    pub constraints: String,
    /// `exclude=`: files of the folder left out of the project
    pub exclude: Vec<String>,
    /// files to copy into the folder on Apply
    pub add: Vec<PathBuf>,
    /// the clock field as typed, in MHz (`mhz`) or ns
    pub period: String,
    pub mhz: bool,
    /// an .xdc file to copy in and use (empty: none)
    pub import: String,
    /// append the board's clock pin for the top module's clock port
    pub add_clock: bool,
}

/// One file of the project's folder (or one to be added) as the Sources page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub name: String, pub kind: Kind, pub inp: bool, pub new: Option<PathBuf> }

/// The constraints file Apply writes. `doc`: the open document (written through `Project::save_doc`); `new`: a file that must not exist yet.
#[derive(Clone, Debug, PartialEq)]
pub struct XdcWrite { pub name: String, pub text: String, pub doc: Option<usize>, pub new: bool }

/// What Apply would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// the new similera.proj (None: unchanged)
    pub proj_text: Option<String>,
    pub xdc: Option<XdcWrite>,
    /// (source, name in the project folder)
    pub copies: Vec<(PathBuf, String)>,
    pub changes: Vec<String>,
    /// the steps made out of date ("Simulation", "Synthesis", "Implementation", "Bitstream")
    pub stale: Vec<&'static str>,
    pub notes: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool { self.proj_text.is_none() && self.xdc.is_none() && self.copies.is_empty() }
    /// The files Apply writes, in the order it writes them.
    pub fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = self.copies.iter().map(|c| format!("{} (added)", c.1)).collect();
        if let Some(x) = &self.xdc { v.push(if x.new { format!("{} (new)", x.name) } else { x.name.clone() }); }
        if self.proj_text.is_some() { v.push("similera.proj".into()); }
        v
    }
}

fn kind_label(k: Kind) -> &'static str { match k { Kind::Design => "design", Kind::Constraint => "constraints", Kind::Sim => "simulation", Kind::Schematic => "schematic" } }
fn shown(v: &str, empty: &str) -> String { if v.trim().is_empty() { empty.to_string() } else { v.trim().to_string() } }
fn file_name(p: &Path) -> Option<String> { p.file_name().map(|n| n.to_string_lossy().to_string()) }
fn sorted(v: &[String]) -> Vec<String> { let mut v: Vec<String> = v.iter().map(|x| x.to_ascii_lowercase()).collect(); v.sort(); v }

/// The period of the field in ns (None when empty or not a number).
fn period_ns(d: &Draft) -> Option<f64> { if d.period.trim().is_empty() { return None; } clockcfg::parse_input(&d.period, if d.mhz { Unit::Mhz } else { Unit::Ns }).ok() }

impl Draft {
    /// The choices as the project holds them.
    pub fn of(p: &Project) -> Draft {
        let period = crate::clock_card::xdc_index(p).and_then(|i| clockcfg::single_period(&p.docs[i].text)).map(|ns| clockcfg::fmt_num(clockcfg::mhz_of(ns))).unwrap_or_default();
        Draft {
            name: p.name.clone(), top: p.top.clone(), sim_top: p.get("sim_top").unwrap_or("").into(), part: p.part.clone(), board: p.get("board").unwrap_or("").into(),
            pack: p.get("pack").unwrap_or("").into(), constraints: p.get("constraints").unwrap_or("").into(), exclude: p.excluded(), add: vec![], period, mhz: true,
            import: String::new(), add_clock: false,
        }
    }
    /// Comparable form: the unit of the clock field and the case and order of the file lists do not count as a change.
    fn key(&self) -> Draft {
        let mut d = self.clone();
        d.period = period_ns(self).map(|ns| format!("{ns:.9}")).unwrap_or_else(|| self.period.trim().to_string());
        d.mhz = false; d.exclude = sorted(&self.exclude); d.name = self.name.trim().into(); d.top = self.top.trim().into(); d.sim_top = self.sim_top.trim().into(); d.import = self.import.trim().into();
        d
    }
}

/// The files of the draft's project: the classified files of the folder (with `exclude=` applied) and the ones to be added, sorted by name.
pub fn files(p: &Project, d: &Draft) -> Vec<Entry> {
    let mut v: Vec<Entry> = project::candidates(&p.dir, &d.exclude, &p.pin_file()).into_iter().map(|(name, kind, x)| Entry { name, kind, inp: !x, new: None }).collect();
    for a in &d.add { if let Some(n) = file_name(a) { if let Some((_, k)) = project::classify_file(a, &p.pin_file()) { v.push(Entry { name: n, kind: k, inp: true, new: Some(a.clone()) }); } } }
    v.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    v
}

/// The text of a file of the draft: the open document (unsaved changes included), else the file on disk, else the file to be added.
fn text_of(p: &Project, e: &Entry) -> Option<String> {
    if let Some(src) = &e.new { return similera_core::fsx::read_to_string(src).ok(); }
    p.docs.iter().find(|d| d.name.eq_ignore_ascii_case(&e.name)).map(|d| d.text.clone()).or_else(|| similera_core::fsx::read_to_string(p.dir.join(&e.name)).ok())
}

/// The modules of the files of `kind` in the draft's project.
pub fn modules(p: &Project, d: &Draft, kind: Kind) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for e in files(p, d).iter().filter(|e| e.inp && e.kind == kind) { for m in text_of(p, e).map(|t| project::module_names(&t)).unwrap_or_default() { if !v.contains(&m) { v.push(m); } } }
    v
}

/// The clock port (clk, clock, ...) of the draft's top module.
fn clock_port(p: &Project, d: &Draft) -> Option<String> {
    let top = d.top.trim();
    files(p, d).iter().filter(|e| e.inp && e.kind == Kind::Design).filter_map(|e| text_of(p, e)).find(|t| project::module_names(t).iter().any(|m| m == top))
        .and_then(|t| project::parse_ports(&t, top).into_iter().find(|x| x.input && x.width == 1 && np::is_clock_name(&x.name)).map(|x| x.name))
}

/// The board the clock pin comes from: the chosen board, else a board built on the chosen part.
fn clock_board(d: &Draft) -> Option<np::BoardInfo> {
    if !d.board.is_empty() { return np::board_info(&d.board); }
    np::boards().into_iter().find(|b| b.part == d.part)
}

/// The constraints file the draft uses: the imported one, else `constraints=` when it is in the project, else the first constraints file.
pub fn xdc_target(p: &Project, d: &Draft) -> Option<String> {
    if !d.import.trim().is_empty() { return file_name(Path::new(d.import.trim())); }
    let fl = files(p, d);
    if !d.constraints.is_empty() { if let Some(e) = fl.iter().find(|e| e.inp && e.name.eq_ignore_ascii_case(&d.constraints)) { return Some(e.name.clone()); } }
    fl.iter().find(|e| e.inp && e.kind == Kind::Constraint).map(|e| e.name.clone())
}

/// The text of the constraints file the draft uses (the imported file when importing).
fn xdc_text(p: &Project, d: &Draft) -> Option<String> {
    if !d.import.trim().is_empty() { return similera_core::fsx::read_to_string(d.import.trim()).ok(); }
    let n = xdc_target(p, d)?;
    files(p, d).into_iter().find(|e| e.name == n).and_then(|e| text_of(p, &e))
}

/// The ports whose pin in the project's constraints file is not a pin of board `b` (PIN-004).
pub fn pins_not_on_board(p: &Project, b: &BoardPack) -> Vec<String> {
    PinTable::from_project(p, b).import_msgs.into_iter().filter(|m| m.id == "PIN-004").map(|m| m.text).collect()
}

/// The board pack of board `id` (a built-in board, else one the registry discovered).
pub fn board_pack(reg: Option<&Registry>, id: &str) -> Option<BoardPack> { BoardPack::builtin(id).or_else(|| reg.and_then(|r| r.board_pack(id))) }

/// What Apply would write for the choices `d` (the project held `base` when the wizard opened). Reads files, writes nothing.
pub fn plan(p: &Project, base: &Draft, d: &Draft) -> Result<Plan, String> {
    let name = d.name.trim();
    if name.is_empty() { return Err("the project needs a name".into()); }
    if name.contains(['\r', '\n']) { return Err("the name is one line".into()); }
    let mut pl = Plan::default();
    // the ending of the pin file of the chosen part
    let end = similera_core::pack::pin_file(&d.part, Some(d.pack.as_str()).filter(|x| !x.is_empty()));
    let classify = |f: &str| project::classify_for(f, &end);
    // files to copy in
    for a in &d.add {
        let Some(n) = file_name(a) else { return Err(format!("`{}` is not a file", a.display())) };
        if classify(&n).is_none() { return Err(format!("`{n}`: only .v, .sv, .vh, .svh, .simsch and .{end} files can be added")); }
        if p.dir.join(&n).fs_exists() { return Err(format!("`{n}` is already in the project folder")); }
        if pl.copies.iter().any(|c| c.1.eq_ignore_ascii_case(&n)) { return Err(format!("`{n}` is added twice")); }
        pl.copies.push((a.clone(), n));
    }
    let fl = files(p, d);
    if !fl.iter().any(|e| e.inp && e.kind == Kind::Design) { return Err("every design file is left out: keep at least one in the project".into()); }
    let top = d.top.trim();
    if top.is_empty() || !modules(p, d, Kind::Design).iter().any(|m| m == top) { return Err(format!("the top module `{top}` is in no design file of the project")); }
    let sim_top = d.sim_top.trim();
    if !sim_top.is_empty() && !modules(p, d, Kind::Sim).iter().any(|m| m == sim_top) { return Err(format!("the simulation top `{sim_top}` is in no simulation file of the project")); }
    // similera.proj: the keys that changed (every other key, and the order of the keys, stays as it is)
    let mut q = Project { name: name.to_string(), dir: p.dir.clone(), part: d.part.clone(), top: top.to_string(), docs: vec![], format: p.format, extra: p.extra.clone() };
    let mut proj_changed = false;
    let line = |pl: &mut Plan, label: &str, a: &str, b: &str, empty: &str| { pl.changes.push(format!("{label}: {} -> {}", shown(a, empty), shown(b, empty))); };
    if base.name.trim() != name { line(&mut pl, "Name", &base.name, name, "(none)"); proj_changed = true; }
    if base.top.trim() != top { line(&mut pl, "Top module", &base.top, top, "(none)"); proj_changed = true; }
    if base.sim_top.trim() != sim_top { line(&mut pl, "Simulation top", &base.sim_top, sim_top, "automatic"); q.set("sim_top", sim_top); proj_changed = true; }
    if base.part != d.part { line(&mut pl, "Part", &base.part, &d.part, "(none)"); proj_changed = true; }
    if base.board != d.board { line(&mut pl, "Board", &base.board, &d.board, "none"); q.set("board", &d.board); proj_changed = true; }
    if base.pack != d.pack { line(&mut pl, "Device pack", &base.pack, &d.pack, "automatic"); q.set("pack", &d.pack); proj_changed = true; }
    let (mut design_set, mut sim_set) = (false, false);
    if sorted(&base.exclude) != sorted(&d.exclude) {
        for e in project::candidates(&p.dir, &[], &p.pin_file()) {
            let (was, now) = (project::is_excluded(&base.exclude, &e.0), project::is_excluded(&d.exclude, &e.0));
            if was == now { continue; }
            pl.changes.push(format!("{}: {}", if now { "Left out of the project" } else { "Back in the project" }, e.0));
            if e.1 == Kind::Sim { sim_set = true; } else if e.1 != Kind::Constraint { design_set = true; }
        }
        q.set("exclude", &d.exclude.join(","));
        proj_changed = true;
    }
    for (from, n) in &pl.copies { pl.changes.push(format!("Added: {n}")); match project::classify_file(from, &end).map(|x| x.1) { Some(Kind::Sim) => sim_set = true, Some(Kind::Design) | Some(Kind::Schematic) => design_set = true, _ => {} } }
    // the constraints file
    let import = d.import.trim();
    let mut target = xdc_target(p, d);
    let mut xdc_new = false;
    let mut orig = String::new();
    if !import.is_empty() {
        let Some(n) = target.clone() else { return Err("the file to import has no name".into()) };
        if classify(&n).map(|x| x.1) != Some(Kind::Constraint) { return Err(format!("`{n}` is not a .{end} file, the pin file of the chosen board")); }
        if p.dir.join(&n).fs_exists() { return Err(format!("`{n}` is already in the project folder: choose it in the list instead of importing it")); }
        if pl.copies.iter().any(|c| c.1.eq_ignore_ascii_case(&n)) { return Err(format!("`{n}` is also added on the Sources tab")); }
        orig = similera_core::fsx::read_to_string(import).map_err(|e| format!("cannot read {import}: {e}"))?;
        xdc_new = true;
        pl.changes.push(format!("Imported: {n} (from {import})"));
        if orig.contains("-dict") { pl.notes.push(format!("{n} uses `set_property -dict`, which the open-source flow does not read. The Pin Assignment pane reads it; its Write constraints writes the pins in the form the flow reads.")); }
    } else if let Some(n) = &target {
        orig = xdc_text(p, d).unwrap_or_default();
        // a constraints file added on the Sources page is written as the constraints file (once)
        if let Some(k) = pl.copies.iter().position(|c| &c.1 == n) { pl.copies.remove(k); xdc_new = true; }
    } else if d.add_clock {
        let n = format!("{}.{end}", project::ident(top));
        if p.dir.join(&n).fs_exists() { return Err(format!("`{n}` is already in the project folder")); }
        target = Some(n);
        xdc_new = true;
    }
    let mut t = orig.clone();
    if let Some(n) = &target {
        let eol = if t.contains("\r\n") { "\r\n" } else { "\n" };
        if d.add_clock {
            let Some(port) = clock_port(p, d) else { return Err(format!("no clock port (clk, clock ...) in `{top}`: the board clock cannot be added")) };
            let Some(b) = clock_board(d) else { return Err("the board clock needs a board: choose one on the Board tab".into()) };
            if board::read_pins(n, &t).iter().any(|x| x.port == port && x.pin.is_some()) { return Err(format!("`{port}` already has a pin in {n}")); }
            let has_clock = clockcfg::parse_clocks(&t).iter().any(|c| c.port.as_deref() == Some(port.as_str()));
            if !t.is_empty() && !t.ends_with('\n') { t.push_str(eol); }
            for l in np::clock_text(&b, &port, n).lines() { if has_clock && l.trim_start().starts_with("create_clock") { continue; } t.push_str(l); t.push_str(eol); }
            pl.changes.push(format!("Board clock: pin {} of the {} for `{port}`, in {n}", b.clock_pin, b.name));
        }
        if let Some(ns) = (!d.period.trim().is_empty() && !board::is_cst(n)).then(|| clockcfg::parse_input(&d.period, if d.mhz { Unit::Mhz } else { Unit::Ns })) {
            let ns = ns.map_err(|e| { let (id, s) = e.id_text(); format!("{id}: {s}") })?;
            let now = clockcfg::single_period(&t);
            if now.map_or(true, |x| (x - ns).abs() > 1e-9) {
                t = clockcfg::set_period(&t, ns, clock_port(p, d).as_deref()).map_err(|e| { let (id, s) = e.id_text(); format!("{id}: {s} (the Timing Constraints tab edits each clock)") })?;
                pl.changes.push(format!("Clock period: {} -> {} ns ({:.2} MHz), in {n}", now.map_or("none".into(), clockcfg::fmt_num), clockcfg::fmt_num(ns), clockcfg::mhz_of(ns)));
            }
        }
        if t != orig || xdc_new {
            let doc = if xdc_new { None } else { p.docs.iter().position(|x| &x.name == n) };
            pl.xdc = Some(XdcWrite { name: n.clone(), text: t.clone(), doc, new: xdc_new });
        }
        // `constraints=` names the file in use when it is not the plain first one (or the key already exists)
        let key = if !import.is_empty() || xdc_new || !base.constraints.is_empty() || !d.constraints.is_empty() { n.clone() } else { String::new() };
        if key != base.constraints {
            line(&mut pl, "Constraints file", &base.constraints, &key, &format!("the first .{end}"));
            q.set("constraints", &key);
            proj_changed = true;
        }
    } else if !d.period.trim().is_empty() && period_ns(d) != period_ns(base) {
        return Err("the project has no constraints file for the clock: import one or add the board clock".into());
    }
    if proj_changed { pl.proj_text = Some(q.proj_text()); }
    // the steps made out of date
    let synth = base.part != d.part || base.board != d.board || base.pack != d.pack || base.top.trim() != top || design_set;
    let imp = pl.xdc.is_some() || base.constraints != q.get("constraints").unwrap_or("");
    if design_set || sim_set || base.sim_top.trim() != sim_top { pl.stale.push("Simulation"); }
    if synth { pl.stale.push("Synthesis"); }
    if synth || imp { pl.stale.extend(["Implementation", "Bitstream"]); }
    Ok(pl)
}

/// Writes the plan: the added files, the constraints file (an open one through `Project::save_doc`), then similera.proj. Returns the names
/// written. A new file never replaces one that exists.
pub fn apply(p: &mut Project, pl: &Plan) -> Result<Vec<String>, String> {
    let mut done = vec![];
    for (from, n) in &pl.copies {
        let to = p.dir.join(n);
        if to.fs_exists() { return Err(format!("{n} exists already; nothing more was written")); }
        similera_core::fsx::copy(from, &to).map_err(|e| format!("cannot copy {} to the project: {e}", from.display()))?;
        done.push(n.clone());
    }
    if let Some(x) = &pl.xdc {
        match x.doc.filter(|i| *i < p.docs.len() && p.docs[*i].name == x.name) {
            Some(i) => { p.docs[i].text = x.text.clone(); p.save_doc(i)?; }
            None => {
                let to = p.dir.join(&x.name);
                if x.new && to.fs_exists() { return Err(format!("{} exists already; nothing more was written", x.name)); }
                similera_core::project::write_xdc(&to, &x.text)?;   // U-5: an existing file keeps its previous text as .xdc.bak
            }
        }
        done.push(x.name.clone());
    }
    if let Some(t) = &pl.proj_text { similera_core::fsx::write(p.dir.join("similera.proj"), t).map_err(|e| format!("cannot write similera.proj: {e}"))?; done.push("similera.proj".into()); }
    Ok(done)
}

// ------------------------------------------------------------------------------------------------------------- window

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub page: usize,
    base: Draft,
    pub cur: Draft,
    confirm: bool,
    plan: Option<Result<Plan, String>>,
    planned: Option<Draft>,
    /// the constraints file the clock field was last filled from
    period_from: Option<String>,
    /// open the Pin Assignment pane after Apply (a board change left pins that are not on the new board)
    pub open_pins: bool,
    err: Option<String>,
    /// U-8b: the wizard fills the main window (its normal size and place are kept and come back on Restore)
    pub maxed: bool,
    /// the window's place last drawn (tests)
    rect: Option<egui::Rect>,
}

pub enum Out { None, Apply(Plan, bool), AddSource, Timing }

impl State {
    pub fn open_for(&mut self, p: &Project) {
        let d = Draft::of(p);
        *self = State { open: true, base: d.clone(), cur: d, ..Default::default() };
        self.period_from = xdc_target(p, &self.cur);
    }
    /// True when a choice differs from what the project holds.
    pub fn edited(&self) -> bool { self.base.key() != self.cur.key() }
    /// True when a choice of page `i` differs from what the project holds (the page list marks it).
    pub fn page_changed(&self, i: usize) -> bool {
        let (a, b) = (self.base.key(), self.cur.key());
        match i {
            0 => a.name != b.name,
            1 => a.top != b.top || a.sim_top != b.sim_top || a.exclude != b.exclude || a.add != b.add,
            2 => a.part != b.part || a.board != b.board || a.pack != b.pack,
            3 => a.constraints != b.constraints || a.import != b.import || a.add_clock != b.add_clock || a.period != b.period,
            _ => false,
        }
    }
    fn refresh(&mut self, p: &Project) {
        // the clock field follows the constraints file in use
        let t = xdc_target(p, &self.cur);
        if t != self.period_from {
            self.period_from = t;
            self.cur.period = xdc_text(p, &self.cur).and_then(|x| clockcfg::single_period(&x)).map(|ns| clockcfg::fmt_num(if self.cur.mhz { clockcfg::mhz_of(ns) } else { ns })).unwrap_or_default();
        }
        if self.planned.as_ref() != Some(&self.cur) { self.plan = Some(plan(p, &self.base, &self.cur)); self.planned = Some(self.cur.clone()); }
    }
    pub fn debug(&self) -> String {
        format!("editproj[open={} page={} edited={} changed={} plan={}]", self.open, self.page, self.edited(), (0..4).filter(|i| self.page_changed(*i)).map(|i| PAGES[i]).collect::<Vec<_>>().join("+"),
            match &self.plan { Some(Ok(pl)) => format!("ok:{}", pl.files().join("+").replace(' ', "_")), Some(Err(e)) => format!("err:{}", e.replace(' ', "_")), None => "-".into() })
    }
}

/// U-8b: Maximize / Restore for the wizard, the same icons as the panes' button (U-8a). Returns true when clicked.
fn max_button(ui: &mut Ui, p: &Palette, maxed: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
    let tip = if maxed { "Restore: the window back to its own size" } else { "Maximize: the window fills the main window" };
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    crate::a11y::name(&resp, if maxed { "Restore" } else { "Maximize" }, true);
    if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(4), p.hover); }
    crate::icons::paint(ui.painter(), r.center(), 6.0, if maxed { crate::icons::Icon::Restore } else { crate::icons::Icon::Maximize }, if resp.hovered() { p.text } else { p.dim });
    resp.clicked()
}

pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, proj: &Project, reg: Option<&Registry>) -> Out {
    let mut out = Out::None;
    if !st.open { return out; }
    st.refresh(proj);
    let mut open = true;
    let (mut go_apply, mut cancel) = (false, false);
    let avail = ctx.content_rect().shrink(16.0);
    let size = vec2(800.0f32.min(avail.width()), 580.0f32.min(avail.height()));
    let blocker = match &st.plan { Some(Err(e)) => Some(e.clone()), _ => None };
    let can_apply = matches!(&st.plan, Some(Ok(pl)) if !pl.is_empty());
    // U-8b: a maximized wizard is a second window (its own id) over the whole main area, so the normal window's size and place,
    // remembered by egui under the first id, are untouched and come back on Restore
    let win = egui::Window::new("Edit Project").open(&mut open).collapsible(false);
    let win = if st.maxed { win.id(egui::Id::new("edit_project_max")).resizable(false).fixed_rect(avail) } else {
        win.resizable(true).default_size(size).min_size(vec2(360.0f32.min(size.x), 240.0f32.min(size.y))).max_size(avail.size()).constrain_to(avail).default_pos(avail.center() - size * 0.5)
    };
    let resp = win.show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&proj.name).size(15.0).strong().color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if max_button(ui, p, st.maxed) { st.maxed = !st.maxed; }
                ui.add(egui::Label::new(RichText::new(proj.dir.display().to_string()).size(12.0).color(p.dim)).truncate());
            });
        });
        ui.separator();
        // 9f: tabs in place of the step list and Next / Back; a dot marks a page whose choices differ from the project
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, n) in PAGES.iter().enumerate() {
                let (cur, changed) = (i == st.page, st.page_changed(i));
                let g = ui.painter().layout_no_wrap(n.to_string(), FontId::proportional(14.0), if cur || changed { p.text } else { p.dim });
                let (rr, r) = ui.allocate_exact_size(vec2(g.size().x + if changed { 34.0 } else { 20.0 }, 30.0), Sense::click());
                let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::a11y::name(&r, &if changed { format!("{n}, changed") } else { n.to_string() }, true);
                if cur { ui.painter().rect_filled(rr, CornerRadius::same(4), p.accent_soft); } else if r.hovered() { ui.painter().rect_filled(rr, CornerRadius::same(4), p.hover); }
                if r.has_focus() { ui.painter().rect_stroke(rr, CornerRadius::same(4), Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                ui.painter().galley(pos2(rr.left() + 10.0, rr.center().y - g.size().y * 0.5), g, p.text);
                if changed { ui.painter().circle_filled(pos2(rr.right() - 12.0, rr.center().y), 4.0, p.accent); }
                if r.clicked() { st.page = i; st.confirm = false; }
                if changed { r.on_hover_text("Changed: Save writes it"); }
            }
        });
        ui.separator();
        let body_h = (ui.available_height() - 58.0).max(80.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| {
                egui::ScrollArea::vertical().id_salt("ep_body").auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());
                    match st.page {
                        0 => page_name(ui, st, p, proj),
                        1 => { if let Some(o) = page_sources(ui, st, p, proj) { out = o; } }
                        2 => page_board(ui, st, p, proj, reg),
                        3 => { if let Some(o) = page_constraints(ui, st, p, proj) { out = o; } }
                        _ => page_summary(ui, st, p),
                    }
                    if let Some(e) = &st.err { ui.add_space(8.0); note(ui, p, Some(true), e); }
                }); });
            });
        });
        ui.separator();
        if st.confirm {
            ui.horizontal(|ui| {
                note(ui, p, Some(false), "Discard the changes? Nothing has been written.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, p, "Keep editing", true, true, "Go back to the changes (Esc)") { st.confirm = false; }
                    if button(ui, p, "Discard", false, true, "Close the window and forget the changes") { cancel = true; }
                });
            });
        } else {
            ui.horizontal(|ui| {
                if button(ui, p, "Cancel", false, true, "Close without writing anything (Esc)") { if st.edited() { st.confirm = true; } else { cancel = true; } }
                if let Some(b) = &blocker {
                    ui.add_space(8.0);
                    let room = (ui.available_width() - 330.0).max(40.0);
                    ui.allocate_ui(vec2(room, 30.0), |ui| { ui.add(egui::Label::new(RichText::new(b).size(12.0).color(p.err)).truncate()).on_hover_text(b); });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tip = blocker.clone().unwrap_or_else(|| if can_apply { "Write the changes (the Summary tab lists them)".into() } else { "Nothing changed".into() });
                    if button(ui, p, "Save", true, can_apply, &tip) { go_apply = true; }
                });
            });
        }
    });
    if let Some(r) = &resp {
        st.rect = Some(r.response.rect);
        let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id);
        if top && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { if st.confirm { st.confirm = false; } else if st.edited() { st.confirm = true; } else { cancel = true; } }
    }
    if !open { if st.edited() { st.confirm = true; } else { cancel = true; } }
    if go_apply { if let Some(Ok(pl)) = &st.plan { out = Out::Apply(pl.clone(), st.open_pins); st.open = false; } }
    if matches!(out, Out::AddSource | Out::Timing) { st.open = false; }
    if cancel { st.open = false; st.confirm = false; }
    out
}

// ------------------------------------------------------------------------------------------------------------- pages

fn page_name(ui: &mut Ui, st: &mut State, p: &Palette, proj: &Project) {
    let w = (ui.available_width() - 140.0).clamp(160.0, 420.0);
    field(ui, "Project name", |ui| { let r = ui.add(egui::TextEdit::singleline(&mut st.cur.name).desired_width(w)); crate::a11y::name(&r, "Project name field", true); });
    if st.cur.name.trim().is_empty() { note(ui, p, Some(true), "the project needs a name"); }
    else { note(ui, p, None, "Shown in the title bar, the status bar and the reports; saved as name= in similera.proj."); }
    ui.add_space(8.0);
    field(ui, "Folder", |ui| { ui.add(egui::Label::new(RichText::new(proj.dir.display().to_string()).monospace().size(12.5).color(p.text)).wrap()); });
    note(ui, p, None, "The folder keeps its name: renaming or moving it is not offered here, because the open files and the run folders point at it.");
}

fn page_sources(ui: &mut Ui, st: &mut State, p: &Palette, proj: &Project) -> Option<Out> {
    let mut out = None;
    let fl = files(proj, &st.cur);
    note(ui, p, None, "Each file of the project folder. A file left out stays on disk; the flow, lint and the command line skip it (exclude= in similera.proj).");
    ui.add_space(4.0);
    egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        egui::Grid::new("ep_files").num_columns(3).spacing([14.0, 4.0]).show(ui, |ui| {
            for h in ["In project", "File", "Kind"] { ui.label(RichText::new(h).size(12.0).color(p.dim)); }
            ui.end_row();
            for e in &fl {
                let mut inp = e.inp;
                let r = ui.checkbox(&mut inp, "");
                crate::a11y::name(&r, &format!("In project: {}", e.name), true);
                if r.changed() {
                    match &e.new {
                        Some(src) => st.cur.add.retain(|a| a != src),
                        None => if inp { st.cur.exclude.retain(|x| !x.eq_ignore_ascii_case(&e.name)); } else { st.cur.exclude.push(e.name.clone()); },
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&e.name).monospace().size(12.5).color(if e.inp { p.text } else { p.dim }));
                    if e.new.is_some() { ui.label(RichText::new("added on Save").size(11.5).color(p.accent)); }
                    else if !e.inp { ui.label(RichText::new("left out").size(11.5).color(p.warn)); }
                });
                ui.label(RichText::new(kind_label(e.kind)).size(12.5).color(p.dim));
                ui.end_row();
            }
        });
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Add existing files...").on_hover_text("Copy files into the project folder on Save").clicked() {
            if let Some(f) = crate::dlgutil::file_dialog().add_filter("HDL and constraints", &["v", "sv", "vh", "svh", "xdc", "cst", "simsch"]).set_title("Add existing files").pick_files() { // S20: owned by the main window
                for x in f { if !st.cur.add.contains(&x) { st.cur.add.push(x); } }
            }
        }
        let free = !st.edited();
        let r = ui.add_enabled(free, egui::Button::new("New from a template..."));
        if free { if r.on_hover_text("Close this window and open Add Sources (it asks for the file's name and type)").clicked() { out = Some(Out::AddSource); } }
        else { r.on_disabled_hover_text("Save or cancel the changes first: this window closes when Add Sources opens"); }
    });
    ui.add_space(10.0);
    let mods = modules(proj, &st.cur, Kind::Design);
    field(ui, "Top module", |ui| {
        egui::ComboBox::from_id_salt("ep_top").selected_text(shown(&st.cur.top, "(choose)")).show_ui(ui, |ui| { for m in &mods { ui.selectable_value(&mut st.cur.top, m.clone(), m); } });
    });
    if !mods.iter().any(|m| m == st.cur.top.trim()) { note(ui, p, Some(true), &format!("`{}` is in no design file of the project: choose the top module", st.cur.top.trim())); }
    let sims = modules(proj, &st.cur, Kind::Sim);
    field(ui, "Simulation top", |ui| {
        egui::ComboBox::from_id_salt("ep_simtop").selected_text(shown(&st.cur.sim_top, "automatic")).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.cur.sim_top, String::new(), "automatic (the testbench module, tb...)");
            for m in &sims { ui.selectable_value(&mut st.cur.sim_top, m.clone(), m); }
        });
    });
    out
}

fn page_board(ui: &mut Ui, st: &mut State, p: &Palette, proj: &Project, reg: Option<&Registry>) {
    egui::Grid::new("ep_board").num_columns(2).spacing([16.0, 8.0]).min_col_width(120.0).show(ui, |ui| {
        match reg {
            Some(reg) => {
                let ch = crate::ui_packs::choices(reg, Some(&st.cur.pack), if st.cur.board.is_empty() { None } else { Some(&st.cur.board) });
                ui.label("Board");
                egui::ComboBox::from_id_salt("ep_bd").selected_text(shown(&st.cur.board, "none")).show_ui(ui, |ui| {
                    if ui.selectable_label(st.cur.board.is_empty(), "none").clicked() { st.cur.board.clear(); }
                    for b in &ch.boards { if ui.selectable_label(st.cur.board == b.id, format!("{}  ({})", board::display_name(&b.title, &b.vendor), b.part)).clicked() { st.cur.board = b.id.clone(); st.cur.part = b.part.clone(); } }
                });
                ui.end_row();
                ui.label("Part");
                egui::ComboBox::from_id_salt("ep_pt").selected_text(st.cur.part.clone()).show_ui(ui, |ui| {
                    for pt in &ch.parts { let l = if pt.build_only { format!("{}  (build only)", pt.name) } else { pt.name.clone() }; ui.selectable_value(&mut st.cur.part, pt.name.clone(), l); }
                });
                ui.end_row();
                ui.label("Device pack");
                egui::ComboBox::from_id_salt("ep_pk").selected_text(shown(&st.cur.pack, "automatic")).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.cur.pack, String::new(), "automatic (the pack that lists the part)");
                    for (id, title) in &ch.packs { ui.selectable_value(&mut st.cur.pack, id.clone(), format!("{id}  {title}")); }
                });
                ui.end_row();
            }
            None => {
                let bl = np::boards();
                ui.label("Board");
                egui::ComboBox::from_id_salt("ep_bd").selected_text(shown(&st.cur.board, "none")).show_ui(ui, |ui| {
                    if ui.selectable_label(st.cur.board.is_empty(), "none").clicked() { st.cur.board.clear(); }
                    for b in &bl { if ui.selectable_label(st.cur.board == b.id, format!("{}  ({})", b.name, b.part)).clicked() { st.cur.board = b.id.clone(); st.cur.part = b.part.clone(); } }
                });
                ui.end_row();
                ui.label("Part");
                egui::ComboBox::from_id_salt("ep_pt").selected_text(st.cur.part.clone()).show_ui(ui, |ui| { for pt in project::PARTS { ui.selectable_value(&mut st.cur.part, pt.to_string(), pt); } });
                ui.end_row();
            }
        }
    });
    note(ui, p, None, "Choosing a board sets the part. A part the board is not built on is kept, and the build then says PCK-014.");
    if st.cur.board != st.base.board && !st.cur.board.is_empty() {
        ui.add_space(8.0);
        caps(ui, p, "Pins on the new board");
        match board_pack(reg, &st.cur.board) {
            Some(bp) => {
                let bad = pins_not_on_board(proj, &bp);
                if bad.is_empty() { note(ui, p, None, "Every pin of the constraints file is a pin of the new board."); st.open_pins = false; }
                else {
                    for m in &bad { note(ui, p, Some(true), &format!("PIN-004: {m}")); }
                    ui.checkbox(&mut st.open_pins, "Open Pin Assignment after Save (Assign by name there, then Write constraints)");
                }
            }
            None => note(ui, p, Some(false), "The board's pin list could not be read: the pins are not checked."),
        }
    }
}

fn page_constraints(ui: &mut Ui, st: &mut State, p: &Palette, proj: &Project) -> Option<Out> {
    let mut out = None;
    let fl = files(proj, &st.cur);
    let target = xdc_target(proj, &st.cur);
    let end = similera_core::pack::pin_file(&st.cur.part, Some(st.cur.pack.as_str()).filter(|x| !x.is_empty()));
    caps(ui, p, "Constraints file in use");
    let xs: Vec<&Entry> = fl.iter().filter(|e| e.inp && e.kind == Kind::Constraint).collect();
    if xs.is_empty() { note(ui, p, None, "The project has no constraints file. Import one, or add the board clock (it writes a new file)."); }
    for e in &xs {
        let on = st.cur.import.trim().is_empty() && target.as_deref() == Some(e.name.as_str());
        if ui.radio(on, RichText::new(&e.name).monospace()).clicked() && !on { st.cur.constraints = e.name.clone(); st.cur.import.clear(); }
    }
    ui.add_space(6.0);
    field(ui, &format!("Import a .{end}"), |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.cur.import).desired_width((ui.available_width() - 110.0).clamp(140.0, 360.0)).hint_text("a vendor or board file (optional)"));
        if ui.button("Browse...").clicked() { if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("Constraints", &[end.as_str()]).pick_file() { st.cur.import = f.display().to_string(); } }
    });
    if !st.cur.import.trim().is_empty() { note(ui, p, None, "Copied into the project folder on Save and used as the constraints file."); }
    ui.add_space(6.0);
    let port = clock_port(proj, &st.cur);
    let b = clock_board(&st.cur);
    let has_pin = port.as_ref().map_or(false, |pt| xdc_text(proj, &st.cur).map_or(false, |t| board::read_pins(target.as_deref().unwrap_or(""), &t).iter().any(|x| &x.port == pt && x.pin.is_some())));
    let why = if port.is_none() { Some(format!("`{}` has no clock port (clk, clock ...)", st.cur.top.trim())) } else if b.is_none() { Some("choose a board on the Board tab".into()) } else if has_pin { Some(format!("`{}` already has a pin in the constraints file", port.clone().unwrap_or_default())) } else { None };
    if why.is_some() { st.cur.add_clock = false; }
    let label = match (&port, &b) { (Some(pt), Some(b)) => format!("Add the board clock: pin {} of the {} for `{pt}`", b.clock_pin, b.name), _ => "Add the board clock".to_string() };
    let r = ui.add_enabled(why.is_none(), egui::Checkbox::new(&mut st.cur.add_clock, label));
    if let Some(w) = &why { r.on_disabled_hover_text(w); }
    ui.add_space(8.0);
    caps(ui, p, "Clock");
    // the pin file of the Gowin boards names no clock: the tools aim at the clock of the board
    if end == "cst" { note(ui, p, None, &b.as_ref().map_or("The clock is the one of the board.".to_string(), |b| format!("The clock is the one of the board: {} MHz.", b.clock_mhz))); return out; }
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 22.0], egui::Label::new(RichText::new("Clock period").color(p.dim)));
        let r = ui.add(egui::TextEdit::singleline(&mut st.cur.period).desired_width(78.0).hint_text("100"));
        crate::a11y::name(&r, "Clock period", true);
        for (mhz, n) in [(false, "ns"), (true, "MHz")] {
            if ui.selectable_label(st.cur.mhz == mhz, n).clicked() && st.cur.mhz != mhz {
                if let Some(ns) = period_ns(&st.cur) { st.cur.period = clockcfg::fmt_num(if mhz { clockcfg::mhz_of(ns) } else { ns }); }
                st.cur.mhz = mhz;
            }
        }
    });
    if let Some(t) = xdc_text(proj, &st.cur) { ui.add(egui::Label::new(RichText::new(clockcfg::target_line(&t)).size(12.0).color(p.dim)).wrap()); }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let free = !st.edited();
        let r = ui.add_enabled(free, egui::Button::new("Open Timing Constraints"));
        if free { if r.on_hover_text("The other clocks and timing commands of the constraints file, and what the open-source flow does with them").clicked() { out = Some(Out::Timing); } }
        else { r.on_disabled_hover_text("Save or cancel the changes first"); }
        ui.label(RichText::new("for several clocks and the other timing commands").size(12.0).color(p.dim));
    });
    out
}

fn page_summary(ui: &mut Ui, st: &mut State, p: &Palette) {
    match &st.plan {
        Some(Ok(pl)) if pl.is_empty() => note(ui, p, None, "Nothing changed: Save has nothing to write."),
        Some(Ok(pl)) => {
            caps(ui, p, "Changes");
            for c in &pl.changes { ui.horizontal_wrapped(|ui| { let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover()); icons::paint(ui.painter(), r.center(), 4.5, Icon::Play, p.accent); ui.label(RichText::new(c).color(p.text)); }); }
            ui.add_space(8.0);
            caps(ui, p, "Written on Save");
            ui.label(RichText::new(pl.files().join(", ")).monospace().size(12.5).color(p.text));
            note(ui, p, None, "No other open file is saved.");
            ui.add_space(8.0);
            caps(ui, p, "Out of date after Save");
            ui.label(RichText::new(if pl.stale.is_empty() { "nothing".to_string() } else { pl.stale.join(", ") }).color(if pl.stale.is_empty() { p.dim } else { p.warn }));
            for n in &pl.notes { ui.add_space(4.0); note(ui, p, Some(false), n); }
            if st.open_pins { ui.add_space(4.0); note(ui, p, None, "Pin Assignment opens after Save."); }
        }
        Some(Err(e)) => note(ui, p, Some(true), e),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn led4_copy(tag: &str) -> Project {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("core").join("tests").join("fixtures").join("led4");
        let d = std::env::temp_dir().join(format!("similera-ep-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        for e in similera_core::fsx::read_dir(&src).unwrap() { let e = e.unwrap(); if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), d.join(e.file_name())).unwrap(); } }
        Project::load(&d).unwrap()
    }
    fn snapshot(p: &Project) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<(String, Vec<u8>)> = similera_core::fsx::read_dir(&p.dir).unwrap().flatten().filter(|e| e.path().fs_is_file()).map(|e| (e.file_name().to_string_lossy().to_string(), similera_core::fsx::read(e.path()).unwrap())).collect();
        v.sort();
        v
    }

    #[test]
    fn u5_apply_writes_proj_and_only_changed_keys() {
        let mut p = led4_copy("keys");
        // keys the wizard does not know about stay, in their order
        p.set("suppress", "LNT-001/x"); p.set("runs_keep", "7"); p.save_proj_file().unwrap();
        let mut p = Project::load(&p.dir).unwrap();
        let before = similera_core::fsx::read_to_string(p.dir.join("similera.proj")).unwrap();
        // an unsaved edit in another file is not saved by Apply
        let vi = p.docs.iter().position(|d| d.name == "led4.v").unwrap();
        p.docs[vi].text.push_str("// unsaved\n");
        let base = Draft::of(&p);
        let mut d = base.clone();
        assert!(plan(&p, &base, &d).unwrap().is_empty(), "no change, nothing to write");
        d.name = "LED demo".into();
        let pl = plan(&p, &base, &d).unwrap();
        assert!(pl.xdc.is_none() && pl.copies.is_empty() && pl.stale.is_empty(), "{pl:?}");
        assert_eq!(pl.files(), vec!["similera.proj".to_string()]);
        let disk_before = snapshot(&p);
        assert_eq!(apply(&mut p, &pl).unwrap(), vec!["similera.proj".to_string()]);
        let after = similera_core::fsx::read_to_string(p.dir.join("similera.proj")).unwrap();
        assert!(after.contains("name=LED demo"));
        // only the name line differs; every other line stays, in its order
        let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().filter(|l| !l.starts_with("name=")).collect(), after.lines().filter(|l| !l.starts_with("name=")).collect());
        assert_eq!(a, b);
        // no other file was written
        for ((n0, b0), (n1, b1)) in disk_before.iter().zip(snapshot(&p).iter()) { assert_eq!(n0, n1); if n0 != "similera.proj" { assert_eq!(b0, b1, "{n0} unchanged"); } }
        assert!(p.docs[vi].text != p.docs[vi].saved, "the unsaved edit stays unsaved");
        // leaving a file out writes exclude= and marks the steps
        similera_core::fsx::write(p.dir.join("extra.v"), "module extra(input a, output b); assign b = a; endmodule\n").unwrap();
        let p = Project::load(&p.dir).unwrap();
        let base = Draft::of(&p);
        let mut d = base.clone();
        d.exclude.push("extra.v".into());
        let pl = plan(&p, &base, &d).unwrap();
        assert!(pl.proj_text.as_deref().unwrap().contains("exclude=extra.v") && pl.changes.iter().any(|c| c == "Left out of the project: extra.v"), "{pl:?}");
        assert_eq!(pl.stale, vec!["Simulation", "Synthesis", "Implementation", "Bitstream"]);
        // the last design file cannot be left out
        d.exclude.push("led4.v".into());
        assert!(plan(&p, &base, &d).unwrap_err().contains("every design file"));
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u5_cancel_writes_nothing() {
        let p = led4_copy("cancel");
        let disk = snapshot(&p);
        let ctx = egui::Context::default();
        let pal = crate::theme::palette_by_id("dark");
        let mut st = State::default();
        st.open_for(&p);
        st.cur.name = "changed".into(); st.cur.part = "xc7a50tcsg324-1".into(); st.cur.period = "50".into();
        let key = |k: egui::Key| vec![egui::Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }, egui::Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }];
        let frame = |st: &mut State, ev: Vec<egui::Event>| {
            for k in 0..3 {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
                if k == 0 { input.events = ev.clone(); }
                let mut o = ctx.run_ui(input, |ui| { let r = show(ui.ctx(), st, &pal, &p, None); assert!(matches!(r, Out::None)); });
                o.textures_delta.clear();
            }
        };
        for pg in 0..PAGES.len() { st.page = pg; frame(&mut st, vec![]); }
        // 9f: every page has a tab, also in a narrow window, and a changed one says so
        let c2 = egui::Context::default(); c2.enable_accesskit();
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(390.0, 700.0)));
        let mut names: Vec<String> = vec![];
        for _ in 0..3 {
            let mut o = c2.run_ui(input.clone(), |ui| { let _ = show(ui.ctx(), &mut st, &pal, &p, None); });
            o.textures_delta.clear();
            names = o.platform_output.accesskit_update.map(|u| u.nodes.iter().filter_map(|(_, n)| n.label().map(str::to_string)).collect()).unwrap_or(names);
        }
        for n in ["Name, changed", "Sources", "Board, changed", "Constraints, changed", "Summary", "Save"] { assert!(names.iter().any(|x| x == n), "{n} not in {names:?}"); }
        assert!(st.edited() && st.page_changed(0) && st.page_changed(2) && st.page_changed(3) && !st.page_changed(1));
        frame(&mut st, key(egui::Key::Escape));
        assert!(st.open && st.confirm, "edited: Esc asks first");
        st.confirm = false; st.open = false; // Discard
        assert_eq!(snapshot(&p), disk, "nothing was written");
        // untouched: Esc closes at once; switching the unit of the clock field is not a change
        st.open_for(&p);
        st.cur.mhz = false; st.cur.period = "10".into();
        assert!(!st.edited(), "100 MHz shown as 10 ns is the same period");
        frame(&mut st, key(egui::Key::Escape));
        assert!(!st.open && !st.confirm);
        assert_eq!(snapshot(&p), disk);
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u8b_maximize_fills_the_main_area_and_restore_brings_back_the_size() {
        let p = led4_copy("maxed");
        let ctx = egui::Context::default();
        let pal = crate::theme::palette_by_id("dark");
        let mut st = State::default();
        st.open_for(&p);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 1000.0));
        let frames = |st: &mut State| {
            for _ in 0..3 {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(screen);
                let mut o = ctx.run_ui(input, |ui| { let _ = show(ui.ctx(), st, &pal, &p, None); });
                o.textures_delta.clear();
            }
        };
        frames(&mut st);
        let normal = st.rect.expect("drawn");
        assert!(normal.width() < 1000.0, "normal size first: {normal:?}");
        st.maxed = true;
        frames(&mut st);
        let big = st.rect.unwrap();
        let avail = screen.shrink(16.0);
        assert!((big.width() - avail.width()).abs() < 2.0 && (big.left() - avail.left()).abs() < 2.0, "maximized: {big:?} vs {avail:?}");
        st.maxed = false;
        frames(&mut st);
        let back = st.rect.unwrap();
        assert!((back.min - normal.min).length() < 1.0 && (back.size() - normal.size()).length() < 1.0, "restored: {back:?} vs {normal:?}");
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u5_part_change_lists_synth_impl_bit_stale() {
        let p = led4_copy("stale");
        let base = Draft::of(&p);
        let mut d = base.clone();
        d.part = "xc7a50tcsg324-1".into();
        let pl = plan(&p, &base, &d).unwrap();
        assert_eq!(pl.stale, vec!["Synthesis", "Implementation", "Bitstream"]);
        assert!(pl.changes.iter().any(|c| c.starts_with("Part: xc7a100tcsg324-1 -> xc7a50tcsg324-1")), "{:?}", pl.changes);
        // the clock alone: implementation and bitstream
        let mut d = base.clone();
        d.period = "50".into();
        let pl = plan(&p, &base, &d).unwrap();
        assert_eq!(pl.stale, vec!["Implementation", "Bitstream"]);
        // the simulation top alone: simulation
        similera_core::fsx::write(p.dir.join("tb_other.sv"), "module tb_other; endmodule\n").unwrap();
        let p = Project::load(&p.dir).unwrap();
        let base = Draft::of(&p);
        let mut d = base.clone();
        d.sim_top = "tb_other".into();
        assert_eq!(plan(&p, &base, &d).unwrap().stale, vec!["Simulation"]);
        d.sim_top = "no_such_tb".into();
        assert!(plan(&p, &base, &d).unwrap_err().contains("simulation top"));
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u5_board_change_reports_pin004() {
        let p = led4_copy("pins");
        let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("core").join("tests").join("fixtures");
        let reg = Registry::from_dirs(&fx.join("packs-test"), &fx.join("boards-test"), similera_core::bundle::Tools::from_bundle(Path::new("C:\\similera fake bundle")));
        // the Nexys A7 itself: every pin of led4.xdc is on it
        let nexys = board_pack(Some(&reg), "nexys_a7_100").expect("built-in board");
        assert!(pins_not_on_board(&p, &nexys).is_empty());
        // a board without the Nexys pins: each pin of led4.xdc is PIN-004
        let dummy = board_pack(Some(&reg), "dummy_board").expect("the test board");
        let bad = pins_not_on_board(&p, &dummy);
        assert!(!bad.is_empty() && bad.iter().all(|m| m.contains("is not a pin the board `dummy_board` lists")), "{bad:?}");
        assert!(bad.iter().any(|m| m.contains("`clk`")), "{bad:?}");
        // drawn on the Board page with the switch to open Pin Assignment
        let mut st = State::default();
        st.open_for(&p);
        st.cur.board = "dummy_board".into(); st.page = 2; st.open_pins = true;
        let ctx = egui::Context::default();
        let pal = crate::theme::palette_by_id("dark");
        let mut texts: Vec<String> = vec![];
        for _ in 0..3 { // a window draws its contents from its second frame (the first one measures it)
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
            let mut o = ctx.run_ui(input, |ui| { let _ = show(ui.ctx(), &mut st, &pal, &p, Some(&reg)); });
            o.textures_delta.clear();
            texts = o.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        }
        assert!(texts.iter().any(|t| t.starts_with("PIN-004")), "{texts:?}");
        assert!(texts.iter().any(|t| t.starts_with("Open Pin Assignment after Save")));
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u5_clock_period_rewrites_the_chosen_xdc_only() {
        let mut p = led4_copy("clock");
        // a second constraints file, chosen with constraints=: the period goes there, led4.xdc stays as it is
        let other = "set_property PACKAGE_PIN E3 [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports clk]\ncreate_clock -period 20.000 [get_ports clk]\n";
        similera_core::fsx::write(p.dir.join("other.xdc"), other).unwrap();
        p.set("constraints", "other.xdc"); p.save_proj_file().unwrap();
        let mut p = Project::load(&p.dir).unwrap();
        let led_xdc = similera_core::fsx::read(p.dir.join("led4.xdc")).unwrap();
        let proj_before = similera_core::fsx::read(p.dir.join("similera.proj")).unwrap();
        let mut st = State::default();
        st.open_for(&p);
        assert_eq!(st.cur.period, "50.0", "the field shows the chosen file's clock in MHz");
        st.cur.period = "125".into();
        st.refresh(&p);
        let Some(Ok(pl)) = st.plan.clone() else { panic!("{:?}", st.plan) };
        assert_eq!(pl.files(), vec!["other.xdc".to_string()], "only the chosen constraints file: similera.proj is not written");
        assert_eq!(pl.stale, vec!["Implementation", "Bitstream"]);
        apply(&mut p, &pl).unwrap();
        let o = similera_core::fsx::read_to_string(p.dir.join("other.xdc")).unwrap();
        assert!(o.contains("create_clock -period 8.0 [get_ports clk]"), "{o}");
        assert_eq!(similera_core::fsx::read(p.dir.join("led4.xdc")).unwrap(), led_xdc, "the other constraints file is untouched");
        assert_eq!(similera_core::fsx::read(p.dir.join("similera.proj")).unwrap(), proj_before);
        let i = p.docs.iter().position(|d| d.name == "other.xdc").unwrap();
        assert_eq!(p.docs[i].text, p.docs[i].saved, "written through save_doc: the document is saved");
        // choosing led4.xdc refills the field from it
        let mut st = State::default();
        st.open_for(&p);
        st.cur.constraints = "led4.xdc".into();
        st.refresh(&p);
        assert_eq!(st.cur.period, "100.0");
        let Some(Ok(pl)) = st.plan.clone() else { panic!() };
        assert!(pl.xdc.is_none() && pl.proj_text.as_deref().unwrap().contains("constraints=led4.xdc"), "{pl:?}");
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }

    #[test]
    fn u5_board_clock_and_import() {
        let p = led4_copy("import");
        // a project without constraints: the board clock writes <top>.xdc
        similera_core::fsx::remove_file(p.dir.join("led4.xdc")).unwrap();
        let p = Project::load(&p.dir).unwrap();
        let base = Draft::of(&p);
        let mut d = base.clone();
        d.board = "nexys_a7_100".into(); d.add_clock = true;
        let pl = plan(&p, &base, &d).unwrap();
        let x = pl.xdc.as_ref().unwrap();
        assert!(x.new && x.name == "led4.xdc" && x.text.contains("PACKAGE_PIN E3 [get_ports clk]") && x.text.contains("create_clock"), "{x:?}");
        assert!(pl.proj_text.as_deref().unwrap().contains("constraints=led4.xdc"));
        // importing a file with the name of one in the folder is refused; another name is copied in
        let src = std::env::temp_dir().join(format!("similera-ep-src-{}", std::process::id()));
        similera_core::fsx::create_dir_all(&src).unwrap();
        similera_core::fsx::write(src.join("vendor.xdc"), "set_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports clk]\n").unwrap();
        let mut d = base.clone();
        d.import = src.join("vendor.xdc").display().to_string();
        let pl = plan(&p, &base, &d).unwrap();
        assert!(pl.xdc.as_ref().unwrap().new && pl.notes.iter().any(|n| n.contains("-dict")), "{pl:?}");
        let mut p2 = Project::load(&p.dir).unwrap();
        apply(&mut p2, &pl).unwrap();
        assert!(p.dir.join("vendor.xdc").fs_exists() && similera_core::fsx::read_to_string(p.dir.join("similera.proj")).unwrap().contains("constraints=vendor.xdc"));
        assert!(plan(&p2, &Draft::of(&p2), &Draft { import: src.join("vendor.xdc").display().to_string(), ..Draft::of(&p2) }).unwrap_err().contains("already in the project folder"));
        let _ = similera_core::fsx::remove_dir_all(&src);
        let _ = similera_core::fsx::remove_dir_all(&p.dir);
    }
}
