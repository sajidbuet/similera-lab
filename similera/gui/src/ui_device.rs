// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-05 (report 64, row S3): the Device view. The die of the project's part as its tile grid (logic, block RAM, DSP, I/O and clock tiles; the
// interconnect is not drawn), with the tiles the implemented design uses filled in. Colours: by resource type (every cell), or by design file
// (the `src` of a cell; cells that synthesis made without a source line stay grey). Wheel zooms at the pointer, a drag pans, Fit shows the whole
// die; hovering a tile names it and lists its cells, a click selects it and the panel lists its cells. The data comes from
// similera_core::floorplan on a thread: the placed design (written by the flow, or by one rerun of the recorded nextpnr command) and the X-Ray
// tile grid of the bundle.
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use similera_core::floorplan::{self, Family, Floorplan, Grid, Kind, Placed, NO_SOURCE};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};

pub struct Loaded { pub grid: Arc<Grid>, pub placed: Placed, pub plan: Floorplan, pub rerun: bool, pub secs: f32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorBy { Type, File }

pub struct State {
    job: Option<mpsc::Receiver<Result<Loaded, String>>>,
    pub data: Option<Loaded>,
    pub err: Option<String>,
    grid_cache: Option<Arc<Grid>>,
    pub color_by: ColorBy,
    /// points per tile, and the offset of the die's top-left corner from the canvas' top-left corner
    pub zoom: f32,
    pub pan: Vec2,
    fit_pending: bool,
    /// the canvas size of the last fit; a new size fits again until the user zooms or pans
    fit_size: Vec2,
    moved: bool,
    /// what the next fit shows: the used tiles (the first view after a load) or the whole die
    fit_design: bool,
    pub sel: Option<usize>,
    pub hover: Option<usize>,
    pub loads: u32,
    /// for the scripted checks: the centre (in points) of the first used logic tile drawn in the last frame
    pub probe: Option<egui::Pos2>,
}

impl Default for State {
    fn default() -> Self { State { job: None, data: None, err: None, grid_cache: None, color_by: ColorBy::Type, zoom: 4.0, pan: Vec2::ZERO, fit_pending: true, fit_size: Vec2::ZERO, moved: false, fit_design: true, sel: None, hover: None, loads: 0, probe: None } }
}

/// What the panel asks the shell to do.
#[derive(Default)]
pub struct Out { pub reload: bool, pub toast: Option<String> }

/// The colours of the design files (a fixed order, so a file keeps its colour while the design changes little).
const FILE_COLOURS: [Color32; 10] = [
    Color32::from_rgb(0x4e, 0x9a, 0xf0), Color32::from_rgb(0xf0, 0x8a, 0x3c), Color32::from_rgb(0x5c, 0xc0, 0x6e), Color32::from_rgb(0xd0, 0x5c, 0xc8),
    Color32::from_rgb(0xe8, 0xc8, 0x3a), Color32::from_rgb(0x3c, 0xc8, 0xc8), Color32::from_rgb(0xe0, 0x5a, 0x5a), Color32::from_rgb(0x9a, 0x7c, 0xf0),
    Color32::from_rgb(0xa8, 0xd0, 0x48), Color32::from_rgb(0xc8, 0x9c, 0x6c),
];

pub fn kind_colour(k: Kind) -> Color32 {
    match k {
        Kind::Clb => Color32::from_rgb(0x4e, 0x9a, 0xf0), Kind::Bram => Color32::from_rgb(0x5c, 0xc0, 0x6e), Kind::Dsp => Color32::from_rgb(0xd0, 0x5c, 0xc8),
        Kind::Io => Color32::from_rgb(0xf0, 0x8a, 0x3c), Kind::Clock => Color32::from_rgb(0xe8, 0xc8, 0x3a), _ => Color32::from_rgb(0x80, 0x80, 0x80),
    }
}

fn dim(c: Color32, a: u8) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a) }

impl State {
    pub fn running(&self) -> bool { self.job.is_some() }

    /// Starts loading (on a thread): the placed design of the last implementation (made by a rerun of nextpnr when the flow did not write it)
    /// and the tile grid of the part (read once per device).
    pub fn start(&mut self, ctx: &egui::Context, project: PathBuf, top: String, part: String, xray_db: PathBuf, nextpnr: PathBuf) {
        if self.job.is_some() { return; }
        // SIMILERA Web (EW-4): the placed design comes from nextpnr, which a browser does not have (the view says why)
        if crate::web::WEB { self.err = Some(crate::web::text(crate::web::Need::Device)); return; }
        let (tx, rx) = mpsc::channel();
        let cached = self.grid_cache.clone();
        let c = ctx.clone();
        similera_core::task::spawn(move || {
            let t0 = web_time::Instant::now();
            let r = (|| -> Result<Loaded, String> {
                let (grid, placed, rerun) = floorplan::load(&project, &top, &part, &xray_db, &nextpnr, cached)?;
                let plan = Floorplan::new(&grid, &placed);
                Ok(Loaded { grid, placed, plan, rerun, secs: t0.elapsed().as_secs_f32() })
            })();
            let _ = tx.send(r);
            c.request_repaint();
        });
        self.job = Some(rx);
        self.err = None;
    }

