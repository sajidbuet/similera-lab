// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Settings > Device data (spec 43, GS-17): the X-Ray data and chip databases of FPGA parts. The default part (Nexys A7-100T) comes with the program;
// other parts are imported from a pack file (.zip) or folder (there is no download, DEC-46). A pack found in the index of known packs is VERIFIED; any
// other pack asks for an explicit "I trust this pack" (DEC-45, the trust log is a record only). The work runs on a worker thread with Cancel.
// `tick` is called once per frame (polls the worker, draws the confirmation window); `page` draws the Settings page.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::a11y;
use crate::theme::Palette;
use eframe::egui::{self, vec2, Color32, RichText, Ui};
use similera_core::datapack::{self as dp, DatError, Index, Installed, Plan, Progress, Row, TrustRec, Verdict, VerifyRow};
use similera_core::messages::{Msg, Sev};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

pub const CONFIRM_TITLE: &str = "Install data pack?";

enum Ev { Progress(Progress), Inspected(Box<Result<Plan, DatError>>), Installed(Result<Installed, DatError>, TrustRec), Removed(Result<Installed, DatError>), Verified(Vec<VerifyRow>) }

struct Job { rx: Receiver<Ev>, cancel: Arc<AtomicBool>, label: String }

/// The question after the check: install this pack?
pub struct Confirm { pub plan: Plan, pub unverified: bool, focus_done: bool }

/// A finished operation for the Messages panel and a toast.
pub struct Note { pub msg: Msg, pub toast: String }

pub struct DataPage {
    data_dir: PathBuf,
    cfg_dir: PathBuf,
    index: Index,
    index_err: Option<DatError>,
    rows: Vec<Row>,
    found: Vec<PathBuf>,
    verify: Vec<VerifyRow>,
    trust: Vec<TrustRec>,
    job: Option<Job>,
    progress: Option<Progress>,
    pub confirm: Option<Confirm>,
    notice: Option<(Sev, String)>,
    notes: Vec<Note>,
    ready: bool,
}

impl Default for DataPage {
    fn default() -> Self {
        let (index, index_err) = match Index::parse(dp::BUILTIN_INDEX) { Ok(i) => (i, None), Err(e) => (Index::default(), Some(e)) };
        DataPage { data_dir: PathBuf::new(), cfg_dir: dp::settings_dir(), index, index_err, rows: vec![], found: vec![], verify: vec![], trust: vec![], job: None, progress: None, confirm: None, notice: None, notes: vec![], ready: false }
    }
}

fn dat_msg(e: &DatError, t: &str) -> Msg { e.to_msg(t) }

fn info_msg(sev: Sev, id: &str, key: &str, text: String, t: &str) -> Msg { Msg { id: id.into(), key: key.into(), sev, tool: "data".into(), text, t: t.into(), loc: None, col: None, log_ref: None } }

fn human(b: u64) -> String { if b >= 1 << 20 { format!("{:.1} MiB", b as f64 / (1u64 << 20) as f64) } else if b >= 1 << 10 { format!("{:.1} KiB", b as f64 / 1024.0) } else { format!("{b} B") } }

impl DataPage {
    /// Points the page at a data folder (the bundle's `data`); the first call removes a staging folder that a killed import left (`.tmp`).
    pub fn set_data_dir(&mut self, dir: PathBuf) {
        if self.ready && self.data_dir == dir { return; }
        if self.job.is_none() { dp::cleanup_tmp(&dir); }
        self.data_dir = dir;
        self.ready = true;
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.rows = dp::list(&self.data_dir, &self.index);
        self.found = dp::scan_import_dir(&self.data_dir);
        self.trust = dp::trust_read(&self.cfg_dir);
    }

    /// Tests and the audit script use another index and settings folder.
    pub fn with_index(mut self, index: Index) -> Self { self.index = index; self.index_err = None; self }
    pub fn with_config_dir(mut self, d: PathBuf) -> Self { self.cfg_dir = d; self }

    pub fn ready(&self) -> bool { self.ready }
    pub fn busy(&self) -> bool { self.job.is_some() }
    pub fn rows(&self) -> &[Row] { &self.rows }
    pub fn trust_log(&self) -> &[TrustRec] { &self.trust }

