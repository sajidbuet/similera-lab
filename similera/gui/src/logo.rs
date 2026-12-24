// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The SIMILERA emblem drawn natively (egui cannot play SVG or SMIL). The scene (src/logo_scene.rs) is generated from assets/logo/similera-emblem.svg by
// assets/logo/tools/gen_scene.py; the timeline below mirrors the animated SVG (assets/logo/tools/build_logo.py): colour changes only, the geometry never moves.
// The wordmark is a fixed bitmap (assets/similera-wordmark-canvas-*.png, same canvas as the full logo) under the emblem.
use crate::logo_scene::{El, SCENE};
use crate::theme::LogoPalette;
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Ui};

/// The one fixed address a click opens. Never built from user data.
pub const URL: &str = "https://sajidlab.org";
/// Length of one cycle in seconds (same as the animated SVG).
pub const T: f32 = 11.6;
// The full logo's canvas (SVG viewBox 108 -170 1650 724) and the emblem's offset inside it.
const VB: (f32, f32, f32, f32) = (108.0, -170.0, 1650.0, 724.0);
const EMB: (f32, f32) = (148.0, -130.0);

#[derive(Clone, Copy)]
struct Pal { navy: Color32, blue: Color32, surf: Color32, tile: Color32, alt: Color32, pulse: Color32, flash: Color32, sweep: Color32 }

fn hex(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }
/// The emblem's colours come from the active theme (`Palette::logo`, see theme.rs `logo_palette`): structure = the strong colour of the theme, blue = its accent,
/// surf = the ink on the structure and accent shapes, tile and alt = the subdued colours of the logic tiles and the alternate routes.
fn pal(l: &LogoPalette) -> Pal { Pal { navy: l.structure, blue: l.accent, surf: l.ink, tile: l.tile, alt: l.alt, pulse: l.pulse, flash: l.flash, sweep: l.sweep } }

fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Piecewise-linear colour keyframes with `base` at 0 and at T (as the SVG keyframes).
fn track(base: Color32, steps: &[(f32, Color32)], t: f32) -> Color32 {
    let mut prev = (0.0f32, base);
    for &(ts, c) in steps.iter().chain(std::iter::once(&(T, base))) {
        if t <= ts { let span = (ts - prev.0).max(1e-6); return mix(prev.1, c, ((t - prev.0) / span).clamp(0.0, 1.0)); }
        prev = (ts, c);
    }
    base
}

/// Fill of state card `i` (0, 1, 2): lit while active.
fn card(i: usize, p: &Pal, t: f32) -> Color32 {
    let (on, off, flash) = (p.blue, p.navy, p.flash);
    match i {
        0 => track(on, &[(2.85, on), (3.0, flash), (3.25, on), (3.4, on), (3.6, off), (5.55, off), (5.75, on), (8.6, on), (8.8, off), (9.85, off), (10.05, on)], t),
        1 => track(off, &[(3.75, off), (3.95, on), (4.3, on), (4.5, off)], t),
        _ => track(off, &[(4.65, off), (4.85, on), (5.2, on), (5.4, off), (8.95, off), (9.15, on), (9.5, on), (9.7, off)], t),
    }
}

/// Colour of an arrow group ("ar ar01", "ar ar12", "ar arb", "ar ars").
fn arrow(grp: &str, p: &Pal, t: f32) -> Color32 {
    let (n, b, a) = (p.navy, p.blue, p.alt);
    if grp.contains("ar01") { track(n, &[(3.3, n), (3.5, b), (4.15, b), (4.35, n)], t) }
    else if grp.contains("ar12") { track(n, &[(4.2, n), (4.4, b), (5.05, b), (5.25, n)], t) }
    else if grp.contains("arb") { track(n, &[(5.1, n), (5.3, b), (5.95, b), (6.15, n), (9.4, n), (9.6, b), (10.25, b), (10.45, n)], t) }
    else { track(a, &[(8.5, a), (8.7, b), (9.35, b), (9.55, a)], t) }
}

/// Pulse windows [start, end] in seconds per pulse path.
fn pulse_window(cls: &str) -> Option<(f32, f32)> {
    if cls.contains("pl-in") { Some((0.35, 1.0)) } else if cls.contains("pl-ch") { Some((1.0, 1.9)) }
    else if cls.contains("pl-rt") { Some((1.9, 2.95)) } else if cls.contains("pl-alt") { Some((7.95, 8.5)) } else { None }
}