    /// Takes a finished load. Returns a note for the Messages list.
    pub fn poll(&mut self) -> Option<(bool, String)> {
        let r = self.job.as_ref()?.try_recv().ok()?;
        self.job = None;
        self.loads += 1;
        match r {
            Ok(l) => {
                let note = format!("Device view: {} cells on {} tiles of {}{} ({:.1} s)", l.placed.cells.len(), l.plan.used.len(), l.grid.device,
                    if l.rerun { "; the placed design was made by running nextpnr again with --write (same placement: its FASM equals the run's)" } else { "" }, l.secs);
                self.grid_cache = Some(l.grid.clone());
                if self.data.as_ref().map_or(true, |d| d.grid.device != l.grid.device) { self.fit_pending = true; self.fit_design = true; }
                self.sel = self.sel.filter(|t| l.plan.used.contains_key(t));
                self.data = Some(l);
                Some((true, note))
            }
            Err(e) => { self.data = None; self.err = Some(e.clone()); Some((false, format!("Device view: {e}"))) }
        }
    }

    /// The colour of a used tile.
    fn used_colour(&self, d: &Loaded, files: &[(String, usize)], t: usize) -> Color32 {
        match self.color_by {
            ColorBy::Type => kind_colour(d.grid.tiles[t].kind),
            ColorBy::File => {
                let cells = &d.plan.used[&t];
                let mut best: Option<(&str, usize)> = None;
                for (g, _) in files {
                    let n = cells.iter().filter(|&&i| &d.placed.cells[i].group == g).count();
                    if n > 0 && best.map_or(true, |b| n > b.1) { best = Some((g.as_str(), n)); }
                }
                match best { Some((g, _)) => file_colour(files, g), None => Color32::from_rgb(0x9a, 0x9a, 0x9a) }
            }
        }
    }