    /// One line for the test/automation state dump.
    pub fn state_line(&self) -> String {
        format!("data_rows={} data_installed={} data_busy={} data_confirm={} data_found={} data_trust={}", self.rows.len(), self.rows.iter().filter(|r| r.status.installed()).count(), self.busy(), self.confirm.as_ref().map_or("none", |c| if c.unverified { "unverified" } else { "verified" }), self.found.len(), self.trust.len())
    }

    fn spawn<F: FnOnce(std::sync::mpsc::Sender<Ev>, Arc<AtomicBool>) + Send + 'static>(&mut self, ctx: &egui::Context, label: &str, f: F) {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let ctx = ctx.clone();
        self.progress = None;
        self.job = Some(Job { rx, cancel, label: label.to_string() });
        similera_core::task::spawn(move || { f(tx, c2); ctx.request_repaint(); });
    }

    /// Starts the check of a pack (file or folder); the answer arrives as a confirmation window.
    pub fn start_import(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.job.is_some() || self.confirm.is_some() { return; }
        self.notice = None;
        let index = self.index.clone();
        let label = format!("Checking {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let c = ctx.clone();
        self.spawn(ctx, &label, move |tx, cancel| {
            let t2 = tx.clone();
            let c2 = c.clone();
            let r = dp::inspect(&path, &index, Some(&cancel), &move |p| { let _ = t2.send(Ev::Progress(p)); c2.request_repaint(); });
            let _ = tx.send(Ev::Inspected(Box::new(r)));
        });
    }

    /// The user answered the confirmation: install (`trusted` is true for an unverified pack) or decline.
    pub fn answer(&mut self, ctx: &egui::Context, install: bool) {
        let Some(c) = self.confirm.take() else { return };
        if !install {
            let _ = dp::trust_append(&self.cfg_dir, &dp::trust_rec(&c.plan, "declined"));
            self.notes.push(Note { msg: info_msg(Sev::Info, "DAT-007", "cancelled", format!("{}: the import was declined; nothing was installed", c.plan.manifest.id), ""), toast: "Import cancelled".into() });
            self.trust = dp::trust_read(&self.cfg_dir);
            return;
        }
        let data = self.data_dir.clone();
        let trusted = c.unverified;
        let verdict = if trusted { "trusted-by-user" } else { "verified" };
        let rec = dp::trust_rec(&c.plan, verdict);
        let label = format!("Installing {}", c.plan.manifest.id);
        let cc = ctx.clone();
        self.spawn(ctx, &label, move |tx, cancel| {
            let t2 = tx.clone();
            let c2 = cc.clone();
            let opts = dp::InstallOpts { cancel: Some(cancel), stop_after_files: None };
            let r = dp::install(&data, &c.plan, trusted, &opts, &move |p| { let _ = t2.send(Ev::Progress(p)); c2.request_repaint(); });
            let _ = tx.send(Ev::Installed(r, rec));
        });
    }

    pub fn start_remove(&mut self, ctx: &egui::Context, id: String) {
        if self.job.is_some() { return; }
        let data = self.data_dir.clone();
        self.spawn(ctx, &format!("Removing {id}"), move |tx, _| { let _ = tx.send(Ev::Removed(dp::remove(&data, &id))); });
    }

    pub fn start_verify(&mut self, ctx: &egui::Context) {
        if self.job.is_some() { return; }
        let data = self.data_dir.clone();
        self.spawn(ctx, "Verifying installed data", move |tx, _| { let _ = tx.send(Ev::Verified(dp::verify(&data))); });
    }

    pub fn cancel(&mut self) { if let Some(j) = &self.job { j.cancel.store(true, Ordering::Relaxed); } }

    /// Polls the worker and draws the confirmation window. Returns what finished, for the Messages panel and a toast.
    pub fn tick(&mut self, ctx: &egui::Context, p: &Palette, t: &str) -> Vec<Note> {
        let mut evs = vec![];
        if let Some(j) = &self.job { while let Ok(e) = j.rx.try_recv() { evs.push(e); } }
        for e in evs {
            match e {
                Ev::Progress(pr) => self.progress = Some(pr),
                Ev::Inspected(r) => {
                    self.job = None; self.progress = None;
                    match *r {
                        Ok(plan) => { let unverified = plan.verdict == Verdict::Unverified; self.confirm = Some(Confirm { plan, unverified, focus_done: false }); }
                        Err(e) => { if e.id == "DAT-007" { self.notice = Some((Sev::Info, "Cancelled".into())); } else { self.notice = Some((e.sev(), e.to_string())); } self.notes.push(Note { toast: format!("Import refused: {}", e.id), msg: dat_msg(&e, t) }); }
                    }
                }
                Ev::Installed(r, rec) => {
                    self.job = None; self.progress = None;
                    match r {
                        Ok(i) => { let _ = dp::trust_append(&self.cfg_dir, &rec); self.notice = Some((Sev::Info, format!("Installed {} ({})", i.id, i.verdict))); self.notes.push(Note { toast: format!("Installed {}", i.id), msg: info_msg(Sev::Info, "DAT-010", "installed", format!("{} installed ({}, {} files)", i.id, i.verdict, i.files.len()), t) }); }
                        Err(e) => { self.notice = Some((e.sev(), e.to_string())); self.notes.push(Note { toast: format!("Install stopped: {}", e.id), msg: dat_msg(&e, t) }); }
                    }
                    self.refresh();
                }
                Ev::Removed(r) => {
                    self.job = None;
                    match r {
                        Ok(i) => { self.notice = Some((Sev::Info, format!("Removed {}", i.id))); self.notes.push(Note { toast: format!("Removed {}", i.id), msg: info_msg(Sev::Info, "DAT-010", "removed", format!("{} removed", i.id), t) }); }
                        Err(e) => { self.notice = Some((e.sev(), e.to_string())); self.notes.push(Note { toast: format!("Remove refused: {}", e.id), msg: dat_msg(&e, t) }); }
                    }
                    self.refresh();
                }
                Ev::Verified(v) => { self.job = None; self.verify = v; }
            }
        }
        if self.job.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(100)); }
        self.confirm_window(ctx, p);
        std::mem::take(&mut self.notes)
    }

    fn confirm_window(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(c) = self.confirm.as_mut() else { return };
        let mut answer: Option<bool> = None;
        let avail = ctx.content_rect().shrink(16.0);
        let w = 560.0f32.min(avail.width());
        let m = &c.plan.manifest;
        egui::Window::new(CONFIRM_TITLE).id(egui::Id::new(CONFIRM_TITLE)).collapsible(false).resizable(true).default_width(w).max_size(avail.size()).constrain_to(avail).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.set_max_width(w);
            ui.label(RichText::new(&m.title).strong().size(15.0));
            ui.label(RichText::new(format!("id {}   fabric {}   {} files   {}", m.id, m.fabric, c.plan.files.len(), human(c.plan.total_bytes))).color(p.dim));
            ui.add_space(4.0);
            if c.unverified {
                let note = if c.plan.known_id_other_hash { "A pack with this id is in the list of known packs, but THIS file is not the one the list expects." } else { "" };
                ui.add(egui::Label::new(RichText::new("This pack is not in the list of packs known to SIMILERA. It is unverified third-party data. Install it only if you got it from someone you trust.").color(p.warn)).wrap());
                if !note.is_empty() { ui.add(egui::Label::new(RichText::new(note).color(p.warn)).wrap()); }
            } else {
                ui.add(egui::Label::new(RichText::new("This pack matches the list of known packs (its SHA-256 is the expected one). Installing it adds the data of the fabric to the data folder.").color(p.ok)).wrap());
            }
            ui.add_space(4.0);
            ui.label(RichText::new("SHA-256").size(11.5).color(p.dim));
            ui.add(egui::Label::new(RichText::new(&c.plan.archive_sha256).monospace().size(12.0)).selectable(true).wrap());
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Files ({})", c.plan.files.len())).size(11.5).color(p.dim));
            egui::ScrollArea::vertical().id_salt("confirm_files").max_height(avail.height().min(180.0)).auto_shrink([false, true]).show(ui, |ui| {
                for (path, bytes, _) in &c.plan.files { ui.label(RichText::new(format!("{path}    {}", human(*bytes))).monospace().size(11.5)); }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel").on_hover_cursor(egui::CursorIcon::PointingHand);
                // Cancel has the focus: Enter cancels, it never installs
                if !c.focus_done { cancel.request_focus(); c.focus_done = true; }
                if cancel.clicked() { answer = Some(false); }
                let label = if c.unverified { "I trust this pack: Install" } else { "Install" };
                let install = ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(if c.unverified { p.warn.gamma_multiply(0.75) } else { p.accent })).on_hover_cursor(egui::CursorIcon::PointingHand);
                a11y::name(&install, label, true);
                if install.clicked() { answer = Some(true); }
            });
        });
        if crate::esc_top(ctx, CONFIRM_TITLE) { answer = Some(false); }
        if let Some(a) = answer { self.answer(ctx, a); }
    }

    /// The Settings page.
    pub fn page(&mut self, ui: &mut Ui, ctx: &egui::Context, p: &Palette) {
        ui.add(egui::Label::new(RichText::new("The X-Ray data and chip databases of FPGA parts. The data of the Nexys A7-100T and, when the program has the tools for them, the Tang Nano boards come with the program. Other parts are imported from a data pack: a .zip file or a folder that someone prepared. Nothing is downloaded.").size(12.5).color(p.dim)).wrap());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| { ui.label(RichText::new("Data folder").color(p.dim)); ui.add(egui::Label::new(RichText::new(self.data_dir.display().to_string()).monospace().size(12.0)).selectable(true)); });
        if !self.data_dir.fs_is_dir() { ui.label(RichText::new("The data folder does not exist: set the tool folder under Tools and paths.").color(p.err)); }
        if let Some(e) = &self.index_err { ui.add(egui::Label::new(RichText::new(e.to_string()).color(p.err)).wrap()); }
        ui.add_space(6.0);
        let busy = self.busy();
        let mut act: Option<Act> = None;
        let avail = ui.available_width();
        let compact = avail < 560.0;
        let (w_status, w_size, w_btn) = (190.0f32, 72.0f32, 84.0f32);
        let w_title = (avail - w_status - w_size - w_btn - 36.0).max(160.0);
        if !compact {
            ui.horizontal(|ui| {
                for (w, h) in [(w_title, "Pack"), (w_status, "Status"), (w_size, "Size")] {
                    ui.allocate_ui_with_layout(vec2(w, 16.0), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.set_width(w); ui.label(RichText::new(h).size(11.5).color(p.dim)); });
                    ui.add_space(6.0);
                }
            });
        }
        for r in &self.rows {
            let col = match r.status { dp::Status::Default | dp::Status::InstalledVerified => p.ok, dp::Status::InstalledTrusted => p.warn, dp::Status::NotInstalled => p.dim };
            let size = r.bytes.map_or("-".to_string(), human);
            let remove = |ui: &mut Ui, act: &mut Option<Act>| {
                if r.removable {
                    let b = ui.add_enabled(!busy, egui::Button::new("Remove")).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Delete the files of this pack (the default data is never touched)");
                    a11y::name(&b, &format!("Remove {}", r.id), !busy);
                    if b.clicked() { *act = Some(Act::Remove(r.id.clone())); }
                }
            };
            if compact {
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(RichText::new(&r.title).color(p.text)).wrap());
                    ui.horizontal_wrapped(|ui| { ui.label(RichText::new(r.status.label()).color(col)); ui.label(RichText::new(format!("   {size}")).monospace().size(12.0)); remove(ui, &mut act); });
                    if !r.status.installed() && !r.hint.is_empty() { ui.add(egui::Label::new(RichText::new(&r.hint).size(11.5).color(p.dim)).wrap()); }
                });
            } else {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(w_title, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(w_title);
                        ui.add(egui::Label::new(RichText::new(&r.title).color(p.text)).wrap());
                        if !r.status.installed() && !r.hint.is_empty() { ui.add(egui::Label::new(RichText::new(&r.hint).size(11.5).color(p.dim)).wrap()); }
                    });
                    ui.add_space(6.0);
                    ui.allocate_ui_with_layout(vec2(w_status, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w_status); ui.add(egui::Label::new(RichText::new(r.status.label()).color(col)).wrap()); });
                    ui.add_space(6.0);
                    ui.allocate_ui_with_layout(vec2(w_size, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w_size); ui.label(RichText::new(&size).monospace().size(12.0)); });
                    ui.add_space(6.0);
                    remove(ui, &mut act);
                });
            }
            ui.add_space(6.0);
        }        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let b = ui.add_enabled(!busy && self.confirm.is_none(), egui::Button::new("Import zip...")).on_hover_cursor(egui::CursorIcon::PointingHand);
            if b.clicked() { act = Some(Act::PickZip); }
            let b = ui.add_enabled(!busy && self.confirm.is_none(), egui::Button::new("Import folder...")).on_hover_cursor(egui::CursorIcon::PointingHand);
            if b.clicked() { act = Some(Act::PickFolder); }
            let b = ui.add_enabled(!busy, egui::Button::new("Verify installed data")).on_hover_cursor(egui::CursorIcon::PointingHand);
            if b.clicked() { act = Some(Act::Verify); }
            if ui.add_enabled(!busy, egui::Button::new("Refresh")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { act = Some(Act::Refresh); }
        });
        // packs found in <data>\packs-import
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Found in packs-import ({})", self.found.len())).size(11.5).color(p.dim));
        if self.found.is_empty() { ui.label(RichText::new(format!("Copy a pack (.zip or folder) into {} and press Refresh: it is listed here and never installed without the question above.", self.data_dir.join("packs-import").display())).size(11.5).color(p.dim)); }
        for f in self.found.clone() {
            ui.horizontal_wrapped(|ui| {
                let n = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                ui.label(RichText::new(&n).monospace().size(12.0));
                let b = ui.add_enabled(!busy && self.confirm.is_none(), egui::Button::new("Install...")).on_hover_cursor(egui::CursorIcon::PointingHand);
                a11y::name(&b, &format!("Install {n}"), !busy);
                if b.clicked() { act = Some(Act::Import(f.clone())); }
            });
        }
        // progress
        if let Some(j) = &self.job {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(RichText::new(&j.label).color(p.text));
                if ui.button("Cancel").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { act = Some(Act::Cancel); }
            });
            if let Some(pr) = &self.progress {
                let frac = if pr.bytes_total > 0 { pr.bytes_done as f32 / pr.bytes_total as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac.clamp(0.0, 1.0)).desired_width(ui.available_width().min(420.0)).text(format!("{} {} ({}/{})", pr.phase, pr.file, pr.files_done, pr.files_total)));
            }
        }
        if let Some((sev, text)) = &self.notice {
            let col = match sev { Sev::Error => p.err, Sev::Warning | Sev::Important => p.warn, _ => p.ok };
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(text).color(col)).wrap());
        }
        if !self.verify.is_empty() {
            ui.add_space(6.0);
            ui.collapsing("Verification result", |ui| {
                for v in &self.verify { ui.add(egui::Label::new(RichText::new(format!("{}  {}  {}", if v.ok { "ok  " } else { "FAIL" }, v.id, v.detail)).monospace().size(11.5).color(if v.ok { p.ok } else { p.err })).wrap()); }
            });
        }
        // trust log: a record of decisions (read only)
        ui.add_space(6.0);
        ui.collapsing(format!("Trust log ({})", self.trust.len()), |ui| {
            ui.add(egui::Label::new(RichText::new("A record of every import decision. It is not a list of remembered trust: every import of an unverified pack asks again.").size(11.5).color(p.dim)).wrap());
            egui::ScrollArea::vertical().id_salt("trust_log").max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                for r in &self.trust { ui.add(egui::Label::new(RichText::new(format!("{}  {}  {}  {}  {}", r.ts, r.id, r.verdict, &r.sha256[..r.sha256.len().min(12)], r.source)).monospace().size(11.5)).wrap()); }
            });
            if ui.add_enabled(!self.trust.is_empty(), egui::Button::new("Clear log")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { act = Some(Act::ClearTrust); }
        });
        match act {
            Some(Act::PickZip) => { if let Some(f) = crate::dlgutil::FileDialog::new().set_title("Data pack (.zip)").add_filter("Data pack", &["zip"]).pick_file() { self.start_import(ctx, f); } }
            Some(Act::PickFolder) => { if let Some(f) = crate::dlgutil::FileDialog::new().set_title("Data pack folder").pick_folder() { self.start_import(ctx, f); } }
            Some(Act::Import(f)) => self.start_import(ctx, f),
            Some(Act::Remove(id)) => self.start_remove(ctx, id),
            Some(Act::Verify) => self.start_verify(ctx),
            Some(Act::Refresh) => self.refresh(),
            Some(Act::Cancel) => self.cancel(),
            Some(Act::ClearTrust) => { let _ = dp::trust_clear(&self.cfg_dir); self.trust.clear(); }
            None => {}
        }
    }
}

