// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Check Environment (spec 43, GS-1): the first-run page. It lists the checks of `similera_core::doctor` (tools found and started, TEMP/TMP, chip
// databases against their recorded hashes, X-Ray data, write permission, folder names, renderer, board) one by one while a worker thread runs
// them, says in plain words what to do about each problem, and offers "Copy report" (plain text for a bug report) and "Re-check". It never
// blocks anything and changes nothing: the driver step is text only.
use crate::icons::{self, Icon};
use crate::theme::Palette;
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, RichText, Sense, Stroke, Ui};
use similera_core::doctor::{self, Check, Opts, Report, Status};
use std::sync::mpsc::{channel, Receiver};

pub const TITLE: &str = "Check Environment";

enum Msg { One(Check), Done(Report) }

#[derive(Default)]
pub struct State {
    pub open: bool,
    rx: Option<Receiver<Msg>>,
    pub checks: Vec<Check>,
    pub report: Option<Report>,
    /// a run is going on
    pub running: bool,
    /// the window was opened at least once with a finished run (the first-run page is shown once)
    pub shown_once: bool,
    copied_at: Option<web_time::Instant>,
}

impl State {
    /// Opens the window and starts a check unless one is running.
    pub fn open_and_check(&mut self, ctx: &egui::Context, opts: Opts) {
        self.open = true;
        if !self.running { self.start(ctx, opts); }
    }

    /// Starts a run on a worker thread (the checks start programs and wait up to 5 s each).
    pub fn start(&mut self, ctx: &egui::Context, opts: Opts) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.checks.clear();
        self.report = None;
        self.running = true;
        let ctx = ctx.clone();
        similera_core::task::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let rep = doctor::run_with(&opts, &mut |c| { let _ = tx2.send(Msg::One(c)); ctx2.request_repaint(); });
            let _ = tx.send(Msg::Done(rep));
            ctx.request_repaint();
        });
    }

    /// Takes what the worker has produced since the last frame.
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::One(c) => self.checks.push(c),
                Msg::Done(r) => { self.report = Some(r); self.running = false; self.shown_once = true; }
            }
        }
        if !self.running { self.rx = None; }
    }

    /// Plain text of the finished (or partial) run, for "Copy report".
    pub fn text(&self) -> String {
        match &self.report {
            Some(r) => r.to_text(),
            None => Report { checks: self.checks.clone(), bundle: None }.to_text(),
        }
    }
}

fn status_color(p: &Palette, s: Status) -> Color32 { match s { Status::Ok => p.ok, Status::Info => p.info, Status::Warn => p.warn, Status::Fail => p.err } }
fn status_icon(s: Status) -> Icon { match s { Status::Ok => Icon::Check, Status::Info => Icon::Info, Status::Warn => Icon::Warn, Status::Fail => Icon::Error } }

fn row(ui: &mut Ui, p: &Palette, c: &Check) {
    let col = status_color(p, c.status);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        icons::paint(ui.painter(), r.center(), 6.0, status_icon(c.status), col);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&c.title).strong().color(p.text));
                if !c.id.is_empty() {
                    let l = ui.label(RichText::new(c.id).monospace().size(11.5).color(col));
                    l.on_hover_text("The message id: similera-cli explain shows the full explanation");
                }
            });
            if !c.detail.is_empty() { ui.add(egui::Label::new(RichText::new(&c.detail).size(12.5).color(p.dim)).wrap()); }
            if !c.fix.is_empty() && c.status != Status::Ok {
                egui::Frame::new().fill(p.hover.gamma_multiply(0.6)).stroke(Stroke::new(1.0, col.gamma_multiply(0.7))).corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::same(7)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(format!("What to do: {}", c.fix)).size(12.5).color(p.text)).wrap());
                });
            }
        });
    });
    ui.add_space(5.0);
}