fn sub_polyline(pts: &[Pos2], a: f32, b: f32) -> Vec<Pos2> {
    // portion of a polyline between fractions a and b (0..1) of its length
    let mut len = vec![0.0f32];
    for w in pts.windows(2) { len.push(len.last().unwrap() + (w[1] - w[0]).length()); }
    let total = *len.last().unwrap();
    if total <= 0.0 { return vec![]; }
    let (sa, sb) = (a * total, b * total);
    let at = |s: f32| -> Pos2 {
        for i in 1..len.len() { if s <= len[i] { let f = (s - len[i - 1]) / (len[i] - len[i - 1]).max(1e-6); return pts[i - 1] + (pts[i] - pts[i - 1]) * f; } }
        *pts.last().unwrap()
    };
    let mut out = vec![at(sa)];
    for i in 1..len.len() { if len[i] > sa && len[i] < sb { out.push(pts[i]); } }
    out.push(at(sb));
    out
}

/// Paints the emblem into `rect` (the full logo canvas) at animation time `t` (0 = the resting opening frame).
pub fn paint_emblem(painter: &egui::Painter, rect: Rect, lp: &LogoPalette, bg: Color32, t: f32) {
    let p = pal(lp);
    let k = rect.width() / VB.2;
    let map = |q: [f32; 2]| -> Pos2 { pos2(rect.left() + (q[0] + EMB.0 - VB.0) * k, rect.top() + (q[1] + EMB.1 - VB.1) * k) };
    let sw = |w: f32| Stroke::new((w * k).max(0.6), Color32::WHITE);
    let faint = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 140);
    let sweep = p.sweep;
    for e in SCENE.iter() {
        let cl: Vec<&str> = e.cls.split_whitespace().collect();
        let has = |x: &str| cl.contains(&x);
        let pts: Vec<Pos2> = e.pts.iter().map(|&q| map(q)).collect();
        match e.kind {
            0 => {
                let r = Rect::from_two_pos(pts[0], pts[1]);
                let rad = (e.e0 * k).round() as u8;
                if has("tile") {
                    let (rr, cc) = tile_rc(e.cls);
                    let t0 = 6.3 + 0.13 * (rr + cc) as f32;
                    painter.rect_filled(r, rad, track(p.tile, &[(t0, p.tile), (t0 + 0.2, sweep), (t0 + 0.55, p.tile)], t));
                } else if has("stb") {
                    let i = if e.grp.contains("st0") { 0 } else if e.grp.contains("st1") { 1 } else { 2 };
                    painter.rect_filled(r, rad, card(i, &p, t));
                } else if has("sw") {
                    let s = track(p.surf, &[(7.5, p.surf), (7.7, p.blue), (8.2, p.blue), (8.5, p.surf), (10.7, p.surf), (10.85, p.blue), (11.2, p.surf)], t);
                    let fill = if has("sw-a") || has("sw-c") { s } else { p.surf };
                    painter.rect(r, rad, fill, Stroke::new(3.0 * k, p.navy), egui::StrokeKind::Inside);
                } else if has("inset") {
                    painter.rect_filled(r, 0, p.blue);
                } else if has("term-or") {
                    painter.rect_filled(r, 0, track(p.navy, &[(0.9, p.navy), (1.05, p.blue), (1.6, p.blue), (1.8, p.navy)], t));
                } else {
                    painter.rect_filled(r, rad, p.navy); // gate cards, terminals, trace end squares
                }
            }
            1 => {
                let fill = if has("fold") { p.blue } else if has("ah") { arrow(e.grp, &p, t) } else if has("rt-head") { p.blue } else { p.navy };
                painter.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
            }
            _ => {
                let closed = e.kind == 3;
                if let Some((t0, t1)) = pulse_window(e.cls) {
                    if has("pl") && t > t0 && t < t1 {
                        let u = -0.12 + (1.0 - (-0.12)) * ((t - t0) / (t1 - t0)); // head of the dash, in path fractions
                        let seg = sub_polyline(&pts, u.max(0.0), (u + 0.12).min(1.0));
                        if seg.len() >= 2 {
                            let (w, c) = if has("pl-ch") { (22.0, p.blue) } else if has("pl-in") { (6.0, p.blue) } else { (6.0, p.pulse) };
                            painter.add(Shape::line(seg, Stroke::new(w * k, c)));
                        }
                    }
                    continue;
                }
                let (w, col): (f32, Color32) = if has("hole") { (22.0, bg) }
                    else if has("gs") { (6.0, if e.grp.contains("g-or") { track(p.surf, &[(0.2, p.surf), (0.45, p.blue), (0.95, p.blue), (1.2, p.surf)], t) } else { p.surf }) }
                    else if has("gl") { (7.0, p.surf) }
                    else if has("tr2") { (5.0, p.navy) }
                    else if has("tr") { (6.0, p.navy) }
                    else if has("tdash") { (5.0, p.blue) }
                    else if has("tdash2") { (5.0, p.navy) }
                    else if has("mesh") { (3.0, faint(p.navy)) }
                    else if has("stub") { (5.0, faint(p.navy)) }
                    else if has("alt1") { (6.0, track(p.alt, &[(7.75, p.alt), (8.0, p.blue), (10.75, p.blue), (11.0, p.alt)], t)) }
                    else if has("alt") { (6.0, p.alt) }
                    else if has("rt-mid") { (8.0, track(p.blue, &[(7.65, p.blue), (7.9, p.alt), (10.75, p.alt), (11.0, p.blue)], t)) }
                    else if has("rt") { (8.0, p.blue) }
                    else if has("al") { (7.0, arrow(e.grp, &p, t)) }
                    else { (5.0, p.navy) };
                let stroke = Stroke::new(w * k, col);
                if has("tdash") { painter.extend(Shape::dashed_line(&pts, stroke, 14.0 * k, 9.0 * k)); }
                else if has("al") && e.grp.contains("ars") { painter.extend(Shape::dashed_line(&pts, stroke, 11.0 * k, 8.0 * k)); }
                else if closed { painter.add(Shape::closed_line(pts, stroke)); }
                else { painter.add(Shape::line(pts, stroke)); }
            }
        }
    }
    let _ = sw;
}

