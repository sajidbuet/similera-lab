// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The VGA monitor of Board Simulation (polish 2026-12-07): the frames the testbench's monitor model (`boardsim`, `similera_vga`) wrote for the
// design's VGA output, shown at the cursor time. A small monitor in the sensor panel (under the temperature) shows every 2nd, 4th or 8th frame
// (Auto: by the resolution); Show Video, or a double-click on the small monitor, opens a window with the video at full resolution (one screen
// pixel per VGA pixel, or fitted to the window) with its own frame skip. Frame skip lowers the work of reading and drawing frames; it does not
// make the simulation faster (the model captures every frame). Simulation only: nothing here touches a board.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::theme::Palette;
use crate::ui_board::{fmt_ns, Sim};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke, Ui};
use similera_core::boardsim::{self, VgaEvent, VGA_MODES};
use std::path::PathBuf;
use web_time::Instant;

/// The frame skips offered: show every frame, every 2nd, 4th or 8th.
pub const SKIPS: [u32; 4] = [1, 2, 4, 8];
/// Disk space kept for frame files of a run (bytes): the files of older frames are removed beyond it (a live run writes about 0.9 MB per
/// 640x480 frame).
pub const KEEP_BYTES: u64 = 256 << 20;
/// Frames kept as textures (the small monitor's, the window's and the ones shown just before).
const TEX_KEEP: usize = 4;
/// Time between two reads of the index while a live run writes it (a short read of the index's new lines): shorter than the video's repaint
/// period, so each repaint finds the newest frame.
const READ_MS: u128 = 10;
/// Time between two repaints while a live run's video is shown (about 30 frames a second).
pub const LIVE_VIDEO_MS: u64 = 33;

/// A whole frame the model wrote: its number (from 0), the simulated time of its last pixel, its mode (index into `VGA_MODES`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRef { pub n: u64, pub t_ns: u64, pub mode: usize }

/// The frames of the shown run and how they are shown.
pub struct Monitor {
    /// folder of the run's frames (`None`: the design has no VGA port, or no run yet)
    dir: Option<PathBuf>,
    /// bytes of the index read so far, and a line not yet whole
    off: u64,
    part: String,
    /// the index has to be read once more (after a run that is not live)
    pending: bool,
    read_at: Option<Instant>,
    pub frames: Vec<FrameRef>,
    /// frames whose files were removed to keep the disk space under `keep_bytes`
    pub dropped: u64,
    pub keep_bytes: u64,
    /// the last timing the model did not know: (time, lines per frame, line frequency in Hz)
    pub unknown: Option<(u64, u32, u32)>,
    tex: Vec<(u64, egui::TextureHandle)>,
    /// frames read from their files so far (each once while it stays a texture)
    pub loads: u64,
    /// frame skip of the small monitor (0 = Auto) and of the window
    pub skip_small: u32,
    pub skip_big: u32,
    /// the window is open; it fits the video to the window (else one screen pixel per VGA pixel)
    pub big: bool,
    pub fit: bool,
    /// the frame each view showed in the last frame of the GUI
    pub shown_small: Option<u64>,
    pub shown_big: Option<u64>,
    pub status: String,
    /// wall times at which a live run's frames arrived (the last few): how often a new frame comes
    arrivals: Vec<Instant>,
}

impl Default for Monitor {
    fn default() -> Self {
        Monitor { dir: None, off: 0, part: String::new(), pending: false, read_at: None, frames: vec![], dropped: 0, keep_bytes: KEEP_BYTES, unknown: None, tex: vec![], loads: 0,
                  skip_small: 0, skip_big: 1, big: false, fit: false, shown_small: None, shown_big: None, status: String::new(), arrivals: vec![] }
    }
}

/// Bytes of one frame file of mode `m` (three hex digits per pixel and a line end per row).
fn file_bytes(m: usize) -> u64 { let v = VGA_MODES[m]; (v.w as u64 * 3 + 1) * v.h as u64 }

/// "every 2nd frame" and the like.
pub fn skip_text(s: u32) -> String { match s { 1 => "every frame".into(), 2 => "every 2nd frame".into(), 3 => "every 3rd frame".into(), n => format!("every {n}th frame") } }