    /// For the scripted checks: `device[loads=n cells=n tiles=n clb=u/a io=u/a bram=u/a dsp=u/a clock=u color=type|file sel=<tile> zoom=z rerun=b]`.
    pub fn debug(&self) -> String {
        match &self.data {
            None => format!("device[loads={} running={} err={}]", self.loads, self.running(), self.err.as_deref().unwrap_or("-").replace(' ', "_")),
            Some(d) => {
                let u = |k: Kind| format!("{}/{}", d.plan.used_of(&d.grid, k), d.grid.count(k));
                format!("device[loads={} running={} cells={} tiles={} clb={} io={} bram={} dsp={} clock={} unplaced={} color={} sel={} zoom={:.2} rerun={} probe={}]", self.loads, self.running(), d.placed.cells.len(), d.plan.used.len(),
                    u(Kind::Clb), u(Kind::Io), u(Kind::Bram), u(Kind::Dsp), d.plan.used_of(&d.grid, Kind::Clock), d.plan.unplaced.len(), if self.color_by == ColorBy::Type { "type" } else { "file" },
                    self.sel.map_or("-".to_string(), |t| d.grid.tiles[t].name.clone()), self.zoom, d.rerun, self.probe.map_or("-".to_string(), |q| format!("{:.0}:{:.0}", q.x, q.y)))
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, can_load: bool) -> Out {
        let mut out = Out::default();
        // toolbar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if crate::wave::chip_button(ui, p, if self.data.is_some() { "Reload" } else { "Load" }) && can_load && !self.running() { out.reload = true; }
            if crate::wave::chip_button(ui, p, "Fit design") { self.fit_pending = true; self.fit_design = true; }
            if crate::wave::chip_button(ui, p, "Fit device") { self.fit_pending = true; self.fit_design = false; }
            ui.separator();
            ui.label(RichText::new("Colour by").color(p.dim));
            for (c, n) in [(ColorBy::Type, "Resource type"), (ColorBy::File, "Design file")] {
                let r = ui.selectable_label(self.color_by == c, n);
                crate::a11y::selected(&r, n, self.color_by == c);
                if r.clicked() { self.color_by = c; }
            }
            if self.running() { ui.separator(); ui.spinner(); ui.label(RichText::new("loading the placed design ...").color(p.dim)); }
        });
        let Some(d) = self.data.as_ref() else {
            ui.add_space(20.0);
            let msg = self.err.clone().unwrap_or_else(|| if self.running() { "Loading ...".into() } else { "Run Implementation, then Load: the view shows where the design was placed on the device.".into() });
            ui.label(RichText::new(msg).color(if self.err.is_some() { p.warn } else { p.dim }));
            return out;
        };
        let files: Vec<(String, usize)> = d.placed.groups().into_iter().filter(|g| g.0 != NO_SOURCE).collect();
        // utilisation line
        ui.horizontal_wrapped(|ui| {
            for k in [Kind::Clb, Kind::Io, Kind::Bram, Kind::Dsp, Kind::Clock] {
                let (u, a) = (d.plan.used_of(&d.grid, k), d.grid.count(k));
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), kind_colour(k));
                ui.label(RichText::new(format!("{} {u} / {a} tiles", d.grid.label(k))).color(p.text));
                ui.add_space(6.0);
            }
            ui.label(RichText::new(format!("{} cells", d.placed.cells.len())).color(p.dim));
            if !d.plan.unplaced.is_empty() { ui.label(RichText::new(format!("{} on sites outside the grid", d.plan.unplaced.len())).color(p.warn)); }
        });
        if self.color_by == ColorBy::File {
            ui.horizontal_wrapped(|ui| {
                for (g, n) in files.iter().take(FILE_COLOURS.len()) {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(2), file_colour(&files, g));
                    ui.label(RichText::new(format!("{g} ({n})")).color(p.text));
                }
                let none = d.placed.cells.iter().filter(|c| c.group == NO_SOURCE).count();
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), Color32::from_rgb(0x9a, 0x9a, 0x9a));
                ui.label(RichText::new(format!("no source line ({none}): cells that synthesis made")).color(p.dim));
            });
        }
        // the canvas, with the selected tile's cells on the right
        let side_w = if self.sel.is_some() { 300.0 } else { 0.0 };
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(vec2((avail.x - side_w).max(120.0), avail.y.max(120.0)), Sense::click_and_drag());
        crate::a11y::name(&resp, "Device floorplan", true);
        let (gw, gh) = (d.grid.w as f32, d.grid.h as f32);
        if !self.moved && (self.fit_size - rect.size()).length() > 1.0 { self.fit_pending = true; }
        if self.fit_pending && rect.width() > 10.0 {
            // the box to show, in tiles: the used tiles with a margin of 4 tiles, or the whole die
            let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, gw, gh);
            if self.fit_design && !d.plan.used.is_empty() {
                (x0, y0, x1, y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for &ti in d.plan.used.keys() {
                    let t = &d.grid.tiles[ti];
                    x0 = x0.min(t.x as f32); x1 = x1.max((t.x + t.cols) as f32);
                    y0 = y0.min(t.y as f32 + 1.0 - t.rows as f32); y1 = y1.max(t.y as f32 + 1.0);
                }
                (x0, y0, x1, y1) = ((x0 - 4.0).max(0.0), (y0 - 4.0).max(0.0), (x1 + 4.0).min(gw), (y1 + 4.0).min(gh));
            }
            self.zoom = ((rect.width() - 16.0) / (x1 - x0)).min((rect.height() - 16.0) / (y1 - y0)).clamp(0.5, 60.0);
            self.pan = vec2((rect.width() - (x1 - x0) * self.zoom) * 0.5 - x0 * self.zoom, (rect.height() - (y1 - y0) * self.zoom) * 0.5 - y0 * self.zoom);
            self.fit_pending = false;
            self.fit_size = rect.size();
            self.moved = false;
        }
        // wheel zoom at the pointer, drag pan
        if let Some(pp) = resp.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let f = (1.0 + scroll * 0.0015).clamp(0.5, 2.0);
                let nz = (self.zoom * f).clamp(0.5, 60.0);
                let local = pp - rect.min - self.pan;
                self.pan += local - local * (nz / self.zoom);
                self.zoom = nz;
                self.moved = true;
            }
        }
        if resp.dragged() { self.pan += resp.drag_delta(); self.moved = true; }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, p.editor);
        let o = rect.min + self.pan;
        let z = self.zoom;
        painter.rect_stroke(Rect::from_min_size(o, vec2(gw * z, gh * z)), CornerRadius::ZERO, Stroke::new(1.0, p.border), StrokeKind::Outside);
        let tile_rect = |t: &floorplan::Tile| -> Rect {
            let rows = t.rows as f32;
            Rect::from_min_size(pos2(o.x + t.x as f32 * z, o.y + (t.y as f32 + 1.0 - rows) * z), vec2(z * t.cols as f32, z * rows))
        };
        let gap = if z >= 4.0 { 0.6 } else { 0.0 };
        let pointer = resp.hover_pos();
        let mut hover: Option<usize> = None;
        self.probe = None;
        for (i, t) in d.grid.tiles.iter().enumerate() {
            if matches!(t.kind, Kind::Interconnect | Kind::Other) { continue; }
            let used = d.plan.used.contains_key(&i);
            // a used tile is drawn at least 3 points wide, so a small design stays visible when the whole die is shown
            let r = if used && z < 3.0 { Rect::from_center_size(tile_rect(t).center(), vec2(3.0, (3.0f32).max(z * t.rows as f32))) } else { tile_rect(t) };
            if !r.intersects(rect) { continue; }
            let c = if used { self.used_colour(d, &files, i) } else { dim(kind_colour(t.kind), 38) };
            painter.rect_filled(r.shrink(gap), CornerRadius::ZERO, c);
            if pointer.map_or(false, |q| r.contains(q)) { hover = Some(i); }
            if used && t.kind == Kind::Clb && self.probe.is_none() && rect.contains(r.center()) { self.probe = Some(r.center()); }
        }
        if let Some(s) = self.sel { if s < d.grid.tiles.len() { painter.rect_stroke(tile_rect(&d.grid.tiles[s]).expand(1.5), CornerRadius::ZERO, Stroke::new(2.0, p.text), StrokeKind::Outside); } }
        if let Some(h) = hover {
            let t = &d.grid.tiles[h];
            painter.rect_stroke(tile_rect(t).expand(1.0), CornerRadius::ZERO, Stroke::new(1.0, p.accent), StrokeKind::Outside);
            let cells = d.plan.used.get(&h).map(|v| v.as_slice()).unwrap_or(&[]);
            let mut tip = if d.grid.family == Family::Map { format!("{} ({})", t.name, place(&d.grid, t)) } else { format!("{} ({})\nsites: {}", t.name, place(&d.grid, t), t.sites.join(", ")) };
            if cells.is_empty() { tip.push_str("\nnot used"); } else {
                tip.push_str(&format!("\n{} cell(s):", cells.len()));
                for &ci in cells.iter().take(8) { let c = &d.placed.cells[ci]; tip.push_str(&format!("\n  {}: {} at {} ({})", short_name(&c.name), c.ty, c.bel, c.group)); }
                if cells.len() > 8 { tip.push_str(&format!("\n  ... {} more (click the tile)", cells.len() - 8)); }
            }
            let _ = resp.clone().on_hover_text_at_pointer(tip);
        }
        if resp.clicked() {
            // the used tile under the pointer, else the nearest used tile within 6 points (a tile is about 1 point wide when the whole die is shown)
            let q = resp.interact_pointer_pos().or(pointer);
            self.sel = hover.filter(|h| d.plan.used.contains_key(h)).or_else(|| q.and_then(|q| d.plan.used.keys().map(|&ti| (ti, tile_rect(&d.grid.tiles[ti]).center().distance(q))).filter(|x| x.1 <= 6.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)));
        }
        self.hover = hover;
        painter.text(rect.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, format!("{}  ({}x{} tiles; wheel zooms, drag pans)", d.grid.device, d.grid.w, d.grid.h), FontId::proportional(11.0), p.dim);
        // the selected tile's cells
        if let Some(s) = self.sel {
            let t = &d.grid.tiles[s];
            let side = Rect::from_min_size(pos2(rect.right(), rect.top()), vec2(side_w, rect.height()));
            let mut close = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink(6.0)), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&t.name).strong().color(p.text));
                    if crate::wave::chip_button(ui, p, "Close") { close = true; }
                });
                ui.label(RichText::new(place(&d.grid, t)).color(p.dim));
                egui::ScrollArea::vertical().id_salt("device_cells").show(ui, |ui| {
                    for &ci in d.plan.used.get(&s).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let c = &d.placed.cells[ci];
                        ui.label(RichText::new(format!("{}/{}  {}", c.site, c.bel, c.ty)).monospace().color(p.text));
                        ui.label(RichText::new(format!("  {}  {}", c.group, c.name)).small().color(p.dim));
                    }
                });
            });
            if close { self.sel = None; }
        }
        out
    }
}

/// A cell's name for the tooltip: the end of a long one (the names synthesis makes begin with its own bookkeeping).
fn short_name(n: &str) -> String { let c = n.chars().count(); if c <= 44 { n.to_string() } else { format!("\u{2026}{}", n.chars().skip(c - 43).collect::<String>()) } }

/// The kind of a tile in words: with its clock region on a chip with X-Ray data, with its exact type where the grid is a tile map.
fn place(g: &Grid, t: &floorplan::Tile) -> String {
    match g.family { Family::Map if t.kind == Kind::Clb => g.label(t.kind).replace("logic", &t.ty), Family::Map => t.ty.clone(), Family::Xray => format!("{}, clock region {}", t.kind.label(), if t.region.is_empty() { "-" } else { &t.region }) }
}

fn file_colour(files: &[(String, usize)], g: &str) -> Color32 {
    match files.iter().position(|f| f.0 == g) { Some(i) if i < FILE_COLOURS.len() => FILE_COLOURS[i], _ => Color32::from_rgb(0x9a, 0x9a, 0x9a) }
}