fn tile_rc(cls: &str) -> (usize, usize) {
    // class string "tile t-R-C"
    let mut it = cls.split_whitespace().filter_map(|c| c.strip_prefix("t-"));
    if let Some(s) = it.next() { let mut p = s.split('-'); return (p.next().and_then(|x| x.parse().ok()).unwrap_or(0), p.next().and_then(|x| x.parse().ok()).unwrap_or(0)); }
    (0, 0)
}

/// Animation state shared by every logo on screen (Welcome page and About box).
#[derive(Default)]
pub struct LogoAnim { pub t: Option<f32>, last_pass: u64, pub reduced_motion: bool, was_hovered: bool, started: Option<web_time::Instant>, freeze: Option<f32>, last_tick: Option<web_time::Instant>, nodraw: bool, frame_ms: u64, rate: f32, log_at: Option<(web_time::Instant, f32, f32)> }

impl LogoAnim {
    pub fn new() -> Self { // test hooks: SIMILERA_LOGO_T=<seconds> freezes the animation at that time (screenshots); SIMILERA_LOGO_LOG=<file> appends the wall-clock length of each cycle
        LogoAnim { t: None, last_pass: 0, reduced_motion: os_reduced_motion(), was_hovered: false, started: None, last_tick: None, rate: 1.0, log_at: None, nodraw: std::env::var_os("SIMILERA_LOGO_NODRAW").is_some(), frame_ms: std::env::var("SIMILERA_LOGO_FRAME_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(67u64).clamp(16, 200), freeze: std::env::var("SIMILERA_LOGO_T").ok().and_then(|v| v.parse().ok()) } }
    pub fn start(&mut self) { if !self.reduced_motion { self.t = Some(0.0); self.started = Some(web_time::Instant::now()); } }
}

/// Draws the logo (fixed wordmark bitmap plus the native emblem) at `height` points and handles hover and click.
/// `looping` (Welcome page): the animation runs continuously and wraps at the end of each cycle; hovering runs it at exactly twice the speed (eased over
/// about 180 ms, no restart); a click restarts the cycle and opens URL. Not looping (About box): the pointer entering the logo starts one cycle, which runs to its end.
/// Repaints are requested only while a cycle runs, at most every `frame_ms` (default 67 ms = 15 fps), and not while the window is minimised; when the logo is not drawn
/// (another tab is in front) nothing is requested, so the animation pauses by itself. `animate` off shows the still logo.
pub fn show(ui: &mut Ui, anim: &mut LogoAnim, wordmark: [&TextureHandle; 2], lp: &LogoPalette, bg: Color32, height: f32, animate: bool, looping: bool) {
    let size = vec2(height * VB.2 / VB.3, height);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("sajidlab.org");
    crate::a11y::name(&resp, "SIMILERA logo: opens sajidlab.org", true);
    let ctx = ui.ctx().clone();
    let live = animate && !anim.reduced_motion;
    let hov = resp.hovered();
    if live && !looping && hov && !anim.was_hovered && anim.t.is_none() { anim.start(); }
    anim.was_hovered = hov;
    if resp.clicked() {
        if live { anim.start(); }
        open_url();
    }
    if live && looping && anim.t.is_none() { anim.start(); }
    if !live { anim.t = None; anim.last_tick = None; }
    if let Some(t) = anim.t {
        let pass = ctx.cumulative_pass_nr();
        if pass != anim.last_pass { // advance once per frame even when two logos are on screen
            anim.last_pass = pass;
            let now = web_time::Instant::now();
            let dt = anim.last_tick.map_or(0.0, |l| (now - l).as_secs_f32()).min(0.1);
            anim.last_tick = Some(now);
            // hover: the playback rate eases to exactly 2x (and back to 1x on leave) over about 180 ms; the phase is the integral of the rate,
            // so there is no jump when the speed changes
            let target = if hov { 2.0 } else { 1.0 };
            let step = dt / 0.18;
            anim.rate = if (target - anim.rate).abs() <= step { target } else if target > anim.rate { anim.rate + step } else { anim.rate - step };
            let nt = t + dt * anim.rate;
            if let Ok(f) = std::env::var("SIMILERA_LOGO_LOG") { // measurement hook: phase advance per wall-clock second
                let (t0, p0, _) = anim.log_at.unwrap_or((now, t, 0.0));
                let adv = if nt >= p0 { nt - p0 } else { nt + T - p0 };
                if (now - t0).as_secs_f32() >= 1.0 {
                    use std::io::Write;
                    if let Ok(mut fh) = similera_core::fsx::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(fh, "phase advance {:.3} s per wall-clock second, rate {:.2}, hovered {}, pointer {:?}, logo {:?}", adv / (now - t0).as_secs_f32(), anim.rate, hov, ctx.pointer_latest_pos().map(|q| (q.x as i32, q.y as i32)), (rect.min.x as i32, rect.min.y as i32, rect.max.x as i32, rect.max.y as i32)); }
                    anim.log_at = Some((now, nt, 0.0));
                } else if anim.log_at.is_none() { anim.log_at = Some((t0, p0, 0.0)); }
            }
            anim.t = if nt < T { Some(nt) } else if looping { Some(nt - T) } else { None };
            if anim.t.is_none() {
                anim.last_tick = None;
                if let (Some(s), Ok(f)) = (anim.started, std::env::var("SIMILERA_LOGO_LOG")) { use std::io::Write; if let Ok(mut fh) = similera_core::fsx::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(fh, "cycle {:.2} s", s.elapsed().as_secs_f32()); } }
            }
        }
        let minimised = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if anim.t.is_some() {
            // minimised: poll twice a second only, so the loop resumes by itself when the window is restored (the flag updates only when a frame runs)
            ctx.request_repaint_after(std::time::Duration::from_millis(if minimised { 500 } else { anim.frame_ms }));
        }
    }
    let painter = ui.painter_at(rect);
    paint_wordmark(&painter, wordmark, rect, lp);
    if !anim.nodraw { paint_emblem(&painter, rect, lp, bg, anim.freeze.unwrap_or(anim.t.unwrap_or(0.0))); } // SIMILERA_LOGO_NODRAW: profiling switch
}

/// The wordmark as two white masks (structure, accent; assets/make-logo-masks.py), each tinted with the theme's colour.
pub fn paint_wordmark(painter: &egui::Painter, masks: [&TextureHandle; 2], rect: Rect, lp: &LogoPalette) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(masks[0].id(), rect, uv, lp.structure);
    painter.image(masks[1].id(), rect, uv, lp.accent);
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    #[link(name = "shell32")]
    extern "system" { pub fn ShellExecuteW(hwnd: *mut c_void, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize; }
    #[link(name = "user32")]
    extern "system" { pub fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, winini: u32) -> i32; }
}