impl Monitor {
    /// A new run: forget the frames of the last one; `dir` is where this run's frames go. The settings are kept.
    pub fn reset(&mut self, dir: Option<PathBuf>) {
        let keep = (self.skip_small, self.skip_big, self.big, self.fit, self.keep_bytes);
        *self = Monitor { dir, pending: true, ..Default::default() };
        (self.skip_small, self.skip_big, self.big, self.fit, self.keep_bytes) = keep;
    }
    /// The design has a VGA port and a run was started.
    pub fn active(&self) -> bool { self.dir.is_some() }
    /// Read what the model added to the index: while a live run runs (every `READ_MS`), and once when a run has ended (a run that is not live
    /// is shown only when it has ended, as the board picture is).
    pub fn poll(&mut self, running: bool, live: bool) {
        let Some(dir) = self.dir.clone() else { return };
        if running && !live { return; }
        if running { if self.read_at.map_or(false, |t| t.elapsed().as_millis() < READ_MS) { return; } }
        else if !self.pending { return; }
        self.read_at = Some(Instant::now());
        if !running { self.pending = false; }
        use std::io::{Read, Seek, SeekFrom};
        let mut add = String::new();
        if let Ok(mut f) = similera_core::fsx::File::open(dir.join(boardsim::VGA_INDEX)) {
            if f.seek(SeekFrom::Start(self.off)).is_ok() { if let Ok(n) = f.read_to_string(&mut add) { self.off += n as u64; } }
        }
        self.part.push_str(&add);
        let Some(cut) = self.part.rfind('\n') else { return };
        let whole: String = self.part.drain(..=cut).collect();
        let before = self.frames.len() as u64 + self.dropped;
        for e in boardsim::vga_index(&whole) {
            match e {
                VgaEvent::Frame { n, t_ns, mode } => { self.frames.push(FrameRef { n, t_ns, mode }); self.unknown = None; }
                VgaEvent::Unknown { t_ns, lines, hz } => self.unknown = Some((t_ns, lines, hz)),
            }
        }
        if live && self.frames.len() as u64 + self.dropped > before { self.arrivals.push(Instant::now()); if self.arrivals.len() > 6 { self.arrivals.remove(0); } }
        // the disk space of the run's frames: the newest are kept
        let mut sum = 0u64;
        let mut cut_at = 0;
        for (i, f) in self.frames.iter().enumerate().rev() { sum += file_bytes(f.mode); if sum > self.keep_bytes { cut_at = i + 1; break; } }
        for f in self.frames.drain(..cut_at) { let _ = similera_core::fsx::remove_file(boardsim::vga_file(&dir, f.n)); self.dropped += 1; }
    }
    /// Wall seconds between two frames of the live run (the mean of the last few), once two have arrived.
    pub fn live_every_s(&self) -> Option<f32> {
        let (a, b) = (self.arrivals.first()?, self.arrivals.last()?);
        (self.arrivals.len() >= 2).then(|| b.duration_since(*a).as_secs_f32() / (self.arrivals.len() - 1) as f32)
    }
    /// What a live run's frame rate is, for the views.
    fn live_note(&self, sim: &Sim) -> Option<String> {
        if !(sim.running() && sim.live()) { return None; }
        Some(match self.live_every_s() {
            Some(s) if s < 0.5 => format!("Live: about {:.0} frames a second (at most 60, a monitor's rate)", 1.0 / s.max(1e-3)),
            Some(s) => format!("Live: a new frame about every {s:.1} s of wall time (the simulator's speed on this PC)"),
            None => "Live: measuring how often a new frame comes ...".to_string(),
        })
    }
    /// The skip of the small monitor: the chosen one, or (Auto) by the resolution: every 2nd frame up to 640x480, every 4th up to 1024x768,
    /// else every 8th.
    pub fn small_skip(&self) -> u32 { if self.skip_small > 0 { self.skip_small } else { self.auto_skip() } }
    fn auto_skip(&self) -> u32 {
        let px = self.frames.last().map_or(0, |f| VGA_MODES[f.mode].w * VGA_MODES[f.mode].h);
        if px <= 640 * 480 { 2 } else if px <= 1024 * 768 { 4 } else { 8 }
    }
    /// The frame a view shows at `t_ns`: the newest whole frame at or before it whose number is a multiple of `skip`.
    pub fn pick(&self, t_ns: u64, skip: u32) -> Option<FrameRef> { self.frames.iter().rev().find(|f| f.t_ns <= t_ns && f.n % skip.max(1) as u64 == 0).copied() }
    /// The time the views show: the cursor's, or during a live run that follows its end, the newest frame (the frames come more often than the
    /// board picture reads the VCD); then a repaint is asked for in `LIVE_VIDEO_MS`.
    fn view_t(&self, ctx: &egui::Context, sim: &Sim) -> u64 {
        if sim.running() && sim.live() && sim.follow {
            // the next frame of the GUI LIVE_VIDEO_MS after this one began (drawing one takes `frame_cpu_ms`)
            ctx.request_repaint_after(std::time::Duration::from_millis(LIVE_VIDEO_MS.saturating_sub(sim.frame_cpu_ms as u64).max(1)));
            u64::MAX
        } else { sim.cursor_ns }
    }
    /// The texture of frame `f` (read from its file the first time).
    fn texture(&mut self, ctx: &egui::Context, f: FrameRef) -> Option<egui::TextureHandle> {
        if let Some((_, t)) = self.tex.iter().find(|x| x.0 == f.n) { return Some(t.clone()); }
        let dir = self.dir.as_ref()?;
        let m = VGA_MODES[f.mode];
        let text = match similera_core::fsx::read_to_string(boardsim::vga_file(dir, f.n)) { Ok(t) => t, Err(e) => { self.status = format!("Cannot read VGA frame {}: {e}", f.n); return None } };
        let (px, bad) = boardsim::vga_frame(&text, m.w, m.h);
        self.status = if bad > 0 { format!("Frame {}: {bad} pixels were X or Z (drawn black)", f.n) } else { String::new() };
        let img = egui::ColorImage::from_rgb([m.w as usize, m.h as usize], &px);
        let opts = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, wrap_mode: egui::TextureWrapMode::ClampToEdge, mipmap_mode: Some(egui::TextureFilter::Linear) };
        let t = ctx.load_texture(format!("vga_frame_{}", f.n), img, opts);
        self.loads += 1;
        self.tex.push((f.n, t.clone()));
        if self.tex.len() > TEX_KEEP { let _ = self.tex.remove(0); }
        Some(t)
    }
    /// What a view says when it has no frame to show at the cursor.
    fn why_none(&self, sim: &Sim) -> String {
        if let Some((_, lines, hz)) = self.unknown {
            return format!("Sync timing not recognised: {lines} lines per frame, lines at {:.2} kHz. Known: 640x480, 800x600, 1024x768, 1280x720 and 1920x1080 at 60 Hz, 1920x1080 at 30 Hz, and SIMILERA's 320x240 and 640x480 simulation modes.", hz as f64 / 1000.0);
        }
        if let Some(f) = self.frames.first() { return format!("No whole frame before the cursor: the first is at {}.", fmt_ns(f.t_ns)); }
        if self.dropped > 0 { return "The frames before the cursor were removed to save disk space.".into(); }
        if sim.running() && sim.live() { return "Waiting for the first whole frame: it needs about two frame times of simulated time (about 33 ms at 640x480).".into(); }
        if sim.running() { return "Simulating ...".into(); }
        if self.active() { return "No whole frame in this run: the first needs about two frame times of simulated time (about 33 ms at 640x480). Simulate longer, or use Live.".into(); }
        "Simulate to see the design's VGA output (the first frame needs about 33 ms of simulated time at 640x480).".into()
    }
    /// Test hook commands: `vga=show|hide`, `vgaskip=auto|<n>`, `vgabigskip=<n>`, `vgafit=on|off`.
    pub fn test_cmd(&mut self, c: &str) -> bool {
        if let Some(v) = c.strip_prefix("vga=") { self.big = v == "show"; true }
        else if let Some(v) = c.strip_prefix("vgaskip=") { self.skip_small = v.parse().unwrap_or(0); true }
        else if let Some(v) = c.strip_prefix("vgabigskip=") { self.skip_big = v.parse::<u32>().unwrap_or(1).max(1); true }
        else if let Some(v) = c.strip_prefix("vgafit=") { self.fit = v == "on"; true }
        else { false }
    }
}

