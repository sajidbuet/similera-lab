// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// New Project wizard (spec 4.3, GB-W1): six pages (name and location, type, sources, board, constraints, summary). It only gathers choices and shows the plan
// of `similera_core::newproject::plan`; nothing is written until Create, and Cancel (or Esc) leaves no file behind. The same code creates the project as
// `similera-cli new`. Drawn like Settings: a step list on the left (like the category list), a scrolling body, a button row pinned at the bottom; every colour
// comes from the Palette, so all themes work.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::config::NewDefaults;
use crate::icons::{self, Icon};
use crate::theme::Palette;
use crate::{syntax, wave};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use similera_core::newproject::{self as np, Constraints, NewSpec, Planned, Starter};
use similera_core::templates::{self, Template};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The board comes before the project type (author 2027-01-02): the examples of the next step are those of the chosen board.
const PAGES: [&str; 6] = ["Name and location", "Board", "Project type", "Sources", "Constraints", "Summary"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Rtl, Example }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Src { Template, Files, Empty }

pub struct State {
    pub open: bool,
    page: usize,
    reached: usize,
    pub name: String,
    pub parent: String,
    kind: Kind,
    example: usize,
    src: Src,
    templ: String,
    vals: BTreeMap<String, String>,
    vals_for: String,
    pub(crate) files: Vec<PathBuf>,   // SIMILERA Web: the browser's picker adds to it (main.rs web_picked)
    top: String,
    board: usize,
    cons: usize, // 0 the example's own, 1 board clock, 2 none, 3 import
    import: String,
    err: Option<String>,
    plan: Option<Result<Planned, np::PrjError>>,
    dirty: bool,
    tpls: Vec<Template>,
    focus_first: bool,
    confirm: bool,
    base: String, // what the fields looked like when the wizard opened: Esc asks before discarding only when something differs
    keys: Vec<(String, String)>, // U-4b (D8): the New project defaults' limits, written into similera.proj at creation
    samples: Option<PathBuf>, // U-6 (D2): the bundle's samples folder, where the sample examples are copied from
    cons_auto: bool,  // S25: an RTL project's constraints follow the top module (board clock with a clock port, else none) until the author picks one
    raise: bool,      // S22: bring the window to the top once when it opens
    cons_err: bool,   // the plan's error comes from the constraints choice (without constraints the plan is fine)
    path_txt: String, // S28: a source file path typed on the Sources page (forward slashes accepted)
    moved: Option<(String, String)>, // an example's folder was taken: (the usual location, the location proposed instead)
}

impl State {
    pub fn new(parent: &str) -> State {
        State { open: false, page: 0, reached: 0, name: "my_design".into(), parent: parent.into(), kind: Kind::Rtl, example: 0, src: Src::Template, templ: "counter".into(), vals: BTreeMap::new(), vals_for: String::new(), files: vec![], top: String::new(), board: 0, cons: 0, import: String::new(), err: None, plan: None, dirty: true, tpls: vec![], focus_first: true, confirm: false, base: String::new(), keys: vec![], samples: None, cons_auto: true, raise: false, cons_err: false, path_txt: String::new(), moved: None }
    }
    pub fn open_dialog(&mut self, bundle: Option<&Path>) { self.open_with(bundle, &NewDefaults::default()); }

    /// U-4b: opens the wizard at the New project defaults (Settings > New project); empty values give the built-in choices. Every opening starts
    /// from them again.
    pub fn open_with(&mut self, bundle: Option<&Path>, d: &NewDefaults) {
        self.name = "my_design".into();
        // the location proposed for one example only is not the start of the next project
        if let Some((home, there)) = self.moved.take() { if self.parent == there { self.parent = home; } }
        if !d.location.trim().is_empty() { self.parent = d.location.trim().to_string(); }
        self.board = np::boards().iter().position(|b| b.id == d.board).unwrap_or(0);
        // S25: the built-in choice (no default set) is an RTL project from a template; "example" starts from an example
        (self.kind, self.src) = match d.starter.as_str() { "example" => (Kind::Example, Src::Template), "files" => (Kind::Rtl, Src::Files), "empty" => (Kind::Rtl, Src::Empty), _ => (Kind::Rtl, Src::Template) };
        self.example = np::EXAMPLES.iter().position(|e| e.id == d.example).unwrap_or(0);
        self.samples = bundle.map(|b| b.join("samples"));
        self.templ = if d.template.is_empty() { "counter".into() } else { d.template.clone() };
        self.cons = match d.constraints.as_str() { "board_clock" => 1, "none" => 2, "import" => 3, _ => 0 };
        self.cons_auto = d.constraints.is_empty() || d.constraints == "own";
        self.raise = true; self.path_txt.clear();
        self.import.clear(); self.top.clear();
        self.keys = d.limits.iter().map(|(k, v)| (k.clone(), v.to_string())).collect();
        self.open = true; self.page = 0; self.reached = 0; self.err = None; self.dirty = true; self.files.clear(); self.vals_for.clear(); self.focus_first = true; self.confirm = false;
        self.tpls = templates::all(bundle, templates::user_dir().as_deref()).into_iter().filter(|t| t.test == "elab").collect();
        if d.example.is_empty() { self.fix_example(); } else { self.fix_board(); }
        if !self.tpls.iter().any(|t| t.id == self.templ) { self.templ = self.tpls.first().map(|t| t.id.clone()).unwrap_or_default(); }
        self.base = self.fingerprint();
    }

    /// U-6: a Welcome card. The wizard opens at the New project defaults with this example chosen and a name of its own; the author picks the
    /// folder, and Create copies the example there (the shipped copy is never opened in place).
    pub fn open_example(&mut self, bundle: Option<&Path>, d: &NewDefaults, id: &str) {
        self.open_with(bundle, d);
        if let Some(i) = np::EXAMPLES.iter().position(|e| e.id == id) {
            self.kind = Kind::Example; self.example = i; self.cons = 0;
            self.name = id.replace('-', "_");
            self.free_location();
            self.fix_board();
            self.base = self.fingerprint();
            // 9f: a sample needs no answers, so it opens on the summary (one click on Create); the steps before it can still be opened at the left
            self.reached = PAGES.len() - 1;
            if self.blocker(0).is_none() { self.page = PAGES.len() - 1; }
        }
    }

    /// An example keeps its own name (the lab guide, the module and the files use it), so when its folder is taken the next free location is
    /// proposed: `projects\led4_2\led4`. In 1.0.2 the card opened with "already holds a project" and Next was grey.
    fn free_location(&mut self) {
        let taken = |d: &Path| destination_note(d).is_some_and(|n| n.0 == Dest::Bad);
        let home = self.parent.trim().to_string();
        if home.is_empty() || !taken(&self.dir()) { return; }
        let there = (2..100).map(|k| Path::new(&home).join(format!("{}_{k}", self.name))).find(|p| !taken(&p.join(&self.name)) && !p.join("similera.proj").fs_exists() && !p.fs_is_file());
        if let Some(t) = there { let t = t.display().to_string(); self.parent = t.clone(); self.moved = Some((home, t)); }
    }

    fn chosen_example(&self) -> Option<&'static np::Example> { if self.kind == Kind::Example { np::EXAMPLES.get(self.example) } else { None } }

    /// An example has files for certain boards only: when the chosen board is not one of them, its usual board is selected.
    fn fix_board(&mut self) {
        let Some(e) = self.chosen_example() else { return };
        let bl = np::boards();
        let now = bl.get(self.board).map_or("", |b| b.id.as_str());
        if !e.fits(now) { if let Some(i) = bl.iter().position(|x| x.id == e.boards[0]) { self.board = i; } }
    }
    /// The examples of the chosen board, as indices of the list.
    fn examples_here(&self) -> Vec<usize> {
        let bl = np::boards();
        let now = bl.get(self.board).map_or("", |b| b.id.as_str());
        (0..np::EXAMPLES.len()).filter(|i| np::EXAMPLES[*i].fits(now)).collect()
    }
    /// The board was chosen: an example that is not written for it gives way to the first one that is.
    fn fix_example(&mut self) {
        if self.kind != Kind::Example { return; }
        let v = self.examples_here();
        if !v.contains(&self.example) { if let Some(i) = v.first() { self.example = *i; } }
    }
    /// The ending of the chosen board's pin file (`xdc`, `cst`).
    fn pin_ending(&self) -> String { np::boards().get(self.board).map_or("xdc".into(), |b| similera_core::pack::pin_file(&b.part, None)) }

    /// The project type. A constraints choice made for the other type does not carry over: an example starts with its own constraint file, an RTL
    /// project with the automatic choice.
    fn set_kind(&mut self, k: Kind) {
        if self.kind != k { self.cons = 0; self.cons_auto = true; }
        self.kind = k;
        self.fix_example();
    }