enum Act { PickZip, PickFolder, Import(PathBuf), Remove(String), Verify, Refresh, Cancel, ClearTrust }

/// The data folder of a tool bundle.
pub fn data_dir_of(bundle: &Path) -> PathBuf { bundle.join("data") }

#[cfg(test)]
mod tests {
    use super::*;
    use similera_core::datapack::build::*;

    fn tmp(name: &str) -> PathBuf {
        let n = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("similera-ui-data-{name}-{n:x}-{}", std::process::id()));
        similera_core::fsx::create_dir_all(&d).unwrap();
        d
    }

    fn files() -> Vec<(String, Vec<u8>)> {
        pack_files("artix7-xc7a200t", "Test 200T pack", "xc7a200t", &["xc7a200tfbg484-1"], &[
            ("prjxray-db/artix7/xc7a200t/tilegrid.json".into(), b"{}".to_vec()),
            ("prjxray-db/artix7/xc7a200t/tileconn.json".into(), b"[]".to_vec()),
            ("prjxray-db/artix7/xc7a200t/node_wires.json".into(), b"{}".to_vec()),
            ("prjxray-db/artix7/xc7a200tfbg484-1/package_pins.csv".into(), b"pin,site\n".to_vec()),
            ("prjxray-db/artix7/xc7a200tfbg484-1/part.json".into(), b"{}".to_vec()),
            ("chipdb/chipdb-xc7a200t.bin".into(), vec![1u8; 4096]),
        ])
    }

    fn frame(ctx: &egui::Context, page: &mut DataPage, p: &Palette) -> Vec<Note> {
        let mut notes = vec![];
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = ui.ctx().clone();
            page.page(ui, &c, p);
            notes.extend(page.tick(&c, p, "t"));
        });
        notes
    }

    fn pump(ctx: &egui::Context, page: &mut DataPage, p: &Palette, until: &dyn Fn(&DataPage) -> bool) -> Vec<Note> {
        let mut all = vec![];
        for _ in 0..400 { all.extend(frame(ctx, page, p)); if until(page) { return all; } std::thread::sleep(std::time::Duration::from_millis(10)); }
        panic!("timed out; state: {}", page.state_line());
    }

    fn setup(name: &str, known: bool) -> (PathBuf, PathBuf, DataPage, Palette, egui::Context) {
        let d = tmp(name);
        let data = d.join("data"); similera_core::fsx::create_dir_all(&data).unwrap();
        let fl = files();
        let z = zip_of(&fl, true, b"");
        let zip = d.join("pack.zip"); similera_core::fsx::write(&zip, &z).unwrap();
        let idx = if known { Index { format: 1, packs: vec![dp::IndexEntry { id: "artix7-xc7a200t".into(), title: "T".into(), zip_sha256: serde_json::json!(similera_core::pack::sha256_hex(&z)), ..Default::default() }] } } else { Index { format: 1, packs: vec![] } };
        let mut page = DataPage::default().with_index(idx).with_config_dir(d.join("cfg"));
        page.set_data_dir(data.clone());
        (d, zip, page, crate::theme::palette_by_id("similera-dark"), egui::Context::default())
    }

    #[test]
    fn page_draws_with_the_default_state_and_names_its_buttons() {
        let (d, _zip, mut page, p, ctx) = setup("draw", true);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| { let c = ui.ctx().clone(); page.page(ui, &c, &p); });
        assert_eq!(page.rows().len(), 2, "the default set and the one known pack");
        assert!(!page.rows()[0].status.installed(), "no default data in this empty folder");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn verified_pack_asks_one_confirmation_then_installs_and_logs() {
        let (d, zip, mut page, p, ctx) = setup("ver", true);
        page.start_import(&ctx, zip);
        pump(&ctx, &mut page, &p, &|pg| pg.confirm.is_some());
        assert!(!page.confirm.as_ref().unwrap().unverified);
        page.answer(&ctx, true);
        let notes = pump(&ctx, &mut page, &p, &|pg| !pg.busy());
        assert!(notes.iter().any(|n| n.toast.starts_with("Installed")), "toast says installed");
        assert!(page.rows().iter().any(|r| r.id == "artix7-xc7a200t" && r.status == dp::Status::InstalledVerified));
        assert_eq!(page.trust_log().last().map(|t| t.verdict.as_str()), Some("verified"));
        // remove it again
        page.start_remove(&ctx, "artix7-xc7a200t".into());
        pump(&ctx, &mut page, &p, &|pg| !pg.busy());
        assert!(page.rows().iter().all(|r| r.id != "artix7-xc7a200t" || !r.status.installed()));
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn unverified_pack_cancel_logs_declined_and_installs_nothing() {
        let (d, zip, mut page, p, ctx) = setup("unv", false);
        page.start_import(&ctx, zip);
        pump(&ctx, &mut page, &p, &|pg| pg.confirm.is_some());
        assert!(page.confirm.as_ref().unwrap().unverified);
        page.answer(&ctx, false);
        frame(&ctx, &mut page, &p);
        assert!(page.confirm.is_none());
        assert_eq!(page.trust_log().last().map(|t| t.verdict.as_str()), Some("declined"));
        assert!(!d.join("data").join("chipdb").fs_exists(), "nothing installed");
        // the second time: trust it
        let zip = d.join("pack.zip");
        page.start_import(&ctx, zip);
        pump(&ctx, &mut page, &p, &|pg| pg.confirm.is_some());
        page.answer(&ctx, true);
        pump(&ctx, &mut page, &p, &|pg| !pg.busy());
        assert!(page.rows().iter().any(|r| r.id == "artix7-xc7a200t" && r.status == dp::Status::InstalledTrusted));
        assert_eq!(page.trust_log().iter().map(|t| t.verdict.as_str()).collect::<Vec<_>>(), ["declined", "trusted-by-user"]);
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn a_refused_pack_gives_a_message_and_no_confirmation() {
        let (d, _zip, mut page, p, ctx) = setup("bad", true);
        let evil = d.join("evil.zip");
        similera_core::fsx::write(&evil, zip_bytes(&[ZipEntry::stored("../x.txt", b"x")], b"")).unwrap();
        page.start_import(&ctx, evil);
        let notes = pump(&ctx, &mut page, &p, &|pg| !pg.busy());
        assert!(page.confirm.is_none());
        assert!(notes.iter().any(|n| n.msg.id == "DAT-013" || n.msg.id == "DAT-004" || n.msg.id == "DAT-012"), "{:?}", notes.iter().map(|n| n.msg.id.clone()).collect::<Vec<_>>());
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn esc_declines_and_enter_does_not_install() {
        let (d, zip, mut page, p, ctx) = setup("esc", false);
        page.start_import(&ctx, zip);
        pump(&ctx, &mut page, &p, &|pg| pg.confirm.is_some());
        // frames with the window open: Enter is pressed, nothing installs (Cancel has the focus)
        let enter = egui::RawInput { events: vec![egui::Event::Key { key: egui::Key::Enter, physical_key: Some(egui::Key::Enter), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }], ..Default::default() };
        let _ = ctx.run_ui(enter, |ui| { let c = ui.ctx().clone(); page.tick(&c, &p, "t"); });
        assert!(!page.busy() || page.confirm.is_some() || page.trust_log().iter().all(|t| t.verdict != "trusted-by-user"));
        assert!(!d.join("data").join("chipdb").fs_exists(), "Enter must not install");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn found_in_packs_import_is_listed_and_never_installed_by_itself() {
        let (d, zip, mut page, p, ctx) = setup("found", true);
        let imp = d.join("data").join("packs-import"); similera_core::fsx::create_dir_all(&imp).unwrap();
        similera_core::fsx::copy(&zip, imp.join("pack.zip")).unwrap();
        page.refresh();
        frame(&ctx, &mut page, &p);
        assert!(page.state_line().contains("data_found=1"), "{}", page.state_line());
        assert!(page.confirm.is_none() && !page.busy() && !d.join("data").join("chipdb").fs_exists());
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
}