/// Info line of a frame: the mode, the frame number and time, the skip.
fn info(f: FrameRef, skip: u32) -> String { format!("{} · frame {} at {} · {}", VGA_MODES[f.mode].name, f.n, fmt_ns(f.t_ns), skip_text(skip)) }

/// The frame skip menu (`auto`: with an Auto entry that says what it chose).
fn skip_menu(ui: &mut Ui, id: &str, skip: &mut u32, auto: Option<u32>) {
    let name = |s: u32| if s == 0 { format!("Auto ({})", skip_text(auto.unwrap_or(2))) } else { format!("Show {}", skip_text(s)) };
    egui::ComboBox::from_id_salt(id).width(150.0).selected_text(name(*skip)).show_ui(ui, |ui| {
        if auto.is_some() { ui.selectable_value(skip, 0, name(0)).on_hover_text("Every 2nd frame up to 640x480, every 4th up to 1024x768, every 8th above"); }
        for s in SKIPS { ui.selectable_value(skip, s, name(s)); }
    }).response.on_hover_text("Frame skip: fewer frames are read and drawn (the simulation itself is not faster)");
}

/// The small monitor (in the sensor panel, under the temperature): the frame at the cursor with the small monitor's skip, the Show Video
/// button and the skip menu. A double-click on the picture opens the window.
pub fn small(ui: &mut Ui, p: &Palette, mon: &mut Monitor, sim: &Sim) {
    crate::ui_sensors::heading_x(ui, p, "VGA monitor", crate::ui_sensors::ABOUT[4], &[], None);
    // following a live run with the window open: the window's frame (one frame read for both views)
    let skip = if mon.big && sim.running() && sim.live() && sim.follow { mon.skip_big } else { mon.small_skip() };
    let f = mon.pick(mon.view_t(ui.ctx(), sim), skip);
    let aspect = f.map_or(0.75, |f| VGA_MODES[f.mode].h as f32 / VGA_MODES[f.mode].w as f32);
    let w = ui.available_width().min(crate::ui_sensors::SIDE_W - 12.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, (w * aspect).round()), Sense::click());
    #[cfg(test)] ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("vga_small"), rect));
    let pt = ui.painter_at(rect.expand(1.0));
    pt.rect_filled(rect, 2.0, Color32::BLACK);
    mon.shown_small = None;
    match f.and_then(|f| mon.texture(ui.ctx(), f).map(|t| (f, t))) {
        Some((f, t)) => {
            pt.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            mon.shown_small = Some(f.n);
        }
        None => {
            let g = ui.painter().layout(mon.why_none(sim), egui::FontId::proportional(10.0), Color32::from_gray(200), rect.width() - 12.0);
            pt.galley(rect.center() - g.size() / 2.0, g, Color32::from_gray(200));
        }
    }
    pt.rect_stroke(rect, 2.0, Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    let resp = resp.on_hover_text("Double-click: the video at full resolution");
    if resp.double_clicked() { mon.big = true; }
    if let Some(f) = f { ui.label(RichText::new(info(f, skip)).small().color(p.dim)); }
    if let Some(n) = mon.live_note(sim) { ui.add(egui::Label::new(RichText::new(n).small().color(p.dim)).wrap()); }
    // wrapped: in the panel's two-column layout the menu goes under the button instead of into the next column
    ui.horizontal_wrapped(|ui| {
        let r = ui.add(egui::Button::selectable(mon.big, if mon.big { "Hide Video" } else { "Show Video" })).on_hover_text("The video at full resolution, in a window of its own");
        #[cfg(test)] ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("vga_show"), r.rect));
        if r.clicked() { mon.big = !mon.big; }
        let auto = mon.auto_skip();
        skip_menu(ui, "vga_small_skip", &mut mon.skip_small, Some(auto));
    });
}