    fn fingerprint(&self) -> String {
        // S25: a constraints choice made automatically is not an edit (Esc does not ask about it)
        let cons = if self.auto_cons() { usize::MAX } else { self.cons };
        format!("{}|{}|{}|{}|{}|{}|{:?}|{}|{}|{}|{}|{}", self.name, self.parent, self.kind == Kind::Example, self.example, self.src as u8, self.templ, self.vals, self.files.len(), self.top, self.board, cons, self.import)
    }
    /// S25: the constraints of an RTL project are chosen from the top module (the author has not picked one).
    fn auto_cons(&self) -> bool { self.cons_auto && self.kind == Kind::Rtl }
    /// True when the author changed something since the wizard opened (Esc then asks before discarding).
    pub fn edited(&self) -> bool { self.fingerprint() != self.base }

    fn dir(&self) -> PathBuf { Path::new(self.parent.trim()).join(self.name.trim()) }

    pub fn spec(&self) -> NewSpec {
        let mut s = NewSpec::new(self.dir(), &self.name);
        // the index counts the boards of the chooser (the installed board packs), not the built-in list
        let bl = np::boards();
        if let Some(b) = bl.get(self.board.min(bl.len().saturating_sub(1))) { s.board = b.id.clone(); }
        s.starter = match self.kind {
            Kind::Example => Starter::Example(np::EXAMPLES[self.example.min(np::EXAMPLES.len() - 1)].id.into()),
            Kind::Rtl => match self.src { Src::Template => Starter::Template { id: self.templ.clone(), values: self.vals.clone() }, Src::Files => Starter::Sources(self.files.clone()), Src::Empty => Starter::Empty },
        };
        s.constraints = match self.cons { 0 if self.kind == Kind::Example => Constraints::Example, 3 if !self.import.trim().is_empty() => Constraints::Import(crate::dlgutil::typed_path(&self.import)), 2 => Constraints::None, 1 => Constraints::BoardClock, _ => if self.kind == Kind::Example { Constraints::Example } else { Constraints::BoardClock } };
        if self.kind == Kind::Rtl && !self.top.trim().is_empty() { s.top = Some(self.top.trim().to_string()); }
        s.keys = self.keys.clone();
        s.samples = self.samples.clone();
        if let Some(e) = self.chosen_example() { s.board = e.board_for(&s.board).to_string(); }
        s
    }

    fn refresh(&mut self) {
        if !self.dirty { return; }
        self.plan = Some(np::plan(&self.spec()));
        self.dirty = false;
        // S25: the board clock when the top module has a clock port, else none (a gate gets no clock constraint and no PRJ-006 note)
        if self.auto_cons() {
            if let Some(Ok(pl)) = &self.plan {
                let want = if has_clock_port(pl) { 1 } else { 2 };
                if self.cons != want { self.cons = want; self.plan = Some(np::plan(&self.spec())); }
            }
        }
        self.cons_err = matches!(&self.plan, Some(Err(e)) if e.id == "PRJ-005") && { let mut s = self.spec(); s.constraints = Constraints::None; np::plan(&s).is_ok() };
    }

    /// What blocks leaving page `page` (the reason shown next to the button and as its tooltip), `None` when Next may be used.
    fn blocker(&self, page: usize) -> Option<String> {
        match page {
            0 => np::validate_name(&self.name).err().map(|e| e.to_string())
                .or_else(|| if self.parent.trim().is_empty() { Some("choose a location".into()) } else { None })
                .or_else(|| nearest_existing(Path::new(self.parent.trim())).filter(|a| !a.fs_is_dir()).map(|a| format!("{} is a file, a project cannot be created below it", a.display())))
                .or_else(|| destination_note(&self.dir()).filter(|d| d.0 == Dest::Bad).map(|d| d.1)),
            2 => if self.kind == Kind::Example && !self.examples_here().contains(&self.example) { Some("there is no example for this board: choose RTL project".into()) } else { None },
            3 => match &self.plan { Some(Err(e)) if e.id == "TPL-001" || (e.id == "PRJ-005" && !self.cons_err) => Some(e.to_string()), _ => if self.kind == Kind::Rtl && self.src == Src::Files && self.files.is_empty() { Some("add at least one file".into()) } else { None } },
            4 => if self.cons == 3 && self.import.trim().is_empty() { Some(format!("choose a .{} file", self.pin_ending())) } else { match &self.plan { Some(Err(e)) if self.cons_err => Some(e.to_string()), _ => None } },
            5 => match &self.plan { Some(Ok(_)) => None, Some(Err(e)) => Some(e.to_string()), None => Some("planning".into()) },
            _ => None,
        }
    }
}

/// `Failed`: Create was pressed and the project was not written; the reason (also shown beside the wizard's buttons) for Messages (S22).
pub enum Out { None, Created(PathBuf, Vec<String>), Failed(String) }

// ------------------------------------------------------------------------------------------------------------- small widgets (all colours from the Palette)

fn mix(a: Color32, b: Color32, t: f32) -> Color32 { let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8; Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b())) }
fn luma(c: Color32) -> f32 { let l = |v: u8| { let s = v as f32 / 255.0; if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } }; 0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b()) }
/// Black or white, whichever reads better on `bg` (the text of the primary button, which sits on the theme's accent).
fn ink_on(bg: Color32) -> Color32 { let (dark, light) = (Color32::from_rgb(8, 12, 20), Color32::WHITE); let l = luma(bg); if (l + 0.05) / (luma(dark) + 0.05) >= (luma(light) + 0.05) / (l + 0.05) { dark } else { light } }

/// A button of the wizard's footer: `primary` is filled with the accent. A disabled button shows `tip` as the reason.
pub(crate) fn button(ui: &mut Ui, p: &Palette, label: &str, primary: bool, enabled: bool, tip: &str) -> bool {
    let font = FontId::proportional(14.0);
    let g = ui.painter().layout_no_wrap(label.into(), font.clone(), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 30.0).max(88.0), 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let resp = resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::NotAllowed });
    let down = enabled && resp.is_pointer_button_down_on();
    let (fill, line, ink) = if !enabled { (p.raised, p.border, p.dim) }
        else if primary { let f = if down { mix(p.accent, Color32::BLACK, 0.25) } else if resp.hovered() { mix(p.accent, Color32::WHITE, 0.18) } else { p.accent }; (f, f, ink_on(p.accent)) }
        else { (if down { p.accent_soft } else if resp.hovered() { p.hover } else { p.raised }, if resp.hovered() { p.accent } else { p.border }, p.text) };
    ui.painter().rect_filled(r, CornerRadius::same(6), fill);
    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, line), StrokeKind::Inside);
    if resp.has_focus() { ui.painter().rect_stroke(r.expand(2.0), CornerRadius::same(8), Stroke::new(2.0, p.accent), StrokeKind::Outside); }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if !tip.is_empty() { let _ = resp.clone().on_hover_text(tip); }
    enabled && resp.clicked()
}

/// A line under a field: an icon and a message in the colour of its severity (`Some(true)` error, `Some(false)` caution, `None` hint).
pub(crate) fn note(ui: &mut Ui, p: &Palette, sev: Option<bool>, text: &str) {
    ui.horizontal_wrapped(|ui| {
        let (c, ic) = match sev { Some(true) => (p.err, Some(Icon::Error)), Some(false) => (p.warn, Some(Icon::Warn)), None => (p.dim, None) };
        if let Some(ic) = ic { let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover()); icons::paint(ui.painter(), r.center(), 5.5, ic, c); }
        ui.label(RichText::new(text).size(12.5).color(c));
    });
}

pub(crate) fn caps(ui: &mut Ui, p: &Palette, t: &str) { ui.label(RichText::new(t.to_uppercase()).size(11.5).color(p.dim)); }

/// A card whose height follows its text: each line is (text, font, colour) wrapped to the card's width; an optional footer chip with a short note is
/// drawn under the lines. Used for every choice of the wizard so nothing is clipped at a narrow width or a large interface scale.
fn text_card(ui: &mut Ui, p: &Palette, width: f32, selected: bool, label: &str, tip: &str, lines: &[(&str, FontId, Color32)], footer: Option<(&str, Color32, &str)>) -> egui::Response {
    const PAD: f32 = 12.0;
    let w = width.max(120.0);
    let galleys: Vec<_> = lines.iter().map(|(t, f, c)| ui.painter().layout((*t).into(), f.clone(), *c, w - 2.0 * PAD)).collect();
    let mut h = 2.0 * 9.0 + galleys.iter().map(|g| g.size().y).sum::<f32>() + 3.0 * galleys.len().saturating_sub(1) as f32;
    if footer.is_some() { h += 30.0; }
    let (r, resp) = ui.allocate_exact_size(vec2(w, h.max(44.0)), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    crate::a11y::selected(&resp, label, selected);
    ui.painter().rect_filled(r, CornerRadius::same(6), if selected { p.accent_soft } else if resp.hovered() { p.hover } else { p.panel });
    ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(if selected { 2.0 } else { 1.0 }, if selected || resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside);
    if resp.has_focus() { ui.painter().rect_stroke(r.expand(2.0), CornerRadius::same(8), Stroke::new(2.0, p.accent), StrokeKind::Outside); }
    let mut y = r.top() + 9.0;
    for g in galleys { let gh = g.size().y; ui.painter().galley(pos2(r.left() + PAD, y), g, Color32::PLACEHOLDER); y += gh + 3.0; }
    if let Some((chip_text, c, note_text)) = footer {
        let cx = chip(ui, pos2(r.left() + PAD, y + 12.0), chip_text, c);
        let g = ui.painter().layout(note_text.into(), FontId::proportional(11.5), p.dim, (w - cx - 3.0 * PAD).max(60.0));
        ui.painter().galley(pos2(r.left() + PAD + cx + 8.0, y + 12.0 - g.size().y / 2.0), g, p.dim);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label));
    resp
}