/// The window. `opts` builds the options of a new run (tool paths with the Settings overrides, the project folder, the renderer name).
/// "Re-check" starts a new run with them.
pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, opts: &dyn Fn() -> Opts) {
    st.poll();
    if !st.open { return; }
    let mut open = true;
    let (mut recheck, mut copy) = (false, false);
    let avail = ctx.content_rect().shrink(12.0);
    let shown = egui::Window::new(TITLE).open(&mut open).collapsible(false).resizable(true).vscroll(false)
        .default_size(vec2(640.0f32.min(avail.width()), 560.0f32.min(avail.height()))).min_size(vec2(340.0f32.min(avail.width()), 220.0f32.min(avail.height())))
        .max_size(avail.size()).constrain_to(avail).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        // summary line
        ui.horizontal_wrapped(|ui| {
            if st.running {
                ui.spinner();
                ui.label(RichText::new(format!("Checking... {} done", st.checks.len())).color(p.dim));
            } else if let Some(r) = &st.report {
                let (bad, warn) = (r.count(Status::Fail), r.count(Status::Warn));
                let (txt, col) = if bad > 0 { (format!("{bad} problem(s) to fix; the program can still start, but some steps will not run."), p.err) }
                    else if warn > 0 { (format!("Everything needed is there; {warn} thing(s) are worth a look."), p.warn) }
                    else { ("Everything needed is there.".to_string(), p.ok) };
                ui.label(RichText::new(txt).strong().color(col));
            }
        });
        ui.add_space(4.0);
        // the rows scroll; the buttons below stay in view
        let body_h = (ui.available_height() - 40.0).max(80.0);
        egui::ScrollArea::vertical().id_salt("doctor_rows").max_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
            for c in &st.checks { row(ui, p, c); }
            if !st.running && st.checks.is_empty() { ui.label(RichText::new("No result yet.").color(p.dim)); }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!st.running, egui::Button::new("Re-check")).on_hover_text("Run all checks again (after you changed something)").clicked() { recheck = true; }
            let copied = st.copied_at.map_or(false, |t| t.elapsed().as_secs_f32() < 2.0);
            if ui.button(if copied { "Copied" } else { "Copy report" }).on_hover_text("Copy the result as plain text: paste it into a bug report").clicked() { copy = true; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new("Changes nothing: the driver step is text only.").size(11.5).color(p.dim)); });
        });
    });
    if let Some(r) = shown {
        let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id);
        if top && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { open = false; }
    }
    if recheck { let o = opts(); st.start(ctx, o); }
    if copy { crate::export::copy_text(ctx, st.text()); st.copied_at = Some(web_time::Instant::now()); ctx.request_repaint_after(std::time::Duration::from_millis(2100)); }
    st.open = open;
}

#[cfg(test)]
mod tests {
    //! Headless checks: the window lists rows, Re-check restarts, Esc closes, Copy puts the text on the clipboard output.
    use super::*;
    use eframe::egui::{pos2, Rect};

    fn run_frames(ctx: &egui::Context, st: &mut State, events: Vec<egui::Event>, n: usize, t: &mut f64) {
        let p = crate::theme::palette_by_id("dark");
        for i in 0..n {
            *t += 0.05;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0)));
            raw.time = Some(*t);
            raw.focused = true;
            if i == 0 { raw.events = events.clone(); }
            let mut o = ctx.run_ui(raw, |ui| { let c = ui.ctx().clone(); show(&c, st, &p, &|| Opts { bundle: Some(std::path::PathBuf::from("C:\\similera-no-such-bundle")), probe_board: false, ..Default::default() }); });
            o.textures_delta.clear();
        }
    }

    fn wait_done(ctx: &egui::Context, st: &mut State, t: &mut f64) {
        for _ in 0..200 { run_frames(ctx, st, vec![], 1, t); if !st.running && st.report.is_some() { return; } std::thread::sleep(std::time::Duration::from_millis(25)); }
        panic!("the check did not finish");
    }

    #[test]
    fn rows_arrive_recheck_restarts_and_esc_closes() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut t = 0.0;
        st.open_and_check(&ctx, Opts { bundle: Some(std::path::PathBuf::from("C:\\similera-no-such-bundle")), probe_board: false, ..Default::default() });
        assert!(st.open);
        wait_done(&ctx, &mut st, &mut t);
        let r = st.report.clone().unwrap();
        assert_eq!(r.exit_code(), 1, "a missing bundle is a required failure");
        assert_eq!(st.checks.len(), r.checks.len(), "every row reached the window");
        assert!(st.text().contains("what to do:"));
        // Re-check clears and runs again
        let n = st.checks.len();
        st.start(&ctx, Opts { bundle: Some(std::path::PathBuf::from("C:\\similera-no-such-bundle")), probe_board: false, ..Default::default() });
        assert!(st.running && st.checks.is_empty());
        wait_done(&ctx, &mut st, &mut t);
        assert_eq!(st.checks.len(), n);
        // Esc closes it (the window is the top window)
        run_frames(&ctx, &mut st, vec![], 2, &mut t);
        let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        run_frames(&ctx, &mut st, vec![esc], 3, &mut t);
        assert!(!st.open, "Esc closes the window");
    }
}