/// Height (points) of one row of controls.
fn ui_rows(ctx: &egui::Context) -> f32 { ctx.global_style().spacing.interact_size.y + ctx.global_style().spacing.item_spacing.y }

/// The video window (open while `mon.big`): the frame at the cursor with the window's own skip, at one screen pixel per VGA pixel (two for 320x240; scrolled
/// when larger than the window) or fitted to the window.
pub fn window(ctx: &egui::Context, p: &Palette, mon: &mut Monitor, sim: &Sim) {
    if !mon.big { mon.shown_big = None; return; }
    let ppp = ctx.pixels_per_point();
    let f = mon.pick(mon.view_t(ctx, sim), mon.skip_big);
    let (w, h) = f.map_or((640.0, 480.0), |f| (VGA_MODES[f.mode].w as f32, VGA_MODES[f.mode].h as f32));
    // small modes (the 320x240 simulation mode) at a whole number of screen pixels per pixel, at least 640 wide
    let k = (640.0 / w).floor().max(1.0);
    let (w, h) = (w * k, h * k);
    let mut open = true;
    egui::Window::new("VGA video (simulation, not the board)").open(&mut open).resizable(true).collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).default_size(vec2(w / ppp + 24.0, h / ppp + 64.0 + 2.0 * ui_rows(ctx))).show(ctx, |ui| {
        ui.horizontal(|ui| {
            skip_menu(ui, "vga_big_skip", &mut mon.skip_big, None);
            ui.checkbox(&mut mon.fit, "Fit to window").on_hover_text("Scale the video to the window (off: one screen pixel per VGA pixel)");
        });
        let mut line = match f { Some(f) => info(f, mon.skip_big), None => mon.why_none(sim) };
        if let Some(n) = mon.live_note(sim) { line.push_str(&format!(" · {n}")); }
        // one line (full text on hover), so the default size keeps the whole frame in view
        ui.add(egui::Label::new(RichText::new(&line).small().color(p.dim)).truncate()).on_hover_text(line);
        mon.shown_big = None;
        let Some((f, t)) = f.and_then(|f| mon.texture(ui.ctx(), f).map(|t| (f, t))) else { return };
        mon.shown_big = Some(f.n);
        let full = vec2(w, h) / ppp;
        if mon.fit {
            let a = ui.available_size().max(vec2(40.0, 30.0));
            let s = (a.x / full.x).min(a.y / full.y);
            let (r, _) = ui.allocate_exact_size(full * s, Sense::hover());
            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            egui::ScrollArea::both().id_salt("vga_video_scroll").show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(full, Sense::hover());
                // on whole screen pixels, so each VGA pixel is one screen pixel
                let min = pos2((r.min.x * ppp).round() / ppp, (r.min.y * ppp).round() / ppp);
                ui.painter().image(t.id(), Rect::from_min_size(min, full), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            });
        }
    });
    mon.big = open;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with an index of `n` frames of mode 0 (one every 16.8 ms from 32 ms) and their files (left half red, right half blue).
    fn frames_dir(tag: &str, n: u64) -> PathBuf {
        let d = std::env::temp_dir().join(format!("similera-vgamon-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        let row = format!("{}{}\n", "f00".repeat(320), "00f".repeat(320));
        let text = row.repeat(480);
        let mut idx = String::new();
        for k in 0..n { similera_core::fsx::write(boardsim::vga_file(&d, k), &text).unwrap(); idx.push_str(&format!("frame {k} {} 0\n", 32_000_000 + k * 16_800_000)); }
        similera_core::fsx::write(d.join(boardsim::VGA_INDEX), idx).unwrap();
        d
    }

    /// The index is read in whole lines (a live run may be writing the next), once after a run that is not live, every READ_MS during a live
    /// run; the views pick the newest frame at or before the cursor that their skip shows; Auto skips more at higher resolutions; the files of
    /// the oldest frames are removed beyond the disk budget.
    #[test]
    fn the_monitor_reads_the_index_and_picks_frames_by_skip() {
        let d = frames_dir("idx", 6);
        let full = similera_core::fsx::read_to_string(d.join(boardsim::VGA_INDEX)).unwrap();
        let cut = full.find("frame 3").unwrap() + 4;
        similera_core::fsx::write(d.join(boardsim::VGA_INDEX), &full[..cut]).unwrap();
        let mut m = Monitor::default();
        m.reset(Some(d.clone()));
        m.poll(true, false);
        assert!(m.frames.is_empty(), "a run that is not live is read when it has ended");
        m.poll(true, true);
        assert_eq!(m.frames.iter().map(|f| f.n).collect::<Vec<_>>(), vec![0, 1, 2]);
        similera_core::fsx::write(d.join(boardsim::VGA_INDEX), &full).unwrap();
        // the last read is "just now" (writing the file may take longer than READ_MS when the whole test suite runs in parallel)
        m.read_at = Some(web_time::Instant::now());
        m.poll(true, true);
        assert_eq!(m.frames.len(), 3, "read again only after READ_MS");
        m.read_at = None;
        m.poll(true, true);
        assert_eq!(m.frames.len(), 6);
        // frames at 32.0, 48.8, 65.6, 82.4, 99.2, 116.0 ms
        assert_eq!(m.pick(31_000_000, 1), None);
        assert_eq!(m.pick(70_000_000, 1).map(|f| f.n), Some(2));
        assert_eq!(m.pick(90_000_000, 2).map(|f| f.n), Some(2));
        assert_eq!(m.pick(200_000_000, 4).map(|f| f.n), Some(4));
        assert_eq!(m.small_skip(), 2);
        m.frames[5].mode = 2; assert_eq!(m.small_skip(), 4);
        m.frames[5].mode = 4; assert_eq!(m.small_skip(), 8);
        m.skip_small = 1; assert_eq!(m.small_skip(), 1);
        m.frames[5].mode = 0;
        // the disk budget: two 640x480 frames; the run has ended, so the last read removes the files of the four oldest
        let mut m2 = Monitor { keep_bytes: 2 * file_bytes(0), ..Default::default() };
        m2.reset(Some(d.clone()));
        m2.poll(false, false);
        assert_eq!((m2.frames.iter().map(|f| f.n).collect::<Vec<_>>(), m2.dropped), (vec![4, 5], 4));
        assert!(!boardsim::vga_file(&d, 3).fs_exists() && boardsim::vga_file(&d, 4).fs_exists());
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// One frame of the small monitor and the window in a headless egui context.
    fn frame(ctx: &egui::Context, mon: &mut Monitor, sim: &Sim, events: Vec<egui::Event>, t: f64) {
        let p = crate::theme::palette(true);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0))), events, time: Some(t), focused: true, ..Default::default() };
        let mut o = ctx.run_ui(raw, |ui| {
            ui.allocate_ui(vec2(214.0, 600.0), |ui| small(ui, &p, mon, sim));
            window(&ui.ctx().clone(), &p, mon, sim);
        });
        o.textures_delta.clear();
    }

    /// The small monitor shows the frame at the cursor (every 2nd: frame 2 when the cursor is after frame 3); a double-click on it opens the
    /// window, which shows every frame (frame 3); its texture is read from the file and decoded once; Hide Video closes the window.
    #[test]
    fn a_double_click_on_the_small_monitor_opens_the_full_video() {
        let d = frames_dir("click", 4);
        let mut mon = Monitor::default();
        mon.reset(Some(d.clone()));
        mon.poll(false, false);
        let mut sim = Sim::default();
        sim.cursor_ns = 90_000_000;
        let ctx = egui::Context::default();
        let mut t = 0.0;
        frame(&ctx, &mut mon, &sim, vec![], t);
        assert_eq!((mon.shown_small, mon.shown_big, mon.loads), (Some(2), None, 1));
        let at = ctx.data(|x| x.get_temp::<Rect>(egui::Id::new("vga_small"))).unwrap().center();
        let pb = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for ev in [vec![egui::Event::PointerMoved(at)], vec![pb(true)], vec![pb(false)], vec![pb(true)], vec![pb(false)], vec![egui::Event::PointerGone], vec![]] {
            t += 0.05;
            frame(&ctx, &mut mon, &sim, ev, t);
        }
        assert!(mon.big, "the double-click opens the window");
        assert_eq!((mon.shown_small, mon.shown_big, mon.loads), (Some(2), Some(3), 2));
        // the decoded picture: left half red, right half blue
        let (px, bad) = boardsim::vga_frame(&similera_core::fsx::read_to_string(boardsim::vga_file(&d, 3)).unwrap(), 640, 480);
        assert_eq!((bad, &px[0..3], &px[(640 * 240 + 639) * 3..(640 * 240 + 640) * 3]), (0, &[255u8, 0, 0][..], &[0u8, 0, 255][..]));
        let at = ctx.data(|x| x.get_temp::<Rect>(egui::Id::new("vga_show"))).unwrap().center();
        let pb = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for ev in [vec![egui::Event::PointerMoved(at)], vec![pb(true)], vec![pb(false)], vec![egui::Event::PointerGone], vec![]] {
            t += 0.4;
            frame(&ctx, &mut mon, &sim, ev, t);
        }
        assert!(!mon.big, "Hide Video closes it");
        assert_eq!(mon.shown_big, None);
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
}