/// A small status chip at `pos` (left edge, vertical centre); returns its width.
fn chip(ui: &Ui, pos: egui::Pos2, text: &str, c: Color32) -> f32 {
    let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(11.5), c);
    let r = Rect::from_min_size(pos2(pos.x, pos.y - 9.0), vec2(g.size().x + 14.0, 18.0));
    ui.painter().rect_filled(r, CornerRadius::same(9), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 36));
    ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, c), StrokeKind::Inside);
    ui.painter().galley(pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, c);
    r.width()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest { New, Empty, Bad }

/// Destination check shown on the first page (no side effect).
fn destination_note(dir: &Path) -> Option<(Dest, String)> {
    if dir.join("similera.proj").fs_exists() { return Some((Dest::Bad, format!("{} already holds a project", dir.display()))); }
    if dir.fs_is_file() { return Some((Dest::Bad, format!("{} is a file", dir.display()))); }
    if dir.fs_is_dir() { let n = similera_core::fsx::read_dir(dir).map(|r| r.count()).unwrap_or(0); if n > 0 { return Some((Dest::Bad, format!("the folder exists and is not empty ({n} entries)"))); } return Some((Dest::Empty, "the folder exists and is empty: it will be used".into())); }
    let _ = Dest::New;
    None
}

/// The nearest folder that exists above `dir` (a location below a file can never be created).
fn nearest_existing(dir: &Path) -> Option<PathBuf> { let mut d = Some(dir); while let Some(x) = d { if x.fs_exists() { return Some(x.to_path_buf()); } d = x.parent(); } None }

/// S25: whether the planned top module has a 1-bit clock input (the rule `newproject` uses for "The board's clock only").
fn has_clock_port(pl: &Planned) -> bool {
    use similera_core::project::{self, Kind as DocKind};
    if pl.top.is_empty() { return false; }
    pl.files.iter().filter(|(n, b)| !n.contains('/') && matches!(project::classify_text(n, &String::from_utf8_lossy(b)), Some((_, DocKind::Design))))
        .map(|(_, b)| String::from_utf8_lossy(b).to_string())
        .filter(|t| project::module_names(t).iter().any(|m| *m == pl.top))
        .any(|t| project::parse_ports(&t, &pl.top).iter().any(|p| p.input && p.width == 1 && np::is_clock_name(&p.name)))
}

pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, logo: Option<&[TextureHandle; 2]>, pick_folder: &dyn Fn(&str, &str) -> Option<PathBuf>) -> Out {
    let mut out = Out::None;
    if !st.open { return out; }
    let mut open = true;
    st.refresh();
    let (mut go_next, mut go_back, mut go_create, mut cancel) = (false, false, false, false);
    // S13: inside the part of the window the taskbar does not cover
    let avail = crate::dlgutil::dialog_area(ctx).shrink(8.0);
    let size = vec2(780.0f32.min(avail.width()), 580.0f32.min(avail.height()));
    let blocker = st.blocker(st.page);
    let last = st.page + 1 == PAGES.len();
    // S22, S23: the wizard is modal. It sits on the foreground layer and is the modal layer, so nothing behind it (Flow Navigator, panes, other
    // dialogs, a pane overlay) takes a click while it is open; its own popups (they open above it) still work. It is raised once when it opens.
    // egui's modal layer only keeps the keyboard focus out of the layers behind; the pointer is stopped by a backdrop that covers the whole
    // window (above every ordinary window, below the wizard) and takes every click and drag that misses the wizard
    let layer = egui::LayerId::new(egui::Order::Foreground, wizard_id());
    if std::mem::take(&mut st.raise) { ctx.move_to_top(layer); }
    let back = egui::LayerId::new(egui::Order::Middle, egui::Id::new("New Project backdrop"));
    ctx.move_to_top(back);
    let screen = ctx.content_rect();
    egui::Area::new(back.id).order(egui::Order::Middle).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(48));
    });
    let resp = egui::Window::new("New Project").id(wizard_id()).order(egui::Order::Foreground).open(&mut open).collapsible(false).resizable(true).default_size(size).min_size(vec2(360.0f32.min(size.x), 240.0f32.min(size.y))).max_size(avail.size())
        .constrain_to(avail).default_pos(avail.center() - size * 0.5).show(ctx, |ui| {
        // ---- header: the small wordmark and the step
        ui.horizontal(|ui| {
            if let Some(l) = logo { let (r, _) = ui.allocate_exact_size(vec2(22.0 * 901.0 / 120.0, 22.0), Sense::hover()); crate::logo::paint_wordmark(ui.painter(), [&l[0], &l[1]], r, &p.logo); }
            let narrow = ui.available_width() < 330.0; // the step list is hidden below this width: the header then names the step
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(if narrow { format!("Step {} of {}: {}", st.page + 1, PAGES.len(), PAGES[st.page]) } else { format!("Step {} of {}", st.page + 1, PAGES.len()) }).size(12.0).color(p.dim)); });
        });
        ui.separator();
        let before = st.fingerprint();
        // the body height follows the window; the footer is pinned below it
        let body_h = (ui.available_height() - 58.0).max(80.0);
        let compact = ui.available_width() < 560.0; // a small window: no step list, the header names the step
        ui.horizontal_top(|ui| {
            // ---- step list (like the category list of Settings)
            if !compact { ui.allocate_ui_with_layout(vec2(176.0, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("wiz_steps").auto_shrink([false, false]).show(ui, |ui| {
                    for (i, n) in PAGES.iter().enumerate() {
                        let cur = i == st.page;
                        let done = i < st.page;
                        let (rr, r) = ui.allocate_exact_size(vec2(166.0, 30.0), Sense::click());
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{}. {}", i + 1, n)));
                        if cur { ui.painter().rect_filled(rr, CornerRadius::same(4), p.accent_soft); } else if r.hovered() { ui.painter().rect_filled(rr, CornerRadius::same(4), p.hover); }
                        if r.has_focus() { ui.painter().rect_stroke(rr, CornerRadius::same(4), Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                        // the mark on the left: a check for a finished step, a filled dot for the current one, a ring for the steps to come
                        let m = pos2(rr.left() + 14.0, rr.center().y);
                        if done { icons::paint(ui.painter(), m, 5.0, Icon::Check, p.ok); }
                        else if cur { ui.painter().circle_filled(m, 4.0, p.accent); }
                        else { ui.painter().circle_stroke(m, 4.0, Stroke::new(1.0, p.dim)); }
                        ui.painter().text(pos2(rr.left() + 30.0, rr.center().y), Align2::LEFT_CENTER, format!("{}. {}", i + 1, n), FontId::proportional(14.0), if cur || done { p.text } else { p.dim });
                        if r.clicked() && i != st.page && (i < st.page || (i <= st.reached && blocker.is_none())) { st.page = i; st.focus_first = true; st.confirm = false; }
                    }
                });
            }); }
            if !compact { let (r, _) = ui.allocate_exact_size(vec2(10.0, body_h), Sense::hover()); ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, p.border)); }
            ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| {
                egui::ScrollArea::vertical().id_salt("wiz_body").auto_shrink([false, false]).show(ui, |ui| { ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());
                    caps(ui, p, PAGES[st.page]);
                    ui.add_space(6.0);
                    match st.page {
                        0 => page_name(ui, st, p, pick_folder),
                        1 => page_board(ui, st, p),
                        2 => page_type(ui, st, p),
                        3 => page_sources(ui, st, p),
                        4 => page_constraints(ui, st, p),
                        _ => page_summary(ui, st, p),
                    }
                    if let Some(e) = &st.err { ui.add_space(8.0); note(ui, p, Some(true), e); }
                }); });
            });
        });
        if st.fingerprint() != before { st.dirty = true; st.err = None; }
        // ---- footer, pinned
        ui.separator();
        if st.confirm {
            ui.horizontal(|ui| {
                note(ui, p, Some(false), "Discard this new project? Nothing has been written yet.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, p, "Keep editing", true, true, "Go back to the wizard (Esc)") { st.confirm = false; }
                    if button(ui, p, "Discard", false, true, "Close the wizard and forget the choices") { cancel = true; }
                });
            });
        } else {
            ui.horizontal(|ui| {
                if button(ui, p, "Cancel", false, true, "Close without creating anything (Esc)") { if st.edited() { st.confirm = true; } else { cancel = true; } }
                // S22: why Create did not proceed stays beside the buttons (the body may be scrolled away from its note)
                let why = st.err.clone().or_else(|| blocker.clone());
                if let Some(b) = &why {
                    ui.add_space(8.0);
                    let room = (ui.available_width() - 250.0).max(40.0);
                    ui.allocate_ui(vec2(room, 30.0), |ui| { ui.add(egui::Label::new(RichText::new(b).size(12.0).color(p.err)).truncate()).on_hover_text(b); });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tip = blocker.clone().unwrap_or_else(|| if last { "Write the project folder (Enter)".into() } else { "Go to the next step (Enter)".into() });
                    if last { if button(ui, p, "Create", true, blocker.is_none(), &tip) { go_create = true; } }
                    else if button(ui, p, "Next ›", true, blocker.is_none(), &tip) { go_next = true; }
                    if button(ui, p, "‹ Back", false, st.page > 0, "Go to the previous step") { go_back = true; }
                });
            });
        }
    });
    // keyboard: Enter = Next / Create when valid, Esc = Cancel (asks first if something was edited); only while this window is the top one
    if st.open { ctx.memory_mut(|m| m.set_modal_layer(layer)); }
    if let Some(r) = &resp {
        let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground)) == Some(r.response.layer_id);
        if top {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { if st.confirm { st.confirm = false; } else if st.edited() { st.confirm = true; } else { cancel = true; } }
            else if !st.confirm && blocker.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) { if last { go_create = true; } else { go_next = true; } }
        }
    }
    // the window's own close button: asks first when something was edited
    if !open { if st.edited() { st.confirm = true; } else { cancel = true; } }
    if go_next { st.page = (st.page + 1).min(PAGES.len() - 1); st.reached = st.reached.max(st.page); st.dirty = true; st.focus_first = true; }
    if go_back && st.page > 0 { st.page -= 1; st.focus_first = true; }
    if go_create {
        let spec = st.spec();
        match np::create(&spec) {
            Ok(c) => { out = Out::Created(c.project.dir.clone(), c.notes.iter().map(|n| n.to_string()).collect()); st.open = false; return out; }
            Err(e) => { st.err = Some(e.to_string()); st.dirty = true; out = Out::Failed(e.to_string()); }
        }
    }
    if cancel { st.open = false; st.confirm = false; }
    out
}