/// Opens the fixed URL in the default browser (ShellExecuteW "open"); nothing but the constant URL is ever passed.
pub fn open_url() {
    // SIMILERA Web (EW-4): a new browser tab
    if crate::web::open_tab(URL) { return; }
    #[cfg(windows)]
    {
        let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let (op, url) = (w("open"), w(URL));
        unsafe { win::ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), 1); }
    }
}

/// True when Windows has "show animations" switched off (SPI_GETCLIENTAREAANIMATION).
fn os_reduced_motion() -> bool {
    #[cfg(windows)]
    {
        let mut on: i32 = 1;
        let ok = unsafe { win::SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut std::ffi::c_void, 0) };
        return ok != 0 && on == 0;
    }
    #[allow(unreachable_code)]
    false
}

#[allow(dead_code)]
fn _use(_: &El) {}

/// Profiling guard (SIMILERA_PROF=<file>): appends the mean time of the application's ui() call every 60 frames.
pub struct Prof { t0: web_time::Instant }
static PROF_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PROF_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
impl Prof { pub fn new() -> Self { Prof { t0: web_time::Instant::now() } } }
impl Drop for Prof {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        let ns = self.t0.elapsed().as_nanos() as u64;
        let s = PROF_NS.fetch_add(ns, Relaxed) + ns; let n = PROF_N.fetch_add(1, Relaxed) + 1;
        if n % 60 == 0 { if let Ok(f) = std::env::var("SIMILERA_PROF") { use std::io::Write; if let Ok(mut fh) = similera_core::fsx::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(fh, "ui() mean {:.2} ms over {} frames", s as f64 / n as f64 / 1e6, n); } } }
    }
}