/// The wizard's window id (and so its layer).
fn wizard_id() -> egui::Id { egui::Id::new("New Project") }

// ------------------------------------------------------------------------------------------------------------- pages

pub(crate) fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) { ui.horizontal(|ui| { ui.allocate_ui_with_layout(vec2(130.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.label(label); }); add(ui); }); }

fn page_name(ui: &mut Ui, st: &mut State, p: &Palette, pick_folder: &dyn Fn(&str, &str) -> Option<PathBuf>) {
    let w = (ui.available_width() - 130.0 - 110.0).clamp(160.0, 420.0);
    field(ui, "Project name", |ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(w).hint_text("my_design"));
        if st.focus_first { r.request_focus(); st.focus_first = false; }
    });
    match np::validate_name(&st.name) { Err(e) => note(ui, p, Some(true), &e.to_string()), Ok(()) => note(ui, p, None, "Also the folder name. Spaces and non-ASCII letters are fine.") }
    ui.add_space(8.0);
    field(ui, "Location", |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.parent).desired_width(w).hint_text("Folder that will hold the project"));
        if ui.add(egui::Button::new("Browse...")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if let Some(d) = pick_folder("Project location", &st.parent) { st.parent = d.display().to_string(); } }
    });
    if st.parent.trim().is_empty() { note(ui, p, Some(true), "choose a location"); }
    else if let Some(a) = nearest_existing(Path::new(st.parent.trim())) { if !a.fs_is_dir() { note(ui, p, Some(true), &format!("{} is a file, a project cannot be created below it", a.display())); } else { note(ui, p, None, "A missing folder is created."); } }
    ui.add_space(10.0);
    caps(ui, p, "Will be created at");
    egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(st.dir().display().to_string()).monospace().size(13.0).color(p.text)).wrap());
    });
    match destination_note(&st.dir()) {
        Some((Dest::Bad, n)) => note(ui, p, Some(true), &n),
        Some((_, n)) => note(ui, p, None, &n),
        None => { if nearest_existing(Path::new(st.parent.trim())).map_or(true, |a| a.fs_is_dir()) && !st.parent.trim().is_empty() { note(ui, p, None, "a new folder"); } }
    }
    if let Some((home, there)) = &st.moved { if st.parent == *there { note(ui, p, None, &format!("{} already holds a project named {}, so another folder is proposed.", home, st.name)); } }
    if !st.dir().to_string_lossy().is_ascii() { note(ui, p, Some(false), "The path has non-ASCII letters. The tools cannot open such paths, so the flow reaches the folder through an ASCII alias; the files stay where they are."); }
    ui.add_space(6.0);
    note(ui, p, None, "Not allowed in a name: \\ / : * ? \" < > | and & % ^ ! (Windows file names and cmd.exe).");
}

fn page_type(ui: &mut Ui, st: &mut State, p: &Palette) {
    let aw = ui.available_width();
    let w = if aw >= 480.0 { ((aw - 12.0) / 2.0).max(150.0) } else { aw };
    ui.horizontal_wrapped(|ui| {
        for (k, title, text) in [(Kind::Example, "From an example", "Design, testbench and constraints, ready to build."), (Kind::Rtl, "RTL project", "A template, files you already have, or an empty project.")] {
            let resp = text_card(ui, p, w, st.kind == k, title, "", &[(title, FontId::proportional(14.5), p.text), (text, FontId::proportional(12.5), p.dim)], None);
            if resp.clicked() { st.set_kind(k); }
        }
    });
    if st.kind == Kind::Example {
        ui.add_space(10.0);
        let list = st.examples_here();
        let board = np::boards().get(st.board).map_or(String::new(), |b| b.name.clone());
        caps(ui, p, &format!("Examples for the {board}"));
        if list.is_empty() { note(ui, p, Some(false), "There is no example for this board yet. Choose RTL project, or another board in the step before."); }
        for i in list {
            let ex = &np::EXAMPLES[i];
            let resp = text_card(ui, p, ui.available_width(), st.example == i, &format!("{} [{}]", ex.title, ex.id), "", &[(ex.title, FontId::proportional(14.0), p.text), (ex.text, FontId::proportional(12.5), p.dim)], Some((ex.lang, p.accent, "")));
            if resp.clicked() { st.example = i; }
        }
    }
}

fn page_sources(ui: &mut Ui, st: &mut State, p: &Palette) {
    if st.kind == Kind::Example {
        note(ui, p, None, "The example brings its own files:");
        egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(Ok(pl)) = &st.plan { for (n, b) in &pl.files { if n != "similera.proj" && n != ".gitignore" { ui.label(RichText::new(format!("{n}   ({} bytes)", b.len())).monospace().size(12.5).color(p.text)); } } }
        });
    } else {
        let aw = ui.available_width();
        let cols = if aw >= 560.0 { 3.0 } else if aw >= 380.0 { 2.0 } else { 1.0 };
        let w = ((aw - 8.0 * (cols - 1.0) - 4.0) / cols).max(120.0);
        ui.horizontal_wrapped(|ui| {
            for (s, title, text) in [(Src::Template, "From a template", "A module to start from"), (Src::Files, "Add existing files", "Verilog and SystemVerilog, and the board's pin file"), (Src::Empty, "Empty project", "Add sources later")] {
                let resp = text_card(ui, p, w, st.src == s, title, "", &[(title, FontId::proportional(13.5), p.text), (text, FontId::proportional(12.0), p.dim)], None);
                if resp.clicked() { st.src = s; }
            }
        });
        ui.add_space(8.0);
        match st.src {
            Src::Template => template_picker(ui, st, p),
            Src::Files => {
                if wave::chip_button(ui, p, "Add files...") {
                    // S20, S28: the dialog is owned by the main window (it opens on its monitor, centred on it)
                    if let Some(f) = crate::dlgutil::file_dialog().add_filter("HDL and constraints", &["v", "sv", "vh", "svh", "xdc", "cst"]).set_title("Add source files").pick_files() { for x in f { if !st.files.contains(&x) { st.files.push(x); } } }
                }
                // S28: a typed path; forward slashes are accepted (the Windows dialog refuses them)
                let mut add_typed = false;
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut st.path_txt).desired_width((ui.available_width() - 70.0).clamp(140.0, 420.0)).hint_text("or type a file path, e.g. F:/labs/top.v"));
                    // Enter here adds the file (it is consumed, so it does not also move to the next step)
                    if r.lost_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) { add_typed = true; }
                    if ui.add_enabled(!st.path_txt.trim().is_empty(), egui::Button::new("Add")).clicked() { add_typed = true; }
                });
                if add_typed && !st.path_txt.trim().is_empty() {
                    let f = crate::dlgutil::typed_path(&st.path_txt);
                    if !f.fs_is_file() { st.err = Some(format!("{} is not a file", f.display())); }
                    else { if !st.files.contains(&f) { st.files.push(f); } st.path_txt.clear(); }
                }
                let mut rm = None;
                for (i, f) in st.files.iter().enumerate() { ui.horizontal(|ui| { if ui.small_button("✕").on_hover_text("Remove").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { rm = Some(i); } ui.label(RichText::new(f.display().to_string()).monospace().size(12.0).color(p.text)); }); }
                if let Some(i) = rm { st.files.remove(i); }
                if st.files.is_empty() { note(ui, p, Some(true), "add at least one file"); }
            }
            Src::Empty => note(ui, p, None, "The project is created without sources. Use Add Sources in the Flow Navigator."),
        }
    }
    ui.add_space(10.0);
    let guess = match &st.plan { Some(Ok(pl)) => pl.top.clone(), _ => String::new() };
    field(ui, "Top module", |ui| {
        if st.kind == Kind::Rtl { ui.add(egui::TextEdit::singleline(&mut st.top).desired_width(200.0).hint_text(if guess.is_empty() { "(guessed)".to_string() } else { guess.clone() }).font(egui::TextStyle::Monospace)); }
        else { ui.label(RichText::new(&guess).monospace().color(p.text)); }
    });
    if st.kind == Kind::Rtl { note(ui, p, None, "Leave empty to use the guess: the module no other module instantiates."); }
}

fn template_picker(ui: &mut Ui, st: &mut State, p: &Palette) {
    caps(ui, p, "Template");
    let h = 150.0f32.min(ui.available_height().max(90.0));
    egui::Frame::new().stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("wiz_tpl_list").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            let list = st.tpls.clone();
            for t in &list {
                let resp = text_card(ui, p, ui.available_width(), st.templ == t.id, &t.name, "", &[(&t.name, FontId::proportional(13.5), p.text), (&t.description, FontId::proportional(12.0), p.dim)], None);
                if resp.clicked() { st.templ = t.id.clone(); }
            }
        });
    });
    if let Some(t) = st.tpls.iter().find(|t| t.id == st.templ).cloned() {
        if st.vals_for != t.id { st.vals = templates::default_values(&t); st.vals_for = t.id.clone(); }
        ui.add_space(6.0);
        if !t.params.is_empty() {
            egui::Grid::new("wiz_params").num_columns(2).spacing([12.0, 6.0]).min_col_width(130.0).show(ui, |ui| {
                for pr in &t.params {
                    ui.label(&pr.label);
                    let mut v = st.vals.get(&pr.id).cloned().unwrap_or_else(|| pr.default.clone());
                    let before = v.clone();
                    match &pr.kind {
                        templates::ParamKind::Ident => { ui.add(egui::TextEdit::singleline(&mut v).desired_width(160.0).font(egui::TextStyle::Monospace)); }
                        templates::ParamKind::Int { min, max } => { let mut n: u32 = v.trim().parse().unwrap_or(*min); if ui.add(egui::DragValue::new(&mut n).range(*min..=*max).speed(0.2)).changed() { v = n.to_string(); } }
                        templates::ParamKind::Choice(c) => { egui::ComboBox::from_id_salt(("wizp", &pr.id)).selected_text(v.clone()).width(110.0).show_ui(ui, |ui| { for x in c { ui.selectable_value(&mut v, x.clone(), x); } }); }
                    }
                    if v != before { st.vals.insert(pr.id.clone(), v); }
                    ui.end_row();
                }
            });
        }
        if let Some(Err(e)) = &st.plan { if e.id == "TPL-001" { note(ui, p, Some(true), &e.to_string()); } }
        if let Ok(text) = templates::render(&t, &st.vals) {
            ui.add_space(6.0);
            caps(ui, p, "Preview");
            egui::Frame::new().fill(p.editor).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                egui::ScrollArea::both().id_salt("wiz_tpl_prev").max_height(130.0).auto_shrink([false, true]).show(ui, |ui| {
                    let job = syntax::job(&text, syntax::Lang::Verilog, p, &FontId::monospace(12.5), &[], None);
                    ui.add(egui::Label::new(job).extend());
                });
            });
        }
    }
}

fn page_board(ui: &mut Ui, st: &mut State, p: &Palette) {
    let boards = np::boards();
    let aw = ui.available_width();
    let w = if aw >= 520.0 { ((aw - 12.0) / 2.0).max(220.0) } else { aw };
    ui.horizontal_wrapped(|ui| {
        for (i, b) in boards.iter().enumerate() {
            let label = format!("{}, {}, {}", b.name, b.part, if b.build_only { "build only" } else if b.tested { "tested" } else { "not tested" });
            let facts = format!("package {}, speed {}, clock pin {} at {:.0} MHz ({})", b.package, b.speed, b.clock_pin, b.clock_mhz, b.clock_std);
            let resp = text_card(ui, p, w, st.board == i, &label, "", &[(&b.name, FontId::proportional(15.0), p.text), (&b.part, FontId::monospace(12.5), p.text), (&facts, FontId::proportional(12.5), p.dim)],
                Some(if b.build_only { ("Build only", p.warn, if similera_core::pack::can_load(&b.part) { "no such board to test on" } else { "loading comes later" }) } else if b.tested { ("Tested board", p.ok, "SRAM load") } else { ("Not tested", p.warn, "not on a board yet") }));
            if resp.clicked() { st.board = i; st.fix_example(); }
        }
    });
    ui.add_space(8.0);
    if let Some(e) = st.chosen_example() { note(ui, p, None, &format!("Example: {}. Another board may have other examples; they are in the next step.", e.title.split(':').next().unwrap_or(e.title))); }
    if let Some(b) = boards.get(st.board) { if b.build_only || !b.tested { note(ui, p, Some(false), &b.note); } }
    note(ui, p, None, "Board facts come from the shipped board packs; the source of the pin data is named in the Pin Assignment pane.");
}

fn page_constraints(ui: &mut Ui, st: &mut State, p: &Palette) {
    let end = st.pin_ending();
    let import = format!("Import a .{end} file");
    let mut opts: Vec<(usize, &str, &str)> = vec![];
    if st.kind == Kind::Example { opts.push((0, "The example's own constraint file", "Pin assignments for the example's ports on the chosen board.")); } else if st.cons == 0 { st.cons = 1; }
    opts.push((1, "The board's clock only", "Writes the clock pin for the top module's clock port; assign the other ports in the Pin Assignment pane."));
    opts.push((2, "None", "Add a constraint file later."));
    opts.push((3, import.as_str(), "Copy a constraint file you already have into the project."));
    for (v, title, text) in opts {
        let resp = text_card(ui, p, ui.available_width(), st.cons == v, title, "", &[(title, FontId::proportional(13.5), p.text), (text, FontId::proportional(12.0), p.dim)], None);
        if resp.clicked() { st.cons = v; st.cons_auto = false; }
    }
    // S25: say why this choice was made for the author
    if st.auto_cons() {
        ui.add_space(4.0);
        let clk = matches!(&st.plan, Some(Ok(pl)) if has_clock_port(pl));
        note(ui, p, None, if clk { "Chosen for you: the top module has a clock port." } else { "Chosen for you: the top module has no clock port (clk, clock...), so no clock constraint is written." });
    }
    if st.cons == 3 {
        ui.add_space(6.0);
        field(ui, "File", |ui| {
            ui.add(egui::TextEdit::singleline(&mut st.import).desired_width((ui.available_width() - 110.0).clamp(140.0, 380.0)).hint_text(format!("Path of a .{end} file")));
            if ui.add(egui::Button::new("Browse...")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { if let Some(f) = crate::dlgutil::file_dialog().add_filter("Constraints", &[end.as_str()]).pick_file() { st.import = f.display().to_string(); } }
        });
        if st.import.trim().is_empty() { note(ui, p, Some(true), &format!("choose a .{end} file")); }
    }
}

fn page_summary(ui: &mut Ui, st: &mut State, p: &Palette) {
    // 9f: a sample opens here: its board can be changed at once, the rest through the steps at the left
    if let Some(e) = st.chosen_example() {
        ui.label(RichText::new(format!("{}. Create makes this project; the name, the folder and the rest can be changed in the steps before.", e.title.trim_end_matches('.'))).color(p.dim));
        let bl = np::boards();
        let fit: Vec<usize> = (0..bl.len()).filter(|i| e.fits(&bl[*i].id)).collect();
        if fit.len() > 1 {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| for i in fit { if ui.selectable_label(st.board == i, &bl[i].name).clicked() && st.board != i { st.board = i; st.dirty = true; } });
        }
        ui.add_space(6.0);
    }
    match &st.plan {
        Some(Ok(pl)) => {
            egui::Grid::new("wiz_sum").num_columns(2).spacing([16.0, 6.0]).min_col_width(110.0).show(ui, |ui| {
                let kv = |ui: &mut Ui, k: &str, v: String, mono: bool| { ui.label(RichText::new(k).color(p.dim)); let t = RichText::new(v).color(p.text); ui.add(egui::Label::new(if mono { t.monospace() } else { t }).wrap()); ui.end_row(); };
                kv(ui, "Folder", pl.dir.display().to_string(), true);
                kv(ui, "Board", format!("{}, part {}", pl.board.name, pl.part), false);
                kv(ui, "Top module", if pl.top.is_empty() { "(none)".into() } else { pl.top.clone() }, true);
                kv(ui, "Files", format!("{} (with the project file)", pl.files.len()), false);
            });
            if pl.board.build_only { ui.add_space(4.0); note(ui, p, Some(false), &pl.board.note); }
            for n in &pl.notes { ui.add_space(4.0); note(ui, p, Some(false), &n.to_string()); }
            ui.add_space(8.0);
            caps(ui, p, "Files");
            egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (n, b) in &pl.files { ui.label(RichText::new(format!("{n}   ({} bytes)", b.len())).monospace().size(12.5).color(p.text)); }
            });
            ui.add_space(8.0);
            caps(ui, p, "similera.proj");
            egui::Frame::new().fill(p.editor).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(&pl.proj_text).monospace().size(12.5).color(p.text));
            });
        }
        Some(Err(e)) => note(ui, p, Some(true), &e.to_string()),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_become_the_spec_the_cli_would_build() {
        let mut s = State::new("C:\\tmp\\parent dir");
        s.open_dialog(None);
        s.name = "Mein Projekt ä".into();
        let sp = s.spec();
        assert_eq!(sp.dir, Path::new("C:\\tmp\\parent dir").join("Mein Projekt ä"));
        // S25: the built-in choice is an RTL project from a template
        assert!(matches!(sp.starter, Starter::Template { ref id, .. } if id == "counter") && sp.constraints == Constraints::BoardClock && sp.board == "nexys_a7_100");
        s.kind = Kind::Example;
        let sp = s.spec();
        assert!(matches!(sp.starter, Starter::Example(ref e) if e == "led4") && sp.constraints == Constraints::Example && sp.board == "nexys_a7_100");
        s.kind = Kind::Rtl; s.src = Src::Template; s.templ = "counter".into(); s.cons = 0; s.board = 1; s.top = " top_x ".into();
        let sp = s.spec();
        assert!(matches!(sp.starter, Starter::Template { ref id, .. } if id == "counter"));
        assert_eq!(sp.constraints, Constraints::BoardClock, "the example's own constraints do not apply to an RTL project");
        assert_eq!((sp.board.as_str(), sp.top.as_deref()), ("nexys_a7_50", Some("top_x")));
        s.cons = 2; assert_eq!(s.spec().constraints, Constraints::None);
        s.cons = 3; s.import = "a.xdc".into(); assert!(matches!(s.spec().constraints, Constraints::Import(_)));
        s.src = Src::Empty; assert!(matches!(s.spec().starter, Starter::Empty));
    }

    #[test]
    fn the_plan_writes_nothing_and_matches_the_choices() {
        let base = std::env::temp_dir().join(format!("similera-wiz-{}", std::process::id()));
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None);
        s.name = "demo".into(); s.kind = Kind::Rtl; s.src = Src::Template; s.templ = "fsm".into(); s.cons = 1;
        s.refresh();
        let Some(Ok(pl)) = &s.plan else { panic!("plan failed") };
        assert!(pl.files.iter().any(|f| f.0 == "fsm3.sv") && pl.proj_text.contains("board=nexys_a7_100") && pl.proj_text.contains("top=fsm3"));
        assert!(!base.fs_exists(), "the wizard writes nothing before Create");
        assert!(s.tpls.iter().all(|t| t.test == "elab"), "only designs are offered as a starting point");
    }

    #[test]
    fn blockers_name_the_reason() {
        let base = std::env::temp_dir().join(format!("similera-wizb-{}", std::process::id()));
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None); s.refresh();
        assert!(s.blocker(0).is_none(), "the default name and a free location are fine");
        s.name = "".into(); assert!(s.blocker(0).unwrap().contains("PRJ-001"));
        for bad in ["a&b", "CON", "nul.txt", "x?"] { s.name = bad.into(); assert!(s.blocker(0).unwrap().contains("PRJ-001"), "{bad}"); }
        s.name = "ok".into(); s.parent = "  ".into(); assert!(s.blocker(0).unwrap().contains("location"));
        s.parent = base.display().to_string();
        s.kind = Kind::Rtl; s.src = Src::Files; s.dirty = true; s.refresh();
        assert_eq!((s.blocker(2), s.blocker(3).as_deref()), (None, Some("add at least one file")));
        s.cons = 3; assert_eq!(s.blocker(4).as_deref(), Some("choose a .xdc file"));
        s.cons = 1; assert!(s.blocker(4).is_none());
        let busy = base.join("busy"); similera_core::fsx::create_dir_all(&busy).unwrap(); similera_core::fsx::write(busy.join("x"), "x").unwrap();
        s.name = "busy".into(); assert!(s.blocker(0).unwrap().contains("not empty"));
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    /// Switching the project type from RTL to an example takes the example's own constraint file: the board clock chosen automatically for the
    /// RTL template (or picked for it) must not stay, else Four LEDs is refused with PRJ-005 and MINI-CPU loses its pin assignments.
    #[test]
    fn switching_to_an_example_uses_its_own_constraints() {
        for picked in [false, true] {
            for (i, e, b) in np::EXAMPLES.iter().enumerate().filter(|(_, e)| !e.folder).flat_map(|(i, e)| e.boards.iter().map(move |b| (i, e, *b))) {
                let mut s = State::new("C:\\tmp\\similera-wiz-switch");
                s.open_dialog(None); s.name = "my_design1".into(); s.board = np::boards().iter().position(|x| x.id == b).unwrap(); s.refresh();
                assert_eq!(s.cons, 1, "the counter template has a clock port");
                if picked { s.cons_auto = false; }
                s.set_kind(Kind::Example); s.example = i; s.dirty = true; s.refresh();
                assert_eq!((s.blocker(2), s.blocker(3), s.spec().board.as_str()), (None, None, b), "{}", e.id);
                assert_eq!(s.spec().constraints, Constraints::Example, "{}", e.id);
                let Some(Ok(pl)) = &s.plan else { panic!("{}: plan failed", e.id) };
                assert_eq!(pl.files.iter().filter(|f| f.0.ends_with(".xdc") || f.0.ends_with(".cst")).count(), 1, "{}", e.id);
                // and back: the template gets the board clock again
                s.set_kind(Kind::Rtl); s.dirty = true; s.refresh();
                assert_eq!(s.spec().constraints, Constraints::BoardClock);
                assert!(matches!(s.plan, Some(Ok(_))));
            }
        }
    }

    /// Phase 4: the Tang Nano 9K. An example without files for it goes to its usual board, one with files stays; the pin file has the board's ending.
    #[test]
    fn the_tang_nano_can_be_chosen() {
        let tang = np::boards().iter().position(|b| b.id == "tang_nano_9k").unwrap();
        let mut s = State::new("C:\\tmp\\similera-wiz-tang");
        s.open_dialog(None); s.name = "t9".into(); s.board = tang; s.dirty = true; s.refresh();
        let Some(Ok(pl)) = &s.plan else { panic!("{:?}", s.plan.as_ref().map(|p| p.is_ok())) };
        assert!(pl.files.iter().any(|f| f.0 == "t9.cst") && pl.part.starts_with("GW1NR"));
        s.cons = 3; assert_eq!(s.blocker(4).as_deref(), Some("choose a .cst file"));
        s.set_kind(Kind::Example);
        for (id, board) in [("mini-cpu", "tang_nano_9k"), ("led6", "tang_nano_9k"), ("led4", "nexys_a7_100"), ("lab-station", "nexys_a7_100")] {
            s.board = tang; s.example = np::EXAMPLES.iter().position(|e| e.id == id).unwrap();
            assert_eq!(s.spec().board, board, "{id}");
            s.fix_board();
            assert_eq!((np::boards()[s.board].id.as_str(), s.spec().board.as_str()), (board, board), "{id}: the page shows what is created");
        }
    }

    /// Phase 8: each new example goes to its own board, MINI-CPU stays on the 20K and leaves the 4K and 1K, which have no files for it.
    #[test]
    fn the_other_tang_nano_boards_can_be_chosen() {
        let at = |id: &str| np::boards().iter().position(|b| b.id == id).unwrap();
        let mut s = State::new("C:\\tmp\\similera-wiz-tang8");
        for (id, part) in [("tang_nano_20k", "GW2AR"), ("tang_nano_4k", "GW1NSR"), ("tang_nano_1k", "GW1NZ")] {
            s.open_dialog(None); s.name = "t8".into(); s.board = at(id); s.dirty = true; s.refresh();
            let Some(Ok(pl)) = &s.plan else { panic!("{id}") };
            assert!(pl.files.iter().any(|f| f.0 == "t8.cst") && pl.part.starts_with(part), "{id}: {}", pl.part);
        }
        s.set_kind(Kind::Example);
        for (ex, chosen, board) in [("mini-cpu", "tang_nano_20k", "tang_nano_20k"), ("led6", "tang_nano_20k", "tang_nano_20k"), ("mini-cpu", "tang_nano_1k", "nexys_a7_100"), ("led6", "tang_nano_4k", "tang_nano_9k"), ("blink", "nexys_a7_100", "tang_nano_4k"), ("rgb3", "tang_nano_4k", "tang_nano_1k")] {
            s.board = at(chosen); s.example = np::EXAMPLES.iter().position(|e| e.id == ex).unwrap(); s.fix_board();
            assert_eq!((np::boards()[s.board].id.as_str(), s.spec().board.as_str()), (board, board), "{ex} on {chosen}");
        }
    }

    /// Author 2027-01-02: the board is chosen first, and the next step offers the examples written for it, and only those.
    #[test]
    fn the_examples_follow_the_board() {
        assert_eq!((PAGES[1], PAGES[2]), ("Board", "Project type"));
        let bl = np::boards();
        let mut s = State::new("C:\\tmp\\similera-wiz-follow");
        s.open_dialog(None); s.set_kind(Kind::Example);
        for (i, b) in bl.iter().enumerate() {
            s.board = i; s.fix_example();
            let v = s.examples_here();
            assert!(!v.is_empty() && v.iter().all(|k| np::EXAMPLES[*k].fits(&b.id)) && v.contains(&s.example), "{}", b.id);
            assert_eq!((s.spec().board.as_str(), s.blocker(2)), (b.id.as_str(), None), "the board stays the chosen one");
        }
        let at = |id: &str| bl.iter().position(|b| b.id == id).unwrap();
        s.board = at("tang_nano_4k"); s.fix_example();
        assert_eq!(s.examples_here().iter().map(|i| np::EXAMPLES[*i].id).collect::<Vec<_>>(), ["blink", "count3"]);
        // an example that fits the new board too is kept
        s.board = at("nexys_a7_50"); s.example = np::EXAMPLES.iter().position(|e| e.id == "mini-cpu").unwrap();
        s.board = at("tang_nano_9k"); s.fix_example();
        assert_eq!(np::EXAMPLES[s.example].id, "mini-cpu");
        // the board chosen first decides when the type is chosen
        s.open_dialog(None); s.board = at("tang_nano_1k"); s.set_kind(Kind::Example);
        assert_eq!((np::EXAMPLES[s.example].id, s.spec().board.as_str()), ("rgb3", "tang_nano_1k"));
    }

    /// A clash caused by the constraints choice is shown on the Constraints page, where it can be changed, not on the Sources page.
    #[test]
    fn a_constraints_clash_blocks_the_constraints_page() {
        let mut s = State::new("C:\\tmp\\similera-wiz-clash");
        s.open_dialog(None); s.set_kind(Kind::Example); s.cons = 1; s.cons_auto = false; s.dirty = true; s.refresh();
        assert_eq!((s.blocker(2), s.blocker(3)), (None, None));
        assert!(s.blocker(4).unwrap().contains("PRJ-005"));
    }

    /// 1.0.2: the card "Four LEDs" opened with a folder that "already holds a project" and Next was grey. The example keeps its name (Lab 1 and the
    /// files use it) and gets another folder; the next project starts from the usual location again.
    #[test]
    fn a_card_proposes_a_free_folder() {
        let base = std::env::temp_dir().join(format!("similera-wizfree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("projects");
        std::fs::create_dir_all(&home).unwrap();
        let mut s = State::new(&home.display().to_string());
        for k in 0..4 {
            s.open_example(None, &NewDefaults::default(), "led4"); s.refresh();
            let want = if k == 0 { home.join("led4") } else { home.join(format!("led4_{}", k + 1)).join("led4") };
            assert_eq!(s.dir(), want);
            assert_eq!((s.blocker(0), s.edited()), (None, false));
            assert_eq!((s.page, s.blocker(s.page)), (PAGES.len() - 1, None), "a sample is one click on Create away");
            let c = np::create(&s.spec()).unwrap();
            assert_eq!(c.project.top, "led4");
            assert!(want.join("led4.v").is_file() && want.join("tb_led4.sv").is_file());
        }
        s.open_dialog(None);
        assert_eq!(s.dir(), home.join("my_design"), "the usual location again");
        // a location the student typed stays
        s.open_example(None, &NewDefaults::default(), "led4"); s.parent = base.join("mine").display().to_string();
        s.open_dialog(None);
        assert_eq!(s.dir(), base.join("mine").join("my_design"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// U-6 (T6f): a Welcome card opens the wizard at its example with the New project defaults' location; Create copies the example from the
    /// bundle's samples folder into the new folder. The shipped copy is not the project and is left unchanged.
    #[test]
    fn welcome_card_copies_not_opens_in_place() {
        fn copy_dir(a: &Path, b: &Path) { similera_core::fsx::create_dir_all(b).unwrap(); for e in similera_core::fsx::read_dir(a).unwrap().filter_map(|e| e.ok()) { let t = b.join(e.file_name()); if e.path().fs_is_dir() { if e.file_name() != "build" { copy_dir(&e.path(), &t); } } else { similera_core::fsx::copy(e.path(), &t).unwrap(); } } }
        fn listing(d: &Path) -> Vec<(String, u64)> { let mut v = vec![]; for e in similera_core::fsx::read_dir(d).unwrap().filter_map(|e| e.ok()) { if e.path().fs_is_dir() { for (n, l) in listing(&e.path()) { v.push((format!("{}/{n}", e.file_name().to_string_lossy()), l)); } } else { v.push((e.file_name().to_string_lossy().to_string(), e.metadata().unwrap().len())); } } v.sort(); v }
        let base = std::env::temp_dir().join(format!("similera-wizcard-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&base);
        let d = NewDefaults { location: base.join("projects").display().to_string(), board: "nexys_a7_50".into(), ..Default::default() };
        let mut s = State::new("C:\\elsewhere");
        for ex in np::EXAMPLES {
            s.open_example(None, &d, ex.id);
            assert!(s.open && !s.edited(), "{}: opening at a card is not an edit", ex.id);
            let sp = s.spec();
            assert!(matches!(sp.starter, Starter::Example(ref e) if e == ex.id) && sp.constraints == Constraints::Example);
            assert_eq!(sp.dir, base.join("projects").join(ex.id.replace('-', "_")));
            assert_eq!(sp.board, ex.board_for("nexys_a7_50"), "{}: a sample keeps its board, the others take the default", ex.id);
            if ex.folder { let src = np::sample_dir(None, ex.id).unwrap(); assert!(!sp.dir.starts_with(&src) && !src.starts_with(&sp.dir)); }
        }
        // a bundle with its samples folder: the card copies from there
        let bundle = base.join("bundle");
        let shipped = bundle.join("samples").join("logo-breaker");
        copy_dir(&np::sample_dir(None, "logo-breaker").unwrap(), &shipped);
        similera_core::fsx::write(shipped.join("SHIPPED.txt"), "from the bundle").unwrap();
        let before = listing(&shipped);
        s.open_example(Some(&bundle), &d, "logo-breaker");
        let c = np::create(&s.spec()).unwrap();
        assert_eq!(c.project.dir, base.join("projects").join("logo_breaker"));
        assert!(c.project.dir.join("SHIPPED.txt").fs_is_file() && c.project.dir.join("sdcard").join("SIMILERA.BMP").fs_is_file());
        assert_eq!(listing(&shipped), before, "the shipped sample is unchanged");
        assert!(!shipped.join("build").fs_exists() && !shipped.join("runs").fs_exists());
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    /// U-4b: every opening starts from the New project defaults (an edit in one session does not carry over), and the built-in choices when
    /// they are empty.
    #[test]
    fn u4_wizard_starts_from_defaults() {
        let d = NewDefaults { location: "C:\\Courses".into(), board: "nexys_a7_50".into(), starter: "template".into(), example: String::new(), template: "fsm".into(), constraints: "none".into(), limits: vec![("runs_keep".into(), 7)] };
        let mut s = State::new("C:\\tmp\\p");
        s.open_with(None, &d);
        let sp = s.spec();
        assert_eq!(sp.dir, Path::new("C:\\Courses").join("my_design"));
        assert!(matches!(sp.starter, Starter::Template { ref id, .. } if id == "fsm"), "{:?}", sp.starter);
        assert_eq!((sp.board.as_str(), &sp.constraints), ("nexys_a7_50", &Constraints::None));
        assert_eq!(sp.keys, vec![("runs_keep".to_string(), "7".to_string())]);
        // edited, closed, opened again: the defaults again
        s.name = "other".into(); s.board = 0; s.cons = 1; s.kind = Kind::Example;
        s.open_with(None, &d);
        let sp = s.spec();
        assert!(sp.name == "my_design" && sp.board == "nexys_a7_50" && sp.constraints == Constraints::None && matches!(sp.starter, Starter::Template { .. }));
        assert!(!s.edited(), "opening at the defaults is not an edit");
        // the built-in choices (S25: an RTL project from the counter template; the board clock, as the counter has a clock port)
        s.open_with(None, &NewDefaults::default());
        let sp = s.spec();
        assert!(matches!(sp.starter, Starter::Template { ref id, .. } if id == "counter") && sp.constraints == Constraints::BoardClock && sp.keys.is_empty(), "{:?}", sp.starter);
        assert_eq!(sp.dir, Path::new("C:\\Courses").join("my_design"), "an empty location keeps the folder used last");
        // the starter kinds
        for (st, want) in [("files", "Sources"), ("empty", "Empty"), ("example", "Example")] {
            s.open_with(None, &NewDefaults { starter: st.into(), example: "mini-cpu".into(), ..Default::default() });
            let got = format!("{:?}", s.spec().starter);
            assert!(got.starts_with(want), "{st}: {got}");
            if st == "example" { assert!(got.contains("mini-cpu")); }
        }
    }

    /// U-4b (D8): the defaults' limits are written into the new project's similera.proj; a limit left unset is not written (the built-in
    /// fallback applies), and the project reads them back.
    #[test]
    fn u4_new_project_has_default_keys_written() {
        let base = std::env::temp_dir().join(format!("similera-wiz-u4b-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&base);
        let mut s = State::new(&base.display().to_string());
        let mut d = NewDefaults::default();
        d.set_limit("runs_keep", Some(7)); d.set_limit("sim_vcd_cap_mb", Some(50)); d.set_limit("sim_timeout_s", Some(0));
        s.open_with(None, &d);
        s.name = "keys".into();
        let c = np::create(&s.spec()).unwrap();
        let text = similera_core::fsx::read_to_string(c.project.dir.join("similera.proj")).unwrap();
        assert!(text.contains("runs_keep=7") && text.contains("sim_vcd_cap_mb=50") && text.contains("sim_timeout_s=0"), "{text}");
        assert!(!text.contains("netlist_vcd_cap_mb") && !text.contains("board_vcd_cap_mb"), "unset limits are not written: {text}");
        let p = similera_core::project::Project::load(&c.project.dir).unwrap();
        assert_eq!(similera_core::rundiff::keep_setting(&p), 7);
        // without defaults, none of the keys
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None); s.name = "plain".into();
        let c = np::create(&s.spec()).unwrap();
        let text = similera_core::fsx::read_to_string(c.project.dir.join("similera.proj")).unwrap();
        assert!(!text.contains("runs_keep") && !text.contains("vcd_cap_mb") && !text.contains("sim_timeout_s"), "{text}");
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    #[test]
    fn esc_asks_only_when_something_was_edited() {
        let mut s = State::new("C:\\tmp\\p");
        s.open_dialog(None);
        assert!(!s.edited(), "nothing changed since opening");
        s.name = "other".into(); assert!(s.edited());
        s.name = "my_design".into(); assert!(!s.edited(), "back to the opening state: not edited");
        s.board = 1; assert!(s.edited());
    }

    fn run_frames(ctx: &egui::Context, s: &mut State, events: Vec<egui::Event>, n: usize) {
        let p = crate::theme::palette_by_id("dark");
        for k in 0..n {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
            if k == 0 { input.events = events.clone(); }
            let mut o = ctx.run_ui(input, |ui| { let _ = show(ui.ctx(), s, &p, None, &|_, _| None); });
            o.textures_delta.clear(); // the test never paints: the font texture deltas are not applied anywhere
        }
    }
    fn key(k: egui::Key) -> Vec<egui::Event> { vec![egui::Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }, egui::Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }] }

    #[test]
    fn enter_moves_on_when_valid_and_not_when_blocked() {
        let ctx = egui::Context::default();
        let base = std::env::temp_dir().join(format!("similera-wizk-{}", std::process::id()));
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None);
        run_frames(&ctx, &mut s, vec![], 3);
        assert_eq!(s.page, 0);
        run_frames(&ctx, &mut s, key(egui::Key::Enter), 3);
        assert_eq!(s.page, 1, "Enter = Next on a valid page");
        s.page = 0; s.name = "a&b".into(); s.dirty = true;
        run_frames(&ctx, &mut s, key(egui::Key::Enter), 3);
        assert_eq!(s.page, 0, "a blocked page does not move on");
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    #[test]
    fn esc_closes_at_once_when_untouched_and_asks_when_edited() {
        let ctx = egui::Context::default();
        let mut s = State::new("C:\\tmp\\p"); s.open_dialog(None);
        run_frames(&ctx, &mut s, vec![], 3);
        run_frames(&ctx, &mut s, key(egui::Key::Escape), 3);
        assert!(!s.open, "untouched: Esc cancels");
        let mut s = State::new("C:\\tmp\\p"); s.open_dialog(None); s.name = "changed".into();
        run_frames(&ctx, &mut s, vec![], 3);
        run_frames(&ctx, &mut s, key(egui::Key::Escape), 3);
        assert!(s.open && s.confirm, "edited: Esc asks first");
        run_frames(&ctx, &mut s, key(egui::Key::Escape), 3);
        assert!(s.open && !s.confirm, "a second Esc keeps editing");
    }

    /// S25: an RTL project's constraints follow the top module until the author picks a card: the board clock for a clocked template, none
    /// for a combinational one; the automatic choice is not an edit.
    #[test]
    fn s25_constraints_follow_the_clock_port() {
        let base = std::env::temp_dir().join(format!("similera-wiz-s25-{}", std::process::id()));
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None);
        s.refresh();
        assert_eq!((s.kind == Kind::Rtl, s.cons), (true, 1), "counter has clk: the board clock");
        assert!(!s.edited());
        s.templ = "combinational_skeleton".into(); s.dirty = true;
        let fp = s.fingerprint();
        s.refresh();
        assert_eq!(s.cons, 2, "a combinational module: none");
        assert_eq!(s.spec().constraints, Constraints::None);
        assert!(matches!(&s.plan, Some(Ok(pl)) if pl.notes.is_empty()), "no PRJ-006 note");
        assert_eq!(fp, s.fingerprint(), "the automatic choice is not an edit");
        s.cons = 1; s.cons_auto = false; s.dirty = true; s.refresh();
        assert_eq!(s.cons, 1, "a card the author picked stays");
        // an empty project has no top module: none
        s.open_dialog(None); s.src = Src::Empty; s.dirty = true; s.refresh();
        assert_eq!(s.spec().constraints, Constraints::None);
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    /// S22: Create that fails says why (Out::Failed for Messages, and the reason stays in the wizard).
    #[test]
    fn s22_create_failure_is_reported() {
        let ctx = egui::Context::default();
        let base = std::env::temp_dir().join(format!("similera-wiz-s22-{}", std::process::id()));
        let busy = base.join("busy"); similera_core::fsx::create_dir_all(&busy).unwrap(); similera_core::fsx::write(busy.join("x"), "x").unwrap();
        let mut s = State::new(&base.display().to_string());
        s.open_dialog(None);
        s.name = "busy".into(); s.page = 5; s.reached = 5; s.dirty = true;
        let p = crate::theme::palette_by_id("dark");
        let mut failed = None;
        for k in 0..4 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
            if k == 2 { input.events = key(egui::Key::Enter); }
            let mut o = ctx.run_ui(input, |ui| { if let Out::Failed(e) = show(ui.ctx(), &mut s, &p, None, &|_, _| None) { failed = Some(e); } });
            o.textures_delta.clear();
        }
        let e = failed.expect("Create was pressed and must report");
        assert!(e.contains("PRJ-002"), "{e}");
        assert!(s.open && s.err.as_deref() == Some(e.as_str()), "the wizard stays open with the reason");
        let _ = similera_core::fsx::remove_dir_all(&base);
    }

    /// S23: while the wizard is open a click outside it does not reach the window behind it.
    #[test]
    fn s23_the_wizard_is_modal() {
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let run = |s: &mut State, ev: Vec<egui::Event>| -> bool {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
            input.events = ev;
            let mut hit = false;
            let mut o = ctx.run_ui(input, |ui| {
                if ui.add_sized(ui.available_size(), egui::Button::new("behind")).clicked() { hit = true; }
                let _ = show(ui.ctx(), s, &p, None, &|_, _| None);
            });
            o.textures_delta.clear();
            hit
        };
        let at = pos2(20.0, 20.0); // outside the centred wizard
        let click = |s: &mut State| -> bool {
            let press = vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }];
            let release = vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }];
            let a = run(s, press); let b = run(s, release); let c = run(s, vec![]);
            a || b || c
        };
        let mut s = State::new("C:\\tmp\\p");
        for _ in 0..3 { run(&mut s, vec![]); }
        assert!(click(&mut s), "without the wizard the click reaches the button");
        s.open_dialog(None);
        for _ in 0..3 { run(&mut s, vec![]); }
        assert!(!click(&mut s), "with the wizard open the click is blocked");
        assert!(s.open);
    }
}
