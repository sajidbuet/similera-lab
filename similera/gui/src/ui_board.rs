// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board pane (GS-20 slice a, report 55 slice A2): the board drawn with egui painter primitives from the layout table `layout.json`
// (`similera_core::boardlayout`), with a tooltip per part (label, pin, I/O standard, direction from `board.json`).
//
// The drawing is a port of `docs/research/measurements/v2-board/board-art/board_art.py` (same shapes, same colours): own art, drawn by eye from the
// author's photo of the author's board, no vendor image, no trademark text (`boards/nexys_a7_100/layout-provenance.md`). The board's name is shown
// only as plain text in the pane's title line ("Nexys A7-100T (Digilent)", `BoardPack::display_name`).
//
// Two layers: the static layer (board, chips, connectors, silk; about 1,100 shapes) is built once per size, zoom, pan, scale and theme and kept as
// a list of shapes; the dynamic layer (switch knobs, LEDs, digits, button caps, hover outline, stamp) is built every frame. Text smaller than
// MIN_TEXT_PX screen pixels is not drawn. The pane never talks to a board: it shows idle parts, or demo values with a stamp that says so.
//
// Cross-probe with Pin Assignment (GS-20 slice b, "GS-20b", report 55 slice A3): both panes share one `Probe`. A click on a port-bit row in Pin
// Assignment selects the bit; this pane finds its part through the project's constraints file (port bit -> PACKAGE_PIN -> `board.json` resource,
// by pin: `boardsim::map`) and outlines it. A click on a part here selects the port bit on that part (Pin Assignment marks and scrolls to its row),
// or says "not connected" when no port bit of the top module is on it.
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use crate::icons::Icon;
use crate::theme::Palette;
use eframe::egui::{self, epaint::TextShape, pos2, vec2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui};
use similera_core::board::BoardPack;
use similera_core::boardlayout::{Layout, Shape as LShape};
use similera_core::boardsim::{self, BoardMap, BoardRun, Replay, SimSpec, Timeline};
use similera_core::bundle::Tools;
use similera_core::messages::Msg;
use similera_core::project::Project;
use similera_core::value4::Bit4;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use web_time::Instant;

/// Margin around the board in board units (connectors overhang the edge). Polish 2026-12-07: 150 -> 30, so the board fills the pane; the stamp
/// ("Simulation, not the board") is no longer drawn: the pane's title, Board Simulation, says it (`BoardState::stamp` still marks a simulated picture).
const PAD: f32 = 30.0;
/// Text smaller than this many screen pixels is not drawn (the reference designators at 100 %).
pub const MIN_TEXT_PX: f32 = 6.0;

type C = Color32;
const fn rgb(r: u8, g: u8, b: u8) -> C { C::from_rgb(r, g, b) }
fn rgba(r: u8, g: u8, b: u8, a: u8) -> C { C::from_rgba_unmultiplied(r, g, b, a) }
const PCB: C = rgb(26, 74, 44);
const PCB_EDGE: C = rgb(16, 48, 28);
const POUR: C = rgb(32, 86, 52);
const TRACE: C = rgb(34, 92, 55);
const SILK: C = rgb(240, 242, 238);
const SILK_DIM: C = rgb(200, 214, 204);
const GOLD: C = rgb(212, 176, 96);
const GOLD_D: C = rgb(120, 96, 50);
const BLK: C = rgb(28, 28, 30);
const BLK_HI: C = rgb(58, 58, 62);
const BLK_LO: C = rgb(12, 12, 14);
const BLK_MID: C = rgb(42, 42, 45);
const MET: C = rgb(182, 184, 188);
const MET_D: C = rgb(120, 122, 128);
const MET_L: C = rgb(210, 212, 216);
const CAP_C: C = rgb(196, 172, 128);
const RES_C: C = rgb(24, 24, 26);
const END_C: C = rgb(200, 200, 196);
const LED_GREEN: C = rgb(80, 255, 120);
const LED_ORANGE: C = rgb(255, 150, 40);
/// A black board (Tang Nano): the board, its edge and its copper lines; chips on it have a lighter edge.
const BPCB: C = rgb(27, 29, 36);
const BPCB_EDGE: C = rgb(62, 66, 78);
const BTRACE: C = rgb(40, 43, 53);
const CHIP_EDGE: C = rgb(74, 75, 82);
const PLASTIC_W: C = rgb(232, 231, 224);
const SEG_ON: C = rgb(255, 60, 44);
const SEG_OFF: C = rgb(104, 104, 101);
const SEG_FACE: C = rgb(48, 48, 50);
const SEG_FRAME: C = rgb(176, 176, 172);
const HOLE_IN: C = rgb(20, 30, 22);
fn shadow() -> C { rgba(0, 0, 0, 85) }

/// What the dynamic layer shows. Idle (all off) by default; GS-21 fills it from a simulation, the demo hook from fixed values.
#[derive(Clone, Debug, Default, PartialEq)]
/// Everything is keyed by resource id and read from the drawing's shape kinds and the order of a shape's resources, never from the ids'
/// spelling (report 61 L1, L2), so another board's pack draws without code changes.
pub struct BoardState {
    /// inputs away from their idle level: switches up, buttons held down
    pub on: BTreeSet<String>,
    /// LEDs lit
    pub lit: BTreeSet<String>,
    /// segments lit per digit, keyed by the digit's enable (the last of its resources); bit 0..6 = a..g, bit 7 = dp
    pub digits: BTreeMap<String, u8>,
    /// colour of each RGB LED, keyed by its first resource (absent = off)
    pub rgb: BTreeMap<String, C>,
    /// a stamp above the board, e.g. "Simulation, not the board"; empty = none
    pub stamp: String,
    /// LEDs whose simulated value is X, and Z (GS-21: drawn in the waveform's X and Z colours, `xz_col`)
    pub led_x: BTreeSet<String>,
    pub led_z: BTreeSet<String>,
    pub xz_col: [C; 2],
    /// serial lines (GS-21u) that are low at the cursor: a start bit or a 0 data bit; a UART line idles high
    pub low: Vec<String>,
    /// the level dot of each Pmod pin with a design port bit (report 63 section 3.2), by resource
    pub pins: BTreeMap<String, PinShow>,
}

/// What a Pmod pin's dot shows (report 63 section 3.2): a level (1 green, 0 dark grey, X and Z in the waveform's colours), or a hollow ring
/// for a port the run did not record (with the reason, for the tooltip).
#[derive(Clone, Debug, PartialEq)]
pub enum PinShow { Lvl(Bit4), Unrecorded(String) }

/// The port bit on a Pmod pin that gets a dot and a click: a design port bit on a pin of a `pmod` part that no bound part drives (report 63).
pub fn pmod_dot<'a>(m: &'a BoardMap, res: &str) -> Option<&'a boardsim::MapBit> {
    boardsim::parts::pmod_pin(m, res)?;
    if boardsim::parts::driver_of(m, res).is_some() { return None; }
    m.by_res(res)
}
/// Why a port bit is not in the run's VCD, in words.
fn unrecorded_why(m: &BoardMap, b: &boardsim::MapBit) -> String {
    if m.clock.as_deref() == Some(b.port.as_str()) { "the board clock: not recorded in the run (it would fill the record)".into() }
    else { format!("not recorded in this run: the port {} is left out of the VCD", b.port) }
}

/// The stamp of simulated values (GS-21 acceptance 5).
pub const SIM_STAMP: &str = "Simulation, not the board";

impl BoardState {
    /// The values of the art prototype's preview, for screenshots: they come from no simulation and the stamp says so. Switches and LEDs
    /// take one pattern in drawing order, the digits show a date, the pressed button is the centre of the arrow keys (else the first button).
    pub fn demo(layout: &Layout, pack: &BoardPack) -> BoardState {
        const PATTERN: u32 = 0b1011_0010_1100_0101;
        let mut v = BoardState { stamp: "Demo values: no simulation, not the board".into(), ..Default::default() };
        let of = |kind: &'static str| layout.shapes.iter().filter(move |s| s.kind == kind && !s.is_hidden()).filter_map(|s| s.res.first().map(|r| (s, r.clone())));
        for (i, (_, r)) in of("switch").enumerate() { if PATTERN >> (i % 16) & 1 == 1 { v.on.insert(r); } }
        for (i, (_, r)) in of("led").enumerate() { if PATTERN >> (i % 16) & 1 == 1 { v.lit.insert(r); } }
        for ((s, _), ch) in of("digit").zip("20261225".chars().cycle()) { if let Some(an) = s.res.last() { v.digits.insert(an.clone(), digit_mask(ch)); } }
        for ((_, r), c) in of("rgbled").zip([rgb(60, 200, 255), rgb(200, 60, 255)].into_iter().cycle()) { v.rgb.insert(r, c); }
        let centre = pack.parts.iter().filter(|d| d.model == "arrow-keys").find_map(|d| d.roles.get("centre")).and_then(|r| r.list().first().map(|s| s.to_string()));
        if let Some(btn) = centre.or_else(|| of("button").find(|(s, _)| !b(s, "static")).map(|(_, r)| r)) { v.on.insert(btn); }
        v
    }
    /// LEDs lit as bits in drawing order (bit i = the i-th LED shape), for the state line.
    pub fn led_bits(&self, layout: &Layout) -> u64 {
        layout.shapes.iter().filter(|s| s.kind == "led" && !s.is_hidden()).filter_map(|s| s.res.first()).enumerate().take(64).fold(0, |m, (i, r)| if self.lit.contains(r) { m | 1 << i } else { m })
    }
    /// Nothing lit (the power switch is off); switches and buttons keep their place.
    pub fn dark(&mut self) { self.lit.clear(); self.led_x.clear(); self.led_z.clear(); self.digits.clear(); self.rgb.clear(); self.low.clear(); self.pins.clear(); }
}

/// The parts a click moves on the drawing (polish 2026-12-07): the push buttons (with CPU RESET and PROG), the slide switches and the power switch.
/// Each is animated (a button goes down while the pointer holds it, a lever slides), whether or not a port of the design is on it.
#[derive(Default)]
pub struct Touch {
    /// the part the pointer holds down (its key, `touch_key`)
    pub held: Option<String>,
    /// animated position of each part, 0 = up / off to 1 = pressed / on, moving to its target
    pub pos: std::collections::HashMap<String, f32>,
    /// the power switch is off: the drawing shows the board dark (the simulated design is not changed)
    pub power_off: bool,
    /// levers of slide switches no port is on that are up (resource ids), flipped by clicks
    pub loose_sw: BTreeSet<String>,
}

/// Seconds a button takes to go down or up, and a lever to slide across.
const PRESS_S: f32 = 0.07;
const SLIDE_S: f32 = 0.14;

/// The key of a part a click can move (`Touch`): its resource id, "prog" for the PROG button, "power" for the power switch.
pub fn touch_key(s: &LShape) -> Option<String> {
    match s.kind.as_str() {
        "power_switch" => Some("power".into()),
        "button" if b(s, "static") => Some(s.label.to_lowercase()),
        "button" | "switch" => s.res.first().cloned(),
        _ => None,
    }
}

/// The box of a shape that is placed by its centre and has a size of its own (the LEDs and buttons of a small board).
fn centred(s: &LShape) -> (f32, f32, f32, f32) { (s.x - s.w / 2.0, s.y - s.h / 2.0, s.w, s.h) }
/// The colour of a lit LED (`"color"` of the shape; green when it is not given).
fn led_col(s: &LShape) -> C { if st(s, "color") == "orange" { LED_ORANGE } else { LED_GREEN } }

/// Where a part a click can move is, in board units (x, y, w, h).
pub fn touch_box(s: &LShape) -> Option<(f32, f32, f32, f32)> {
    touch_key(s)?;
    let r = s.r.unwrap_or(0.0);
    Some(if s.kind == "button" && s.w > 0.0 { centred(s) } else if s.kind == "button" { (s.x - r, s.y - r, 2.0 * r, 2.0 * r) } else { (s.x, s.y, s.w, s.h) })
}

impl Touch {
    /// Position of a part (0 when it was never drawn).
    pub fn at(&self, key: &str) -> f32 { self.pos.get(key).copied().unwrap_or(0.0) }
    /// Moves every part towards where it should be (held or pressed in the run, lever up, power on); `dt` in seconds. A part seen for the first
    /// time starts where it should be. Returns true while something still moves.
    pub fn animate(&mut self, layout: &Layout, v: &BoardState, dt: f32) -> bool {
        let mut moving = false;
        for s in &layout.shapes {
            let Some(k) = touch_key(s) else { continue };
            let (target, secs) = match s.kind.as_str() {
                "power_switch" => (!self.power_off, SLIDE_S),
                "switch" => (v.on.contains(&k) || self.loose_sw.contains(&k), SLIDE_S),
                _ => (self.held.as_deref() == Some(k.as_str()) || v.on.contains(&k), PRESS_S),
            };
            let t = if target { 1.0 } else { 0.0 };
            let p = self.pos.entry(k).or_insert(t);
            let step = (dt / secs).max(0.0);
            *p = if *p < t { (*p + step).min(t) } else { (*p - step).max(t) };
            if *p != t { moving = true; }
        }
        moving
    }
}

/// Smooth start and stop of an animation (0..1 to 0..1).
fn ease(a: f32) -> f32 { let a = a.clamp(0.0, 1.0); a * a * (3.0 - 2.0 * a) }

/// Seven-segment mask of a character (bit 0..6 = a..g).
pub fn digit_mask(ch: char) -> u8 {
    let s = match ch { '0' => "abcdef", '1' => "bc", '2' => "abged", '3' => "abgcd", '4' => "fgbc", '5' => "afgcd", '6' => "afgedc", '7' => "abc", '8' => "abcdefg", '9' => "abcdfg", '-' => "g", _ => "" };
    s.bytes().fold(0, |m, c| m | 1 << (c - b'a'))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// shapes in the cached static layer, text shapes among them, text hidden as too small
    pub static_shapes: usize,
    pub static_text: usize,
    pub hidden_text: usize,
    /// shapes added in the last frame by the dynamic layer
    pub dynamic_shapes: usize,
    /// time to build the static layer the last time it was built, microseconds; times it was built
    pub build_us: u128,
    pub builds: u32,
    /// time spent in the pane's code in the last frame (static layer copied plus the dynamic layer), microseconds
    pub frame_us: u128,
}

/// The static layer for one scale, scale factor and theme; drawn at `origin`. A pan only moves the shapes (no rebuild).
struct Cache { key: (i32, i32, u32, bool), origin: Pos2, shapes: Vec<Shape> }

/// GS-20b: the selection shared by the Board pane and Pin Assignment (both read and write it; it lives in the Board pane's state).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    /// the selected port bit (`led[0]`): set by a click on its row in Pin Assignment, or on its part on the board
    pub bit: Option<String>,
    /// the resource clicked on the board (`led5`); `None` when the selection came from a row
    pub res: Option<String>,
    /// the selection came from the board: Pin Assignment scrolls its row into view once and clears this
    pub scroll: bool,
    /// one line about a click on the board, shown in both panes ("LD0 (pin H17): port bit led[0]", "LD5 (pin V17): not connected ...")
    pub text: String,
    /// Pin Assignment has changes not written to the constraints file (set by Pin Assignment; the board follows the file)
    pub pins_dirty: bool,
}

impl Probe {
    /// A click on a port-bit row (Pin Assignment).
    pub fn select_bit(&mut self, bit: &str) { *self = Probe { bit: Some(bit.to_string()), pins_dirty: self.pins_dirty, ..Default::default() }; }
    /// Is `bit` the selected port bit (its row is marked)?
    pub fn is_selected(&self, bit: &str) -> bool { self.bit.as_deref() == Some(bit) }
}

/// The map of the project on the board, rebuilt when the project's sources, constraints, top or part change.
pub fn map_key(proj: &Project) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&proj.dir, &proj.top, &proj.part).hash(&mut h);
    for d in &proj.docs { (&d.name, &d.text).hash(&mut h); }
    h.finish()
}

/// The resource to select for a click on shape `s`: the first of its resources that a port bit is on (a digit's enable before its segments),
/// else its first resource.
pub fn click_res(s: &LShape, map: Option<&BoardMap>) -> Option<String> {
    let mut ids: Vec<&String> = s.res.iter().collect();
    if s.kind == "digit" { ids.rotate_right(1); }
    ids.iter().find(|r| map.map_or(false, |m| m.by_res(r).is_some())).or(ids.first()).map(|r| r.to_string())
}

// ------------------------------------------------------------------------------------------------------------------------------- replay (B3)
/// Is a resource active high? From the board pack (`board.json` `active`; report 61 L3: board data, not the drawing). The Nexys A7 values
/// were confirmed by the author on 2026-12-06 (report 55 D3).
fn active_high(m: &BoardMap, id: &str) -> bool { !m.active_low.contains(id) }

/// A PWM duty cycle (the LED's light, linear) as a screen channel value: sRGB encoding, so 25 % looks about as bright as the LED does [I].
pub fn duty_to_screen(d: f64) -> u8 {
    let d = d.clamp(0.0, 1.0);
    let s = if d <= 0.003_130_8 { 12.92 * d } else { 1.055 * d.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// The outputs of a finished run at simulated time `t_ns`, as the picture shows them (GS-21 slice a, report 55 section 3): LEDs lit when their
/// port bit is at the active level (X and Z in the waveform's colours), RGB LEDs mixed from their three bits (a pulsing bit at its duty cycle,
/// `Replay::pwm_duty`, in a window of at most `window_ns`), seven-segment digits by the
/// persistence model (`Replay::segment_lit`: a segment is lit if it is on for more than `threshold` of the time its digit is enabled, in a
/// window of two scan periods that ends at the cursor, at most `window_ns`). Inputs are not set here (they come from the timeline). The
/// stamp field says "Simulation, not the board" (kept for the state line; no longer drawn since 2026-12-07: the tab says "Board Simulation").
pub fn picture(r: &Replay, layout: &Layout, t_ns: u64, window_ns: u64, threshold: f64, p: &Palette) -> BoardState {
    let mut v = BoardState { stamp: SIM_STAMP.into(), xz_col: [p.wave.x_stroke, p.wave.z_line], ..Default::default() };
    for s in layout.shapes.iter().filter(|s| !s.is_hidden()) {
        match s.kind.as_str() {
            "led" => {
                let Some(id) = s.res.first() else { continue };
                match r.res_at(id, t_ns) {
                    Some(Bit4::H) if active_high(&r.map, id) => { v.lit.insert(id.clone()); }
                    Some(Bit4::L) if !active_high(&r.map, id) => { v.lit.insert(id.clone()); }
                    Some(Bit4::X) => { v.led_x.insert(id.clone()); }
                    Some(Bit4::Z) => { v.led_z.insert(id.clone()); }
                    _ => {}
                }
            }
            "rgbled" => {
                // resources in the order red, green, blue; a pulsing channel at its duty cycle (Q7, author 2026-12-09: time-averaged, as the
                // eye sees PWM), a steady one at its level
                let Some(key) = s.res.first() else { continue };
                let ch = |i: usize| -> u8 {
                    let Some(id) = s.res.get(i) else { return 0 };
                    let Some(b) = r.map.by_res(id) else { return 0 };
                    let l = active_high(&r.map, id);
                    match r.pwm_duty(b, l, t_ns, window_ns) {
                        Some(d) => duty_to_screen(d),
                        None => match r.bit_at(b, t_ns) { Bit4::H if l => 255, Bit4::L if !l => 255, _ => 0 },
                    }
                };
                let c = rgb(ch(0), ch(1), ch(2));
                if c != C::BLACK { v.rgb.insert(key.clone(), c); }
            }
            "digit" => {
                // resources in the order a..g, dp, then the digit's enable (`boardlayout` checks there are nine)
                let Some((an_id, segs)) = s.res.split_last() else { continue };
                let Some(an) = r.map.by_res(an_id) else { continue };
                let mut lit = 0u8;
                for (bitno, id) in segs.iter().enumerate().take(8) {
                    let Some(seg) = r.map.by_res(id) else { continue };
                    if r.segment_lit(seg, active_high(&r.map, id), an, active_high(&r.map, an_id), t_ns, window_ns, threshold) { lit |= 1 << bitno; }
                }
                if lit != 0 { v.digits.insert(an_id.clone(), lit); }
            }
            "pin" => {
                let Some(id) = s.res.first() else { continue };
                if boardsim::parts::claims(&r.map, id).any(|(_, k, _)| k.name == "uart") && r.res_at(id, t_ns) == Some(Bit4::L) { v.low.push(id.clone()); }
                // report 63: the level of a Pmod pin's port bit (inputs too: the run recorded what the generator or the timeline drove)
                if let Some(b) = pmod_dot(&r.map, id) { v.pins.insert(id.clone(), if r.has(b) { PinShow::Lvl(r.bit_at(b, t_ns)) } else { PinShow::Unrecorded(unrecorded_why(&r.map, b)) }); }
            }
            _ => {}
        }
    }
    v
}

/// The inputs at `t_ns` from the stimulus timeline: the inputs away from their idle level (a switch drawn up, a button drawn pressed).
pub fn inputs_at(tl: &Timeline, m: &BoardMap, t_ns: u64, v: &mut BoardState) {
    v.on.clear();
    for b in m.inputs() {
        if m.clock.as_deref() == Some(b.bit.as_str()) { continue; }
        let idle = boardsim::idle_level(m, &b.res);
        if tl.level_at(&b.bit, t_ns, idle) != idle { v.on.insert(b.res.clone()); }
    }
}

/// The Pmod inputs at `t_ns` from the timeline and its generators, for the pins the run does not show (before a run): 1 or 0 (report 63 3.2).
pub fn pmod_inputs_at(tl: &Timeline, m: &BoardMap, t_ns: u64, v: &mut BoardState) {
    for b in m.inputs() {
        if m.clock.as_deref() == Some(b.bit.as_str()) || pmod_dot(m, &b.res).is_none() { continue; }
        let lvl = tl.level_with_gen(m, &b.bit, t_ns, boardsim::idle_level(m, &b.res));
        v.pins.entry(b.res.clone()).or_insert(PinShow::Lvl(if lvl { Bit4::H } else { Bit4::L }));
    }
}

/// Simulated time as text: ns, µs, ms or s with up to three decimals.
pub fn fmt_ns(t: u64) -> String {
    let (v, u) = if t >= 1_000_000_000 { (t as f64 / 1e9, "s") } else if t >= 1_000_000 { (t as f64 / 1e6, "ms") } else if t >= 1_000 { (t as f64 / 1e3, "us") } else { (t as f64, "ns") };
    let s = format!("{v:.3}"); let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {u}")
}

/// Simulated time with a fixed number of decimals (three; ns without), for the time shown beside the controls: while a live run grows, the
/// text keeps its width and the controls after it do not move (only when the unit changes).
pub fn fmt_ns_fixed(t: u64) -> String {
    if t < 1_000 { return format!("{t} ns"); }
    let (v, u) = if t >= 1_000_000_000 { (t as f64 / 1e9, "s") } else if t >= 1_000_000 { (t as f64 / 1e6, "ms") } else { (t as f64 / 1e3, "us") };
    format!("{v:.3} {u}")
}

/// The status text of a live run: what can be changed on this board (a Tang Nano 9K has buttons only).
fn live_hint(b: &BoardPack) -> String {
    let (part, group) = (|m: &str| (!crate::web::WEB || boardsim::BASIC_PART_MODELS.contains(&m)) && b.parts.iter().any(|d| d.model == m), |g: &str| b.resources.iter().any(|r| r.group == g));
    let all: Vec<&str> = [("the temperature", part("adt7420")), ("the tilt", part("adxl362")), ("the switches", group("switches")), ("the buttons", group("buttons"))].into_iter().filter(|x| x.1).map(|x| x.0).collect();
    let list = match all.split_last() { None => "the inputs".to_string(), Some((l, [])) => l.to_string(), Some((l, rest)) => format!("{} or {l}", rest.join(", ")) };
    format!("Live: the simulation runs until Stop. Change {list} (Set inputs is on): the board follows.")
}

/// The measured speed of a live run (`rate`: simulated ns per second), e.g. "simulated 1.2 ms per second" (two significant digits).
pub fn live_speed_text(rate: f64) -> String {
    let (v, u) = if rate >= 1e9 { (rate / 1e9, "s") } else if rate >= 1e6 { (rate / 1e6, "ms") } else if rate >= 1e3 { (rate / 1e3, "us") } else { (rate, "ns") };
    let s = if v >= 10.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("simulated {s} {u} per second")
}

/// Play speeds: simulated time per second of wall time.
pub const SPEEDS: [u64; 8] = [1_000, 10_000, 100_000, 1_000_000, 10_000_000, 100_000_000, 1_000_000_000, 10_000_000_000];

enum SimEv { Log(String), Done(Box<Result<(BoardRun, Result<Replay, String>), String>>), Built(Result<similera_core::vlt::Built, String>) }
/// A run, or (`build`) the Verilator build of the design.
struct SimJob { rx: Receiver<SimEv>, cancel: Arc<AtomicBool>, started: Instant, est_s: f64, live: Option<LiveJob>, build: bool }

/// Verilator only: whether the design's program is built (Build turns into Simulate, and Live is enabled, once it is). Checked about once a
/// second while the pane is shown (`vlt_check`), from the editor's text, so an edit asks for a new build at once.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum VltState {
    #[default]
    Unknown,
    /// Verilator or g++ is missing (what is missing, and how to fix it)
    NoTools(String),
    /// the testbench cannot be made (e.g. a parameter override that is not one)
    Error(String),
    /// not built for this text of the design and these overrides; `changed`: a build of an earlier text was seen
    Needed { changed: bool },
    /// built: the program, and whether it is the fast path (`Harness`) or the timing testbench
    Built(std::path::PathBuf, similera_core::vlt::Kind),
}
impl VltState {
    pub fn key(&self) -> &'static str {
        match self { VltState::Unknown => "unknown", VltState::NoTools(_) => "notools", VltState::Error(_) => "error", VltState::Needed { .. } => "needed", VltState::Built(..) => "built" }
    }
}
/// A live run (no end): the control file the testbench reads, the map, the fields of its line, the VCD being written, what was last written.
/// The VCD is read in pieces: `off` bytes read so far, `buf` the part after the last whole time step, `rd` the reader's state (`None` until the
/// first piece, the header, has made the live replay).
struct LiveJob { ctl: std::path::PathBuf, vcd: std::path::PathBuf, map: BoardMap, fields: Vec<boardsim::LiveField>, seq: u64, sent: String, read_at: Option<Instant>, /** the clock generators when the run started (report 63: a change applies from the next run) */ gens: Vec<boardsim::Gen>,
                 off: u64, buf: Vec<u8>, rd: Option<similera_core::vcd::Reader>, /** the first bytes of the VCD: others mean that Celox started the file again at its size limit */ head: Vec<u8>,
                 /// G-12: the forced signals of this run (fixed when it starts), their control file, its sequence number and the last line sent
                 force_paths: Vec<String>, force_file: std::path::PathBuf, force_seq: u64, force_sent: String,
                 /// the speed shown while it runs: the first reading of the VCD (wall time, simulated time) and simulated ns per wall second since
                 speed0: Option<(Instant, u64)>, rate: Option<f64> }

/// G-12: one signal of the Force row: its name below the design's instance, the value as typed, and whether it is forced now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForceRow { pub path: String, pub val: String, pub on: bool }

/// The control values of the Force row for the signals `paths` (in order): (forced, value); None when a value of a forced signal is not a number.
fn force_vals(rows: &[ForceRow], paths: &[String]) -> Option<Vec<(bool, u64)>> {
    paths.iter().map(|p| match rows.iter().find(|r| &r.path == p) {
        Some(r) => { let v = boardsim::parse_force_value(&r.val); if r.on { v.ok().map(|x| (true, x)) } else { Some((false, v.unwrap_or(0))) } }
        None => Some((false, 0)),
    }).collect()
}

/// GS-21 replay mode: the stimulus timeline (clicks on switches and buttons), the run (the existing Icarus tools on a worker thread, with
/// Stop and the VCD cap of `boardsim::run`), and the picture of the finished run at the cursor (Play, Step, slider).
pub struct Sim {
    pub timeline: Timeline,
    /// run length and button press length as typed ("10ms", "1ms")
    pub run_txt: String,
    pub press_txt: String,
    /// the top's parameters with the typed override ("" = the source's default); for the top named in `params_for`
    pub params: Vec<(String, String, String)>,
    params_for: String,
    /// A6: the values "Speed up" writes into `params` (empty: the top has no slow counter with a parameter, and no button is shown)
    pub short: Vec<(String, String)>,
    /// clicks on switches and buttons record stimulus (else they cross-probe, GS-20b)
    pub set_inputs: bool,
    pub cursor_ns: u64,
    pub playing: bool,
    pub speed: usize,
    job: Option<SimJob>,
    pub replay: Option<Replay>,
    changes: Vec<u64>,
    /// the inputs and parameters the shown replay was run with (to say when they changed since)
    ran_with: Option<(Timeline, Vec<(u64, String)>, Option<u32>, Vec<(String, String)>, u64)>,
    /// U-1: `boardsim::sources_key` when the last run started (both engines), to say when the design or the XDC changed since
    ran_src: Option<String>,
    /// U-1: when the pane was opened (Act::Board): the first runnable button is outlined for `FLASH_S`
    flash: Option<Instant>,
    /// U-1: an Error in the check row: Build, Simulate and Live are disabled
    pub blocked: bool,
    /// GS-21u: text sent into the design on `uart_txd_in` (time, text as typed with escapes), the baud rate as typed, the text being typed
    pub sends: Vec<(u64, String)>,
    pub baud_txt: String,
    pub send_txt: String,
    /// the bytes decoded from `uart_rxd_out` of the shown run, at the baud rate they were decoded with
    serial: Option<(u32, Vec<boardsim::SerialByte>)>,
    pub log: Vec<String>,
    pub status: String,
    pub last: Option<BoardRun>,
    /// persistence window (ns) and threshold of the seven-segment model
    pub window_ns: u64,
    pub threshold: f64,
    /// Serial Monitor: the line ending added to each text sent (an index into `EOLS`), and whether the log shows the whole run instead of the part up to the cursor
    pub eol: usize,
    pub serial_all: bool,
    /// the next finished run puts the cursor at its end (a run started by Send in the Serial Monitor, so the answer is seen at once)
    pub cursor_to_end: bool,
    /// number of runs shown so far (the sensor panel decodes the sound once per run)
    pub runs: u64,
    /// live mode (polish 2026-12-07): the next run started is live (no end); the cursor follows the live end; the shown run was live
    pub want_live: bool,
    pub follow: bool,
    pub shown_live: bool,
    /// time (us) the last live read of the VCD took (the read of the new bytes and the update of the replay)
    pub live_read_us: u128,
    /// live options (saved in the settings): time between two refreshes of the picture in ms (0 = Auto), the simulator below normal priority;
    /// `live_cfg_changed` tells the shell to save them
    pub live_refresh: u32,
    pub live_low_prio: bool,
    /// report 74: Verilator's fast path records the outputs every 4 clocks (RunOpts::coarse_wave); the design is still simulated exactly
    pub wave_coarse: bool,
    /// Celox is chosen: live runs use it when the design is in its checked set (saved in the settings; off by default); with the engine Icarus,
    /// which does every other run (`celox`)
    pub fast: bool,
    /// the desktop's Celox program is installed (looked at once every two seconds while the pane is shown)
    pub celox_here: bool,
    pub celox_checked: Option<Instant>,
    /// report 74: the project asks for a profile-guided Verilator build (project key board_pgo, shown here; `pgo_changed`: the user changed it)
    pub pgo: bool,
    pub pgo_changed: bool,
    pub live_cfg_changed: bool,
    /// CPU time (ms) the whole window takes to draw a frame, smoothed (from the shell, every frame): what Auto refresh is chosen from
    pub frame_cpu_ms: f32,
    /// the settings row (run length, parameters, press length, live options) is shown; hidden by default (polish 2026-12-07)
    pub show_settings: bool,
    /// the keyboard presses the buttons (saved in the settings): the arrows BTNU, BTND, BTNL, BTNR; Enter and Space BTNC. `keys_down`: the
    /// buttons the keyboard held in the last frame (bits in the order of `KEY_BUTTONS`)
    pub keys: bool,
    /// with the USB keyboard (PS/2) part bound, the arrow keys, Enter and Space go to the PS/2 keyboard instead of the buttons (saved, B3 of report 62)
    pub arrows_ps2: bool,
    /// PS/2 keys held in a live run (their break is sent on release), Shift as last seen, the Type text box, the decoded bytes of the shown run
    /// (run number, end time, bytes)
    ps2_held: Vec<&'static str>,
    ps2_shift: bool,
    pub ps2_type_txt: String,
    ps2_log: Option<(u64, u64, Vec<boardsim::ps2::Ps2Byte>)>,
    /// the mouse (report 72): the PC mouse is bound to the pad (the pointer hidden and held on the pad; Esc releases it), the pointer
    /// commands sent for it, the pad's centre, the raw motion not yet sent (fractions), the buttons last sent, and the Move field
    pub mouse_bound: bool,
    mouse_grabbed: bool,
    pub mouse_pad: Option<egui::Pos2>,
    mouse_frac: (f32, f32, f32),
    mouse_btn: u8,
    pub mouse_move_txt: String,
    /// the sensor panel also lists the parts the design does not use, greyed out (saved in the settings)
    pub all_parts: bool,
    /// the Pmod strip under the board drawing is shown (saved in the settings); off gives its height to the drawing
    pub strip: bool,
    keys_down: u8,
    /// the simulator of a run (saved in the settings): Icarus Verilog (interpreted) or Verilator (compiled to a program; faster runs, a compile first)
    pub engine: boardsim::Engine,
    /// G-13: Simulate also runs the mapped netlist on the same stimulus and compares the board outputs (Icarus, not live)
    pub netlist_cmp: bool,
    /// G-12: the Force row (shown with Force): the signals a live run forces, the name being typed, and the names from the last Check Design
    /// (with the netlist file's time, so a new Check Design is seen)
    pub forces: Vec<ForceRow>,
    pub show_force: bool,
    /// A narrow pane: the controls behind "..." are shown.
    pub more: bool,
    pub force_new: String,
    force_cands: Option<(Option<std::time::SystemTime>, Vec<(String, u32)>)>,
    /// Verilator: the build state, when it was last checked, and Build pressed (the shell then calls `start_run`, which builds)
    pub vlt: VltState,
    vlt_checked: Option<Instant>,
    pub want_build: bool,
    /// Open in Waveform was pressed (the pane hands the window of the run to the shell)
    pub want_wave: bool,
    /// the microSD card (report 65): the project folder (relative card paths of the hook `sd=`), the build folder of the last run with the card
    /// (its log, journal and Save card image), the log as last read (path, length, text: read again when the file grows, as in a live run),
    /// the path field and the blank card's size in the panel
    pub proj_dir: std::path::PathBuf,
    pub sd_build: Option<std::path::PathBuf>,
    sd_log: Option<(std::path::PathBuf, u64, String)>,
    pub sd_path_txt: String,
    pub sd_blank_mib: u32,
    /// the XADC (report 66): the build folder of the last run with the XADC part (its DRP log), the log's rows as parsed so far
    pub xadc_build: Option<std::path::PathBuf>,
    xadc_log: crate::ui_sensors::XadcRows,
    /// the Quad-SPI flash (report 67): the build folder of the last run with the flash (its log, journal and base), the log as last read
    /// (path, length, text), the journal as last read (length, bytes), the file field of the source, the hex view's address field and
    /// address, the view as last made ((cursor, address, journal length), bytes, registers)
    pub qspi_build: Option<std::path::PathBuf>,
    qspi_log: Option<(std::path::PathBuf, u64, String)>,
    qspi_jnl: Option<(u64, Vec<u8>)>,
    pub qspi_file_txt: String,
    pub qspi_addr_txt: String,
    pub qspi_addr: u32,
    qspi_view: Option<((u64, u32, u64), Vec<u8>, boardsim::qspi::RegsAt)>,
    /// the Ethernet PHY (report 68): the build folder of the last run with the PHY (its log, journal and RX file), the log as last read
    /// (path, length, text), the journal as last read (length, frames), the selected frame, and the send builder's fields (kind, arguments,
    /// bad FCS, RXER byte) and the address fields
    pub eth_build: Option<std::path::PathBuf>,
    eth_log: Option<(std::path::PathBuf, u64, String)>,
    eth_jnl: Option<(u64, Vec<boardsim::eth::JFrame>)>,
    pub eth_sel: Option<usize>,
    pub eth_kind: usize,
    pub eth_args: String,
    pub eth_badfcs: bool,
    pub eth_rxer_txt: String,
    pub eth_pc_txt: String,
    pub eth_board_txt: String,
    /// the host bridge (report 73): the switch (this session), the ports' text (saved as the project key `board_eth_bridge_ports` when a live
    /// run starts), and the bridge of the live run
    pub eth_bridge_on: bool,
    pub eth_bridge_ports: String,
    pub eth_bridge: Option<boardsim::bridge::Bridge>,
}

/// The buttons the keyboard presses (option Keyboard): the role of the board pack's `arrow-keys` part (report 61; on the Nexys A7 BTNU, BTND,
/// BTNL, BTNR, BTNC) and the keys that press it.
pub const KEY_BUTTONS: [(&str, &[egui::Key]); 5] = [("up", &[egui::Key::ArrowUp]), ("down", &[egui::Key::ArrowDown]), ("left", &[egui::Key::ArrowLeft]),
                                                     ("right", &[egui::Key::ArrowRight]), ("centre", &[egui::Key::Enter, egui::Key::Space])];

/// The PS/2 key (`boardsim::ps2` name) of a key of the PC, for the keys egui reports (report 62 section 4.4).
pub fn ps2_key_name(k: egui::Key) -> Option<&'static str> {
    use egui::Key as K;
    const LETTERS: [&str; 26] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z"];
    const LETTER_KEYS: [K; 26] = [K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M, K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z];
    const DIGIT_KEYS: [K; 10] = [K::Num0, K::Num1, K::Num2, K::Num3, K::Num4, K::Num5, K::Num6, K::Num7, K::Num8, K::Num9];
    const F_KEYS: [K; 12] = [K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12];
    const F_NAMES: [&str; 12] = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"];
    if let Some(i) = LETTER_KEYS.iter().position(|x| *x == k) { return Some(LETTERS[i]); }
    if let Some(i) = DIGIT_KEYS.iter().position(|x| *x == k) { return Some(["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][i]); }
    if let Some(i) = F_KEYS.iter().position(|x| *x == k) { return Some(F_NAMES[i]); }
    Some(match k {
        K::Escape => "esc", K::Tab => "tab", K::Backspace => "backspace", K::Enter => "enter", K::Space => "space",
        K::Minus => "minus", K::Equals => "equals", K::Comma => "comma", K::Period => "period", K::Slash => "slash", K::Semicolon => "semicolon",
        K::Quote => "quote", K::Backslash => "backslash", K::OpenBracket => "lbracket", K::CloseBracket => "rbracket", K::Backtick => "backquote",
        K::ArrowUp => "up", K::ArrowDown => "down", K::ArrowLeft => "left", K::ArrowRight => "right",
        _ => return None,
    })
}

/// The window of the board run that Open in Waveform loads when there is no strip (a design with no Pmod port; report 63 section 3.6): 40 us
/// centred on the cursor. With the strip, its window.
pub const WAVE_WINDOW_NS: u64 = 40_000;
/// Most steps of half a board clock the Waveform tab gets from Open in Waveform (80 us at 100 MHz); a longer window uses the tab's own grid.
pub const WAVE_MAX_STEPS: u64 = 16_000;

/// The refresh choices of a live run: ms between two refreshes (0 = Auto) and the name in the menu.
pub const LIVE_REFRESH: [(u32, &str); 5] = [(0, "Auto"), (100, "10 per second"), (200, "5 per second"), (500, "2 per second"), (1000, "1 per second")];
/// Auto refresh keeps the drawing of a live run under this share of one core.
pub const LIVE_AUTO_SHARE: f32 = 0.15;

impl Default for Sim {
    fn default() -> Self {
        Sim { timeline: Timeline::default(), run_txt: "10ms".into(), press_txt: "1ms".into(), params: vec![], params_for: String::new(), short: vec![], set_inputs: false, cursor_ns: 0, playing: false, speed: 3,
              job: None, netlist_cmp: false, forces: vec![], show_force: false, more: false, force_new: String::new(), force_cands: None, replay: None, changes: vec![], ran_with: None, ran_src: None, flash: None, blocked: false, sends: vec![], baud_txt: boardsim::DEFAULT_BAUD.to_string(), send_txt: String::new(), serial: None, log: vec![], status: String::new(), last: None, window_ns: boardsim::PERSIST_WINDOW_NS, threshold: boardsim::PERSIST_THRESHOLD, eol: 1, serial_all: false, cursor_to_end: false, runs: 0, want_live: false, follow: true, shown_live: false, live_read_us: 0, live_refresh: 0, live_low_prio: true, wave_coarse: false, fast: false, celox_here: false, celox_checked: None, pgo: false, pgo_changed: false, live_cfg_changed: false, frame_cpu_ms: 0.0, show_settings: false, all_parts: false, strip: true, keys: false, arrows_ps2: false, ps2_held: vec![], ps2_shift: false, ps2_type_txt: String::new(), ps2_log: None, mouse_bound: false, mouse_grabbed: false, mouse_pad: None, mouse_frac: (0.0, 0.0, 0.0), mouse_btn: 0, mouse_move_txt: "10,0".into(), keys_down: 0, engine: boardsim::Engine::Icarus, vlt: VltState::Unknown, vlt_checked: None, want_build: false, want_wave: false,
              proj_dir: Default::default(), sd_build: None, sd_log: None, sd_path_txt: String::new(), sd_blank_mib: 64, xadc_build: None, xadc_log: Default::default(),
              qspi_build: None, qspi_log: None, qspi_jnl: None, qspi_file_txt: String::new(), qspi_addr_txt: "400000".into(), qspi_addr: 0x400000, qspi_view: None,
              eth_build: None, eth_log: None, eth_jnl: None, eth_sel: None, eth_kind: 0, eth_args: String::new(), eth_badfcs: false, eth_rxer_txt: String::new(),
              eth_pc_txt: String::new(), eth_board_txt: String::new(), eth_bridge_on: false, eth_bridge_ports: String::new(), eth_bridge: None }
    }
}

impl Sim {
    pub fn running(&self) -> bool { self.job.is_some() }
    /// The Verilator build is running.
    pub fn building(&self) -> bool { self.job.as_ref().map_or(false, |j| j.build) }
    /// Choose the simulator; Verilator's build state is checked again at once.
    pub fn set_engine(&mut self, e: boardsim::Engine) {
        if self.engine != e { self.engine = e; self.live_cfg_changed = true; }
        self.vlt_checked = None;
    }
    /// Celox is the chosen simulator.
    pub fn celox(&self) -> bool { self.fast && self.engine == boardsim::Engine::Icarus }
    pub fn celox_check_due(&self) -> bool { !crate::web::WEB && self.celox_checked.is_none_or(|t| t.elapsed().as_secs() >= 2) }
    pub fn celox_check(&mut self, bundle: &std::path::Path) { self.celox_here = similera_core::celox::find(bundle).is_some(); self.celox_checked = Some(Instant::now()); }
    /// Live runs in Celox (true) or in Icarus.
    pub fn set_fast(&mut self, on: bool) { if self.fast != on { self.fast = on; self.live_cfg_changed = true; } }
    /// A check of the Verilator build state is due (Verilator chosen, nothing running, the last check a second ago or more).
    pub fn vlt_check_due(&self) -> bool { self.engine == boardsim::Engine::Verilator && self.job.is_none() && self.vlt_checked.map_or(true, |t| t.elapsed().as_millis() >= 1000) }
    /// Simulate and Live can start: always with Icarus; with Verilator once the program is built.
    pub fn can_run(&self) -> bool { self.engine == boardsim::Engine::Icarus || matches!(self.vlt, VltState::Built(..)) }
    /// A live run is running.
    pub fn live(&self) -> bool { self.job.as_ref().map_or(false, |j| j.live.is_some()) }
    /// The speed of the live run: simulated ns per second of wall time, measured from the VCD read since the run's first piece (None until
    /// half a second of it).
    pub fn live_rate(&self) -> Option<f64> { self.job.as_ref().and_then(|j| j.live.as_ref()).and_then(|l| l.rate) }
    /// G-12: the live run forces `path` (it was in the Force row when the run started).
    pub fn live_forces(&self, path: &str) -> bool { self.job.as_ref().and_then(|j| j.live.as_ref()).map_or(false, |l| l.force_paths.iter().any(|p| p == path)) }
    /// G-12: add `path` to the Force row (not during a live run: its list is fixed when it starts), or with `val` set its value and force it.
    pub fn force_set(&mut self, path: &str, val: Option<&str>) -> Result<(), String> {
        let path = path.trim();
        boardsim::force_path_ok(path)?;
        if let Some(v) = val { boardsim::parse_force_value(v)?; }
        if let Some(r) = self.forces.iter_mut().find(|r| r.path == path) {
            if let Some(v) = val { r.val = v.trim().to_string(); r.on = true; }
            return Ok(());
        }
        if self.live() { return Err(format!("Force: `{path}` can be added after Stop; a live run forces the signals that were in the Force row when it started")); }
        if self.forces.len() >= boardsim::MAX_FORCES { return Err(format!("Force: at most {} signals", boardsim::MAX_FORCES)); }
        self.forces.push(ForceRow { path: path.to_string(), val: val.unwrap_or("0").trim().to_string(), on: val.is_some() });
        Ok(())
    }
    /// Live mode, every frame: write the control line when the values at the live end change, and read the VCD again (at most every 300 ms) so the
    /// picture follows the simulation.
    fn live_tick(&mut self, ctx: &egui::Context) {
        let every = self.live_interval_ms();
        let Some(j) = self.job.as_mut() else { return };
        let Some(lj) = j.live.as_mut() else { return };
        let t_live = self.replay.as_ref().map_or(0, |r| r.end_ns);
        // the generators stay as they were when the run started (report 63 section 3.4)
        let frozen;
        let tl = if self.timeline.gens == lj.gens { &self.timeline } else { frozen = Timeline { gens: lj.gens.clone(), ..self.timeline.clone() }; &frozen };
        let line = boardsim::live_line(&lj.map, &lj.fields, 0, tl, t_live);
        if line != lj.sent {
            lj.seq += 1;
            if similera_core::fsx::write(&lj.ctl, boardsim::live_line(&lj.map, &lj.fields, lj.seq, tl, t_live)).is_ok() { lj.sent = line; }
        }
        // G-12: the forced signals (a value that is not a number keeps the last line sent)
        if !lj.force_paths.is_empty() {
            if let Some(vals) = force_vals(&self.forces, &lj.force_paths) {
                let line = boardsim::force_line(0, &vals);
                if line != lj.force_sent {
                    lj.force_seq += 1;
                    if similera_core::fsx::write(&lj.force_file, boardsim::force_line(lj.force_seq, &vals)).is_ok() { lj.force_sent = line; }
                }
            }
        }
        if lj.read_at.map_or(true, |t| t.elapsed().as_millis() as u64 >= every) {
            lj.read_at = Some(Instant::now());
            let t0 = Instant::now();
            // only what vvp added since the last read, and only up to the last time stamp (vvp may be writing the rest)
            use std::io::{Read, Seek, SeekFrom};
            if let Ok(mut f) = similera_core::fsx::File::open(&lj.vcd) {
                // Celox writes the file again from the time reached before it gets larger than the limit: read it from the start. Its first bytes
                // have the number of the part, as the new file can already be longer than the old one (the window was minimised)
                let mut head = vec![0; 64]; let n = f.read(&mut head).unwrap_or(0); head.truncate(n);
                if !lj.head.is_empty() && !head.starts_with(&lj.head) {
                    lj.off = 0; lj.buf.clear(); lj.rd = None; lj.speed0 = None;
                    self.status = "Live: the waveform file reached its limit and was started again; the part before is gone (Project Settings > Board-run VCD limit)".into();
                }
                if n == 64 { lj.head = head; }
                if f.seek(SeekFrom::Start(lj.off)).is_ok() { if let Ok(n) = f.read_to_end(&mut lj.buf) { lj.off += n as u64; } }
            }
            if let Some(cut) = lj.buf.windows(2).rposition(|w| w == b"\n#") {
                let piece: Vec<u8> = lj.buf.drain(..cut).collect();
                let text = String::from_utf8_lossy(&piece);
                // Replay during a live run plays at its speed up to the live end (no jump to the end)
                let at_end = !self.playing && (self.follow || self.cursor_ns >= self.replay.as_ref().map_or(0, |x| x.end_ns));
                let fed = match (&mut lj.rd, self.replay.as_mut()) {
                    (Some(rd), Some(r)) => r.feed(rd, &text).map(|v| { for t in v { if self.changes.last().map_or(true, |l| t > *l) { self.changes.push(t); } } }),
                    _ => {
                        let (mut v, mut rd) = (similera_core::vcd::Vcd::empty(), similera_core::vcd::Reader::default());
                        similera_core::vcd::feed(&mut v, &mut rd, &text).map(|_| {
                            let r = Replay::new(lj.map.clone(), v, 0);
                            self.changes = r.output_changes();
                            self.replay = Some(r);
                            lj.rd = Some(rd);
                        })
                    }
                };
                match fed {
                    Ok(()) => {
                        let end = self.replay.as_ref().map_or(0, |r| r.end_ns);
                        match lj.speed0 {
                            None => lj.speed0 = Some((Instant::now(), end)),
                            Some((t0, e0)) => { let s = t0.elapsed().as_secs_f64(); if s >= 0.5 { lj.rate = Some(end.saturating_sub(e0) as f64 / s); } }
                        }
                        if at_end { self.cursor_ns = self.replay.as_ref().map_or(0, |r| r.end_ns); }
                        self.serial = None;
                        self.shown_live = true;
                    }
                    Err(e) => self.status = format!("Live: cannot read {}: {e}", lj.vcd.display()),
                }
            }
            self.live_read_us = t0.elapsed().as_micros();
        }
        self.bridge_tick();
        ctx.request_repaint_after(std::time::Duration::from_millis(every));
    }
    /// The host bridge in a live run: datagrams from PC programs go in at the live end; the design's UDP to the virtual PC goes back.
    fn bridge_tick(&mut self) {
        let Some(mut br) = self.eth_bridge.take() else { return };
        let t = self.input_time();
        for d in br.take_in() {
            let send = boardsim::eth::Send { kind: boardsim::eth::Kind::Udp { src: d.from.port(), port: d.port, data: d.data }, badfcs: false, rxer: None };
            self.status = format!("Bridge: {}", self.eth_send_one(t, &send));
        }
        if let Some(fs) = self.eth_frames().cloned() { let cfg = self.eth_cfg().clone(); br.give_out(&fs, &cfg); }
        self.eth_bridge = Some(br);
    }
    pub fn stop(&self) {
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
            // SIMILERA Web: the run is in the simulation Worker, which does not watch the flag
            #[cfg(target_arch = "wasm32")]
            similera_core::webclient::cancel();
        }
    }
    /// When a click records an input: at the live end in a live run (the run takes it at its next poll), else at the cursor (report 63).
    pub fn input_time(&self) -> u64 { if self.live() { self.replay.as_ref().map_or(0, |r| r.end_ns) } else { self.cursor_ns } }
    /// A click on a Pmod pin with Set inputs on (report 63 section 3.3): an input toggles its level at `input_time`; outputs, inouts, pins
    /// another part drives and pins with no port are refused. Returns the status line.
    pub fn pmod_click(&mut self, m: &BoardMap, res: &str, top: &str) -> String {
        let pin = boardsim::parts::pmod_pin(m, res).map_or_else(|| res.to_string(), |p| p.0);
        let Some(b) = m.by_res(res).cloned() else { return format!("{pin}: no port of {top} is on it") };
        if let Some(p) = boardsim::parts::driver_of(m, res) { return format!("{pin}: set by {p}"); }
        if boardsim::parts::analog(m, res) { return format!("{pin} ({}): analog, an input of the XADC; set its voltage in the XADC section of the sensor panel", b.name); }
        if b.inout {
            return format!("{pin} ({}): an inout of the design; it is shown, not set ({})", b.name,
                           if boardsim::pulled_up(m, &b.bit) { "its pull-up comes from PULLUP in the XDC" } else { "it has no PULLUP in the XDC: released, it reads Z in Icarus and 0 in Verilator" });
        }
        if !b.input { return format!("{pin} ({}): an output of the design; it is shown, not set", b.name); }
        let t = self.input_time();
        let cur = self.timeline.level_at(&b.bit, t, boardsim::idle_level(m, res));
        match self.timeline.set(m, res, t, !cur) {
            Ok(()) if self.live() => format!("{pin} ({}) = {} at {}, the live end: the running simulation takes it at its next poll", b.name, !cur as u8, fmt_ns(t)),
            Ok(()) => format!("{pin} ({}) = {} at {}: recorded in the timeline (Simulate to see it)", b.name, !cur as u8, fmt_ns(t)),
            Err(e) => e,
        }
    }
    /// Put the clock generator `text` (`jb2=1us,50%@10us-110us`, as `--gen`) in the timeline; returns the status line (with the roundings).
    pub fn set_gen_text(&mut self, m: &BoardMap, text: &str) -> Result<String, String> {
        let (res, per, duty, start, stop) = boardsim::parse_gen(text)?;
        let (g, notes) = self.timeline.set_gen(m, &res, per, duty, start, stop)?;
        let pin = boardsim::parts::pmod_pin(m, &res).map_or_else(|| res.clone(), |p| p.0);
        let mut s = format!("{pin} ({}): clock generator {}, high {}, from {}{}: recorded in the timeline", g.bit, fmt_ns(g.period_ns), fmt_ns(g.high_ns), fmt_ns(g.start_ns), g.stop_ns.map_or(" to the end".to_string(), |e| format!(" to {}", fmt_ns(e))));
        s.push_str(if self.live() { " (applies from the next run, not in this live run)" } else { " (Simulate to see it)" });
        if !notes.is_empty() { s.push_str(&format!(". {}", notes.join("; "))); }
        Ok(s)
    }
    /// The board run's VCD cut to the strip's window `from`..`to` (report 63 sections 3.6 and 4), the window in words, and the grid for the
    /// Waveform tab: half a board clock (the design's outputs change after rising clock edges and the generators at falling ones, so with the
    /// window's start on the grid every change is on a grid point) when the window has at most `WAVE_MAX_STEPS` of them, else the tab's own.
    pub fn wave_window(&self, from: u64, to: u64) -> Result<(String, String, Option<u32>), String> {
        let run = self.last.as_ref().ok_or("no board run yet: Simulate first")?;
        let end = self.replay.as_ref().map_or(0, |r| r.end_ns);
        let text = similera_core::fsx::read(&run.vcd).map_err(|e| format!("cannot read {}: {e}", run.vcd.display()))?;
        let half = ((boardsim::cycle_ns(&run.map) / 2.0).floor() as u64).max(1);
        let from = from.min(end.saturating_sub(1)) / half * half;
        let to = to.min(end).max(from + 1);
        let fine = (to - from) / half <= WAVE_MAX_STEPS;
        let cut = similera_core::vcd::window(&String::from_utf8_lossy(&text), from, to)?;
        let what = format!("the board run from {} to {}; times in the Waveform tab count from {}{}", fmt_ns(from), fmt_ns(to), fmt_ns(from),
                           if fine { String::new() } else { format!(". Zoom the strip to {} or less to see every clock edge", fmt_ns(WAVE_MAX_STEPS * half)) });
        Ok((cut, what, fine.then_some(half as u32)))
    }
    /// Option Keyboard, every frame of the pane: a key that goes down or up presses or releases its button. In a live run the button follows
    /// the key (down while it is held, recorded at the live end); otherwise a key press records a button press at the cursor (the press length
    /// of Settings), as a click with Set inputs does. Not while a text field has the keyboard; the keys are taken so that no other control uses
    /// them (Space and Enter would press a focused button).
    ///
    /// With the USB keyboard (PS/2) part bound (report 62), the other keys go to it as set-2 codes (the arrows, Enter and Space too when
    /// "Arrow keys: PS/2" is chosen): in Live a key's make code at the live end when it goes down and its break code when it comes up;
    /// otherwise a press records the key at the cursor, held for the press length. Keys with Ctrl or Alt stay the window's shortcuts.
    pub fn keyboard(&mut self, ctx: &egui::Context, m: Option<&BoardMap>) {
        if !self.keys || ctx.text_edit_focused() { self.keys_down = 0; return; }
        // the PS/2 keys go to the keyboard only while it is the device plugged in (not the mouse, report 72)
        let ps2 = m.map_or(false, |m| boardsim::parts::first(m, "ps2-hid").is_some()) && !self.timeline.ps2_is_mouse_at(self.input_ns());
        let arrows_ps2 = ps2 && self.arrows_ps2;
        let was_shift = self.ps2_shift;
        let (now, ev, shift) = ctx.input_mut(|i| {
            let mut v = 0u8;
            if !arrows_ps2 {
                for (k, (_, keys)) in KEY_BUTTONS.iter().enumerate() {
                    for key in keys.iter() { if i.key_down(*key) { v |= 1 << k; } i.consume_key(egui::Modifiers::NONE, *key); }
                }
            }
            let mut ev: Vec<(&'static str, bool)> = vec![];
            if ps2 {
                // Shift has no key event of its own: its make and break follow the modifier
                if i.modifiers.shift != was_shift { ev.push(("lshift", i.modifiers.shift)); }
                i.events.retain(|e| match e {
                    egui::Event::Key { key, pressed, repeat, modifiers, .. } if !(modifiers.ctrl || modifiers.alt || modifiers.command) => match ps2_key_name(*key) {
                        Some(n) => { if !*repeat { ev.push((n, *pressed)); } false }
                        None => true,
                    },
                    _ => true,
                });
            }
            (v, ev, i.modifiers.shift)
        });
        if ps2 { self.ps2_shift = shift; }
        let changed = now ^ self.keys_down;
        self.keys_down = now;
        let Some(m) = m else { return };
        let live = self.live();
        let t = if live { self.replay.as_ref().map_or(0, |r| r.end_ns) } else { self.cursor_ns };
        for (name, down) in ev {
            let Some(k) = boardsim::ps2::key(name) else { continue };
            if live {
                let held = self.ps2_held.iter().position(|h| *h == name);
                match (down, held) {
                    (true, None) => { self.ps2_held.push(name); self.timeline.ps2_bytes(t, &k.make()); }
                    (false, Some(i)) => { self.ps2_held.remove(i); self.timeline.ps2_bytes(t, &k.brk()); }
                    _ => {}
                }
            } else if down {
                match self.timeline.ps2_key(t, name, self.press_ns()) {
                    Ok(_) => self.status = format!("PS/2 key {} at {}: recorded in the timeline (Simulate to see it)", name.to_uppercase(), fmt_ns(t)),
                    Err(e) => self.status = e,
                }
            }
        }
        if changed == 0 { return; }
        for (k, (role, _)) in KEY_BUTTONS.iter().enumerate() {
            if changed & (1 << k) == 0 { continue; }
            let down = now & (1 << k) != 0;
            let Some(res) = boardsim::parts::role_res(m, "arrow-keys", role) else { if down { self.status = format!("This board has no button for the {role} key"); } continue };
            let res = res.as_str();
            let name = m.part_names.get(res).cloned().unwrap_or_else(|| res.to_uppercase());
            if m.by_res(res).is_none() { if down { self.status = format!("{name}: no port of the design is on it, so the key changes nothing"); } continue; }
            let idle = boardsim::idle_level(m, res);
            let r = if live { self.timeline.set(m, res, t, if down { !idle } else { idle }) }
                    else if down { let w = self.press_ns(); self.timeline.press(m, res, t, w, idle) } else { Ok(()) };
            match r {
                Ok(()) if !live && down => self.status = format!("{name} at {}: recorded in the timeline (Simulate to see it)", fmt_ns(t)),
                Ok(()) => {}
                Err(e) => self.status = e,
            }
        }
    }
    /// Time (ms) between two refreshes of a live run: the chosen one, or (Auto) the shortest of 100, 200, 500 and 1000 ms at which drawing the
    /// window takes at most `LIVE_AUTO_SHARE` of one core.
    pub fn live_interval_ms(&self) -> u64 {
        if self.live_refresh > 0 { return self.live_refresh as u64; }
        let need = self.frame_cpu_ms / LIVE_AUTO_SHARE;
        [100u64, 200, 500, 1000].into_iter().find(|s| *s as f32 >= need).unwrap_or(1000)
    }
    /// The overrides typed (name, value), empty values left out.
    pub fn overrides(&self) -> Vec<(String, String)> { self.params.iter().filter(|(_, _, v)| !v.trim().is_empty()).map(|(n, _, v)| (n.clone(), v.trim().to_string())).collect() }
    pub fn run_ns(&self) -> Result<u64, String> { boardsim::parse_time(&self.run_txt).and_then(|t| if t == 0 { Err("the run length is zero".into()) } else { Ok(t) }) }
    /// The time an input goes in: the live end in a live run, else the cursor.
    pub fn input_ns(&self) -> u64 { if self.live() { self.replay.as_ref().map_or(0, |r| r.end_ns) } else { self.cursor_ns } }
    /// The PC mouse on the pad (report 72, M1 and M4). While bound in a live run, the raw motion, the buttons and the wheel go to the PS/2
    /// mouse as moves at the live end (one count per raw count of the PC, dY up positive; a wheel notch away from the user is dZ -1, [I]);
    /// the pointer is hidden and held on the pad, so a click lands on the pad. Esc, losing the window's focus or the end of the live run
    /// releases it.
    pub fn mouse(&mut self, ctx: &egui::Context) {
        if !self.mouse_bound {
            if self.mouse_grabbed { self.mouse_grabbed = false; ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::CursorGrab::None)); ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true)); }
            return;
        }
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if esc || !self.live() || !ctx.input(|i| i.focused) {
            self.mouse_bound = false;
            self.mouse_frac = (0.0, 0.0, 0.0);
            self.status = if esc { "The PC mouse is released".into() } else if !self.live() { "The PC mouse is released: the live run ended".into() } else { "The PC mouse is released: the window lost the focus".into() };
            return self.mouse(ctx);
        }
        if !self.mouse_grabbed {
            self.mouse_grabbed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::CursorGrab::Confined));
        }
        if let Some(c) = self.mouse_pad { ctx.send_viewport_cmd(egui::ViewportCommand::CursorPosition(c)); }
        let (d, dz, btn) = ctx.input_mut(|i| {
            let (mut d, mut dz) = (egui::Vec2::ZERO, 0.0f32);
            for e in &i.events {
                match e {
                    egui::Event::MouseMoved(v) => d += *v,
                    egui::Event::MouseWheel { unit, delta, .. } => dz -= match unit { egui::MouseWheelUnit::Line => delta.y, egui::MouseWheelUnit::Page => delta.y * 3.0, egui::MouseWheelUnit::Point => delta.y / 40.0 },
                    _ => {}
                }
            }
            // the wheel is the mouse's, not the panes'
            i.smooth_scroll_delta = egui::Vec2::ZERO;
            let b = |x| i.pointer.button_down(x) as u8;
            (d, dz, b(egui::PointerButton::Primary) | b(egui::PointerButton::Secondary) << 1 | b(egui::PointerButton::Middle) << 2)
        });
        let f = (self.mouse_frac.0 + d.x, self.mouse_frac.1 - d.y, self.mouse_frac.2 + dz);
        let (dx, dy, dz) = (f.0.trunc() as i32, f.1.trunc() as i32, f.2.trunc() as i32);
        self.mouse_frac = (f.0 - dx as f32, f.1 - dy as f32, f.2 - dz as f32);
        if dx != 0 || dy != 0 || dz != 0 || btn != self.mouse_btn {
            let t = self.input_ns();
            self.timeline.ps2_move_live(t, dx, dy, dz, btn);
            self.mouse_btn = btn;
        }
        ctx.request_repaint();
    }
    /// A move of the Move field (`<dx>,<dy>[,<buttons>][,<dz>]`) at the cursor, or at the live end in a live run.
    pub fn mouse_move(&mut self, text: &str) -> Result<u64, String> {
        let (dx, dy, dz, b) = boardsim::parse_mouse_move(text)?;
        let t = self.input_ns();
        Ok(if self.live() { self.timeline.ps2_move_live(t, dx, dy, dz, b) } else { self.timeline.ps2_move(t, dx, dy, dz, b) })
    }
    pub fn press_ns(&self) -> u64 { boardsim::parse_time(&self.press_txt).ok().filter(|t| *t > 0).unwrap_or(boardsim::DEFAULT_PRESS_NS) }
    /// The top's parameters, read again when the top changes (the typed values are kept for names that stay).
    fn load_params(&mut self, proj: &Project) {
        if self.eth_bridge_ports.is_empty() { if let Some(v) = proj.get(boardsim::bridge::PORTS_KEY) { self.eth_bridge_ports = v.to_string(); } }
        let who = format!("{}|{}", proj.dir.display(), proj.top);
        if self.params_for == who && !self.params.is_empty() { return; }
        let other_dir = !self.params_for.is_empty() && !self.params_for.starts_with(&format!("{}|", proj.dir.display()));
        self.params_for = who;
        let text = proj.docs.iter().find(|d| similera_core::project::module_names(&d.text).iter().any(|m| *m == proj.top)).map(|d| d.text.clone()).unwrap_or_default();
        // the values typed last time in this project; another project's values are not taken over
        let mut old = std::mem::take(&mut self.params);
        if other_dir { old.clear(); }
        let tops = boardsim::top_params(&text, &proj.top);
        self.short = boardsim::speed_up(&text, &proj.top);
        let saved = if tops.is_empty() { vec![] } else { read_params(&params_file(&proj.dir)) };
        self.params = tops.into_iter().map(|(n, d)| { let v = old.iter().find(|o| o.0 == n).map(|o| o.2.clone()).filter(|v| !v.trim().is_empty()).or_else(|| saved.iter().find(|s| s.0 == n).map(|s| s.1.clone())).unwrap_or_default(); (n, d, v) }).collect();
    }
    /// A6: all slow counters have the value of "Speed up".
    pub fn sped_up(&self) -> bool { !self.short.is_empty() && self.short.iter().all(|(n, v)| self.params.iter().any(|p| p.0 == *n && p.2.trim() == v)) }
    /// Writes the short values into the parameter fields, or empties those fields again (the source's values).
    pub fn set_speed_up(&mut self, on: bool, proj: &Project) {
        for (n, v) in &self.short { if let Some(p) = self.params.iter_mut().find(|p| p.0 == *n) { p.2 = if on { v.clone() } else { String::new() }; } }
        self.save_params(proj);
    }
    /// Keeps the typed parameter values with the project (`build/board-params.txt`: not a design file, so nothing becomes out of date).
    fn save_params(&self, proj: &Project) {
        let f = params_file(&proj.dir);
        let t: String = self.params.iter().filter(|x| !x.2.trim().is_empty()).map(|x| format!("{}={}\n", x.0, x.2.trim())).collect();
        if t.is_empty() { let _ = similera_core::fsx::remove_file(&f); return; }
        if let Some(d) = f.parent() { let _ = similera_core::fsx::create_dir_all(d); }
        let _ = similera_core::fsx::write(&f, t);
    }
    /// The inputs, parameters or run length changed since the shown run.
    pub fn stale(&self) -> bool { !self.live() && !self.shown_live && self.replay.is_some() && self.ran_with.as_ref().map_or(true, |w| *w != self.ran_key()) }
    /// What a run depends on (the baud rate only when text is sent into the design).
    fn ran_key(&self) -> (Timeline, Vec<(u64, String)>, Option<u32>, Vec<(String, String)>, u64) {
        (self.timeline.clone(), self.sends.clone(), if self.sends.is_empty() { None } else { self.baud().ok() }, self.overrides(), self.run_ns().unwrap_or(0))
    }
    pub fn baud(&self) -> Result<u32, String> { self.baud_txt.trim().parse::<u32>().ok().filter(|b| *b > 0).ok_or_else(|| format!("`{}` is not a baud rate (e.g. 115200, 9600)", self.baud_txt.trim())) }
    /// The stimulus of a run: the clicked changes and the serial text as 8N1 frames on `uart_txd_in`.
    pub fn stimulus(&self, m: &BoardMap) -> Result<Timeline, String> {
        let mut tl = self.timeline.clone();
        if !self.sends.is_empty() { let b = self.baud()?; let res = boardsim::uart_in(m).ok_or("the board pack declares no serial line")?; for (t, s) in &self.sends { tl.serial(m, &res, *t, &boardsim::unescape(s), b)?; } }
        Ok(tl)
    }
    /// Queue `text` to be sent into the design at `t_ns` (checked against the map now, sent with the next Run).
    pub fn send(&mut self, m: &BoardMap, t_ns: u64, text: &str) -> Result<(), String> {
        if text.is_empty() { return Err("nothing to send: type some text first".into()); }
        let b = self.baud()?;
        Timeline::default().serial(m, &boardsim::uart_in(m).ok_or("the board pack declares no serial line")?, t_ns, &boardsim::unescape(text), b)?;
        self.sends.push((t_ns, text.to_string()));
        self.sends.sort_by_key(|s| s.0);
        Ok(())
    }
    /// When text typed in the Serial Monitor is sent: at the cursor, but not before the last queued text has gone out (one 8N1 frame is ten bit times),
    /// so two texts sent one after the other do not overlap on the line.
    pub fn next_send_ns(&self) -> u64 {
        let bit = self.baud().map_or(0, |b| 1_000_000_000u64 / b as u64);
        let free = self.sends.iter().map(|(t, s)| t + (boardsim::unescape(s).len() as u64 * 10 + 2) * bit).max().unwrap_or(0);
        self.cursor_ns.max(free)
    }
    /// The text of the send field with the chosen line ending (as typed, with escapes).
    pub fn send_text(&self) -> String { format!("{}{}", self.send_txt, EOLS[self.eol.min(EOLS.len() - 1)].1) }
    /// The bytes the design sent on `uart_rxd_out` in the shown run (decoded again when the baud rate changes); `None` without a run, a valid
    /// baud rate or a port on `uart_rxd_out`.
    pub fn received(&mut self) -> Option<&Vec<boardsim::SerialByte>> {
        let b = self.baud().ok()?;
        if self.serial.as_ref().map_or(true, |(sb, _)| *sb != b) { self.serial = self.replay.as_ref().and_then(|r| boardsim::uart_out(&r.map).and_then(|o| r.serial(&o, b))).map(|v| (b, v)); }
        self.serial.as_ref().map(|(_, v)| v)
    }
    /// The bytes on the PS/2 lines of the shown run (report 62), decoded again when the run or its live end changes; `None` without a run or
    /// a bound USB keyboard part.
    pub fn ps2_bytes(&mut self) -> Option<&Vec<boardsim::ps2::Ps2Byte>> {
        let r = self.replay.as_ref()?;
        let key = (self.runs, r.end_ns);
        if self.ps2_log.as_ref().map_or(true, |l| (l.0, l.1) != key) { self.ps2_log = r.ps2().map(|v| (key.0, key.1, v)); }
        self.ps2_log.as_ref().map(|l| &l.2)
    }
    /// The microSD card's log of the last run with the card (read again when the file grows: a live run writes it as it goes).
    pub fn sd_log_text(&mut self) -> Option<&str> {
        let f = self.sd_build.as_ref()?.join(boardsim::SD_LOG);
        let len = similera_core::fsx::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if self.sd_log.as_ref().map_or(true, |l| l.0 != f || l.1 != len) { self.sd_log = Some((f.clone(), len, similera_core::fsx::read_to_string(&f).unwrap_or_default())); }
        self.sd_log.as_ref().map(|l| l.2.as_str())
    }
    /// The DRP list up to `t_ns` (newest first, at most `max`) from the XADC's log of the last run with the XADC part. Only what the file
    /// gained since the last call is read (a live run keeps adding to it).
    pub fn xadc_lines(&mut self, t_ns: u64, max: usize) -> Vec<String> {
        let Some(b) = &self.xadc_build else { return vec![] };
        self.xadc_log.update_from(&b.join(similera_core::xprims::XADC_LOG_BOARD));
        self.xadc_log.lines_at(t_ns, max)
    }
    /// The Quad-SPI flash's log of the last run with the flash (read again when the file grows, as in a live run).
    pub fn qspi_log_text(&mut self) -> Option<&str> {
        let f = self.qspi_build.as_ref()?.join(boardsim::parts::QSPI_LOG);
        let len = similera_core::fsx::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if self.qspi_log.as_ref().map_or(true, |l| l.0 != f || l.1 != len) { self.qspi_log = Some((f.clone(), len, similera_core::fsx::read_to_string(&f).unwrap_or_default())); }
        self.qspi_log.as_ref().map(|l| l.2.as_str())
    }
    /// The flash as at the cursor (report 67 section 3.6): 64 bytes from the view's address and the registers, made again only when the
    /// cursor, the address or the journal changes.
    pub fn qspi_at_cursor(&mut self) -> Option<(Vec<u8>, boardsim::qspi::RegsAt)> {
        let b = self.qspi_build.clone()?;
        let f = b.join(boardsim::parts::QSPI_JNL);
        let len = similera_core::fsx::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if self.qspi_jnl.as_ref().map_or(true, |j| j.0 != len) { self.qspi_jnl = Some((len, similera_core::fsx::read(&f).unwrap_or_default())); }
        let key = (self.cursor_ns, self.qspi_addr, len);
        if self.qspi_view.as_ref().map_or(true, |v| v.0 != key) {
            let j = self.qspi_jnl.as_ref().map_or(&[][..], |j| j.1.as_slice());
            let (bytes, regs) = boardsim::qspi::view(&b, j, self.cursor_ns.saturating_mul(1000), self.qspi_addr, 64).ok()?;
            self.qspi_view = Some((key, bytes, regs));
        }
        self.qspi_view.as_ref().map(|v| (v.1.clone(), v.2))
    }
    /// The flash settings (from the panel and the hooks; `None` in the timeline is the default).
    pub fn flash_cfg(&mut self) -> &mut boardsim::qspi::FlashCfg { self.timeline.qspi.get_or_insert_with(Default::default) }
    /// Reset flash: the project's flash state made again from the source and the chosen registers (the project's bitstream: `build/<top>.bit`);
    /// returns the status line.
    pub fn qspi_reset(&mut self, top: &str) -> String {
        if self.proj_dir.as_os_str().is_empty() { return "Reset flash: no project is open".into(); }
        let cfg = self.timeline.qspi.clone().unwrap_or_default();
        let bit = self.proj_dir.join("build").join(format!("{top}.bit"));
        match boardsim::qspi::reset(&self.proj_dir, &cfg, &bit) {
            Ok(()) => format!("Reset flash: the project's flash state is the {} source again ({}, SR1 {:02X}h, CR1 {:02X}h); used from the next run", cfg.src.name(), cfg.chip.part(), cfg.sr1, cfg.cr1),
            Err(e) => format!("Reset flash: {e}"),
        }
    }
    /// Save flash image: the 16 MiB as at the cursor (`at_end`: the end of the last run) into `out`; returns the status line.
    pub fn qspi_save(&self, out: &std::path::Path, at_end: bool) -> String {
        let Some(b) = &self.qspi_build else { return "Save flash image: no simulation run has used the Quad-SPI flash yet".into() };
        let t = if at_end { None } else { Some(self.cursor_ns.saturating_mul(1000)) };
        match boardsim::qspi::save(b, t, out) {
            Ok(n) => format!("Saved the flash image to {} ({n} journal record(s) {})", out.display(), if at_end { "of the run" } else { "up to the cursor" }),
            Err(e) => format!("Save flash image: {e}"),
        }
    }
    /// A file of the source (`<offset>=<file>`, a relative path from the project): added to the files at offsets, which become the source.
    pub fn qspi_add_file(&mut self, v: &str) -> Result<String, String> {
        let base = if self.proj_dir.as_os_str().is_empty() { similera_core::fsx::current_dir().unwrap_or_default() } else { self.proj_dir.clone() };
        let (off, p) = boardsim::qspi::parse_file_arg(v, &base)?;
        if !p.fs_is_file() { return Err(format!("file not found: {}", p.display())); }
        let c = self.flash_cfg();
        let mut files = match std::mem::take(&mut c.src) { boardsim::qspi::FlashSrc::Files(v) => v, _ => vec![] };
        files.retain(|f| f.0 != off);
        files.push((off, p.clone()));
        files.sort_by_key(|f| f.0);
        c.src = boardsim::qspi::FlashSrc::Files(files);
        Ok(format!("Quad-SPI flash: {} at {off:06X}h added to the source; used at the next Reset flash (or the first run)", p.display()))
    }
    /// The Ethernet settings (from the panel and the hooks; `None` in the timeline is the default).
    pub fn eth_cfg(&mut self) -> &mut boardsim::eth::EthCfg { self.timeline.eth.get_or_insert_with(Default::default) }
    /// The PHY's log of the last run with the PHY (read again when the file grows, as in a live run).
    pub fn eth_log_text(&mut self) -> Option<&str> {
        let f = self.eth_build.as_ref()?.join(boardsim::eth::LOG);
        let len = similera_core::fsx::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if self.eth_log.as_ref().map_or(true, |l| l.0 != f || l.1 != len) { self.eth_log = Some((f.clone(), len, similera_core::fsx::read_to_string(&f).unwrap_or_default())); }
        self.eth_log.as_ref().map(|l| l.2.as_str())
    }
    /// The frames of the PHY's journal (read again when the file grows).
    pub fn eth_frames(&mut self) -> Option<&Vec<boardsim::eth::JFrame>> {
        let f = self.eth_build.as_ref()?.join(boardsim::eth::JNL);
        let len = similera_core::fsx::metadata(&f).map(|m| m.len()).unwrap_or(0);
        if self.eth_jnl.as_ref().map_or(true, |j| j.0 != len) { self.eth_jnl = Some((len, boardsim::eth::records(&similera_core::fsx::read(&f).unwrap_or_default()))); }
        self.eth_jnl.as_ref().map(|j| &j.1)
    }
    /// The PHY as at the cursor, from its log (report 68 section 3.10); `None` without a run with the PHY.
    pub fn eth_state(&mut self) -> Option<boardsim::eth::PhyState> {
        let t = self.cursor_ns.saturating_mul(1000);
        let log = self.eth_log_text()?;
        if log.is_empty() { return None; }
        Some(boardsim::eth::state_at(&boardsim::eth::log_lines(log), t))
    }
    /// A frame from the PC (`<kind>[,<args>][,badfcs][,rxer=<n>]`, as `--eth-send` without the time) at `t`: recorded in the timeline; in a
    /// live run written to the RX file at once (before the frame count that makes it due reaches the run). A frame is never put before the
    /// last one already queued (the RX file is read in order). Returns the status line.
    pub fn eth_send(&mut self, t: u64, s: &str) -> String {
        match boardsim::eth::parse_send(s) { Ok(x) => self.eth_send_one(t, &x), Err(e) => format!("Ethernet: {e}") }
    }
    fn eth_send_one(&mut self, t: u64, send: &boardsim::eth::Send) -> String {
        let base = if self.proj_dir.as_os_str().is_empty() { similera_core::fsx::current_dir().unwrap_or_default() } else { self.proj_dir.clone() };
        let live = self.live();
        let c = self.eth_cfg();
        let t = t.max(c.frames.last().map_or(0, |f| f.t_ns));
        match c.send(t, send, &base) {
            Ok(v) => {
                if live { if let Some(b) = &self.eth_build { if let Err(e) = boardsim::eth::append_rx(&b.join(boardsim::eth::RX_FILE), &v) { return format!("Ethernet: {e}"); } } }
                let what: Vec<String> = v.iter().map(|f| f.what.clone()).collect();
                format!("Ethernet: {} frame(s) from the PC at {} ({}){}", v.len(), fmt_ns(t), what.join("; "), if live { "" } else { " (Simulate to see it)" })
            }
            Err(e) => format!("Ethernet: {e}"),
        }
    }
    /// Save capture: the journal's frames up to the cursor as a pcap file; returns the status line.
    pub fn eth_save(&mut self, out: &std::path::Path) -> String {
        let t = self.cursor_ns.saturating_mul(1000);
        let Some(fs) = self.eth_frames().cloned() else { return "Save capture: no simulation run has used the Ethernet PHY yet".into() };
        match boardsim::eth::save_pcap(&fs, Some(t), out) {
            Ok(n) => format!("Saved {n} frame(s) up to the cursor to {}", out.display()),
            Err(e) => format!("Save capture: {e}"),
        }
    }
    /// The hooks of the Ethernet PHY (report 68 section 3.8): `ethsend=<time>,<kind>,...` (`@` for the input time), `ethcable=<time>,in|out`,
    /// `ethpartner=`, `ethtiming=`, `ethpc=<mac>,<ip>`, `ethboard=`, `ethreplies=on|off`, `ethsave=<file>`, `ethsel=<n>`; `None` when `c` is
    /// not one of them.
    fn eth_hook(&mut self, c: &str) -> Option<String> {
        let (k, v) = c.split_once('=')?;
        let r: Result<String, String> = match k {
            "ethsend" => {
                let (t, rest) = v.split_once(',').unwrap_or((v, ""));
                let t = if t.trim() == "@" { Ok(self.input_time()) } else { boardsim::parse_time(t.trim()) };
                t.map(|t| self.eth_send(t, rest))
            }
            "ethcable" => boardsim::eth::parse_cable(v).map(|(t, on)| { self.eth_cfg().set_cable(t, on); format!("Ethernet: cable {} at {}", if on { "in" } else { "out" }, fmt_ns(t)) }),
            "ethpartner" => boardsim::eth::Partner::parse(v).ok_or(format!("ethpartner={v}: expected 100fd, 100hd, 10fd or 10hd")).map(|p| { self.eth_cfg().partner = p; String::new() }),
            "ethtiming" => boardsim::eth::Timing::parse(v).ok_or(format!("ethtiming={v}: expected scaled or realistic")).map(|x| { self.eth_cfg().timing = x; String::new() }),
            "ethpc" => boardsim::eth::parse_addr(v).map(|(m, i)| { let c = self.eth_cfg(); c.pc_mac = m; c.pc_ip = i; String::new() }),
            "ethboard" => boardsim::eth::parse_addr(v).map(|(m, i)| { let c = self.eth_cfg(); c.board_mac = m; c.board_ip = i; String::new() }),
            "ethreplies" => match v.trim() { "on" => Ok(true), "off" => Ok(false), _ => Err(format!("ethreplies={v}: expected on or off")) }.map(|x| { self.eth_cfg().replies = x; String::new() }),
            "ethsave" => Ok(self.eth_save(std::path::Path::new(v))),
            "ethsel" => v.trim().parse::<usize>().map_err(|_| format!("ethsel={v}: a frame number")).map(|n| { self.eth_sel = Some(n); String::new() }),
            "ethbridge" => match v.trim() { "on" => Ok(true), "off" => Ok(false), _ => Err(format!("ethbridge={v}: expected on or off")) }.map(|x| { self.eth_bridge_on = x; String::new() }),
            "ethbridgeports" => boardsim::bridge::parse_ports(v).map(|_| { self.eth_bridge_ports = v.trim().to_string(); String::new() }),
            _ => return None,
        };
        Some(r.unwrap_or_else(|e| e))
    }
    /// An XADC input from the panel or a hook: recorded at `t`; returns the status line.
    pub fn set_xadc(&mut self, t: u64, ch: u8, w: boardsim::Wave) -> String {
        self.timeline.set_xadc(t, ch, w);
        format!("{}: recorded in the timeline{}", xadc_ev_text(&(t, ch, self.timeline.xadc_at(ch, t))), if self.live() { "" } else { " (Simulate to see it)" })
    }
    /// Save card image: the source of the last run's card with the blocks the design wrote, into `out`; returns the status line.
    pub fn sd_save(&self, out: &std::path::Path) -> String {
        let Some(b) = &self.sd_build else { return "Save card image: no simulation run has used the microSD card yet".into() };
        match boardsim::sd_save(b, out) {
            Ok(n) => format!("Saved the card image to {} ({n} block(s) written by the design{})", out.display(), if self.live() { ", up to the last one flushed" } else { "" }),
            Err(e) => format!("Save card image: {e}"),
        }
    }
    /// The card's source from text (`sd=`, the path field): a folder, an image, `blank:<n>MiB` or `none`; a relative path from the project.
    pub fn set_sd_text(&mut self, v: &str) -> Result<String, String> {
        let base = if self.proj_dir.as_os_str().is_empty() { similera_core::fsx::current_dir().unwrap_or_default() } else { self.proj_dir.clone() };
        let src = boardsim::parse_sd(v, &base)?;
        let s = format!("microSD card: {}: from the next run{}", boardsim::sd_text(&src), if self.live() { " (this live run keeps its card)" } else { "" });
        self.timeline.sd_card().src = Some(src);
        Ok(s)
    }
    /// Type `text` on the PS/2 keyboard: at the live end in a live run, else at the cursor (one key packet after another).
    pub fn ps2_type(&mut self, text: &str) -> Result<u64, String> {
        if text.is_empty() { return Err("nothing to type: write some text first".into()); }
        let t = if self.live() { self.replay.as_ref().map_or(0, |r| r.end_ns) } else { self.cursor_ns };
        let mut tl = self.timeline.clone();
        let end = tl.ps2_type(t, &String::from_utf8_lossy(&boardsim::unescape(text)))?;
        self.timeline = tl;
        Ok(end)
    }
    fn set_replay(&mut self, r: Replay) {
        self.changes = r.output_changes();
        // play the whole run in about ten seconds: the largest speed not above a tenth of the run
        let tenth = (r.end_ns / 10).max(1);
        self.speed = SPEEDS.iter().rposition(|s| *s <= tenth).unwrap_or(0);
        self.cursor_ns = if std::mem::take(&mut self.cursor_to_end) { r.end_ns } else { 0 }; self.playing = false;
        self.serial = None;
        self.runs += 1;
        self.shown_live = false;
        self.replay = Some(r);
    }
    /// Step to the next (or previous) change of an output; returns false at the end.
    pub fn step(&mut self, fwd: bool) -> bool {
        let t = self.cursor_ns;
        let n = if fwd { self.changes.iter().copied().find(|c| *c > t) } else { self.changes.iter().rev().copied().find(|c| *c < t) };
        match n { Some(c) => { self.cursor_ns = c; true } None => false }
    }
    /// Commands of the test hook (`SIMILERA_INJECT` lines `board:<cmd>`): `run=<time>`, `press=<time>`, `param=<NAME>=<value>`, `cursor=<time>`,
    /// `step`, `back`, `end`, `inputs=on|off`, `set=<res>=<0|1>@<time>`, `baud=<n>`, `send=<text>@<time>`, `stop`, the PS/2 keyboard's
    /// `ps2key=<name>@<time>[+<hold>]`, `ps2type=<text>@<time>`, `ps2=on|off|fast|slow@<time>`, `arrows=ps2|buttons`; `go` returns true (the shell
    /// then starts the run).
    pub fn test_cmd(&mut self, cmd: &str, map: Option<&BoardMap>) -> bool {
        let c = cmd.trim();
        if c == "go" { return true; }
        if c == "live" { self.want_live = true; return true; }
        if let Some(v) = c.strip_prefix("settings=") { self.show_settings = v == "on"; return false; }
        if let Some(v) = c.strip_prefix("refresh=") { self.live_refresh = if v == "auto" { 0 } else { v.parse().unwrap_or(0) }; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("netlist=") { self.netlist_cmp = v == "on"; return false; }
        // G-12: `forcerow=on|off`, `force=<path>=<value>` (adds the signal or sets it; forced), `release=<path>`, `unforce=<path>` (removes it)
        if let Some(v) = c.strip_prefix("forcerow=") { self.show_force = v == "on"; return false; }
        if let Some(v) = c.strip_prefix("force=") { if let Some((path, val)) = v.rsplit_once('=') { if let Err(e) = self.force_set(path, Some(val)) { self.status = e; } } return false; }
        if let Some(v) = c.strip_prefix("release=") { if let Some(r) = self.forces.iter_mut().find(|r| r.path == v) { r.on = false; } return false; }
        if let Some(v) = c.strip_prefix("unforce=") { if !self.live() { self.forces.retain(|r| r.path != v); } return false; }
        if let Some(v) = c.strip_prefix("lowprio=") { self.live_low_prio = v == "on"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("pgo=") { self.pgo = v == "on"; self.pgo_changed = true; return false; }
        if let Some(v) = c.strip_prefix("fast=") { self.fast = v == "on"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("wave=") { self.wave_coarse = v == "coarse"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("follow=") { self.follow = v == "on"; return false; }
        if let Some(v) = c.strip_prefix("keys=") { self.keys = v == "on"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("arrows=") { self.arrows_ps2 = v == "ps2"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("ps2key=") {
            // <name>@<time>[+<hold>]: a key on the PS/2 keyboard (report 62)
            if let Some((k, at)) = v.rsplit_once('@') {
                let (at, hold) = at.split_once('+').map_or((at, None), |(a, h)| (a, Some(h)));
                let r = boardsim::parse_time(at).and_then(|t| { let h = hold.map_or(Ok(self.press_ns()), boardsim::parse_time)?; self.timeline.ps2_key(t, k, h) });
                if let Err(e) = r { self.status = e; }
            }
            return false;
        }
        if let Some(v) = c.strip_prefix("ps2dev=") {
            if let Some((what, at)) = v.split_once('@') { if let Ok(t) = boardsim::parse_time(at) { self.timeline.ps2_mouse(t, what == "mouse"); } }
            return false;
        }
        if let Some(v) = c.strip_prefix("ps2wheel=") {
            if let Some((what, at)) = v.split_once('@') { if let Ok(t) = boardsim::parse_time(at) { self.timeline.ps2_wheel(t, what == "on"); } }
            return false;
        }
        if let Some(v) = c.strip_prefix("ps2move=") {
            if let Some((mv, at)) = v.rsplit_once('@') { if let Ok(t) = boardsim::parse_time(at) { let keep = self.cursor_ns; self.cursor_ns = t; if let Err(e) = self.mouse_move(mv) { self.status = e; } self.cursor_ns = keep; } }
            return false;
        }
        if let Some(v) = c.strip_prefix("mousebind=") { self.mouse_bound = v == "on"; return false; }
        if let Some(v) = c.strip_prefix("ps2type=") { if let Some((text, at)) = v.rsplit_once('@') { if let Ok(t) = boardsim::parse_time(at) { let keep = self.cursor_ns; self.cursor_ns = t; if let Err(e) = self.ps2_type(text) { self.status = e; } self.cursor_ns = keep; } } return false; }
        if let Some(v) = c.strip_prefix("ps2=") {
            // on|off|fast|slow@<time>: plug in or out, the fast clock on or off
            if let Some((what, at)) = v.split_once('@') { if let Ok(t) = boardsim::parse_time(at) { match what { "on" => self.timeline.ps2_plug(t, true), "off" => self.timeline.ps2_plug(t, false), "fast" => self.timeline.ps2_fast(t, true), _ => self.timeline.ps2_fast(t, false) } } }
            return false;
        }
        // report 63: a clock generator (`gen=jb2=1us,50%@10us-110us`, as --gen), its removal (`nogen=jb2`), a click on a Pmod pin (`pin=jb1`)
        if let Some(v) = c.strip_prefix("gen=") { if let Some(m) = map { self.status = self.set_gen_text(m, v).unwrap_or_else(|e| e); } return false; }
        if let Some(v) = c.strip_prefix("nogen=") { if let Some(b) = map.and_then(|m| m.by_res(v)) { let bit = b.bit.clone(); self.timeline.remove_gen(&bit); } return false; }
        if let Some(v) = c.strip_prefix("pin=") { if let Some(m) = map { self.status = self.pmod_click(m, v, &m.top.clone()); } return false; }
        if c == "wave" { self.want_wave = true; return false; }
        // report 65: the microSD card (`sd=` as --sd, `sdtype=hc|sc`, `sdins=0|1@<time>`; `sdsave=<file>`: Save card image)
        if let Some(v) = c.strip_prefix("sd=") { self.status = self.set_sd_text(v).unwrap_or_else(|e| e); return false; }
        if let Some(v) = c.strip_prefix("sdtype=") { if let Some(hc) = boardsim::parse_sd_type(v) { self.timeline.sd_card().hc = hc; } return false; }
        if let Some(v) = c.strip_prefix("sdins=") { if let Some((on, at)) = v.split_once('@') { if let Ok(t) = boardsim::parse_time(at) { self.timeline.sd_insert(t, on.trim() == "1"); } } return false; }
        if let Some(v) = c.strip_prefix("sdsave=") { self.status = self.sd_save(std::path::Path::new(v)); return false; }
        // report 67: the Quad-SPI flash (`flash=blank|files|bitstream`, `flashfile=<offset>=<file>`, `flashchip=`, `flashtiming=`, `flashsr1=`,
        // `flashcr1=`, `flashreset`, `flashsave=<file>` (as at the cursor), `flashaddr=<hex>` (the hex view))
        if let Some(v) = c.strip_prefix("flash=") {
            let src = match v.trim() { "blank" => Some(boardsim::qspi::FlashSrc::Blank), "bitstream" => Some(boardsim::qspi::FlashSrc::Bitstream), "files" => Some(boardsim::qspi::FlashSrc::Files(vec![])), _ => None };
            match src { Some(s) => { let c = self.flash_cfg(); if !(matches!(s, boardsim::qspi::FlashSrc::Files(_)) && matches!(c.src, boardsim::qspi::FlashSrc::Files(_))) { c.src = s; } } None => self.status = format!("flash={v}: expected blank, files or bitstream") }
            return false;
        }
        if let Some(v) = c.strip_prefix("flashfile=") { self.status = self.qspi_add_file(v).unwrap_or_else(|e| e); return false; }
        if let Some(v) = c.strip_prefix("flashchip=") { match boardsim::qspi::Chip::parse(v) { Some(x) => self.flash_cfg().chip = x, None => self.status = format!("flashchip={v}: expected fl128s or fl127s") } return false; }
        if let Some(v) = c.strip_prefix("flashtiming=") { match boardsim::qspi::Timing::parse(v) { Some(x) => self.flash_cfg().timing = x, None => self.status = format!("flashtiming={v}: expected scaled or datasheet") } return false; }
        if let Some(v) = c.strip_prefix("flashsr1=") { if let Some(x) = boardsim::qspi::parse_reg(v) { self.flash_cfg().sr1 = x; } return false; }
        if let Some(v) = c.strip_prefix("flashcr1=") { if let Some(x) = boardsim::qspi::parse_reg(v) { self.flash_cfg().cr1 = x; } return false; }
        if c == "flashreset" { let top = map.map_or(String::new(), |m| m.top.clone()); self.status = self.qspi_reset(&top); return false; }
        if let Some(v) = c.strip_prefix("flashsave=") { self.status = self.qspi_save(std::path::Path::new(v), false); return false; }
        if let Some(v) = c.strip_prefix("flashaddr=") { if let Ok(a) = u32::from_str_radix(v.trim().trim_end_matches(['h', 'H']), 16) { self.qspi_addr = a & 0xFF_FFFF; self.qspi_addr_txt = format!("{:06X}", self.qspi_addr); } return false; }
        // report 66: the XADC's inputs (`xadc=vaux3:0.5@1ms`, `xadc=vaux3:sine:0.5,0.4,1ms@0`, `dietemp=85@1ms`, as --xadc and --die-temp)
        if let Some(v) = c.strip_prefix("xadc=").map(|v| v.split_once(':').unwrap_or((v, ""))).or_else(|| c.strip_prefix("dietemp=").map(|v| ("die", v))) {
            if let Some(m) = map { self.status = match boardsim::parse_xadc(m, v.0, v.1) { Ok((ch, w, t)) => self.set_xadc(t, ch, w), Err(e) => e }; }
            return false;
        }
        // report 68: the Ethernet PHY
        if c.starts_with("eth") { if let Some(s) = self.eth_hook(c) { if !s.is_empty() { self.status = s; } return false; } }
        if let Some(v) = c.strip_prefix("allparts=") { self.all_parts = v == "on"; self.live_cfg_changed = true; return false; }
        if let Some(v) = c.strip_prefix("engine=") { self.set_engine(boardsim::Engine::from_key(v)); return false; }
        if c == "build" { self.want_build = true; return true; }
        if c == "stop" { self.stop(); }
        else if c == "step" { self.step(true); } else if c == "back" { self.step(false); }
        else if c == "end" { if let Some(r) = &self.replay { self.cursor_ns = r.end_ns; } }
        else if let Some(v) = c.strip_prefix("run=") { self.run_txt = v.into(); }
        else if let Some(v) = c.strip_prefix("press=") { self.press_txt = v.into(); }
        else if let Some(v) = c.strip_prefix("baud=") { self.baud_txt = v.into(); }
        else if let Some(v) = c.strip_prefix("send=") {
            if let (Some((text, t)), Some(m)) = (v.rsplit_once('@'), map) { match boardsim::parse_time(t).and_then(|t| self.send(m, t, text)) { Ok(()) => {} Err(e) => self.status = e } }
        }
        else if let Some(v) = c.strip_prefix("inputs=") { self.set_inputs = v == "on"; }
        else if let Some(v) = c.strip_prefix("temp=") {
            if let Some((c, t)) = v.split_once('@') { if let (Ok(c), Ok(t)) = (c.trim().parse::<f64>(), boardsim::parse_time(t)) { self.timeline.set_temp(t, c); } }
        }
        else if let Some(v) = c.strip_prefix("tilt=") {
            if let Some((rp, t)) = v.split_once('@') { if let (Some((r, p)), Ok(t)) = (rp.split_once(','), boardsim::parse_time(t)) { if let (Ok(r), Ok(p)) = (r.trim().parse::<f64>(), p.trim().parse::<f64>()) { self.timeline.set_tilt(t, r, p); } } }
        }
        else if let Some(v) = c.strip_prefix("mic=") {
            // report 71: the CLI's --mic text, one setting per command (`tone:<hz>:<level>` still works); a relative WAV path stays relative to the project
            if let Err(e) = boardsim::parse_mic(&mut self.timeline, v, None) { self.status = e; }
        }
        else if let Some(v) = c.strip_prefix("cursor=") { if let Ok(t) = boardsim::parse_time(v) { self.cursor_ns = t; } }
        else if let Some(v) = c.strip_prefix("param=") { if let Some((n, val)) = v.split_once('=') { if let Some(p) = self.params.iter_mut().find(|p| p.0 == n) { p.2 = val.into(); } else { self.params.push((n.into(), String::new(), val.into())); } } }
        else if let Some(v) = c.strip_prefix("set=") {
            if let (Some((lhs, t)), Some(m)) = (v.split_once('@'), map) { if let (Some((res, val)), Ok(t)) = (lhs.split_once('='), boardsim::parse_time(t)) { if let Err(e) = self.timeline.set(m, res, t, val == "1") { self.status = e; } } }
        }
        false
    }
    /// Takes what the worker sent; a finished run is returned once (its messages go to the Messages panel).
    fn poll(&mut self) -> Option<(Vec<Msg>, String)> {
        let mut done = None;
        let mut built = None;
        if let Some(j) = &self.job { while let Ok(e) = j.rx.try_recv() { match e { SimEv::Log(l) => self.log.push(l), SimEv::Done(r) => done = Some(*r), SimEv::Built(b) => built = Some(b) } } }
        if let Some(b) = built {
            let secs = self.job.take().map_or(0.0, |j| j.started.elapsed().as_secs_f32());
            self.vlt_checked = None;
            return Some(match b {
                Ok(b) => {
                    self.status = if b.cached { "The Verilator program of this design was already built: Simulate and Live run it.".to_string() }
                                  else { format!("Built with Verilator in {secs:.0} s. Simulate and Live now run the program; edit the design or a parameter and Build again.") };
                    self.vlt = VltState::Built(b.exe, b.kind);
                    (vec![], "Verilator build finished".to_string())
                }
                Err(e) => {
                    for l in e.lines() { self.log.push(format!("  {l}")); }
                    let stopped = e.lines().any(|l| l.trim() == "stopped");
                    self.status = if stopped { "Build stopped.".to_string() } else { format!("The Verilator build failed: {} (the log has the details)", e.lines().next().unwrap_or("")) };
                    let msgs = if stopped { vec![] } else { vec![boardsim::bsim_msg("BSIM-001", similera_core::messages::Sev::Error, format!("building the design with Verilator failed: {}", e.lines().next().unwrap_or("")))] };
                    (msgs, if stopped { "Verilator build stopped".to_string() } else { "Verilator build failed".to_string() })
                }
            });
        }
        let r = done?;
        let was_live = self.job.take().map_or(false, |j| j.live.is_some());
        self.eth_bridge = None;
        match r {
            // SIMILERA Web: a live run whose Worker had to be ended after Stop keeps the picture read so far
            Err(e) if was_live && e == "simulation stopped" && self.replay.is_some() => {
                let end = self.replay.as_ref().map_or(0, |r| r.end_ns);
                self.status = format!("Live simulation stopped after {} of simulated time (the simulator did not answer Stop and was ended). The picture shows the run up to there.", fmt_ns(end));
                self.cursor_ns = end;
                Some((vec![], format!("Live simulation stopped: {}", fmt_ns(end))))
            }
            Err(e) => { self.status = format!("The board simulation could not start: {e}"); Some((vec![], self.status.clone())) }
            Ok((run, rep)) => {
                let msgs = run.msgs.clone();
                let toast;
                match (&run.stopped, run.exit, rep) {
                    (Some(boardsim::Stopped::Cancelled), _, Ok(r)) if was_live => {
                        self.status = format!("Live simulation stopped after {} of simulated time ({:.0} s). The picture shows the run; Replay or Step through it. A live run records no sound: Simulate for the speaker.", fmt_ns(r.end_ns), run.sim_s);
                        toast = format!("Live simulation stopped: {}", fmt_ns(r.end_ns));
                        let end = r.end_ns;
                        self.set_replay(r);
                        self.shown_live = true;
                        self.cursor_ns = end;
                    }
                    (None, 0, Ok(r)) => {
                        let how = if self.engine == boardsim::Engine::Verilator { "with the Verilator program".to_string() } else { format!("(compile {:.1} s)", run.compile_s) };
                        self.status = format!("Simulated {} in {:.1} s {how}, VCD {} bytes. Replay or Step through the run.", fmt_ns(r.end_ns), run.sim_s, similera_core::simnet::grp(run.vcd_bytes));
                        toast = format!("Board simulation finished: {}", fmt_ns(r.end_ns));
                        self.set_replay(r);
                    }
                    (_, _, rep) => {
                        let why = msgs.iter().find(|m| m.sev >= similera_core::messages::Sev::Warning).map_or("it did not finish".to_string(), |m| format!("[{}] {}", m.id, m.text));
                        self.status = format!("The board simulation stopped: {why}");
                        // what was simulated up to the stop can still be looked at
                        if let Ok(r) = rep { if run.vcd_bytes > 0 { self.set_replay(r); self.status.push_str(" The picture shows the part that was simulated."); } }
                        toast = "Board simulation stopped".to_string();
                    }
                }
                self.last = Some(run);
                Some((msgs, toast))
            }
        }
    }
}

/// Start a run of the board-level simulator for `proj` on the pane's board (saves the modified sources first, like the other runs). The work
/// runs on a worker thread; the pane polls it.
pub fn start_run(st: &mut State, ctx: &egui::Context, proj: &mut Project, tools: Tools) -> Result<(), String> {
    if st.sim.running() { return Err("a board simulation is already running".into()); }
    let pack = st.pack.clone().ok_or("no board pack for the project's part (see the check row in Board Simulation)")?;
    if !has_xdc(proj) { return Err("no constraints file (.xdc): add one, so the ports are on board pins".into()); }
    // SIMILERA Web: Simulate and Live with Icarus only (Build is stopped by the shell's board_out with WEB-001 before this, and Live with
    // WEB-003 when the page has no shared memory)
    if crate::web::WEB { st.sim.engine = boardsim::Engine::Icarus; st.sim.netlist_cmp = false; st.sim.want_build = false; }
    if std::mem::take(&mut st.sim.want_build) { return start_build(st, ctx, proj, tools, pack); }
    let live = std::mem::take(&mut st.sim.want_live);
    let run_ns = if live { 0 } else { st.sim.run_ns()? };
    st.sim.load_params(proj);
    let overrides = st.sim.overrides();
    let n = proj.save_all()?;
    let map = crate::web::board_map(boardsim::map(proj, &pack), &pack);
    st.sim.proj_dir = proj.dir.clone();
    if boardsim::parts::has(&map, "sd-spi") { st.sim.sd_build = Some(proj.dir.join("build")); st.sim.sd_log = None; }
    if boardsim::parts::has(&map, "xadc") { st.sim.xadc_build = Some(proj.dir.join("build")); st.sim.xadc_log = Default::default(); }
    if boardsim::parts::has(&map, "qspi-flash") { st.sim.qspi_build = Some(proj.dir.join("build")); st.sim.qspi_log = None; st.sim.qspi_jnl = None; st.sim.qspi_view = None; }
    if boardsim::parts::has(&map, "eth-rmii") { st.sim.eth_build = Some(proj.dir.join("build")); st.sim.eth_log = None; st.sim.eth_jnl = None; st.sim.eth_sel = None; }
    let mut spec = SimSpec { run_ns, overrides: overrides.clone(), timeline: if live { st.sim.timeline.clone() } else { st.sim.stimulus(&map)? }, engine: st.sim.engine, ..Default::default() };
    let mut live_job = None;
    if live {
        // the control file starts with the values at time 0; the testbench reads it every LIVE_POLL_NS
        let build = proj.dir.join("build");
        similera_core::fsx::create_dir_all(&build).map_err(|e| format!("cannot create {}: {e}", build.display()))?;
        let ctl = build.join("board_live.txt");
        // the VCD of an earlier run would be read as the start of this one (it stays until vvp opens the file again)
        let _ = similera_core::fsx::remove_file(build.join("board.vcd"));
        let fields = boardsim::live_fields(&map);
        let line = boardsim::live_line(&map, &fields, 0, &st.sim.timeline, 0);
        similera_core::fsx::write(&ctl, boardsim::live_line(&map, &fields, 1, &st.sim.timeline, 0)).map_err(|e| format!("cannot write {}: {e}", ctl.display()))?;
        spec.live = Some(boardsim::Live { ctl: similera_core::exec::fwd(&ctl), poll_ns: boardsim::LIVE_POLL_NS });
        // G-12: the Force row's signals (Icarus only); the control file starts with the row's values
        let force_file = build.join(boardsim::FORCE_FILE);
        let mut force_paths: Vec<String> = vec![];
        if !st.sim.forces.is_empty() && st.sim.engine == boardsim::Engine::Icarus {
            force_paths = st.sim.forces.iter().map(|r| r.path.clone()).collect();
            let vals = force_vals(&st.sim.forces, &force_paths).ok_or("Force: a forced signal's value is not a number (e.g. 5, 0x1F, 8'hFF)")?;
            similera_core::fsx::write(&force_file, boardsim::force_line(1, &vals)).map_err(|e| format!("cannot write {}: {e}", force_file.display()))?;
            spec.forces = force_paths.clone();
            spec.force_file = similera_core::exec::fwd(&force_file);
        }
        let force_sent = force_vals(&st.sim.forces, &force_paths).map_or(String::new(), |v| boardsim::force_line(0, &v));
        live_job = Some(LiveJob { ctl, vcd: build.join("board.vcd"), map: map.clone(), fields, seq: 1, sent: line, read_at: None, gens: st.sim.timeline.gens.clone(), off: 0, buf: vec![], rd: None,
                                  force_paths, force_file, force_seq: 1, force_sent, speed0: None, rate: None, head: vec![] });
        st.sim.set_inputs = true;
        st.sim.follow = true;
        st.sim.playing = false;
        // the host bridge (report 73): UDP on 127.0.0.2 while the live run goes
        st.sim.eth_bridge = None;
        if st.sim.eth_bridge_on && boardsim::parts::has(&map, "eth-rmii") {
            use boardsim::bridge;
            let txt = if st.sim.eth_bridge_ports.trim().is_empty() { proj.get(bridge::PORTS_KEY).unwrap_or("5000").to_string() } else { st.sim.eth_bridge_ports.trim().to_string() };
            let ports = bridge::parse_ports(&txt).map_err(|e| format!("Bridge to 127.0.0.2: {e}"))?;
            st.sim.eth_bridge_ports = txt.clone();
            if proj.get(bridge::PORTS_KEY) != Some(txt.as_str()) { proj.set(bridge::PORTS_KEY, &txt); proj.save_proj_file()?; }
            let replies = st.sim.timeline.eth.as_ref().map_or(true, |e| e.replies);
            st.sim.eth_bridge = Some(bridge::Bridge::open(&ports, replies));
        }
    }
    // the VGA monitor's frames of the last run are not this run's (the run writes them again into a fresh folder)
    let vga_dir = proj.dir.join("build").join(boardsim::VGA_DIR);
    let _ = similera_core::fsx::remove_dir_all(&vga_dir);
    st.side.vga.reset(boardsim::parts::has(&map, "vga").then_some(vga_dir));
    let (est, _) = boardsim::estimate_for(&proj.dir.join("build"), boardsim::cycles(&map, run_ns), st.sim.engine);
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (c2, ctx2, dir) = (cancel.clone(), ctx.clone(), proj.dir.clone());
    let low = live && st.sim.live_low_prio;
    let celox = live && st.sim.celox();
    let coarse = st.sim.wave_coarse && st.sim.engine == boardsim::Engine::Verilator;
    let netlist = !live && st.sim.netlist_cmp && st.sim.engine == boardsim::Engine::Icarus;
    st.sim.log.clear();
    if n > 0 { st.sim.log.push(format!("saved {n} modified file(s) before the simulation")); }
    st.sim.status = if live { live_hint(&pack) }
                    else { format!("Running {} of simulated time (estimated {:.0} s) ...", fmt_ns(run_ns), est.max(1.0)) };
    st.sim.ran_with = Some(st.sim.ran_key());
    st.sim.ran_src = Some(boardsim::sources_key(proj));
    // SIMILERA Web: a run (Icarus, the basic parts) goes to the simulation Worker (core::webclient); a live run shares its input files and
    // the growing VCD with the page through webclient (the pane writes and reads them as on the desktop); Build is not started in the
    // browser (the shell's board_out gives WEB-001), the engine is Icarus there (engine_switch)
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (low, coarse, celox, netlist, &c2, &ctx2, &dir);
        let req = similera_core::webproto::BoardReq::of_spec(&spec, Some(&pack.id));
        let keep = similera_core::flow::Cfg::from_project(proj, &tools).keep_runs;
        let notify: similera_core::flow::Notify = { let c = ctx.clone(); Arc::new(move || c.request_repaint()) };
        let (txd, wmap) = (tx.clone(), map.clone());
        let fwd = similera_core::exec::fwd;
        let io = live_job.as_ref().map(|l| similera_core::webclient::LiveIo { inputs: vec![fwd(&l.ctl), fwd(&l.force_file)], vcd: fwd(&l.vcd), frames: fwd(&proj.dir.join("build").join(boardsim::VGA_DIR)), fast: st.sim.fast });
        similera_core::webclient::start_board(notify, &proj.dir, keep, req, io, Box::new(move |r| {
            let r = r.and_then(|b| {
                for l in &b.log { let _ = txd.send(SimEv::Log(l.clone())); }
                let mut run = b.into_run(wmap)?;
                if let Some(m) = crate::web::left_out_msg(&run.map, &similera_core::timeutil::now().hms()) { run.msgs.insert(0, m); }
                let rep = Replay::of_run(&run, run_ns);
                Ok((run, rep))
            });
            let _ = txd.send(SimEv::Done(Box::new(r)));
        }));
    }
    #[cfg(not(target_arch = "wasm32"))]
    similera_core::task::spawn(move || {
        let txl = tx.clone(); let ctxl = ctx2.clone();
        let mut log = move |l: &str| { let _ = txl.send(SimEv::Log(l.to_string())); ctxl.request_repaint(); };
        let r = Project::load(&dir).and_then(|p| {
            let mut o = boardsim::RunOpts::for_project(&p);
            o.low_priority = low;
            o.coarse_wave = coarse;
            o.celox = celox;
            if netlist {
                // G-13: the picture shows the RTL run; the compare's findings join its messages
                let nc = boardsim::run_netlist_compare(&p, &pack, &spec, &tools, &o, Some(&c2), &mut log)?;
                if let Some(c) = &nc.compare { log(&format!("netlist {} (board outputs at each clock edge)", c.summary_line())); }
                let mut run = nc.rtl;
                run.msgs = nc.msgs;
                if nc.exit != 0 && nc.compare.is_none() { run.exit = 1; }
                let rep = Replay::of_run(&run, run_ns);
                return Ok((run, rep));
            }
            boardsim::run(&p, &pack, &spec, &tools, &o, Some(&c2), &mut log).map(|run| { let rep = Replay::of_run(&run, run_ns); (run, rep) })
        });
        let _ = tx.send(SimEv::Done(Box::new(r)));
        ctx2.request_repaint();
    });
    st.sim.job = Some(SimJob { rx, cancel, started: Instant::now(), est_s: est, live: live_job, build: false });
    Ok(())
}

/// Build (Verilator): save the sources, then verilate, compile and link the design's program on a worker thread. The program serves every
/// Simulate and Live run until the design or a parameter override changes.
fn start_build(st: &mut State, ctx: &egui::Context, proj: &mut Project, tools: Tools, pack: BoardPack) -> Result<(), String> {
    let vt = similera_core::vlt::find(&tools.root)?;
    st.sim.load_params(proj);
    let overrides = st.sim.overrides();
    let n = proj.save_all()?;
    // the first build on this PC also compiles Verilator's runtime [M: 24 s, then about 8 s a design]
    let first = !similera_core::vlt::runtime_dir(&vt, similera_core::vlt::Kind::Harness).join("ok").fs_is_file();
    let est = if first { 35.0 } else { 10.0 };
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (c2, ctx2, dir) = (cancel.clone(), ctx.clone(), proj.dir.clone());
    st.sim.log.clear();
    if n > 0 { st.sim.log.push(format!("saved {n} modified file(s) before the build")); }
    st.sim.log.push(format!("Verilator build of `{}` (Verilator {}, g++ {})", proj.top, vt.verilator.display(), vt.gpp.display()));
    st.sim.status = format!("Building the Verilator program of `{}` (about {est:.0} s{}) ...", proj.top, if first { "; the first build on this PC also compiles Verilator's runtime" } else { "" });
    similera_core::task::spawn(move || {
        let txl = tx.clone(); let ctxl = ctx2.clone();
        let mut log = move |l: &str| { let _ = txl.send(SimEv::Log(l.to_string())); ctxl.request_repaint(); };
        let r = Project::load(&dir).and_then(|p| boardsim::vlt_build(&p, &pack, &overrides, &tools, Some(&c2), &mut log));
        let _ = tx.send(SimEv::Built(r));
        ctx2.request_repaint();
    });
    st.sim.job = Some(SimJob { rx, cancel, started: Instant::now(), est_s: est, live: None, build: true });
    Ok(())
}

/// Verilator: check whether the design's program is built (the shell calls it while the pane is shown and `vlt_check_due`).
pub fn vlt_check(st: &mut State, proj: &Project, tools: &Tools) {
    st.sim.vlt_checked = Some(Instant::now());
    let Some(pack) = st.pack.clone() else { return };
    if let Err(e) = similera_core::vlt::find(&tools.root) { st.sim.vlt = VltState::NoTools(e); return; }
    st.sim.load_params(proj);
    let was_built = matches!(st.sim.vlt, VltState::Built(..) | VltState::Needed { changed: true });
    st.sim.vlt = match boardsim::vlt_status(proj, &pack, &st.sim.overrides(), tools) {
        Ok(s) if s.built => VltState::Built(s.exe, s.kind),
        Ok(_) => VltState::Needed { changed: was_built },
        Err(e) => VltState::Error(e),
    };
}

/// What the pane asks the shell to do.
#[derive(Default)]
pub struct Out {
    /// Run was pressed: the shell calls `start_run` with its tool paths
    pub run: bool,    /// messages of a finished run, for the Messages panel, and a toast
    pub msgs: Vec<Msg>,
    pub toast: Option<String>,
    /// open the Serial Monitor (Simulation): its button was pressed (the shell also shows it while Board Simulation is visible)
    pub open_serial: bool,
    /// the breadboard is to be shown or hidden
    pub bread: bool,
    /// U-1: an item of the check row was clicked: where to go
    pub jump: Option<Jump>,
    /// Open in Waveform (report 63 section 3.6): the window of the board run as a VCD text, and what it is in words
    pub open_wave: Option<(String, String, Option<u32>)>,
}

/// The clock generator dialog of a Pmod input (report 63 section 3.4): the resource and the four fields as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GenDlg { pub res: String, pub period: String, pub duty: String, pub start: String, pub stop: String }
impl GenDlg {
    /// The `--gen` text of the fields (an empty start is time 0, an empty stop none).
    pub fn text(&self) -> String {
        let start = if self.start.trim().is_empty() { "0" } else { self.start.trim() };
        let stop = if self.stop.trim().is_empty() { String::new() } else { format!("-{}", self.stop.trim()) };
        format!("{}={},{}%@{start}{stop}", self.res, self.period.trim(), self.duty.trim().trim_end_matches('%'))
    }
}

pub struct State {
    pub sim: Sim,
    loaded_for: Option<String>,
    pack: Option<BoardPack>,
    layout: Option<Layout>,
    note: String,
    zoom: f32,
    pan: egui::Vec2,
    cache: Option<Cache>,
    pub show: BoardState,
    /// show the demo values (`BoardState::demo`, built from the pack's drawing when it is loaded) while there is no run
    pub demo: bool,
    pub stats: Stats,
    /// resource id under the pointer (first of the shape's list), for the state line
    pub hover: Option<String>,
    /// last drawing origin (points) and scale (points per board unit), for scripted hovering
    pub view: (f32, f32, f32),
    /// GS-20b: the selection shared with Pin Assignment
    pub probe: Probe,
    /// counts the changes of the project's `breadboard.json` (the Breadboard tab): its parts are in the map
    pub bb_rev: u64,
    /// the project's map on the board (key from `map_key` and `bb_rev`)
    map: Option<(u64, BoardMap)>,
    /// U-1: `boardsim::sources_key` of the project's texts, computed with the map
    src_key: String,
    /// resources outlined as selected in the last frame
    pub sel: Vec<String>,
    /// what the dynamic layer drew in the last frame (simulated values, demo or idle)
    pub shown: BoardState,
    /// widths (points) of the parts of the control row in the last frame they were drawn in it (`controls`)
    /// the breadboard is shown in the pane, beside the board (a project whose board can take one)
    pub bread: bool,
    w_it: [f32; It::N],
    w_run: f32,
    w_play: f32,
    /// the buttons, switches and power switch a click moves, and their animation
    pub touch: Touch,
    /// the sensor panel beside the board (temperature, tilt, microphone, speaker)
    pub side: crate::ui_sensors::Side,
    /// the sensor panel was shown in the last frame
    pub side_shown: bool,
    /// frames drawn by the pane (state line: how often it repaints)
    pub frames: u64,
    /// report 63: the Pmod input the right-click menu is for, and the open clock generator dialog
    pub menu_pin: Option<String>,
    pub gen_dlg: Option<GenDlg>,
    /// report 63 step B: the logic-analyser strip's window and rows, and where it was drawn in the last frame
    pub strip: Strip,
    pub strip_rect: Option<Rect>,
}

impl Default for State {
    fn default() -> Self { State { sim: Sim::default(), loaded_for: None, pack: None, layout: None, note: String::new(), zoom: 1.0, pan: egui::Vec2::ZERO, cache: None, show: BoardState::default(), demo: false, stats: Stats::default(), hover: None, view: (0.0, 0.0, 0.0),
        probe: Probe::default(), bb_rev: 0, map: None, src_key: String::new(), sel: vec![], shown: BoardState::default(), bread: false, w_it: It::START_W, w_run: RUN_W, w_play: 290.0, touch: Touch::default(), side: crate::ui_sensors::Side::default(), side_shown: false, frames: 0, menu_pin: None, gen_dlg: None, strip: Strip::default(), strip_rect: None } }
}

impl State {
    /// Load the board of the project's part. With no board pack for it there is no board (D7, 2026-12-10: no fallback to the Nexys A7-100T);
    /// the check row says so and Simulate is blocked.
    pub fn load_for_part(&mut self, part: &str) {
        if self.loaded_for.as_deref() == Some(part) { return; }
        self.loaded_for = Some(part.to_string());
        self.cache = None;
        self.map = None;
        let (pack, note) = (BoardPack::for_part(part), String::new());
        let found = pack.as_ref().map(Layout::for_board);
        // SIMILERA Web: the parts the browser does not simulate are not drawn (web::board_layout; unchanged on the desktop)
        self.layout = found.clone().and_then(|r| r.ok()).flatten().map(|l| match &pack { Some(b) => crate::web::board_layout(l, b), None => l });
        self.note = match (&pack, found) {
            (Some(b), Some(Err(e))) => format!("The drawing of {} is not shown: {e}", b.display_name()),
            (Some(b), Some(Ok(None))) => format!("There is no drawing for {} yet, so its board cannot be simulated. Run Simulation (the testbench) works.", b.display_name()),
            _ => note,
        };
        self.pack = pack;
    }
    pub fn state_line(&self) -> String {
        format!("board={} board_static={} board_text={} board_text_hidden={} board_dynamic={} board_build_us={} board_builds={} board_frame_us={} board_hover={} board_zoom={:.2} board_view={:.1},{:.1},{:.4} board_sel={} board_sel_bit={} board_sim_running={} board_sim_t={} board_sim_end={} board_sim_leds={:04x} board_sim_stamp={} board_sim_inputs={} board_serial_rx={} board_serial_sends={} board_temp={:.1} board_tilt={:.0},{:.0} board_mic={} board_side={} board_sound_hz={} board_plays={} board_side_shown={} board_live={} board_live_read_us={} board_frames={} board_live_every_ms={} board_frame_cpu_ms={:.1} board_live_low_prio={} board_vga_frames={} board_vga_small={} board_vga_big={} board_vga_open={} board_vga_skip={},{} board_vga_loads={} board_keys={} board_engine={} board_vlt={} board_building={} board_xadc_inputs={} board_sensor_status={}",
            self.pack.as_ref().map_or("-".to_string(), |b| b.id.clone()), self.stats.static_shapes, self.stats.static_text, self.stats.hidden_text, self.stats.dynamic_shapes,
            self.stats.build_us, self.stats.builds, self.stats.frame_us, self.hover.as_deref().unwrap_or("-"), self.zoom, self.view.0, self.view.1, self.view.2,
            if self.sel.is_empty() { "-".to_string() } else { self.sel.join(",") }, self.probe.bit.as_deref().unwrap_or("-"),
            self.sim.running() as u8, self.sim.cursor_ns, self.sim.replay.as_ref().map_or(0, |r| r.end_ns), self.layout.as_ref().map_or(0, |l| self.shown.led_bits(l)),(self.shown.stamp == SIM_STAMP) as u8, self.sim.timeline.changes.len(),
            self.sim.serial.as_ref().map_or("-".to_string(), |(_, v)| v.iter().map(|b| format!("{:02x}", b.byte)).collect::<String>()), self.sim.sends.len(),
            self.sim.timeline.temp_at(self.sim.cursor_ns), self.sim.timeline.tilt_at(self.sim.cursor_ns).0, self.sim.timeline.tilt_at(self.sim.cursor_ns).1,
            crate::ui_sensors::mic_text(&self.sim.timeline.mic).replace(' ', "_"), match self.side.tilt_view { crate::ui_sensors::TILT_3D => "3d", crate::ui_sensors::TILT_BUTTONS => "orientation", _ => "2d" },
            self.side.sound_hz().map_or("-".to_string(), |h| format!("{h:.0}")), self.side.plays, self.side_shown as u8, self.sim.live() as u8, self.sim.live_read_us, self.frames, self.sim.live_interval_ms(), self.sim.frame_cpu_ms, self.sim.live_low_prio as u8,
            self.side.vga.frames.len(), self.side.vga.shown_small.map_or("-".to_string(), |n| n.to_string()), self.side.vga.shown_big.map_or("-".to_string(), |n| n.to_string()), self.side.vga.big as u8,
            self.side.vga.small_skip(), self.side.vga.skip_big, self.side.vga.loads, self.sim.keys as u8, self.sim.engine.key(), self.sim.vlt.key(), self.sim.building() as u8, self.sim.timeline.xadc.len(), self.side.status.replace(' ', "_"))
    }
    /// Commands of the test hook (`board:<cmd>`): the sensor panel's (`side=2d|3d`, `play`, `loop=on|off`), else `Sim::test_cmd`; true: start a run.
    pub fn test_cmd(&mut self, cmd: &str, map: Option<&BoardMap>) -> bool {
        if self.side.test_cmd(cmd.trim(), &self.sim) { return false; }
        self.sim.test_cmd(cmd, map)
    }
    /// The board of the project and its drawing.
    pub fn parts(&self) -> (Option<&BoardPack>, Option<&Layout>) { (self.pack.as_ref(), self.layout.as_ref()) }
    /// The project's map on its board (the ribbon, the Breadboard tab, the test hook).
    pub fn map_of(&mut self, proj: &Project) -> Option<BoardMap> { self.load_for_part(&proj.part); self.map_for(proj) }
    /// The project's map on the board (rebuilt when the project changes; `None` without a board).
    fn map_for(&mut self, proj: &Project) -> Option<BoardMap> {
        let pack = self.pack.as_ref()?;
        let k = map_key(proj) ^ self.bb_rev.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if self.map.as_ref().map_or(true, |(mk, _)| *mk != k) { self.map = Some((k, crate::web::board_map(boardsim::map(proj, pack), pack))); self.src_key = boardsim::sources_key(proj); }
        self.map.as_ref().map(|(_, m)| m.clone())
    }
    /// The resource ids to outline for the current selection, and the line about it.
    fn resolve(&self, map: Option<&BoardMap>, top: &str) -> (Vec<String>, String) {
        // the silk name of a one-resource part (LD0, SW3, BTNC), else the `board.json` label (a segment cathode is on eight digits)
        let silk = |id: &str| self.layout.as_ref().and_then(|l| l.shapes_of(id).into_iter().find(|s| s.res.len() == 1 && !s.label.is_empty()).map(|s| s.label.clone()));
        let label = |id: &str| self.pack.as_ref().and_then(|b| b.by_id(id)).map_or(id.to_string(), |r| format!("{} (pin {})", silk(id).unwrap_or_else(|| if r.label.is_empty() { r.id.clone() } else { r.label.clone() }), r.pin));
        if let Some(res) = &self.probe.res {
            // a click on the board: the part itself, with the port bit on it if any
            let t = match map.and_then(|m| m.by_res(res)) {
                Some(b) => format!("{}: port bit {}", label(res), b.name),
                None => format!("{}: not connected (no port bit of {} is on this pin in the constraints file)", label(res), if top.is_empty() { "the top module" } else { top }),
            };
            return (vec![res.clone()], t);
        }
        let Some(bit) = &self.probe.bit else { return (vec![], String::new()) };
        match map.and_then(|m| m.by_bit(bit)) {
            Some(b) => (vec![b.res.clone()], format!("{bit} -> {}", label(&b.res))),
            None => (vec![], format!("{bit}: no pin in the constraints file, so not on the board")),
        }
    }
}

/// The board without what moves or shines, for the Breadboard tab: `o` is the corner of its circuit board, `s` points a drawing unit.
pub fn board_shapes(painter: &egui::Painter, layout: &Layout, o: Pos2, s: f32, ppp: f32, bg: C) -> Vec<Shape> {
    let mut pt = Pt { painter, o: o - vec2(PAD, PAD) * s, s, ppp, bg, out: Vec::with_capacity(1000), text: 0, hidden_text: 0 };
    for sh in layout.shapes.iter().filter(|x| !x.is_hidden()) { draw_static(&mut pt, sh); }
    pt.out
}
/// The board's own lights and buttons at the cursor, for the Breadboard tab.
#[allow(clippy::too_many_arguments)]
pub fn board_lights(painter: &egui::Painter, st: &mut State, layout: &Layout, map: Option<&BoardMap>, o: Pos2, s: f32, ppp: f32, p: &Palette) -> Vec<Shape> {
    let mut shown = st.sim.replay.as_ref().map_or_else(BoardState::default, |r| picture(r, layout, st.sim.cursor_ns, st.sim.window_ns, st.sim.threshold, p));
    if let Some(m) = map { inputs_at(&st.sim.timeline, m, st.sim.cursor_ns, &mut shown); }
    let (down, dt) = painter.ctx().input(|i| (i.pointer.primary_down(), i.stable_dt));
    if !down { st.touch.held = None; }
    if st.touch.animate(layout, &shown, dt.clamp(0.0, 0.05)) { painter.ctx().request_repaint(); }
    let mut pt = Pt { painter, o: o - vec2(PAD, PAD) * s, s, ppp, bg: p.editor, out: Vec::with_capacity(60), text: 0, hidden_text: 0 };
    for sh in &layout.shapes { draw_dynamic(&mut pt, sh, &shown, &st.touch); }
    pt.out
}

// ------------------------------------------------------------------------------------------------------------------------------- painter
/// Board units to screen points, collecting shapes.
struct Pt<'a> { painter: &'a egui::Painter, o: Pos2, s: f32, ppp: f32, bg: C, out: Vec<Shape>, text: usize, hidden_text: usize }

impl<'a> Pt<'a> {
    fn p(&self, x: f32, y: f32) -> Pos2 { pos2(self.o.x + (x + PAD) * self.s, self.o.y + (y + PAD) * self.s) }
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect { Rect::from_min_max(self.p(x, y), self.p(x + w, y + h)) }
    fn cr(&self, r: f32) -> CornerRadius { CornerRadius::same((r * self.s).round().clamp(0.0, 255.0) as u8) }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: C, r: f32) { let (rc, cr) = (self.r(x, y, w, h), self.cr(r)); self.out.push(Shape::rect_filled(rc, cr, fill)); }
    fn rect_o(&mut self, x: f32, y: f32, w: f32, h: f32, col: C, r: f32, width: f32) {
        let (rc, cr) = (self.r(x, y, w, h), self.cr(r)); self.out.push(Shape::rect_stroke(rc, cr, Stroke::new((width * self.s).max(0.6), col), StrokeKind::Inside));
    }
    fn circle(&mut self, x: f32, y: f32, r: f32, fill: C) { let c = self.p(x, y); self.out.push(Shape::circle_filled(c, r * self.s, fill)); }
    fn circle_o(&mut self, x: f32, y: f32, r: f32, col: C, width: f32) { let c = self.p(x, y); self.out.push(Shape::circle_stroke(c, r * self.s, Stroke::new((width * self.s).max(0.6), col))); }
    fn line(&mut self, pts: &[(f32, f32)], col: C, width: f32) { let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect(); self.out.push(Shape::line(v, Stroke::new((width * self.s).max(0.6), col))); }
    fn poly(&mut self, pts: &[(f32, f32)], fill: C) { let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect(); self.out.push(Shape::convex_polygon(v, fill, Stroke::NONE)); }
    fn font(&self, size: f32) -> FontId { FontId::proportional(size * self.s) }
    /// Text at (x, y) with a PIL-style anchor (`mm` centre, `lm` left middle, `rm` right middle); angle 90 = reads bottom to top.
    fn text(&mut self, x: f32, y: f32, t: &str, size: f32, col: C, bold: bool, anchor: &str, angle: f32) {
        if t.is_empty() { return; }
        if size * self.s * self.ppp < MIN_TEXT_PX { self.hidden_text += 1; return; }
        let g = self.painter.layout_no_wrap(t.to_string(), self.font(size), col);
        let (w, h) = (g.size().x, g.size().y);
        let c = self.p(x, y);
        let shapes: Vec<Shape> = if angle.abs() < 1.0 {
            let pos = match anchor { "lm" => pos2(c.x, c.y - h / 2.0), "rm" => pos2(c.x - w, c.y - h / 2.0), _ => pos2(c.x - w / 2.0, c.y - h / 2.0) };
            let mut v = vec![Shape::galley(pos, g.clone(), col)];
            if bold { v.push(Shape::galley(pos + vec2((size * self.s * 0.045).max(0.5), 0.0), g, col)); }
            v
        } else {
            // rotated a quarter turn counter-clockwise about `pos`: the galley then spans x in [0, h], y in [-w, 0]
            vec![Shape::Text(TextShape::new(pos2(c.x - h / 2.0, c.y + w / 2.0), g, col).with_angle(-std::f32::consts::FRAC_PI_2))]
        };
        self.text += 1;
        self.out.extend(shapes);
    }
    /// Width of a text in board units.
    fn text_w(&self, t: &str, size: f32) -> f32 { self.painter.layout_no_wrap(t.to_string(), self.font(size), SILK).size().x / self.s.max(1e-3) }
    fn ring(&mut self, x: f32, y: f32, r: f32, square: bool) {
        if square { self.rect(x - r, y - r, 2.0 * r, 2.0 * r, GOLD, 1.0); } else { self.circle(x, y, r, GOLD); }
        self.circle(x, y, r * 0.45, HOLE_IN);
    }
    fn glow(&mut self, x: f32, y: f32, r: f32, col: C) {
        let a = |k: u8| rgba(col.r(), col.g(), col.b(), k);
        self.circle(x, y, r * 3.2, a(40)); self.circle(x, y, r * 1.9, a(95)); self.circle(x, y, r, col); self.circle(x - r * 0.3, y - r * 0.3, r * 0.35, rgba(255, 255, 255, 170));
    }
}

fn f(s: &LShape, k: &str) -> f32 { s.num_field(k).unwrap_or(0.0) as f32 }
fn st<'s>(s: &'s LShape, k: &str) -> &'s str { s.str_field(k).unwrap_or("") }
fn b(s: &LShape, k: &str) -> bool { s.extra.get(k).and_then(|v| v.as_bool()).unwrap_or(false) }
fn strs(s: &LShape, k: &str) -> Vec<String> { s.extra.get(k).and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default() }
fn pts(s: &LShape) -> Vec<(f32, f32)> {
    s.extra.get("pts").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| { let q = p.as_array()?; Some((q.first()?.as_f64()? as f32, q.get(1)?.as_f64()? as f32)) }).collect()).unwrap_or_default()
}
fn ints(s: &LShape, k: &str) -> Vec<i64> { s.extra.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default() }

fn legs(p: &mut Pt, x: f32, y: f32, r: f32) {
    for dx in [-r - 7.0, r - 1.0] { for dy in [-r + 4.0, r - 12.0] { p.rect(x + dx, y + dy, 8.0, 8.0, MET, 1.0); } }
}

/// An LED with a size of its own: metal ends, light body; the light itself is drawn by draw_dynamic.
fn led_body(p: &mut Pt, s: &LShape) {
    let (x, y, w, h) = centred(s);
    p.rect(x, y, w, h, END_C, 1.0);
    if h > w { p.rect(x, y + h * 0.2, w, h * 0.6, rgb(244, 236, 200), 1.0); } else { p.rect(x + w * 0.2, y, w * 0.6, h, rgb(244, 236, 200), 1.0); }
}
/// The contacts around a flat chip, `qfn` on each side.
fn qfn_legs(p: &mut Pt, s: &LShape) {
    let n = f(s, "qfn").max(1.0) as usize; let (x, y, w, h) = (s.x, s.y, s.w, s.h);
    p.rect(x + 4.0, y + 6.0, w, h, shadow(), 4.0);
    let (sx, sy) = (w * 0.88 / n as f32, h * 0.88 / n as f32);
    for i in 0..n {
        let (a, b) = (x + w * 0.06 + (i as f32 + 0.25) * sx, y + h * 0.06 + (i as f32 + 0.25) * sy);
        for yy in [y - 5.0, y + h - 1.0] { p.rect(a, yy, sx * 0.5, 6.0, MET, 0.0); }
        for xx in [x - 5.0, x + w - 1.0] { p.rect(xx, b, 6.0, sy * 0.5, MET, 0.0); }
    }
}

/// The static part of one shape (port of `draw_static` in board_art.py).
fn draw_static(p: &mut Pt, s: &LShape) {
    let (x, y, w, h) = (s.x, s.y, s.w, s.h);
    let rr = s.r.unwrap_or(0.0);
    match s.kind.as_str() {
        "pcb" if st(s, "color") == "black" => { p.rect(x + 8.0, y + 10.0, w, h, shadow(), rr); p.rect(x, y, w, h, BPCB_EDGE, rr); p.rect(x + 3.0, y + 3.0, w - 6.0, h - 6.0, BPCB, rr - 3.0); }
        "pcb" => { p.rect(x + 8.0, y + 10.0, w, h, shadow(), rr); p.rect(x, y, w, h, PCB_EDGE, rr); p.rect(x + 5.0, y + 5.0, w - 10.0, h - 10.0, PCB, rr - 3.0); }
        "pour" => p.rect(x, y, w, h, POUR, 3.0),
        "trace" => p.line(&pts(s), if st(s, "color") == "black" { BTRACE } else { TRACE }, 2.0),
        "silkline" => p.line(&pts(s), SILK, 1.5),
        "hole" => { p.circle(x, y, rr, SILK_DIM); p.circle(x, y, rr - 3.0, GOLD); let bg = p.bg; p.circle(x, y, rr * 0.55, bg); }
        "via" => { p.circle(x, y, rr, GOLD_D); p.circle(x, y, rr * 0.45, rgb(14, 30, 18)); }
        "silk" => p.text(x, y, st(s, "text"), f(s, "size"), if b(s, "dim") { SILK_DIM } else { SILK }, b(s, "bold"), st(s, "anchor"), f(s, "angle")),
        "boxlabel" => {
            let lines = strs(s, "lines"); let sz = f(s, "size");
            let tw = lines.iter().map(|t| p.text_w(t, sz)).fold(0.0, f32::max) * 1.08 + 10.0; let th = lines.len() as f32 * sz * 1.15 + 6.0;
            p.rect(x - tw / 2.0, y - th / 2.0, tw, th, SILK, 1.5);
            for (i, t) in lines.iter().enumerate() { p.text(x, y - th / 2.0 + 3.0 + sz * 1.15 * (i as f32 + 0.5), t, sz, PCB_EDGE, true, "mm", 0.0); }
        }
        "switch" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, BLK, 3.0); p.rect(x + 2.0, y, w - 4.0, 16.0, rgb(96, 66, 50), 2.0);
            p.rect(x + 16.0, y + 34.0, w - 32.0, h - 56.0, BLK_LO, 2.0);
        }
        "led" if w > 0.0 => led_body(p, s),
        "led" => p.rect(x - 9.0, y - 5.0, 18.0, 10.0, rgb(226, 222, 210), 1.5),
        "rgbled" if w > 0.0 => led_body(p, s),
        "rgbled" => p.rect(x - 10.0, y - 10.0, 20.0, 20.0, rgb(226, 224, 216), 2.0),
        "status_led" if w > 0.0 => { led_body(p, s); if b(s, "on") { p.glow(x, y, rr, led_col(s)); } }
        "status_led" => {
            p.rect(x - 8.0, y - 4.0, 16.0, 8.0, rgb(226, 222, 210), 1.5);
            if !s.label.is_empty() { p.text(x, y - 16.0, &s.label, 12.0, SILK, true, "mm", 0.0); }
            let (r, sub) = (st(s, "ref").to_string(), st(s, "sub").to_string());
            if sub == "right" { p.text(x + 14.0, y + 6.0, &r, 9.0, SILK, false, "lm", 0.0); }
            else { p.text(x, y + 14.0, &r, 8.0, SILK, false, "mm", 0.0); if !sub.is_empty() { p.text(x, y + 26.0, &sub, 8.0, SILK, false, "mm", 0.0); } }
        }
        "seg7_module" => {
            p.rect(x + 5.0, y + 6.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, SEG_FRAME, 3.0); p.rect(x + 5.0, y + 10.0, w - 10.0, h - 15.0, SEG_FACE, 2.0);
            let c = f(s, "colon"); p.circle(c, y + 48.0, 4.0, SEG_OFF); p.circle(c - 3.0, y + 80.0, 4.0, SEG_OFF);
        }
        "button" if w > 0.0 => {
            // a flat push button on four feet: metal frame, light cap (drawn by draw_dynamic, it goes down)
            let (bx, by, _, _) = centred(s);
            p.rect(bx + 3.0, by + 5.0, w, h, shadow(), 4.0);
            for lx in [bx - 12.0, bx + w - 4.0] { for ly in [by + h * 0.14, by + h * 0.86 - 13.0] { p.rect(lx, ly, 16.0, 13.0, MET, 1.5); } }
            p.rect(bx, by, w, h, MET_D, 5.0); p.rect(bx + 2.0, by + 2.0, w - 4.0, h - 4.0, MET_L, 4.0); p.rect(bx + 5.0, by + 5.0, w - 10.0, h - 10.0, MET, 3.0);
            p.text(bx + w + 22.0, y, &s.label, 22.0, SILK, true, "mm", 90.0);
        }
        "button" => {
            let r = rr; p.rect(x - r + 4.0, y - r + 5.0, 2.0 * r, 2.0 * r, shadow(), 3.0); legs(p, x, y, r);
            p.rect(x - r, y - r, 2.0 * r, 2.0 * r, BLK_MID, 3.0); p.rect(x - r + 3.0, y - r + 3.0, 2.0 * r - 6.0, 2.0 * r - 6.0, rgb(54, 54, 58), 2.0);
            // the cap (PROG too) is drawn by draw_dynamic, which animates the press
            let pin = st(s, "pin").to_string();
            if b(s, "pin_right") { p.text(x + r + 10.0, y + 20.0, &format!("({pin})"), 10.0, SILK, false, "lm", 0.0); }
            if b(s, "two_lines") { p.text(x, y + r + 14.0, &s.label, 11.0, SILK, false, "mm", 0.0); p.text(x, y + r + 28.0, &format!("({pin})"), 11.0, SILK, false, "mm", 0.0); }
            else if !pin.is_empty() && !b(s, "pin_right") { p.text(x, y + r + 14.0, &format!("{} ({pin})", s.label), 11.0, SILK, false, "mm", 0.0); }
            else { p.text(x, y + r + 14.0, &s.label, 11.0, SILK, false, "mm", 0.0); }
        }
        "pmod" => {
            let left = st(s, "side") == "left"; let hw = 105.0;
            p.rect(x + 4.0, y + 5.0, hw, h, shadow(), 3.0); p.rect(x, y, hw, h, BLK, 3.0); p.rect(x + 6.0, y + 6.0, hw - 12.0, h - 12.0, BLK_MID, 2.0);
            let px0 = if left { x + hw + 22.0 } else { x - 22.0 }; let px1 = if left { px0 + 34.0 } else { px0 - 34.0 };
            p.rect_o(px0.min(px1) - 12.0, y + 6.0, (px1 - px0).abs() + 24.0, h - 12.0, SILK, 3.0, 1.5);
            for i in 0..6 {
                let gy = y + 20.0 + i as f32 * 29.0; let edge = if left { x + hw } else { x };
                p.line(&[(edge, gy), (px1, gy)], GOLD, 4.0);
                p.ring(px0, gy, 6.0, if left { i == 5 } else { i == 0 }); p.ring(px1, gy, 6.0, false);
            }
            let names = strs(s, "names"); let nx = if left { px1 + 16.0 } else { px1 - 16.0 }; let a = if left { "lm" } else { "rm" };
            let n = |i: usize| names.get(i).cloned().unwrap_or_default();
            if left { p.text(nx, y + 20.0, &n(0), 11.0, SILK, false, a, 0.0); p.text(nx, y + 49.0, &n(1), 11.0, SILK, false, a, 0.0); p.text(px1 + 12.0, y + 165.0, "1", 10.0, SILK, false, a, 0.0); }
            else { p.text(nx, y + 136.0, &n(0), 11.0, SILK, false, a, 0.0); p.text(nx, y + 165.0, &n(1), 11.0, SILK, false, a, 0.0); p.text(px1 - 10.0, y + 6.0, "1", 10.0, SILK, false, a, 0.0); }
            p.text((px0 + px1) / 2.0, y + h + 12.0, &s.label, 12.0, SILK, true, "mm", 0.0);
            for (i, t) in strs(s, "xadc").iter().enumerate() { p.text(px1 - 16.0 - if i % 2 == 0 { 0.0 } else { 6.0 }, y + 14.0 + i as f32 * 13.5, t, 9.0, SILK, false, "rm", 0.0); }
        }
        "usb_micro" => {
            p.rect(x + 3.0, y + 4.0, w, h, shadow(), 4.0);
            for ly in [y + 6.0, y + h - 14.0] { p.rect(x + w - 4.0, ly, 14.0, 8.0, MET_D, 1.0); }
            p.rect(x, y, w, h, MET, 5.0); p.rect(x + 6.0, y + 8.0, w - 16.0, h - 16.0, MET_L, 3.0); p.rect(x + 2.0, y + 30.0, 10.0, h - 60.0, MET_D, 2.0);
            for i in 0..3 { p.rect(x + w - 22.0, y + 30.0 + i as f32 * 12.0, 6.0, 6.0, MET_D, 1.0); }
        }
        "dc_jack" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 4.0); p.rect(x - 4.0, y, w + 8.0, 66.0, BLK, 4.0);
            p.rect(x, y + 60.0, w, h - 60.0, BLK, 4.0); p.rect(x + 18.0, y + 66.0, w - 36.0, h - 100.0, BLK_MID, 3.0); p.rect(x + 30.0, y + 70.0, 14.0, h - 110.0, BLK_HI, 2.0);
            p.rect(x + 22.0, y + h - 30.0, 30.0, 18.0, MET, 2.0); p.rect(x + w - 52.0, y + h - 30.0, 30.0, 18.0, MET, 2.0);
        }
        "power_switch" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, BLK, 3.0); p.rect(x + 14.0, y + 16.0, w - 28.0, h - 32.0, BLK_LO, 2.0); // the lever is drawn by draw_dynamic (it slides)
        }
        "usb_a" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 3.0);
            for i in 0..4 { p.rect(x + 22.0 + i as f32 * 32.0, y + h - 6.0, 10.0, 30.0, MET, 1.0); }
            p.rect(x - 8.0, y + h - 50.0, 10.0, 24.0, MET_D, 1.0); p.rect(x + w - 2.0, y + h - 50.0, 10.0, 24.0, MET_D, 1.0);
            p.rect(x, y, w, h, MET, 3.0); p.rect(x + 6.0, y + 6.0, w - 12.0, h - 12.0, MET_L, 2.0);
            // the embossed arch, as three convex pieces (egui fills convex polygons only)
            for ax in [x + 22.0, x + 92.0] {
                p.poly(&[(ax, y + 95.0), (ax + 10.0, y + 18.0), (ax + 16.0, y + 30.0), (ax + 10.0, y + 95.0)], MET_D);
                p.poly(&[(ax + 10.0, y + 18.0), (ax + 30.0, y + 18.0), (ax + 24.0, y + 30.0), (ax + 16.0, y + 30.0)], MET_D);
                p.poly(&[(ax + 30.0, y + 18.0), (ax + 40.0, y + 95.0), (ax + 30.0, y + 95.0), (ax + 24.0, y + 30.0)], MET_D);
            }
            p.line(&[(x + 8.0, y + h - 18.0), (x + w - 8.0, y + h - 18.0)], MET_D, 2.0);
        }
        "rj45" => {
            p.rect(x - 12.0, y + h - 30.0, w + 4.0, 88.0, rgb(92, 112, 102), 3.0); p.rect(x - 4.0, y + h + 14.0, w - 12.0, 30.0, rgb(128, 148, 138), 2.0);
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, MET, 3.0); p.rect(x + 8.0, y + 8.0, w - 16.0, h - 24.0, MET_L, 2.0);
            for i in 0..4 { p.line(&[(x + 16.0, y + 30.0 + i as f32 * 8.0), (x + w - 16.0, y + 30.0 + i as f32 * 8.0)], MET_D, 1.0); }
            p.rect(x + 20.0, y + h - 46.0, w - 40.0, 22.0, MET_D, 2.0);
        }
        "vga" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 4.0);
            let m = x + w / 2.0;
            p.poly(&[(m - 95.0, y + 62.0), (m - 80.0, y), (m + 80.0, y), (m + 95.0, y + 62.0)], MET); p.poly(&[(m - 82.0, y + 60.0), (m - 72.0, y + 12.0), (m + 72.0, y + 12.0), (m + 82.0, y + 60.0)], MET_L);
            for hx in [x + 50.0, x + w - 50.0] {
                p.poly(&[(hx - 22.0, y + 46.0), (hx - 11.0, y + 22.0), (hx + 11.0, y + 22.0), (hx + 22.0, y + 46.0), (hx + 11.0, y + 66.0), (hx - 11.0, y + 66.0)], MET_D);
                p.circle(hx, y + 44.0, 7.0, MET_L);
            }
            p.rect(x, y + 62.0, w, 54.0, BLK, 4.0); p.rect(x + 4.0, y + 66.0, w - 8.0, 10.0, BLK_HI, 2.0);
            p.rect(x + 40.0, y + 112.0, w - 80.0, h - 140.0, BLK, 4.0); p.rect(x + 100.0, y + 120.0, w - 200.0, h - 160.0, BLK_MID, 4.0);
            for hx in [x + 10.0, x + w - 62.0] {
                p.rect(hx, y + 112.0, 52.0, 136.0, MET_D, 4.0); p.rect(hx + 8.0, y + 120.0, 36.0, 120.0, MET, 3.0);
                for t in 0..6 { p.line(&[(hx + 10.0, y + 132.0 + t as f32 * 18.0), (hx + 42.0, y + 132.0 + t as f32 * 18.0)], MET_D, 2.0); }
            }
            for i in 0..5 { p.rect(x + w / 2.0 - 75.0 + i as f32 * 34.0, y + h - 28.0, 14.0, 26.0, MET, 1.0); }
        }
        "audio_jack" => {
            p.rect(x + 4.0, y + 5.0, w, h, shadow(), 4.0); p.rect(x + 28.0, y, w - 56.0, 60.0, BLK, 4.0); p.rect(x + 40.0, y + 4.0, 10.0, 52.0, BLK_HI, 2.0);
            p.rect(x, y + 50.0, w, h - 50.0, BLK, 4.0); p.rect(x + 10.0, y + 60.0, w - 20.0, h - 80.0, BLK_MID, 3.0);
            for i in 0..3 { p.rect(x + 18.0 + i as f32 * 32.0, y + h - 10.0, 14.0, 18.0, MET, 1.0); }
            p.circle(x + w + 12.0, y + h + 20.0, 7.0, GOLD); p.circle(x + w + 12.0, y + h + 20.0, 3.0, HOLE_IN); p.text(x + w + 12.0, y + h + 4.0, "J7", 9.0, SILK, false, "mm", 0.0);
        }
        "fpga" if s.extra.contains_key("qfn") => {
            qfn_legs(p, s); p.rect(x, y, w, h, CHIP_EDGE, 4.0); p.rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, BLK_MID, 3.0);
            p.circle(x + 18.0, y + 18.0, 5.0, BLK_HI); p.text(x + w / 2.0, y + h / 2.0, &s.label, 38.0, rgb(178, 180, 186), false, "mm", 0.0);
        }
        "fpga" => {
            p.rect(x + 5.0, y + 6.0, w, h, shadow(), 4.0); p.rect(x, y, w, h, BLK, 5.0); p.rect(x + 4.0, y + 4.0, w - 8.0, h - 8.0, BLK_MID, 4.0);
            p.rect(x + 30.0, y + 40.0, w - 60.0, h - 80.0, rgb(236, 236, 232), 6.0); p.text(x + w / 2.0, y + h / 2.0, &s.label, 22.0, rgb(40, 120, 70), true, "mm", 0.0);
            p.circle(x + 14.0, y + 14.0, 3.0, BLK_HI);
        }
        "chip" if st(s, "look") == "crystal" => {
            // a clock crystal: ceramic base with gold edges, metal lid
            p.rect(x + 2.0, y + 3.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, GOLD, 3.0); p.rect(x + 3.0, y + 3.0, w - 6.0, h - 6.0, MET_L, 4.0); p.rect(x + 6.0, y + 6.0, w - 12.0, h - 12.0, MET, 3.0);
        }
        "chip" if st(s, "look") == "coil" => {
            p.rect(x + 2.0, y + 3.0, w, h, shadow(), 3.0); p.rect(x, y, w, h, MET, 3.0);
            if w > 50.0 { p.rect(x + 5.0, y, w - 10.0, h, rgb(86, 88, 94), 8.0); p.circle(x + w / 2.0, y + h / 2.0, w * 0.32, rgb(112, 114, 120)); } else { p.rect(x + w * 0.2, y, w * 0.6, h, rgb(70, 72, 80), 1.0); }
        }
        "chip" if st(s, "look") == "diode" => { p.rect(x + w * 0.25, y - 7.0, w * 0.5, h + 14.0, MET, 1.0); p.rect(x, y, w, h, CHIP_EDGE, 2.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK, 2.0); p.rect(x + 1.5, y + h * 0.14, w - 3.0, h * 0.12, SILK_DIM, 0.0); }
        "chip" if s.extra.contains_key("qfn") => { qfn_legs(p, s); p.rect(x, y, w, h, CHIP_EDGE, 3.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK_MID, 2.0); p.circle(x + 9.0, y + 9.0, 3.0, BLK_HI); }
        "chip" if st(s, "feet") == "bottom" => {
            // three feet below, `legs` above (one: in the middle)
            let n = f(s, "legs");
            for i in 0..3 { let xx = x + w * (0.16 + 0.34 * i as f32) - 4.0; if (i == 1) == (n < 2.0) || n > 2.0 { p.rect(xx, y - 11.0, 8.0, 12.0, MET, 1.0); } if i != 1 || n > 1.0 { p.rect(xx, y + h - 1.0, 8.0, 12.0, MET, 1.0); } }
            p.rect(x, y, w, h, CHIP_EDGE, 2.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK, 2.0);
        }
        "chip" if f(s, "legs") == 1.0 => {
            // a regulator with one foot on the left and two on the right
            p.rect(x - 11.0, y + h * 0.5 - 4.0, 12.0, 8.0, MET, 1.0); for k in [0.16, 0.84] { p.rect(x + w - 1.0, y + h * k - 4.0, 12.0, 8.0, MET, 1.0); }
            p.rect(x, y, w, h, CHIP_EDGE, 2.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK, 2.0);
        }
        "chip" if s.extra.contains_key("legs") => {
            for i in 0..3 { let yy = y + h * (0.16 + 0.34 * i as f32) - 4.0; if i != 1 || f(s, "legs") > 2.0 { p.rect(x - 11.0, yy, 12.0, 8.0, MET, 1.0); } p.rect(x + w - 1.0, yy, 12.0, 8.0, MET, 1.0); }
            p.rect(x, y, w, h, CHIP_EDGE, 2.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK, 2.0);
        }
        "chip" => {
            p.rect(x + 3.0, y + 4.0, w, h, shadow(), 3.0);
            if b(s, "soic") { for i in 0..4 { let yy = y + 3.0 + i as f32 * (h - 6.0) / 4.0; p.rect(x - 5.0, yy, 6.0, 3.0, MET, 0.5); p.rect(x + w - 1.0, yy, 6.0, 3.0, MET, 0.5); } }
            p.rect(x, y, w, h, BLK, 2.0); p.rect(x + 3.0, y + 3.0, w - 6.0, h - 6.0, BLK_MID, 2.0); p.circle(x + 6.0, y + 6.0, 1.8, BLK_HI);
        }
        "pinrow" => {
            // plated holes, the first one square (`square`: another one, -1 none); the pin numbers stand outside the board, where the real one has none on this side
            let (n, pt, names) = (f(s, "n") as usize, f(s, "pitch"), strs(s, "names"));
            let col = if p.bg.r() as u32 + p.bg.g() as u32 + p.bg.b() as u32 > 384 { rgb(70, 74, 80) } else { rgb(196, 200, 206) };
            for i in 0..n {
                let cx = x + i as f32 * pt;
                if i as f32 == s.extra.get("square").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 { p.rect(cx - rr, y - rr, 2.0 * rr, 2.0 * rr, GOLD, 1.5); } else { p.circle(cx, y, rr, GOLD); }
                p.circle(cx, y, rr * 0.62, PLASTIC_W); p.circle(cx, y, rr * 0.55, HOLE_IN);
                p.text(cx, { let d = s.extra.get("names_off").and_then(|v| v.as_f64()).unwrap_or(46.0) as f32; if st(s, "names_side") == "top" { y - d } else { y + d } }, names.get(i).map_or("", |t| t), 18.0, col, false, "mm", 0.0);
            }
        }
        "usb_c" => {
            // the socket lies on the board and opens to the left
            p.rect(x + 4.0, y + 6.0, w, h, shadow(), 10.0);
            for ly in [y - 6.0, y + h - 8.0] { p.rect(x + w * 0.42, ly, 26.0, 14.0, MET_D, 3.0); p.rect(x + w - 24.0, ly, 22.0, 14.0, MET_D, 3.0); }
            for i in 0..12 { p.rect(x + w - 2.0, y + h * 0.16 + i as f32 * h * 0.057, 14.0, 6.0, MET, 0.5); }
            p.rect(x, y, w, h, MET_D, 9.0); p.rect(x + 2.0, y + 3.0, w - 4.0, h - 6.0, MET, 8.0); p.rect(x + 2.0, y + 12.0, w - 6.0, h * 0.2, MET_L, 6.0);
            p.rect(x, y + 4.0, 5.0, h - 8.0, BLK_HI, 2.0);
            for ly in [y + h * 0.3, y + h * 0.62] { p.rect(x + w * 0.42, ly, w * 0.3, 13.0, MET_D, 4.0); p.rect(x + w * 0.45, ly + 3.0, w * 0.24, 7.0, MET_L, 3.0); }
            p.line(&[(x + w * 0.84, y + 6.0), (x + w * 0.84, y + h - 6.0)], MET_D, 2.0);
        }
        "hdmi" => {
            // the socket opens to the right; its lines come out on the left
            let foot = 34.0; let n = f(s, "n").max(1.0) as usize;
            for i in 0..n { let ly = y + 42.0 + i as f32 * (h - 84.0) / (n as f32 - 0.5).max(1.0); p.rect(x - 34.0, ly, 40.0, 6.0, MET, 0.5); }
            p.rect(x + 4.0, y + 7.0, w, h, shadow(), 6.0); p.rect(x, y + 6.0, foot + 10.0, h - 12.0, BLK, 3.0); p.rect(x + 3.0, y + 9.0, 8.0, h - 18.0, BLK_HI, 2.0);
            for ly in [y - 9.0, y + h - 7.0] { p.rect(x + foot + 10.0, ly, 44.0, 16.0, MET_D, 4.0); p.rect(x + w - 92.0, ly, 40.0, 16.0, MET_D, 4.0); }
            let (sx, sw) = (x + foot, w - foot);
            p.rect(sx, y, sw, h, MET_D, 4.0); p.rect(sx + 2.0, y + 2.0, sw - 4.0, h - 4.0, MET, 3.0); p.rect(sx + 2.0, y + 14.0, sw - 6.0, h * 0.16, MET_L, 3.0);
            p.rect(x + w - 10.0, y - 4.0, 10.0, h + 8.0, MET_L, 3.0); p.line(&[(x + w - 11.0, y), (x + w - 11.0, y + h)], MET_D, 2.0);
            // the two spring tongues, each a dark cut with the bent metal in it
            for ly in [y + h * 0.24, y + h * 0.68] {
                p.rect(sx + sw * 0.40, ly, sw * 0.50, h * 0.11, BLK_HI, 4.0); p.rect(sx + sw * 0.42, ly + 5.0, sw * 0.46, h * 0.11 - 10.0, MET_L, 3.0); p.rect(sx + sw * 0.42, ly + 5.0, 14.0, h * 0.11 - 10.0, MET_D, 3.0);
            }
        }
        "fpc" => {
            // a flat-cable connector: contacts on one side, the flap that holds the cable on the other
            let n = f(s, "n").max(1.0) as usize; let white = st(s, "latch") == "white";
            p.rect(x + 3.0, y + 5.0, w, h, shadow(), 3.0);
            if st(s, "contacts") == "top" {
                for ex in [x - 10.0, x + w - 8.0] { p.rect(ex, y + h * 0.5, 18.0, h * 0.34, MET, 2.0); }
                let step = (w - 56.0) / (n as f32 - 1.0).max(1.0); for i in 0..n { p.rect(x + 26.0 + i as f32 * step, y - 8.0, 5.0, 14.0, MET, 0.5); }
                p.rect(x, y, w, h, BLK, 3.0); p.rect(x + 14.0, y + 4.0, w - 28.0, h * 0.24, BLK_HI, 1.0);
                for i in 0..n { p.rect(x + 26.0 + i as f32 * step, y + 6.0, 4.0, h * 0.2, GOLD_D, 0.0); }
                p.rect(x + 8.0, y + h * 0.36, w - 16.0, h * 0.62, if white { rgb(188, 187, 180) } else { BLK_MID }, 3.0); p.rect(x + 8.0, y + h * 0.36, w - 16.0, h * 0.5, if white { PLASTIC_W } else { BLK_HI }, 3.0);
            } else if st(s, "contacts") == "bottom" {
                for ex in [x - 10.0, x + w - 8.0] { p.rect(ex, y + h * 0.16, 18.0, h * 0.34, MET, 2.0); }
                let step = (w - 56.0) / (n as f32 - 1.0).max(1.0); for i in 0..n { p.rect(x + 26.0 + i as f32 * step, y + h - 6.0, 5.0, 14.0, MET, 0.5); }
                p.rect(x, y, w, h, BLK, 3.0); p.rect(x + 14.0, y + h * 0.72, w - 28.0, h * 0.24, BLK_HI, 1.0);
                for i in 0..n { p.rect(x + 26.0 + i as f32 * step, y + h * 0.74, 4.0, h * 0.2, GOLD_D, 0.0); }
                p.rect(x + 8.0, y + h * 0.02, w - 16.0, h * 0.62, if white { rgb(188, 187, 180) } else { BLK_MID }, 3.0); p.rect(x + 8.0, y + h * 0.14, w - 16.0, h * 0.5, if white { PLASTIC_W } else { BLK_HI }, 3.0);
            } else {
                for ey in [y - 6.0, y + h - 10.0] { p.rect(x + w * 0.45, ey, w * 0.4, 16.0, MET, 2.0); }
                let step = (h - 48.0) / (n as f32 - 1.0).max(1.0); for i in 0..n { p.rect(x - 14.0, y + 22.0 + i as f32 * step, 18.0, 5.0, MET, 0.5); }
                p.rect(x, y, w, h, CHIP_EDGE, 3.0); p.rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0, BLK, 3.0); p.rect(x + w * 0.5, y + 8.0, w * 0.44, h - 16.0, if white { PLASTIC_W } else { BLK_MID }, 3.0);
            }
        }
        "mic" => { p.circle(x, y, rr + 3.0, GOLD); p.circle(x, y, rr, rgb(190, 172, 120)); p.circle(x, y, 3.0, rgb(60, 50, 30)); }
        "passive" => {
            p.rect(x, y, w, h, if st(s, "part") == "cap" { CAP_C } else { RES_C }, 1.0);
            if w >= h { p.rect(x, y, w * 0.22, h, END_C, 0.5); p.rect(x + w * 0.78, y, w * 0.22, h, END_C, 0.5); }
            else { p.rect(x, y, w, h * 0.22, END_C, 0.5); p.rect(x, y + h * 0.78, w, h * 0.22, END_C, 0.5); }
        }
        "header" => {
            let (n, pt, v) = (f(s, "n") as usize, f(s, "pitch"), b(s, "vertical"));
            let (bw, bh) = if v { (24.0, n as f32 * pt) } else { (n as f32 * pt, 24.0) };
            let (bx, by) = (x - 12.0, y - 12.0);
            if b(s, "ring_only") { p.rect_o(bx, by, bw, bh, SILK, 2.0, 1.5); } else { p.rect_o(bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, SILK, 2.0, 1.5); }
            let names = strs(s, "names"); let side = st(s, "names_side").to_string();
            for i in 0..n {
                let (cx, cy) = if v { (x, y + i as f32 * pt) } else { (x + i as f32 * pt, y) };
                p.ring(cx, cy, 6.0, i == 0);
                let name = names.get(i).cloned().unwrap_or_default();
                if side == "right" { p.text(cx + 22.0, cy, &name, 11.0, SILK, false, "lm", 0.0); }
                else if !name.is_empty() { let tw = p.text_w(&name, 10.0); p.text(cx, cy + 18.0 + tw / 2.0, &name, 10.0, SILK, false, "mm", 90.0); }
            }
        }
        "testpoint" => {
            p.rect_o(x - 12.0, y - 12.0, 24.0, 52.0, SILK, 2.0, 1.5); p.ring(x, y, 7.0, true); p.ring(x, y + 28.0, 7.0, false);
            let names = strs(s, "names");
            p.text(x - 18.0, y, names.first().map_or("", |v| v), 11.0, SILK, false, "rm", 0.0); p.text(x - 18.0, y + 28.0, names.get(1).map_or("", |v| v), 11.0, SILK, false, "rm", 0.0);
            p.text(x, y - 22.0, st(s, "ref"), 10.0, SILK, false, "mm", 0.0);
        }
        "jumper" => {
            let (n, v, pt) = (f(s, "n") as usize, b(s, "vertical"), 30.0);
            let (bw, bh) = if v { (24.0, n as f32 * pt) } else { (n as f32 * pt, 24.0) };
            p.rect(x - 2.0, y - 2.0, bw + 4.0, bh + 4.0, BLK, 2.0);
            for i in 0..n { let (cx, cy) = if v { (x + 12.0, y + 15.0 + i as f32 * pt) } else { (x + 15.0 + i as f32 * pt, y + 12.0) }; p.circle(cx, cy, 4.0, GOLD); }
            let on = ints(s, "on"); let (a, bb) = (on.first().copied().unwrap_or(0) as f32, on.get(1).copied().unwrap_or(0) as f32);
            let blue = rgb(40, 96, 220);
            if v { p.rect(x - 4.0, y + a * pt + 2.0, 32.0, (bb - a + 1.0) * pt - 4.0, blue, 4.0); } else { p.rect(x + a * pt + 2.0, y - 4.0, (bb - a + 1.0) * pt - 4.0, 32.0, blue, 4.0); }
            for (i, t) in strs(s, "names").iter().enumerate() {
                if v { p.text(x + 40.0, y + 15.0 + i as f32 * pt, t, 11.0, SILK, false, "lm", 0.0); }
                else { let tw = p.text_w(t, 10.0); p.text(x + 15.0 + i as f32 * pt, y + 36.0 + tw / 2.0, t, 10.0, SILK, false, "mm", 90.0); }
            }
            if !s.label.is_empty() {
                if v { p.text(x + 12.0, y + bh + 14.0, &s.label, 9.0, SILK, false, "mm", 0.0); }
                else if s.label == "MODE" { p.text(x + bw + 8.0, y + 12.0, &s.label, 11.0, SILK, false, "lm", 0.0); }
                else { p.text(x + bw / 2.0, y + bh + 14.0, &s.label, 9.0, SILK, false, "mm", 0.0); }
            }
        }
        _ => {}
    }
}

/// Segment polygons of one digit (a..g), slanted like the display's glyphs.
fn seg_polys(cx: f32, cy: f32, w: f32, h: f32) -> [(char, Vec<(f32, f32)>); 7] {
    let (t, slant, g) = (8.0, 0.08, 2.0);
    let (x0, x1, y0, ym, y1) = (cx - w / 2.0, cx + w / 2.0, cy - h / 2.0, cy, cy + h / 2.0);
    let hbar = |xa: f32, xb: f32, y: f32| vec![(xa, y), (xa + t / 2.0, y - t / 2.0), (xb - t / 2.0, y - t / 2.0), (xb, y), (xb - t / 2.0, y + t / 2.0), (xa + t / 2.0, y + t / 2.0)];
    let vbar = |x: f32, ya: f32, yb: f32| vec![(x, ya), (x + t / 2.0, ya + t / 2.0), (x + t / 2.0, yb - t / 2.0), (x, yb), (x - t / 2.0, yb - t / 2.0), (x - t / 2.0, ya + t / 2.0)];
    let sl = |v: Vec<(f32, f32)>| v.into_iter().map(|(x, y)| (x - slant * (y - cy), y)).collect::<Vec<_>>();
    [('a', sl(hbar(x0 + g, x1 - g, y0))), ('b', sl(vbar(x1, y0 + g, ym - g))), ('c', sl(vbar(x1, ym + g, y1 - g))), ('d', sl(hbar(x0 + g, x1 - g, y1))),
     ('e', sl(vbar(x0, ym + g, y1 - g))), ('f', sl(vbar(x0, y0 + g, ym - g))), ('g', sl(hbar(x0 + g, x1 - g, ym)))]
}


/// The dynamic part of one shape (port of `draw_dynamic`).
fn draw_dynamic(p: &mut Pt, s: &LShape, v: &BoardState, t: &Touch) {
    let (x, y, w, h) = (s.x, s.y, s.w, s.h);
    let first = s.res.first().map(|r| r.as_str()).unwrap_or("");
    match s.kind.as_str() {
        "switch" => {
            // the lever slides between down and up (Touch animates it)
            let a = ease(t.at(first));
            let ky = (y + h - 26.0 - 50.0) + (y + 38.0 - (y + h - 26.0 - 50.0)) * a;
            p.rect(x + 13.0, ky, w - 26.0, 50.0, rgb(92, 92, 98), 2.0); p.rect(x + 13.0, ky, w - 26.0, 6.0, rgb(150, 150, 156), 2.0);
        }
        "led" => {
            if v.lit.contains(first) { p.glow(x, y, s.r.unwrap_or(7.0), led_col(s)); }
            else if v.led_x.contains(first) || v.led_z.contains(first) {
                // an unknown (X) or floating (Z) output: a ring in the waveform's X or Z colour, never a lit or dark LED
                let c = if v.led_x.contains(first) { v.xz_col[0] } else { v.xz_col[1] };
                p.circle(x, y, 3.5, c); p.circle_o(x, y, 8.0, c, 2.5);
            } else if w <= 0.0 { p.circle(x, y, 3.5, rgb(250, 236, 170)); }
        }
        // report 68: a status LED driven by a modelled part (the Ethernet PHY's LD23 and LD24), keyed by its reference
        "status_led" => if v.lit.contains(st(s, "ref")) { p.glow(x, y, s.r.unwrap_or(5.0), LED_GREEN); },
        "rgbled" => {
            let c = v.rgb.get(first).copied().unwrap_or(C::BLACK);
            if c.r() as u32 + c.g() as u32 + c.b() as u32 > 0 { p.glow(x, y, s.r.unwrap_or(8.0), c); } else { p.circle(x, y, 4.0, rgb(250, 246, 230)); }
        }
        "digit" => {
            let m = s.res.last().and_then(|an| v.digits.get(an)).copied().unwrap_or(0);
            for (seg, pl) in seg_polys(x, y, w - 20.0, h - 18.0) { p.poly(&pl, if m >> (seg as u8 - b'a') & 1 == 1 { SEG_ON } else { SEG_OFF }); }
            p.circle(x + w / 2.0 - 4.0, y + h / 2.0 - 7.0, 4.0, if m >> 7 & 1 == 1 { SEG_ON } else { SEG_OFF });
        }
        "pin" => {
            // a serial line that is low at the cursor (a frame on the line): an amber box on its part of the connector
            if s.res.first().map_or(false, |r| v.low.contains(r)) {
                let amber = rgb(255, 190, 60);
                p.rect_o(x + 2.0, y + 2.0, w - 4.0, h - 4.0, amber, 2.0, 3.0); p.circle(x + w / 2.0, y + h / 2.0, 4.0, amber);
            }
            // report 63: a Pmod pin's level, a dot of radius 5 at its centre (a hollow ring: not recorded)
            if let Some(d) = s.res.first().and_then(|r| v.pins.get(r)) {
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                match d {
                    PinShow::Lvl(Bit4::H) => p.circle(cx, cy, 5.0, LED_GREEN),
                    PinShow::Lvl(Bit4::L) => p.circle(cx, cy, 5.0, rgb(70, 70, 76)),
                    PinShow::Lvl(Bit4::Z) => p.circle(cx, cy, 5.0, v.xz_col[1]),
                    PinShow::Lvl(_) => p.circle(cx, cy, 5.0, v.xz_col[0]),
                    PinShow::Unrecorded(_) => p.circle_o(cx, cy, 5.0, rgb(150, 150, 156), 1.5),
                }
            }
        }
        "button" if w > 0.0 => {
            // the light oval cap: pressed, it is a little smaller, darker and without its shine, with an amber ring
            let a = ease(touch_key(s).map_or(0.0, |k| t.at(&k)));
            let (cw, ch) = if h > w { (w * 0.62 - 3.0 * a, h * 0.56 - 3.0 * a) } else { (w * 0.56 - 3.0 * a, h * 0.62 - 3.0 * a) }; let round = cw.min(ch) / 2.0; let g = |c: u8| (c as f32 * (1.0 - 0.28 * a)) as u8;
            p.rect(x - cw / 2.0 + 1.0, y - ch / 2.0 + 3.0 * (1.0 - a), cw, ch, rgba(0, 0, 0, 70), round);
            p.rect(x - cw / 2.0, y - ch / 2.0, cw, ch, rgb(g(206), g(204), g(194)), round); p.rect(x - cw / 2.0 + 2.0, y - ch / 2.0 + 2.0, cw - 4.0, ch - 4.0, rgb(g(238), g(236), g(226)), round);
            if a > 0.01 { let k = if h > w { 0.84 } else { 0.72 }; p.rect_o(x - w * k / 2.0, y - h * 0.42, w * k, h * 0.84, rgba(255, 190, 40, (255.0 * a) as u8), w.min(h) * 0.4, 4.0); }
        }
        "button" => {
            // the cap goes down (smaller, darker, its shine fading) while it is held or pressed in the run, with an amber ring
            let cap = if st(s, "cap") == "red" { rgb(196, 42, 42) } else { rgb(22, 22, 24) };
            let a = ease(touch_key(s).map_or(0.0, |k| t.at(&k)));
            let k = 1.0 - 0.4 * a;
            p.circle(x + a, y + 1.5 * a, 13.0 - 1.5 * a, rgb((cap.r() as f32 * k) as u8, (cap.g() as f32 * k) as u8, (cap.b() as f32 * k) as u8));
            p.circle(x - 4.0 + a, y - 4.0 + 1.5 * a, 4.0, rgba(255, 255, 255, (60.0 * (1.0 - a)) as u8));
            if a > 0.01 { p.circle_o(x, y, 17.0, rgba(255, 210, 80, (255.0 * a) as u8), 3.0); }
        }
        "power_switch" => {
            // the lever: up = on (the drawing's default), down = off
            let a = ease(t.at("power"));
            p.rect(x + 16.0, y + 20.0 + 36.0 * (1.0 - a), w - 32.0, 44.0, BLK_HI, 2.0);
        }
        _ => {}
    }
}

/// Hover area of a shape that stands for resources, in board units (x, y, w, h).
pub fn hit_box(s: &LShape) -> Option<(f32, f32, f32, f32)> {
    if s.res.is_empty() || s.is_hidden() { return None; }
    let r = s.r.unwrap_or(0.0);
    Some(match s.kind.as_str() {
        "led" | "button" if s.w > 0.0 => { let b = centred(s); (b.0 - 3.0, b.1 - 3.0, b.2 + 6.0, b.3 + 6.0) }
        "led" => (s.x - 12.0, s.y - 9.0, 24.0, 18.0),
        "rgbled" => (s.x - 12.0, s.y - 12.0, 24.0, 24.0),
        "button" => (s.x - r, s.y - r, 2.0 * r, 2.0 * r),
        "digit" => (s.x - s.w / 2.0, s.y - s.h / 2.0, s.w, s.h),
        "mic" => (s.x - r - 3.0, s.y - r - 3.0, 2.0 * r + 6.0, 2.0 * r + 6.0),
        "pmod" => if st(s, "side") == "left" { (s.x, s.y, 105.0 + 22.0 + 34.0 + 12.0, s.h) } else { (s.x - 22.0 - 34.0 - 12.0, s.y, 105.0 + 22.0 + 34.0 + 12.0, s.h) },
        _ if s.w > 0.0 && s.h > 0.0 => (s.x, s.y, s.w, s.h),
        _ => return None,
    })
}

/// Tooltip text of a shape: one line per resource (label, pin, I/O standard, direction).
pub fn tooltip(s: &LShape, pack: &BoardPack) -> String {
    let line = |id: &str| match pack.by_id(id) {
        Some(r) => format!("{}  pin {}  {}{}", if r.label.is_empty() { &r.id } else { &r.label }, r.pin, if r.std.is_empty() { "-" } else { &r.std }, if r.dir.is_empty() || r.dir == "not recorded" { String::new() } else { format!("  {}", r.dir) }),
        None => format!("{id} (not in board.json)"),
    };
    if matches!(s.kind.as_str(), "switch" | "led" | "button") && s.res.len() == 1 { return format!("{}   {}", s.label, line(&s.res[0])); }
    // one pin of a header, connector or chip (report 55 D1: one shape per resource)
    if s.kind == "pin" && s.res.len() == 1 {
        let mut t = format!("{}\n{}", s.str_field("on").unwrap_or("board"), line(&s.res[0]));
        if let Some(n) = s.str_field("note") { t.push_str(&format!("\n({n})")); }
        return t;
    }
    let head = match s.kind.as_str() {
        "digit" => format!("Seven-segment digit {} (segment pins are shared by all eight digits)", s.label),
        _ if !s.label.is_empty() => s.label.clone(),
        k => k.replace('_', " "),
    };
    let mut ids: Vec<&str> = s.res.iter().map(|r| r.as_str()).collect();
    if s.kind == "digit" { ids.rotate_right(1); } // the digit enable first, then the segments
    let mut out = if head.is_empty() { vec![] } else { vec![head] };
    out.extend(ids.iter().map(|id| line(id)));
    out.join("\n")
}

// ------------------------------------------------------------------------------------------------------------------------------- serial
/// Line endings the Serial Monitor can add to the text it sends (label, the ending as escaped text).
pub const EOLS: [(&str, &str); 4] = [("No line ending", ""), ("LF \\n", "\\n"), ("CR \\r", "\\r"), ("CR+LF", "\\r\\n")];

/// How a line of the Serial Monitor's log is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineState {
    /// sent, or received up to its new line
    Done,
    /// received, without its new line yet (at the cursor or at the end of the run)
    Partial,
    /// received with a framing error in one of its bytes
    Bad,
    /// typed but not in the shown run: the next Run sends it
    Queued,
}

/// One line of the Serial Monitor's log: its time (the first byte's start bit, or the time the text is sent), its direction and its text (escaped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine { pub t_ns: u64, pub sent: bool, pub text: String, pub state: LineState }

/// The Serial Monitor's log in time order: the texts sent into the design and the bytes it sent back, cut into lines at `\n` (a `\r` is not shown).
/// With `upto`, only what happened by then (a received byte whose stop bit has ended); a sent text that is not in the shown run (`in_run`) is queued.
pub fn serial_log(sends: &[(u64, String)], in_run: &dyn Fn(&(u64, String)) -> bool, rx: Option<&[boardsim::SerialByte]>, upto: Option<u64>) -> Vec<LogLine> {
    let mut v: Vec<LogLine> = vec![];
    for s in sends {
        let text = s.1.trim_end_matches("\\n").trim_end_matches("\\r").trim_end_matches("\\n").to_string();
        if !in_run(s) { v.push(LogLine { t_ns: s.0, sent: true, text, state: LineState::Queued }); }
        else if upto.map_or(true, |u| s.0 <= u) { v.push(LogLine { t_ns: s.0, sent: true, text, state: LineState::Done }); }
    }
    let mut cur: Option<(u64, String, bool)> = None;
    for b in rx.unwrap_or(&[]).iter().filter(|b| upto.map_or(true, |u| b.end_ns <= u)) {
        let c = cur.get_or_insert_with(|| (b.t_ns, String::new(), false));
        if !b.ok { c.2 = true; }
        match b.byte {
            b'\n' => { let (t, text, bad) = cur.take().unwrap_or_default(); v.push(LogLine { t_ns: t, sent: false, text, state: if bad { LineState::Bad } else { LineState::Done } }); }
            b'\r' => {}
            x => c.1.push_str(&boardsim::escape(&[x])),
        }
    }
    if let Some((t, text, bad)) = cur { v.push(LogLine { t_ns: t, sent: false, text, state: if bad { LineState::Bad } else { LineState::Partial } }); }
    // queued texts last (they are not in the run), the rest by time
    v.sort_by_key(|l| (l.state == LineState::Queued, l.t_ns));
    v
}

/// GS-21u (report 55 slice U), the Serial Monitor (Simulation) pane (polish 2026-12-07: its own pane under Hardware, instead of a row of the board
/// pane, shown while Board Simulation is visible): the baud rate and line ending, the log of what was sent into the design on `uart_txd_in` and what it sent back on `uart_rxd_out`
/// (decoded 8N1 from the run, up to the board's cursor unless "Whole run" is on), and the send field. Nothing goes to a board or a COM port.
pub fn serial_monitor(ui: &mut Ui, p: &Palette, st: &mut State, proj: &Project) -> Out {
    let mut out = Out::default();
    if let Some((msgs, toast)) = st.sim.poll() { out.msgs = msgs; out.toast = Some(toast); }
    st.sim.live_tick(ui.ctx());
    st.side.vga.poll(st.sim.running() && !st.sim.building(), st.sim.live());
    st.load_for_part(&proj.part);
    st.sim.load_params(proj);
    let Some(m) = st.map_for(proj) else {
        ui.label(RichText::new("No board for the project's part, so no USB-UART line to simulate.").color(p.dim));
        return out;
    };
    // the serial lines come from the board pack's `uart` part (report 61): uart_txd_in from the PC, uart_rxd_out to the PC on the Nexys A7
    let (uin, uout) = (boardsim::uart_in(&m).unwrap_or_default(), boardsim::uart_out(&m).unwrap_or_default());
    let (tx, rx) = (m.by_res(&uin).is_some(), m.by_res(&uout).is_some());
    if uin.is_empty() && uout.is_empty() {
        ui.add(egui::Label::new(RichText::new("The board's pack declares no USB-UART (no `uart` part), so there is no serial line to simulate.").color(p.dim)).wrap());
        return out;
    }
    if !tx && !rx {
        ui.add(egui::Label::new(RichText::new(format!("{} has no port on the board's USB-UART pins ({uin} from the PC, {uout} to the PC), so there is no serial text to show. Put a port on them in the constraints file to use this monitor in the board simulation.", if proj.top.is_empty() { "The top module" } else { &proj.top })).color(p.dim)).wrap());
        return out;
    }
    let sim = &mut st.sim;
    // row 1: the line's settings
    ui.horizontal_wrapped(|ui| {
        ui.label("Baud").on_hover_text("Baud rate (bits per second), both directions; the design's divider must match (115200 at 100 MHz is 868 clock cycles per bit)");
        ui.add(egui::TextEdit::singleline(&mut sim.baud_txt).desired_width(64.0));
        ui.label(RichText::new("8N1").color(p.dim).small()).on_hover_text("8 data bits, no parity, 1 stop bit");
        egui::ComboBox::from_id_salt("serial_eol").width(96.0).selected_text(EOLS[sim.eol.min(EOLS.len() - 1)].0).show_ui(ui, |ui| {
            for (i, (l, _)) in EOLS.iter().enumerate() { ui.selectable_value(&mut sim.eol, i, *l); }
        }).response.on_hover_text("Added to each text sent");
        ui.checkbox(&mut sim.serial_all, "Whole run").on_hover_text("On: the whole run. Off: up to the cursor of Board Simulation (Replay shows the text as it arrives)");
        let queued = sim.sends.len();
        if queued > 0 && ui.small_button("Clear sent").on_hover_text("Remove every text sent into the design (the next Simulate sends none)").clicked() { sim.sends.clear(); }
    });
    if let Err(e) = sim.baud() { ui.label(RichText::new(e).color(p.err).small()); }
    // the log
    let ran: Vec<(u64, String)> = sim.ran_with.as_ref().map_or(vec![], |w| w.1.clone());
    let has_run = sim.replay.is_some();
    let upto = if sim.serial_all { None } else { Some(sim.cursor_ns) };
    let got: Option<Vec<boardsim::SerialByte>> = if rx && has_run { sim.received().cloned() } else { None };
    let lines = serial_log(&sim.sends, &|s| has_run && ran.contains(s), got.as_deref(), upto);
    let later = if upto.is_some() { serial_log(&sim.sends, &|s| has_run && ran.contains(s), got.as_deref(), None).iter().filter(|l| l.state != LineState::Queued).count().saturating_sub(lines.iter().filter(|l| l.state != LineState::Queued).count()) } else { 0 };
    let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let log_h = (ui.available_height() - 2.0 * row_h - 8.0).max(48.0);
    egui::Frame::new().stroke(Stroke::new(1.0, p.dim.gamma_multiply(0.4))).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
        ui.set_min_height(log_h);
        egui::ScrollArea::vertical().id_salt("serial_log").max_height(log_h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if lines.is_empty() {
                let t = if !has_run { "Nothing yet: type a text below and Send (the run simulates it), or Simulate in Board Simulation." } else if upto == Some(0) && later > 0 { "Nothing before the cursor: Replay in Board Simulation, or tick Whole run." } else { "No text on the line in this run." };
                ui.label(RichText::new(t).color(p.dim).small());
            }
            for l in &lines {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(74.0, row_h - 4.0), egui::Label::new(RichText::new(if l.state == LineState::Queued { "next run".to_string() } else { fmt_ns(l.t_ns) }).monospace().small().color(p.dim)));
                    ui.label(RichText::new(if l.sent { "sent" } else { "recv" }).monospace().small().color(if l.sent { p.accent } else { p.dim }))
                        .on_hover_text(if l.sent { format!("Sent into the design on {uin}") } else { format!("Sent by the design on {uout}") });
                    let (col, tip) = match l.state {
                        LineState::Done => (if l.sent { p.accent } else { p.text }, None),
                        LineState::Partial => (p.text, Some("No new line yet (at the cursor, or the run ends first)")),
                        LineState::Bad => (p.warn, Some("A byte of this line has a framing error: is the baud rate right?")),
                        LineState::Queued => (p.dim, Some("Not in the shown run: the next Simulate sends it")),
                    };
                    let mut rt = RichText::new(if l.text.is_empty() { "(empty line)".to_string() } else { l.text.clone() }).monospace().color(col);
                    if l.state == LineState::Queued { rt = rt.italics(); }
                    let r = ui.label(rt);
                    if let Some(t) = tip { r.on_hover_text(t); }
                });
            }
            if later > 0 { ui.label(RichText::new(format!("{later} more line(s) after the cursor ({})", fmt_ns(sim.cursor_ns))).color(p.dim).small()); }
        });
    });
    // the send row
    ui.horizontal(|ui| {
        // room for Send and Simulate (or Stop) at the right
        let w = (ui.available_width() - 178.0).max(80.0);
        let r = ui.add_enabled(tx, egui::TextEdit::singleline(&mut sim.send_txt).hint_text(if tx { "text to send (\\n = new line)".to_string() } else { format!("{uin} is not connected") }).desired_width(w));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let busy = sim.running();
        let send = ui.add_enabled(tx && !busy, egui::Button::new("Send")).on_hover_text(format!("Send the text (with the line ending) into the design on {uin}, then simulate the run again (Enter does the same)")).clicked();
        if (send || enter) && tx && !busy {
            let (t, text) = (sim.next_send_ns(), sim.send_text());
            match sim.send(&m, t, &text) {
                Ok(()) => { sim.send_txt.clear(); sim.status = format!("Serial text \"{text}\" sent at {}", fmt_ns(t)); sim.cursor_to_end = true; out.run = true; r.request_focus(); }
                Err(e) => sim.status = e,
            }
        }
        if busy { if icon_button(ui, p, Icon::Stop, Color32::WHITE, "Stop", Some(STOP_RED), true, "Stop the simulation") { sim.stop(); } }
        else if icon_button(ui, p, Icon::Play, p.ok, "Simulate", None, true, "Simulate again with the texts sent and the inputs (Simulate in Board Simulation)") { sim.cursor_to_end = true; out.run = true; }
    });
    // one line of state: what was received, framing errors, a run in progress or a run that is out of date
    let n_rx = got.as_ref().map_or(0, |v| v.len());
    let bad = got.as_ref().map_or(0, |v| v.iter().filter(|b| !b.ok).count());
    let changes = sim.replay.as_ref().map_or(0, |r| r.res_changes(&uout));
    let (text, col) = if sim.running() { ("Simulating ...".to_string(), p.dim) }
        else if !rx { (format!("{uout} is not connected: the design sends nothing to the PC"), p.dim) }
        else if has_run && got.is_none() { (format!("{uout} is not in the run's waveform, or the baud rate is not valid"), p.warn) }
        else if has_run && n_rx == 0 && changes > 2 { (format!("No complete frame although {uout} changes {changes} times: is the baud rate right?"), p.warn) }
        else if bad > 0 { (format!("{n_rx} bytes received, {bad} with a framing error: is the baud rate right?"), p.warn) }
        else if has_run && sim.stale() { (format!("{n_rx} bytes received; inputs or texts changed since this run: Simulate again"), p.warn) }
        else if has_run { (format!("{n_rx} bytes received in {}", fmt_ns(sim.replay.as_ref().map_or(0, |r| r.end_ns))), p.dim) }
        else { ("Simulated USB-UART line: nothing is sent to a board or a COM port".to_string(), p.dim) };
    ui.add(egui::Label::new(RichText::new(&text).color(col).small()).truncate()).on_hover_text(text);
    out
}

// ----------------------------------------------------------------------------------------------------------- U-2: the shared command list
/// A command of Board Simulation. The pane's run buttons and the ribbon's Board Sim tab take their enable state and tip from the same list
/// (`sim_cmds`, `board_commands`); `board_cmd` carries one out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardCmd { Simulate, Live, Build, Stop, Replay, NetlistCmp, Icarus, /** for live runs */ Celox, Verilator, RunSettings, ShowBoard, /** the breadboard in the pane */ Breadboard, Demo, OpenWave, Checks, Keyboard, ClearInputs, Force, Serial }

/// A command with its state: enabled, on (a toggle), its label and its tip (with the reason when it is disabled).
#[derive(Clone, Debug, PartialEq)]
pub struct CmdState { pub cmd: BoardCmd, pub enabled: bool, pub on: bool, pub label: String, pub tip: String }

/// The commands that act on the run and not on the pane: with the Breadboard tab in front they leave it there.
pub fn acts_on_the_run(c: BoardCmd) -> bool { use BoardCmd::*; matches!(c, Simulate | Live | Build | Stop | Replay | Icarus | Celox | Verilator | ClearInputs) }
/// Verilator before its build: Build comes in place of Simulate.
pub fn needs_build(sim: &Sim) -> bool { sim.engine == boardsim::Engine::Verilator && !sim.can_run() }
/// The entry of `cmd` in a list from `sim_cmds` or `board_commands`.
pub fn cmd_of(v: &[CmdState], cmd: BoardCmd) -> CmdState { v.iter().find(|c| c.cmd == cmd).cloned().expect("every command is in the list") }

const BLOCKED: &str = "An Error in the check row (under the banner) blocks the run: click it to go to its cause.";

/// The run and engine commands (U-2): Build, Simulate, Live, Stop, Replay, Compare with netlist, the engine and the run settings. `has_board`:
/// a board pack and its drawing; `has_map`: the design's map on it; `blocked`: an Error in the check row.
pub fn sim_cmds(sim: &Sim, has_board: bool, has_map: bool, blocked: bool) -> Vec<CmdState> {
    use BoardCmd::*;
    let mut v = vec![];
    let mut c = |cmd: BoardCmd, enabled: bool, on: bool, label: &str, tip: String| v.push(CmdState { cmd, enabled, on, label: label.to_string(), tip });
    let running = sim.running();
    let vlt = sim.engine == boardsim::Engine::Verilator;
    let no_board = "Board Simulation needs a board pack for the project's part (see the check row in the pane).";
    let ok_map = has_board && has_map && !blocked && !running;
    let why = |tip: String| if !has_board || !has_map { no_board.to_string() } else if blocked { BLOCKED.to_string() } else if running { "A board run or build is running: Stop it first.".to_string() } else { tip };
    let (bok, btip) = match &sim.vlt {
        VltState::NoTools(e) => (false, format!("Verilator cannot build on this PC: {e}\nChoose Icarus to simulate without it.")),
        VltState::Error(e) => (true, format!("Build the design with Verilator. Now the testbench cannot be made: {e}")),
        VltState::Needed { changed: true } => (true, "The design or a parameter changed since the last build: Build compiles it again (about 10 s). Then Simulate and Live run the new program.".to_string()),
        _ => (true, "Build: Verilator compiles the design with the board's testbench into a program (about 10 s; the first build on this PC about 35 s). Then Simulate and Live run that program, about three times faster than Icarus, until the design or a parameter changes. Never the board.".to_string()),
    };
    let btip = if !vlt { "Build is for the Verilator simulator; Icarus needs no build.".to_string() } else { why(btip) };
    c(Build, vlt && bok && ok_map, false, "Build", btip);
    let stip = if vlt && !sim.can_run() { "Simulate runs the Verilator program: Build first (or choose Icarus, which needs no build).".to_string() }
               else if vlt { why("Simulate: run the built Verilator program for the run length (Settings) with the inputs of the timeline; no compile. Never the board. When it is done, Replay shows the result in slow motion.".into()) }
               else { why("Simulate the design in Icarus Verilog for the run length (Settings) with the inputs of the timeline; never the board. When it is done, Replay shows the result in slow motion.".into()) };
    c(Simulate, ok_map && sim.can_run(), false, "Simulate", stip);
    let ltip = if sim.can_run() { why("Run without an end, so you can change the temperature, the tilt, the switches and the buttons while it runs and watch the board follow. Stop ends it; then Replay or Step through what was simulated. The simulator runs much slower than the real board, and a live run records no sound.".into()) }
               else { "Live runs the Verilator program: Build first (or choose Icarus, which needs no build).".to_string() };
    c(Live, ok_map && sim.can_run(), false, "Live", ltip);
    c(Stop, running, false, "Stop Board Run", if !running { "Nothing is running in Board Simulation.".into() } else if sim.building() { "Stop the build".into() } else { "Stop the simulation; what was simulated so far can be replayed".into() });
    c(Replay, sim.replay.is_some(), sim.playing, "Replay", if sim.replay.is_some() { "Replay the simulated result in slow motion; it does not simulate again.".into() } else { "Nothing to replay yet: Simulate first.".into() });
    c(NetlistCmp, !running && !vlt, sim.netlist_cmp, "Compare with netlist", if vlt { "Only with the Icarus simulator.".into() } else { "Simulate also builds the mapped netlist (Yosys) and runs it on the same switches and buttons, then compares the board outputs at every clock edge (SIM-002 in Messages). No delays: timing is not checked.".into() });
    let idle = |t: &str| if running { "The simulator cannot change during a run or a build.".to_string() } else { t.to_string() };
    c(Icarus, !running, !vlt && !sim.fast, "Icarus", idle("Icarus Verilog: interprets the design; Simulate and Live start at once."));
    let vt = match &sim.vlt { VltState::NoTools(e) => format!("Verilator: not available on this PC ({e})"), _ => "Verilator: compiles the design into a program (Build), which then runs faster than Icarus.".to_string() };
    c(Verilator, !running, vlt, "Verilator", idle(&vt));
    c(RunSettings, has_board, sim.show_settings, "Run settings", "Open the run settings: run length, the top's parameters, the button press length and the live options.".into());
    // SIMILERA Web (EW-4, author 2026-12-23): Simulate and Live run in the simulation Worker (Icarus, the basic parts); Build needs the desktop
    // (the tip says so and a click gives WEB-001, the shell's `board_out`); Live in a page without shared memory says why (WEB-003); Verilator
    // and the netlist compare are not offered
    if crate::web::WEB {
        let live_why = crate::web::live_blocked();
        for x in v.iter_mut() {
            match x.cmd {
                Build => x.tip = crate::web::tip(&x.tip, crate::web::Need::BoardSim),
                Live => if let Some(w) = &live_why { x.tip = format!("{}\n\n[{}] {}", x.tip, crate::web::LIVE_CODE, crate::web::live_text(w)); },
                Verilator => { x.enabled = false; x.tip = crate::web::VERILATOR_TIP.into(); }
                NetlistCmp => { x.enabled = false; x.tip = crate::web::tip(&x.tip, crate::web::Need::SimNet); }
                _ => {}
            }
        }
    }
    let s = crate::web::celox(sim.celox_here);
    v.push(CmdState { cmd: Celox, enabled: s.ready && !running, on: sim.celox(), label: crate::web::CELOX.into(), tip: if s.ready && running { "The simulator cannot change during a run or a build.".into() } else { s.tip } });
    v
}

/// Every command of the ribbon's Board Sim tab (U-2): `sim_cmds` with the board, results and inputs commands. `map`: the design's map
/// (`State::map_of`). The check-row items are computed here, so the state is right even when the pane was not drawn this frame.
pub fn board_commands(st: &State, proj: &Project, map: Option<&BoardMap>) -> Vec<CmdState> {
    use BoardCmd::*;
    let items = checks(st, proj, map);
    let blocked = items.iter().any(|c| c.error);
    let has_board = st.layout.is_some() && st.pack.is_some();
    let mut v = sim_cmds(&st.sim, has_board, map.is_some(), blocked);
    let sim = &st.sim;
    let mut c = |cmd: BoardCmd, enabled: bool, on: bool, label: &str, tip: String| v.push(CmdState { cmd, enabled, on, label: label.to_string(), tip });
    c(ShowBoard, true, false, "Show Board", "Show the Board Simulation pane: the project's board, drawn; nothing is sent to a board.".into());
    c(Breadboard, true, st.bread_shown(), "Breadboard", if st.takes_bread() { "Show or hide the breadboard beside the board in Board Simulation: parts and wires on the board's pins, run together with the design.".into() } else { "Show the Breadboard tab: 74-series chips, LEDs and switches with a 5 V supply. Beside an FPGA board: with a Tang Nano project.".into() });
    c(Demo, st.pack.is_some(), st.demo, "Demo", "Show the board's outputs lit with demo values (no simulation).".into());
    c(OpenWave, sim.replay.is_some() && sim.last.is_some(), false, "Open in Waveform", "Show the signals of the board run in the Waveform tab, around the cursor.".into());
    let (e, w) = (items.iter().filter(|c| c.error).count(), items.iter().filter(|c| !c.error).count());
    let label = match (e, w) { (0, 0) => "No problems".to_string(), (0, 1) => "1 warning".into(), (0, n) => format!("{n} warnings"), (1, _) => "1 error".into(), (n, _) => format!("{n} errors") };
    let tip = if items.is_empty() { "The check row of Board Simulation has no Error and no Warning.".to_string() } else { format!("The check row of Board Simulation (click: show the pane):\n{}", items.iter().map(|c| format!("{} {}", if c.error { "Error:" } else { "Warning:" }, c.text)).collect::<Vec<_>>().join("\n")) };
    c(Checks, true, false, &label, tip);
    c(Keyboard, has_board, sim.keys, "Keyboard", "The PC's arrow keys, Enter and Space press the board's buttons while the pane is shown. Saved for next time.".into());
    let any = sim.timeline != Timeline::default() || !sim.sends.is_empty();
    c(ClearInputs, any && !sim.running(), false, "Clear Inputs", if any { "Remove every input of the timeline (switches, buttons, sensors, sent text).".into() } else { "The timeline has no inputs.".into() });
    c(Force, has_board, sim.show_force, "Force", "Show or hide the Force row: hold a signal of the design at a value during a Live run (Icarus only).".into());
    let uart = map.map_or(false, |m| boardsim::parts::has(m, "uart"));
    c(Serial, uart, false, "Serial Monitor", if uart { "Show the Serial Monitor (Simulation): the text sent to and received from the design on the USB-UART pins.".into() } else { "The design has no port on the board's USB-UART pins.".into() });
    v
}

/// Carry out a Board Simulation command from the ribbon (U-2). The shell shows the pane first and starts a run when `Out::run` is set.
pub fn board_cmd(st: &mut State, cmd: BoardCmd) -> Out {
    use BoardCmd::*;
    let mut out = Out::default();
    let sim = &mut st.sim;
    match cmd {
        Simulate => out.run = true,
        Live => { sim.want_live = true; out.run = true; }
        Build => { sim.want_build = true; out.run = true; }
        Stop => sim.stop(),
        Replay => {
            let end = sim.replay.as_ref().map_or(0, |r| r.end_ns);
            if sim.cursor_ns >= end && !sim.live() { sim.cursor_ns = 0; }
            sim.playing = !sim.playing;
            if sim.playing { sim.follow = false; }
        }
        // SIMILERA Web: no Verilator and no netlist compare (sim_cmds greys them out)
        NetlistCmp | Verilator if crate::web::WEB => {}
        NetlistCmp => sim.netlist_cmp = !sim.netlist_cmp,
        Icarus => { sim.set_engine(boardsim::Engine::Icarus); sim.set_fast(false); }
        Celox => { sim.set_engine(boardsim::Engine::Icarus); sim.set_fast(true); }
        Verilator => { sim.set_engine(boardsim::Engine::Verilator); sim.set_fast(false); sim.netlist_cmp = false; }
        RunSettings => sim.show_settings = true,
        ShowBoard | Breadboard | Checks => {}   // (the shell shows the pane, and the breadboard)
        Demo => st.demo = !st.demo,
        OpenWave => sim.want_wave = true,
        Keyboard => { sim.keys = !sim.keys; sim.live_cfg_changed = true; }
        ClearInputs => { sim.timeline = Timeline::default(); sim.sends.clear(); }
        Force => sim.show_force = !sim.show_force,
        Serial => out.open_serial = true,
    }
    out
}

// ------------------------------------------------------------------------------------------------------------------------------- pane
/// Simulate (or Build) and Live, and while a run goes Stop with its time and speed.
fn run_buttons(ui: &mut Ui, p: &Palette, sim: &mut Sim, map: Option<&BoardMap>, out: &mut Out) {
    let cmds = sim_cmds(sim, true, map.is_some(), sim.blocked);
    if sim.running() {
        let building = sim.building();
        let stop = cmd_of(&cmds, BoardCmd::Stop);
        if icon_button(ui, p, Icon::Stop, Color32::WHITE, "Stop", Some(STOP_RED), stop.enabled, &stop.tip) { sim.stop(); }
        if building {
            ui.spinner();
            let s = sim.job.as_ref().map_or(0, |j| j.started.elapsed().as_secs());
            ui.label(RichText::new(format!("BUILDING {s} s")).monospace().color(p.dim).strong()).on_hover_text("Verilator is compiling the design into a program (the log below shows the steps)");
        }
        if sim.live() {
            ui.label(RichText::new(format!("LIVE {}", sim.replay.as_ref().map_or("0 ns".to_string(), |r| fmt_ns_fixed(r.end_ns)))).monospace().color(p.ok).strong()).on_hover_text("Simulated time so far");
            if let Some((text, tip)) = crate::web::fast_note(sim.celox()) { ui.label(RichText::new(text).color(p.dim)).on_hover_text(tip); }
            if let Some(r) = sim.live_rate() {
                ui.label(RichText::new(live_speed_text(r).trim_start_matches("simulated ").replace(" per second", "/s")).color(p.dim)).on_hover_text("Simulated time per second of wall time, measured since the first picture of this run. An input takes effect at the next poll of the testbench (every 200 us of simulated time).");
            }
        }
    } else {
        let hl = sim.flash.map_or(false, |t| t.elapsed().as_secs_f32() < FLASH_S);
        if hl { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }
        if needs_build(sim) {
            // the first button builds, and Live waits for the program
            let b = cmd_of(&cmds, BoardCmd::Build);
            if icon_button_hl(ui, p, Icon::Gear, p.accent, "Build", None, b.enabled, &b.tip, hl && b.enabled) { sim.want_build = true; out.run = true; }
        } else {
            let s = cmd_of(&cmds, BoardCmd::Simulate);
            if icon_button_hl(ui, p, Icon::Play, p.ok, "Simulate", None, s.enabled, &s.tip, hl && s.enabled) { out.run = true; }
        }
        let l = cmd_of(&cmds, BoardCmd::Live);
        if icon_button(ui, p, Icon::Live, p.ok, "Live", None, l.enabled, &l.tip) {
            sim.want_live = true; out.run = true;
        }
    }
}
/// A6: offered only when the top has a parameter that sets the length of a slow counter.
pub fn speed_up_toggle(ui: &mut Ui, sim: &mut Sim, proj: &Project) {
    if !sim.short.is_empty() {
        let mut on = sim.sped_up();
        let list = sim.short.iter().map(|(n, v)| { let d = sim.params.iter().find(|p| p.0 == *n).map_or("", |p| p.1.as_str()); format!("{n}: {d} becomes {v}") }).collect::<Vec<_>>().join("\n");
        let tip = format!("Speed up for simulation: the slow counters of this design run over {} times sooner, so a blinking LED or a step of the processor shows after milliseconds of simulated time.\n\n{list}\n\nOnly the simulation changes. Your source files and the bitstream for the board stay as they are. Click again for the values of the source.", boardsim::SPEED_UP);
        if ui.add_enabled(!sim.running(), egui::Button::selectable(on, "Speed up")).on_hover_text(&tip).on_disabled_hover_text("Stop the run first.").clicked() { on = !on; sim.set_speed_up(on, proj); }
    }
}

/// The run settings, in the pop-up of the Settings button (here and in the Breadboard tab): the run length, the button press length, the top's
/// parameters as simulation-only overrides, the estimate (its tooltip has the cycle count and where the estimate comes from), and the live options.
/// `compare`: with "Compare with netlist" (Board Simulation on the desktop).
pub fn settings_panel(ui: &mut Ui, p: &Palette, sim: &mut Sim, map: Option<&BoardMap>, proj: &Project, compare: bool) {
    // every field has an id of its own, so that nothing that appears or goes away beside it takes the keyboard from the field being typed in
    let mut params_changed = false;
    ui.set_width(320.0);
    egui::ScrollArea::vertical().id_salt("board_settings_scroll").max_height((ui.ctx().content_rect().height() - 260.0).max(140.0)).show(ui, |ui| {
        egui::Grid::new("board_settings_grid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            ui.label("Run for");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut sim.run_txt).id(egui::Id::new("board_run_for")).desired_width(70.0)).on_hover_text("Run length: simulated time, e.g. 2ms, 500us, 0.9s");
                match (sim.run_ns(), map) {
                    (Ok(ns), Some(m)) => {
                        let cycles = boardsim::cycles(m, ns);
                        let (est, src) = boardsim::estimate_for(&proj.dir.join("build"), cycles, sim.engine);
                        let dur = if est < 1.0 { "1 s".to_string() } else if est < 120.0 { format!("{est:.0} s") } else { format!("{:.1} min", est / 60.0) };
                        let fixed = if sim.params.is_empty() { "\nThe top module has no parameters, so its clock cannot be scaled: a counter of 100 MHz cycles needs a long run to show a change." } else { "" };
                        ui.label(RichText::new(format!("(about {dur})")).color(if est > 120.0 { p.warn } else { p.dim }).small()).on_hover_text(format!("About {dur} of wall time for {cycles} clock cycles (estimate from {src}){fixed}"));
                    }
                    (Err(e), _) => { ui.label(RichText::new(e).color(p.err).small()); }
                    _ => {}
                }
            });
            ui.end_row();
            ui.label("Button press");
            ui.add(egui::TextEdit::singleline(&mut sim.press_txt).id(egui::Id::new("board_press")).desired_width(70.0)).on_hover_text("How long a click on a button holds it down (simulated time)");
            ui.end_row();
            if !sim.params.is_empty() {
                ui.label(RichText::new("Parameters").color(p.dim)).on_hover_text("Parameters of the top module, for the simulation only: a value here overrides the one in the generated testbench, not in your source. Empty: the source's value (shown greyed).");
                ui.label(RichText::new("only for the simulation").color(p.dim).small());
                ui.end_row();
                for (n, d, v) in sim.params.iter_mut() {
                    ui.label(RichText::new(n.as_str()).monospace());
                    params_changed |= ui.add(egui::TextEdit::singleline(v).id(egui::Id::new(("board_param", n.as_str()))).hint_text(d.as_str()).desired_width(120.0)).changed();
                    ui.end_row();
                }
            }
        });
        if compare {
            ui.separator();
            let idle = !sim.running();
            ui.add_enabled(idle && sim.engine == boardsim::Engine::Icarus, egui::Checkbox::new(&mut sim.netlist_cmp, "Compare with netlist"))
                .on_hover_text("Simulate also builds the mapped netlist (Yosys) and runs it on the same switches and buttons, then compares the board outputs at every clock edge. A difference (SIM-002 in Messages) means synthesis built something other than the RTL simulation shows. No delays: timing is not checked.")
                .on_disabled_hover_text("Only with the Icarus simulator, and not during a run");
        }
        ui.separator();
        live_options(ui, p, sim);
    });
    if params_changed { sim.save_params(proj); }
}

/// The parameter values typed in Board Simulation's settings, one `NAME=value` per line.
fn params_file(dir: &std::path::Path) -> std::path::PathBuf { dir.join("build").join("board-params.txt") }
fn read_params(f: &std::path::Path) -> Vec<(String, String)> {
    similera_core::fsx::read_to_string(f).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(n, v)| (n.trim().to_string(), v.trim().to_string())).filter(|x| !x.1.is_empty()).collect()
}

/// G-12: the Force row, shown with Force: each signal with its Force check box, its value and x (remove); a field to add a name, with the
/// names of the last Check Design in a menu. During a live run the list is fixed (it was compiled into the testbench), and Force, Release and
/// the values take effect at the next poll of the run (every 200 us of simulated time).
fn force_row(ui: &mut Ui, p: &Palette, sim: &mut Sim, proj: &Project) {
    // the names from the last Check Design (read again when its netlist changes)
    let nl = proj.dir.join("build").join(similera_core::lint::NETLIST);
    let mtime = similera_core::fsx::metadata(&nl).and_then(|m| m.modified()).ok();
    if sim.force_cands.as_ref().map_or(true, |(t, _)| *t != mtime) { sim.force_cands = Some((mtime, boardsim::force_candidates(&proj.dir.join("build"), &proj.top))); }
    let cands = sim.force_cands.as_ref().map(|c| c.1.clone()).unwrap_or_default();
    let live = sim.live();
    let icarus = sim.engine == boardsim::Engine::Icarus;
    egui::Frame::group(ui.style()).inner_margin(egui::Margin::symmetric(6, 3)).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            // a narrow pane moves whole items to the next line instead of breaking their text ("Signal / s")
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.label(RichText::new("Force").strong()).on_hover_text("Simulation only: the generated testbench forces the signal (Verilog force), so the design's own logic cannot change it until Release. A released register keeps the forced value until the design assigns it again; a released wire follows its driver at once. Never the board.");
            if !icarus { ui.label(RichText::new("Icarus only: choose Icarus to force signals").color(p.warn).small()); }
            let mut remove = None;
            let in_runs: Vec<bool> = sim.forces.iter().map(|r| sim.live_forces(&r.path)).collect();
            for (i, r) in sim.forces.iter_mut().enumerate() {
                let in_run = in_runs[i];
                let w = cands.iter().find(|c| c.0 == r.path).map(|c| c.1);
                let name = match w { Some(w) if w > 1 => format!("{} [{}]", r.path, w), _ => r.path.clone() };
                let tip = if live && !in_run { "Added during this run: it is forced from the next Live run" } else { "Forced (checked) or released (unchecked)" };
                ui.checkbox(&mut r.on, RichText::new(name).monospace()).on_hover_text(tip);
                let bad = boardsim::parse_force_value(&r.val).err();
                let mut te = egui::TextEdit::singleline(&mut r.val).id(egui::Id::new(("board_force", r.path.as_str()))).desired_width(104.0).hint_text("value");
                if bad.is_some() { te = te.text_color(p.err); }
                ui.add(te).on_hover_text(bad.unwrap_or_else(|| "The value: 5, 0x1F, 8'hFF or 4'b0101 (bits above the signal's width are dropped)".to_string()));
                if ui.add_enabled(!in_run, egui::Button::new("x").small()).on_hover_text("Remove from the Force row").on_disabled_hover_text("Stop the live run to remove it").clicked() { remove = Some(i); }
                ui.separator();
            }
            if let Some(i) = remove { sim.forces.remove(i); }
            if !sim.forces.is_empty() { ui.end_row(); }
            let resp =ui.add(egui::TextEdit::singleline(&mut sim.force_new).id(egui::Id::new("board_force_new")).desired_width(120.0).hint_text("signal, e.g. cnt"));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut add: Option<String> = None;
            if (ui.add_enabled(!live && !sim.force_new.trim().is_empty(), egui::Button::new("Add")).on_hover_text("Add the signal to the Force row (released, value 0)").on_disabled_hover_text("Type a name; during a live run, Stop first").clicked() || enter) && !live { add = Some(sim.force_new.clone()); }
            if !cands.is_empty() {
                ui.add_enabled_ui(!live, |ui| {
                    ui.menu_button("Signals", |ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            let f = sim.force_new.trim().to_ascii_lowercase();
                            for (n, w) in cands.iter().filter(|(n, _)| f.is_empty() || n.to_ascii_lowercase().contains(&f)) {
                                if ui.button(RichText::new(if *w > 1 { format!("{n} [{w}]") } else { n.clone() }).monospace()).clicked() { add = Some(n.clone()); ui.close(); }
                            }
                        });
                    }).response.on_hover_text("The signals of the design from the last Check Design (inside an instance: instance.signal). Check Design again after an edit.");
                });
            } else {
                ui.label(RichText::new("Check Design lists the signal names here").color(p.dim).small());
            }
            if let Some(n) = add {
                match sim.force_set(&n, None) { Ok(()) => sim.force_new.clear(), Err(e) => sim.status = e }
            }
        });
    });
}

/// The fill of Stop: a deep red, so its white text keeps a contrast of about 5.6 : 1 (WCAG AA) in both themes.
const STOP_RED: Color32 = Color32::from_rgb(0xC6, 0x28, 0x28);

/// The simulator switch at the start of the run controls: Icarus (interprets; Simulate and Live start at once) or Verilator (Build first, then
/// faster runs). Not while a run or a build is going.
fn engine_switch(ui: &mut Ui, p: &Palette, sim: &mut Sim) {
    use boardsim::Engine;
    let idle = !sim.running();
    let mut e = sim.engine;
    let vtip = match &sim.vlt {
        VltState::NoTools(err) => format!("Verilator: not available on this PC ({err})"),
        VltState::Built(_, similera_core::vlt::Kind::Harness) => "Verilator: the design is built (fast path: the clock and the inputs driven from C++); Simulate and Live run its program, about 20 times faster than Icarus on the VGA demos.".to_string(),
        VltState::Built(_, similera_core::vlt::Kind::Timing) => "Verilator: the design is built as the timing testbench (it has delays or clock models such as MMCM or PLL), about three times faster than Icarus.".to_string(),
        _ => "Verilator: compiles the design into a program first (Build, about 10 s), then Simulate and Live run it: about 20 times faster than Icarus for designs without delays, about three times for designs with delays or MMCM/PLL models. A new build is needed after each change of the design or a parameter.".to_string(),
    };
    egui::Frame::new().stroke(Stroke::new(1.0, p.border)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(2, 0)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_enabled_ui(idle, |ui| {
            let on = e == Engine::Icarus && !sim.fast;
            if ui.add(egui::Button::selectable(on, "Icarus")).on_hover_text("Icarus Verilog: interprets the design; Simulate and Live start at once.").on_disabled_hover_text("The simulator cannot change during a run or a build").clicked() { e = Engine::Icarus; sim.set_fast(false); }
            // Celox, for live runs (in the browser once it has been loaded)
            let s = crate::web::celox(sim.celox_here);
            let r = ui.add_enabled(s.ready, egui::Button::selectable(sim.fast && e == Engine::Icarus, crate::web::CELOX)).on_hover_text(&s.tip).on_disabled_hover_text(if idle { s.tip.as_str() } else { "The simulator cannot change during a run or a build" });
            if let Some(f) = s.loading {   // a thin line under the name: how much of it has been loaded
                let (a, b) = (r.rect.left() + 6.0, r.rect.right() - 6.0);
                for (to, c) in [(b, ui.visuals().widgets.noninteractive.bg_stroke.color), (a + (b - a) * f, ui.visuals().hyperlink_color)] { ui.painter().hline(a..=to, r.rect.bottom() - 2.0, egui::Stroke::new(2.0, c)); }
            }
            if r.clicked() { e = Engine::Icarus; sim.set_fast(true); }
            // SIMILERA Web: Verilator is shown, but needs the desktop
            if crate::web::WEB {
                ui.add_enabled(false, egui::Button::selectable(false, "Verilator")).on_disabled_hover_text(crate::web::VERILATOR_TIP);
            } else {
                let warn = matches!(sim.vlt, VltState::NoTools(_)) && e == Engine::Verilator;
                ui.selectable_value(&mut e, Engine::Verilator, if warn { RichText::new("Verilator").color(p.warn) } else { RichText::new("Verilator") }).on_hover_text(vtip).on_disabled_hover_text("The simulator cannot change during a run or a build");
            }
        });
    });
    if crate::web::WEB { e = Engine::Icarus; }
    if e != sim.engine { sim.set_engine(e); if e != Engine::Icarus { sim.set_fast(false); } }
    // G-13: the comparison with the mapped netlist is in the settings (Icarus only; not in the browser, it needs Yosys)
    if crate::web::WEB || (!sim.running() && sim.engine != Engine::Icarus) { sim.netlist_cmp = false; }
}

/// A button with one of the own icons on its left (Simulate, Live, Stop, Replay); `fill` colours the whole button (Stop is red, with white
/// text). Returns true when clicked and enabled.
pub fn icon_button(ui: &mut Ui, p: &Palette, ic: Icon, icol: Color32, label: &str, fill: Option<Color32>, enabled: bool, tip: &str) -> bool {
    icon_button_hl(ui, p, ic, icol, label, fill, enabled, tip, false)
}
/// `icon_button`, outlined in the accent colour when `hl` (U-1: the first runnable button just after the pane was opened).
fn icon_button_hl(ui: &mut Ui, p: &Palette, ic: Icon, icol: Color32, label: &str, fill: Option<Color32>, enabled: bool, tip: &str, hl: bool) -> bool {
    let font = ui.style().text_styles.get(&egui::TextStyle::Button).cloned().unwrap_or_else(|| egui::FontId::proportional(14.0));
    let g = ui.painter().layout_no_wrap(label.into(), font.clone(), p.text);
    let h = ui.spacing().interact_size.y.max(g.size().y + 6.0);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 32.0, h), if enabled { Sense::click() } else { Sense::hover() });
    crate::a11y::name(&resp, label, enabled);
    #[cfg(test)] ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<(String, bool)>>(egui::Id::new("board_buttons")).push((label.to_string(), enabled)));
    let v = if enabled { ui.style().interact(&resp).clone() } else { ui.visuals().widgets.noninteractive.clone() };
    let bg = match fill {
        Some(c) if enabled => if resp.hovered() { Color32::from_rgb(c.r().saturating_add(25), c.g().saturating_add(25), c.b().saturating_add(25)) } else { c },
        _ => v.weak_bg_fill,
    };
    let pt = ui.painter();
    pt.rect(r, v.corner_radius, bg, if fill.is_some() && enabled { Stroke::NONE } else { v.bg_stroke }, egui::StrokeKind::Inside);
    let cy = r.center().y;
    crate::icons::paint(pt, pos2(r.left() + 13.0, cy), 5.5, ic, if enabled { icol } else { p.dim });
    pt.text(pos2(r.left() + 24.0, cy), egui::Align2::LEFT_CENTER, label, font, if !enabled { p.dim } else if fill.is_some() { Color32::WHITE } else { v.text_color() });
    if hl {
        pt.rect_stroke(r.expand(2.0), v.corner_radius, Stroke::new(2.0, p.accent), StrokeKind::Outside);
        #[cfg(test)] ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("board_flash"), label.to_string()));
    }
    if enabled { let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand); resp.on_hover_text(tip).clicked() } else { resp.on_disabled_hover_text(tip); false }
}
/// The parts of the control row that can leave it. The row is always one line (author 2026-12-31): Simulate, Live, Speed up and the replay with its
/// cursor stay, and what does not fit goes behind "...", where the buttons have their names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum It { Fit, Engine, Settings, StepBack, StepOn, SetInputs, Keys, Inputs, Wave, Serial, Force, AllParts }
impl It {
    const N: usize = 12;
    /// The first one leaves first.
    const HIDE: [It; It::N] = [It::AllParts, It::Force, It::Serial, It::Fit, It::Wave, It::Keys, It::Inputs, It::StepBack, It::StepOn, It::Engine, It::Settings, It::SetInputs];
    /// Widths for the first frame; measured afterwards.
    const START_W: [f32; It::N] = [28.0, 240.0, 28.0, 60.0, 60.0, 78.0, 28.0, 90.0, 28.0, 28.0, 28.0, 28.0];
}
/// The width kept for Simulate and Live, or Stop with the time and the speed of a live run: a run that starts must not push a button out of the row.
const RUN_W: f32 = 270.0;
const FOLLOW_W: f32 = 60.0;

/// The parts that leave a row of `avail` points: none when all fit, else as few as possible in the order of `It::HIDE`, with room for "...".
fn row_hides(has: &[It], w: &[f32; It::N], core: f32, avail: f32, gap: f32) -> Vec<It> {
    let need = |out: &[It]| core + has.iter().filter(|i| !out.contains(i)).map(|i| w[*i as usize] + gap).sum::<f32>() + if out.is_empty() { 0.0 } else { 28.0 + gap };
    let mut out = vec![];
    for i in It::HIDE { if need(&out) <= avail { break; } if has.contains(&i) { out.push(i); } }
    // a wide part that left may have made room for a smaller one that left before it
    for i in out.clone().into_iter().rev() { let less: Vec<It> = out.iter().copied().filter(|x| *x != i).collect(); if need(&less) <= avail { out = less; } }
    out
}

/// The control row, and with "..." on a second one with what did not fit.
fn controls(ui: &mut Ui, p: &Palette, st: &mut State, map: Option<&BoardMap>, proj: &Project, out: &mut Out, uart: bool, ps2: bool) {
    let has: Vec<It> = [It::Fit, It::Engine, It::Settings, It::StepBack, It::StepOn, It::SetInputs, It::Keys, It::Inputs, It::Wave, It::Serial, It::Force, It::AllParts].into_iter().filter(|i| match i {
        It::Inputs => inputs_n(&st.sim) > 0, It::Wave => st.sim.replay.is_some() && st.sim.last.is_some(), It::Serial => uart, It::AllParts => !crate::web::WEB, _ => true })
        // beside the breadboard: its own Fit is in the row below, a click on a button always presses it, and there is no side panel
        .filter(|i| !st.bread_shown() || !matches!(i, It::Fit | It::SetInputs | It::AllParts)).collect();
    let gap = ui.spacing().item_spacing.x;
    let avail = ui.available_width();
    let hides = |st: &State| {
        // the lines between the parts (3) count with the core
        let core = st.w_run.max(RUN_W) + st.w_play + if st.sim.live() { 0.0 } else { FOLLOW_W } + 4.0 * gap + 3.0 * (6.0 + gap);
        row_hides(&has, &st.w_it, core, avail, gap)
    };
    let hidden = hides(st);
    if st.sim.show_settings && hidden.contains(&It::Settings) { st.sim.more = true; }
    let mut ran = Out::default();
    ui.horizontal(|ui| {
        let mut draw = |ui: &mut Ui, st: &mut State, items: &[It]| -> bool {
            let mut any = false;
            for i in items { if has.contains(i) && !hidden.contains(i) { let x = ui.cursor().min.x; item(ui, p, st, map, proj, out, *i, false, ps2); st.w_it[*i as usize] = ui.cursor().min.x - x - gap; any = true; } }
            any
        };
        draw(ui, st, &[It::Fit, It::Engine]);
        let x = ui.cursor().min.x;
        run_buttons(ui, p, &mut st.sim, map, &mut ran);
        speed_up_toggle(ui, &mut st.sim, proj);
        st.w_run = ui.cursor().min.x - x - gap;
        draw(ui, st, &[It::Settings]);
        ui.separator();
        draw(ui, st, &[It::StepBack]);
        let x = ui.cursor().min.x;
        cursor_items(ui, p, &mut st.sim);
        st.w_play = ui.cursor().min.x - x - gap;
        draw(ui, st, &[It::StepOn]);
        ui.separator();
        if draw(ui, st, &[It::SetInputs, It::Keys, It::Inputs]) && has.iter().any(|i| matches!(i, It::Wave | It::Serial | It::Force | It::AllParts) && !hidden.contains(i)) { ui.separator(); }
        draw(ui, st, &[It::Wave, It::Serial, It::Force, It::AllParts]);
        if !hidden.is_empty() {
            let more = st.sim.more;
            if crate::wave::wave_bar::icon_btn(ui, p, Icon::More, more, true, false, "More controls", "The controls that do not fit in this row").clicked() { st.sim.more = !more; }
        }
    });
    out.run |= ran.run;
    if hidden.is_empty() { st.sim.more = false; }
    if st.sim.more { ui.horizontal_wrapped(|ui| for i in has.iter().filter(|i| hidden.contains(i)) { item(ui, p, st, map, proj, out, *i, true, ps2); }); }
    // the measured widths ask for another choice: draw this frame again, so that the board is not drawn twice at two sizes
    if hides(st) != hidden { ui.ctx().request_discard("board pane: controls measured"); }
}

/// One part of the control row; `named`: in the row of "...", with its name.
fn item(ui: &mut Ui, p: &Palette, st: &mut State, map: Option<&BoardMap>, proj: &Project, out: &mut Out, it: It, named: bool, ps2: bool) {
    use crate::wave::wave_bar::icon_btn;
    let end = st.sim.replay.as_ref().map_or_else(|| st.sim.run_ns().unwrap_or(0), |r| r.end_ns);
    match it {
        It::Fit => fit_item(ui, p, st, named),
        It::Engine => engine_switch(ui, p, &mut st.sim),
        It::Settings => {
            let sim = &mut st.sim;
            let changed = sim.params.iter().filter(|x| !x.2.trim().is_empty()).count();
            let tip = format!("Run settings: run length, the top's parameters, the button press length and the live options.\nNow: run length {}, {} of {} parameter(s) changed, button press {}, live refresh {}", sim.run_txt.trim(), changed, sim.params.len(), sim.press_txt.trim(),
                              if sim.live_refresh == 0 { "Auto".to_string() } else { format!("{} per second", 1000 / sim.live_refresh) });
            let b = if named { ui.button("Settings").on_hover_text(tip) } else { icon_btn(ui, p, Icon::Sliders, sim.show_settings || changed > 0, true, true, "Settings", &tip) };
            if b.clicked() { sim.show_settings = !sim.show_settings; }
            let mut open = sim.show_settings;
            egui::Popup::from_response(&b).id(egui::Id::new("board_settings")).open_bool(&mut open).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| settings_panel(ui, p, sim, map, proj, !crate::web::WEB));
            sim.show_settings = open;
        }
        It::StepBack => {
            if icon_btn(ui, p, Icon::ToStart, false, true, false, "Start", "Cursor to the start of the run").clicked() { st.sim.cursor_ns = 0; st.sim.playing = false; }
            if icon_btn(ui, p, Icon::StepPrev, false, true, false, "Previous change", "Previous change of an output").clicked() { st.sim.step(false); st.sim.playing = false; }
        }
        It::StepOn => {
            if icon_btn(ui, p, Icon::StepNext, false, true, false, "Next change", "Next change of an output").clicked() { st.sim.step(true); st.sim.playing = false; }
            if icon_btn(ui, p, Icon::ToEnd, false, true, false, "End", "Cursor to the end of the run").clicked() { st.sim.cursor_ns = end; st.sim.playing = false; }
        }
        It::SetInputs => { ui.toggle_value(&mut st.sim.set_inputs, "Set inputs").on_hover_text("On: a click on a switch toggles it, a click on a button presses it, at the cursor time (kept in Inputs). Off: a click selects the part (Pin Assignment). With no inputs, switches and buttons stay at their idle level."); }
        It::Keys => keys_item(ui, p, &mut st.sim, named, ps2),
        It::Inputs => inputs_menu(ui, p, &mut st.sim),
        It::Wave => {
            let tip = format!("Open in Waveform: every signal of the board run in the Waveform tab over the Pmod strip's window (without the strip, {} around the cursor), at half a board clock while the window is short enough (the whole run would be resampled too coarsely to see fast edges)", fmt_ns(WAVE_WINDOW_NS));
            if (if named { ui.button("Open in Waveform").on_hover_text(tip) } else { icon_btn(ui, p, Icon::Wave, false, true, false, "Open in Waveform", &tip) }).clicked() { st.sim.want_wave = true; }
        }
        It::Serial => {
            let tip = "Serial Monitor (Simulation): the text sent to and received from the design on the USB-UART pins";
            if (if named { ui.button("Serial").on_hover_text(tip) } else { icon_btn(ui, p, Icon::Doc, false, true, false, "Serial", tip) }).clicked() { out.open_serial = true; }
        }
        It::Force => {
            let n = st.sim.forces.iter().filter(|r| r.on).count();
            let name = if n > 0 { format!("Force ({n})") } else { "Force".to_string() };
            let tip = "Force: show or hide the Force row, which holds any signal of the design (a register, a wire inside an instance, an input with no board pin) at a value during a Live run, and releases it. Icarus only.";
            if named { ui.toggle_value(&mut st.sim.show_force, name).on_hover_text(tip); }
            else if icon_btn(ui, p, Icon::Pin, st.sim.show_force || n > 0, true, false, &name, tip).clicked() { st.sim.show_force = !st.sim.show_force; }
        }
        // (not in the browser: the panel's parts are not simulated there)
        It::AllParts => {
            let tip = "All parts: the panel beside the board also lists the parts this design does not use, greyed out; each part's i button says what it is and how to use it. Saved for next time.";
            let hit = if named { ui.toggle_value(&mut st.sim.all_parts, "All parts").on_hover_text(tip).changed() } else { let c = icon_btn(ui, p, Icon::Chip, st.sim.all_parts, true, false, "All parts", tip).clicked(); if c { st.sim.all_parts = !st.sim.all_parts; } c };
            if hit { st.sim.live_cfg_changed = true; }
        }
    }
}
/// The board's buttons from the PC's keyboard, and where the arrow keys go when the design has the USB keyboard.
fn keys_item(ui: &mut Ui, p: &Palette, sim: &mut Sim, named: bool, ps2: bool) {
    let tip = "Keyboard: the PC's keys press the board's buttons while this pane is shown (not while you type in a text field): the arrow keys press the up, down, left and right buttons, Enter and Space the centre button (the board pack's arrow-keys part). In Live a button is down while its key is held; otherwise a key press records a button press at the cursor. With the USB keyboard (PS/2) in use, the other keys type on it. Saved for next time.";
    let hit = if named { ui.toggle_value(&mut sim.keys, "Keyboard").on_hover_text(tip).changed() } else { let c = crate::wave::wave_bar::icon_btn(ui, p, Icon::Keys, sim.keys, true, false, "Keyboard", tip).clicked(); if c { sim.keys = !sim.keys; } c };
    if hit { sim.live_cfg_changed = true; }
    if sim.keys && ps2 {
        egui::ComboBox::from_id_salt("arrows_to").width(96.0).selected_text(if sim.arrows_ps2 { "Arrows: PS/2" } else { "Arrows: buttons" }).show_ui(ui, |ui| {
            if ui.selectable_value(&mut sim.arrows_ps2, false, "Arrows: buttons").changed() { sim.live_cfg_changed = true; }
            if ui.selectable_value(&mut sim.arrows_ps2, true, "Arrows: PS/2").changed() { sim.live_cfg_changed = true; }
        }).response.on_hover_text("Where the arrow keys, Enter and Space go: the board's buttons (BTNU, BTND, BTNL, BTNR, BTNC) or the USB keyboard (PS/2) as key codes. Saved for next time.");
    }
}
/// Fit; its tooltip has the board's name and lists the parts that are not drawn.
fn fit_item(ui: &mut Ui, p: &Palette, st: &mut State, named: bool) {
    let full = st.pack.as_ref().map_or("Board".to_string(), |b| b.display_name());
    let mut tip = format!("{full}: own drawing of the board (from a photo of a real board, not to scale in every detail). Hover a part for its pin; click it (or a port bit in Pin Assignment) to select it. Wheel: zoom, drag: move, double-click: fit.");
    if let Some(l) = &st.layout {
        // one hidden shape per resource (D1): the parts are counted once, each with its resources
        let mut hidden: Vec<(&str, Vec<&str>)> = vec![];
        for s in l.shapes.iter().filter(|s| s.is_hidden()) {
            match hidden.iter_mut().find(|h| h.0 == s.label.as_str()) { Some(h) => h.1.extend(s.res.iter().map(|r| r.as_str())), None => hidden.push((s.label.as_str(), s.res.iter().map(|r| r.as_str()).collect())) }
        }
        if !hidden.is_empty() { tip.push_str(&format!("\n\n{} parts not visible on the front of the board, so not drawn:\n{}", hidden.len(), hidden.iter().map(|(l, r)| format!("{l}: {}", r.join(", "))).collect::<Vec<_>>().join("\n"))); }
    }
    let zoomed = (st.zoom - 1.0).abs() > 1e-3;
    let tip = format!("Fit: the whole board in the pane (double-click the drawing does the same). Zoom now {:.0} %.\n\n{tip}", st.zoom * 100.0);
    let hit = if named { ui.button(if zoomed { format!("Fit ({:.0} %)", st.zoom * 100.0) } else { "Fit".to_string() }).on_hover_text(tip) } else { crate::wave::wave_bar::icon_btn(ui, p, Icon::Fit, zoomed, true, false, "Fit", &tip) }.clicked();
    if hit { st.zoom = 1.0; st.pan = egui::Vec2::ZERO; }
}

/// Play or pause, the cursor and the speed (also in the Breadboard tab).
pub fn cursor_items(ui: &mut Ui, p: &Palette, sim: &mut Sim) {
    let end = sim.replay.as_ref().map_or_else(|| sim.run_ns().unwrap_or(0), |r| r.end_ns);
    let (ic, name) = if sim.playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Replay") };
    if crate::wave::wave_bar::icon_btn(ui, p, ic, sim.playing, sim.replay.is_some(), false, name, "Replay the simulated result at the speed beside it; it does not simulate again").clicked() { if sim.cursor_ns >= end && !sim.live() { sim.cursor_ns = 0; } sim.playing = !sim.playing; if sim.playing { sim.follow = false; } }
    ui.spacing_mut().slider_width = 90.0;
    let mut ms = sim.cursor_ns as f64 / 1e6;
    if ui.add(egui::Slider::new(&mut ms, 0.0..=(end as f64 / 1e6).max(1e-6)).show_value(false)).changed() { sim.cursor_ns = (ms * 1e6).round() as u64; sim.playing = false; }
    ui.label(RichText::new(fmt_ns_fixed(sim.cursor_ns)).monospace().small()).on_hover_text(format!("Cursor time; the run ends at {}", fmt_ns(end)));
    speed_box(ui, sim);
    if sim.live() && ui.toggle_value(&mut sim.follow, "Follow").on_hover_text("Keep the cursor at the newest simulated time").changed() && sim.follow { sim.playing = false; }
}
fn speed_box(ui: &mut Ui, sim: &mut Sim) {
    egui::ComboBox::from_id_salt("board_speed").width(64.0).selected_text(format!("{}/s", fmt_ns(SPEEDS[sim.speed]))).show_ui(ui, |ui| {
        for (i, s) in SPEEDS.iter().enumerate() { ui.selectable_value(&mut sim.speed, i, format!("{}/s", fmt_ns(*s))); }
    }).response.on_hover_text("Play speed: simulated time per second");
}
/// Live options, folded in the settings: how often the picture of a live run is refreshed, and whether the simulator runs below normal priority.
/// For slower PCs: fewer refreshes leave more of the PC to the simulation and to other programs.
fn live_options(ui: &mut Ui, p: &Palette, sim: &mut Sim) {
    let every = sim.live_interval_ms();
    egui::CollapsingHeader::new("Live options").id_salt("board_live_options").show(ui, |ui| {
        ui.label(RichText::new("Refresh the picture").strong());
        for (ms, name) in LIVE_REFRESH {
            let text = if ms == 0 { format!("Auto (now {} per second)", 1000 / every.max(1)) } else { name.to_string() };
            if ui.radio(sim.live_refresh == ms, text).clicked() { sim.live_refresh = ms; sim.live_cfg_changed = true; }
        }
        ui.label(RichText::new(format!("Drawing one frame takes {:.1} ms of CPU time on this PC. Auto keeps the drawing under {:.0} % of one core.", sim.frame_cpu_ms, LIVE_AUTO_SHARE * 100.0)).small().color(p.dim));
        ui.separator();
        if ui.checkbox(&mut sim.live_low_prio, "Simulator at lower priority").on_hover_text("The simulator (vvp or the Verilator program) gets the CPU time other programs leave: the window and the PC stay responsive; on a busy PC the simulation runs slower. Applies from the next live run.").changed() { sim.live_cfg_changed = true; }
        ui.label(RichText::new("Each refresh reads what the simulator added and redraws the window. Fewer refreshes leave more of a slow PC to the simulation; the board then changes in larger steps.").small().color(p.dim));
        ui.separator();
        let mut exact = !sim.wave_coarse;
        if ui.checkbox(&mut exact, "Exact waveform timing (Verilator)").on_hover_text("On: the outputs are recorded after every clock edge. Off: about every 4 clocks (every 8th evaluation, two a clock; and at once when an input changes), about 5 % faster. The design is simulated clock for clock either way; only the waveform's timing is coarser, and a pulse shorter than 4 clocks may not show in it. Applies from the next run.").changed() { sim.wave_coarse = !exact; sim.live_cfg_changed = true; }
        if ui.checkbox(&mut sim.pgo, crate::PGO_LABEL).on_hover_text("On: the next Verilator build of this design compiles it three times: once plainly, once to measure where the simulation spends its time (a short run with the inputs at rest), and once with that profile. The build takes about 43 s longer; the simulation then runs about 10 to 19 % faster (measured on the samples). Same results. Saved in the project (board_pgo).").changed() { sim.pgo_changed = true; }
    }).header_response.on_hover_text(format!("How a live run uses this PC (now: {} refreshes per second{})", 1000 / every.max(1), if sim.live_low_prio { ", simulator at lower priority" } else { "" }));
}
/// How many inputs a run gets: switches, buttons, texts, sensors, the microphone and the card.
fn inputs_n(sim: &Sim) -> usize { inputs_count(sim).0 }
/// The same, with the microphone's inputs and whether the card's source is set.
fn inputs_count(sim: &Sim) -> (usize, usize, bool) {
    // the microphone (report 71): a WAV file is one item, the generator one per frequency setting
    let mic_n = match &sim.timeline.mic { boardsim::Mic::Silence => 0, boardsim::Mic::Wav { .. } => 1, boardsim::Mic::Synth { freq, .. } => freq.len().max(1) };
    // the microSD card (report 65 section 3.7): its source and type when chosen, and the insert and remove events
    let sd_set = sim.timeline.sd.as_ref().map_or(false, |c| c.src.is_some() || !c.hc);
    let sd_ev = sim.timeline.sd.as_ref().map_or(0, |c| c.inserted.len());
    (sim.timeline.changes.len() + sim.sends.len() + sim.timeline.temp.len() + sim.timeline.tilt.len() + sim.timeline.ps2.len() + sim.timeline.gens.len() + mic_n + sd_set as usize + sd_ev + sim.timeline.xadc.len(), mic_n, sd_set)
}
/// The inputs of the timeline as a menu (oldest first; x removes one; "Clear all inputs"), its title counting them and the ones after the run
/// length (not simulated, the testbench stops first). Shown in the first row after the run settings, only when there are inputs.
fn inputs_menu(ui: &mut Ui, p: &Palette, sim: &mut Sim) {
    let (n, mic_n, sd_set) = inputs_count(sim);
    if n == 0 { return; }
    let (mut del_temp, mut del_tilt, mut del_ps2, mut del_mic, mut del_gen, mut del_sd, mut del_sd_ev, mut del_xadc) = (None, None, None, None::<usize>, None, false, None, None);
    let run_end = sim.run_ns().unwrap_or(u64::MAX);
    let late = |t: u64| if t > run_end { " (after the run length: not simulated)" } else { "" };
    let (mut del, mut del_send, mut clear) = (None, None, false);
    let n_late = sim.timeline.changes.iter().filter(|c| c.t_ns > run_end).count() + sim.sends.iter().filter(|(t, _)| *t > run_end).count();
    let title = if n_late > 0 { RichText::new(format!("Inputs ({n}, {n_late} after the run)")).color(p.warn) } else { RichText::new(format!("Inputs ({n})")) };
    let tip = inputs_text(sim, run_end);
    ui.menu_button(title, |ui| {
        for (i, c) in sim.timeline.changes.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this change").clicked() { del = Some(i); }
                ui.label(RichText::new(format!("{} {}={}{}", fmt_ns(c.t_ns), c.bit, c.value as u8, late(c.t_ns))).monospace().small().color(if c.t_ns > run_end { p.warn } else { p.text }));
            });
        }
        for (i, (t, s)) in sim.sends.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this text").clicked() { del_send = Some(i); }
                ui.label(RichText::new(format!("{} serial \"{s}\"{}", fmt_ns(*t), late(*t))).monospace().small().color(if *t > run_end { p.warn } else { p.text }));
            });
        }
        for (i, (t, c)) in sim.timeline.temp.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this temperature").clicked() { del_temp = Some(i); }
                ui.label(RichText::new(format!("{} temperature {c:.1} °C{}", fmt_ns(*t), late(*t))).monospace().small().color(if *t > run_end { p.warn } else { p.text }));
            });
        }
        for (i, (t, r, pi)) in sim.timeline.tilt.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this tilt").clicked() { del_tilt = Some(i); }
                ui.label(RichText::new(format!("{} tilt roll {r:+.0}° pitch {pi:+.0}°{}", fmt_ns(*t), late(*t))).monospace().small().color(if *t > run_end { p.warn } else { p.text }));
            });
        }
        for (i, e) in sim.timeline.ps2.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this keyboard input").clicked() { del_ps2 = Some(i); }
                ui.label(RichText::new(format!("{}{}", ps2_ev_text(e), late(e.0))).monospace().small().color(if e.0 > run_end { p.warn } else { p.text }));
            });
        }
        for g in sim.timeline.gens.iter() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this clock generator").clicked() { del_gen = Some(g.bit.clone()); }
                ui.label(RichText::new(format!("{} clock {}{}", fmt_ns(g.start_ns), g.text(&g.bit), late(g.start_ns))).monospace().small().color(if g.start_ns > run_end { p.warn } else { p.text }));
            });
        }
        for (i, e) in sim.timeline.xadc.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text("Remove this XADC input").clicked() { del_xadc = Some(i); }
                ui.label(RichText::new(format!("{}{}", xadc_ev_text(e), late(e.0))).monospace().small().color(if e.0 > run_end { p.warn } else { p.text }));
            });
        }
        for (i, (t, row)) in mic_rows(&sim.timeline.mic).into_iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("x").on_hover_text(if mic_n == 1 { "Remove it: back to silence" } else { "Remove this frequency setting" }).clicked() { del_mic = Some(i); }
                ui.label(RichText::new(format!("{row}{}", late(t))).monospace().small().color(if t > run_end { p.warn } else { p.text }));
            });
        }
        if let Some(c) = &sim.timeline.sd {
            if sd_set {
                ui.horizontal(|ui| {
                    if ui.small_button("x").on_hover_text("Back to the default card (the project's sdcard/ folder, else a blank 64 MiB SDHC card)").clicked() { del_sd = true; }
                    ui.label(RichText::new(format!("microSD: {}, {}", c.src.as_ref().map_or("default card".to_string(), boardsim::sd_text), if c.hc { "SDHC" } else { "SDSC" })).monospace().small());
                });
            }
            for (i, (t, on)) in c.inserted.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("x").on_hover_text("Remove this event").clicked() { del_sd_ev = Some(i); }
                    ui.label(RichText::new(format!("{} microSD card {}{}", fmt_ns(*t), if *on { "inserted" } else { "removed" }, late(*t))).monospace().small().color(if *t > run_end { p.warn } else { p.text }));
                });
            }
        }
        ui.separator();
        if ui.button("Clear all inputs").clicked() { clear = true; ui.close(); }
    }).response.on_hover_text(tip);
    if let Some(i) = del { sim.timeline.remove(i); }
    if let Some(i) = del_send { sim.sends.remove(i); }
    if let Some(i) = del_temp { sim.timeline.temp.remove(i); }
    if let Some(i) = del_tilt { sim.timeline.tilt.remove(i); }
    if let Some(i) = del_ps2 { sim.timeline.ps2.remove(i); }
    if let Some(i) = del_xadc { sim.timeline.xadc.remove(i); }
    if let Some(i) = del_mic {
        let empty = match &mut sim.timeline.mic { boardsim::Mic::Synth { freq, .. } if i < freq.len() => { freq.remove(i); freq.is_empty() }, _ => true };
        if empty { sim.timeline.mic = boardsim::Mic::Silence; }
    }
    if let Some(b) = del_gen { sim.timeline.remove_gen(&b); }
    if let Some(c) = sim.timeline.sd.as_mut() { if del_sd { c.src = None; c.hc = true; } if let Some(i) = del_sd_ev { c.inserted.remove(i); } }
    if clear { sim.timeline = Timeline::default(); sim.sends.clear(); }
}

/// The microphone's rows of the Inputs list (report 71): (time, text): "0 ns mic WAV file x.wav", "0 ns mic sine 50 %, 1000 Hz", "3.000 ms mic
/// 2000 Hz", "5.000 ms mic ramp to 4000 Hz in 2.000 ms (log)".
pub fn mic_rows(m: &boardsim::Mic) -> Vec<(u64, String)> {
    match m {
        boardsim::Mic::Silence => vec![],
        boardsim::Mic::Wav { path } => vec![(0, format!("0 ns mic WAV file {path}"))],
        boardsim::Mic::Synth { square, level, freq } => freq.iter().enumerate().map(|(i, (t, s))| {
            let what = match *s { boardsim::Seg::Hold(h) => format!("{h:.0} Hz"), boardsim::Seg::Ramp { to_hz, dur_ns, log } => format!("ramp to {to_hz:.0} Hz in {}{}", fmt_ns(dur_ns), if log { " (log)" } else { "" }) };
            let head = if i == 0 { format!("{} {:.0} %, ", if *square { "square" } else { "sine" }, level * 100.0) } else { String::new() };
            (*t, format!("{} mic {head}{what}", fmt_ns(*t)))
        }).collect(),
    }
}

/// A keyboard input of the timeline as text: "1.000 ms PS/2 key 1C (make A)", "0 ns PS/2 unplugged".
pub fn ps2_ev_text(e: &(u64, boardsim::Ps2Ev)) -> String {
    let what = match &e.1 {
        boardsim::Ps2Ev::Plug(on) => (if *on { "plugged in" } else { "unplugged" }).to_string(),
        boardsim::Ps2Ev::Fast(on) => format!("fast clock {}", if *on { "on" } else { "off" }),
        boardsim::Ps2Ev::Mouse(on) => (if *on { "mouse plugged in (instead of the keyboard)" } else { "keyboard plugged in (instead of the mouse)" }).to_string(),
        boardsim::Ps2Ev::Wheel(on) => format!("mouse wheel option {}", if *on { "on" } else { "off" }),
        boardsim::Ps2Ev::Move { dx, dy, dz, buttons } => {
            let b: Vec<&str> = [(1u8, "L"), (2, "R"), (4, "M")].iter().filter(|x| buttons & x.0 != 0).map(|x| x.1).collect();
            format!("move dx {dx:+}, dy {dy:+}{}{}", if *dz != 0 { format!(", wheel {dz:+}") } else { String::new() }, if b.is_empty() { String::new() } else { format!(", buttons {}", b.join("")) })
        }
        boardsim::Ps2Ev::Bytes(b) => {
            let hex: Vec<String> = b.iter().map(|x| format!("{x:02X}")).collect();
            let last = b.last().copied().unwrap_or(0);
            let d = boardsim::ps2::describe(&b[..b.len().saturating_sub(1)], last, false);
            if d.is_empty() { format!("key {}", hex.join(" ")) } else { format!("key {} ({d})", hex.join(" ")) }
        }
    };
    format!("{} PS/2 {what}", fmt_ns(e.0))
}

/// An XADC input of the timeline as text: `1 ms XADC VAUX3 0.5 V`, `0 ns XADC die temperature sine:30,10,1ms (°C)`.
pub fn xadc_ev_text(e: &(u64, u8, boardsim::Wave)) -> String {
    let what = if e.1 == similera_core::xprims::XADC_DIE { "die temperature".to_string() } else { format!("VAUX{}", e.1) };
    let unit = if e.1 == similera_core::xprims::XADC_DIE { "°C" } else { "V" };
    if e.2.shape == boardsim::WaveShape::Dc { format!("{} XADC {what} {} {unit}", fmt_ns(e.0), e.2.text()) } else { format!("{} XADC {what} {} ({unit})", fmt_ns(e.0), e.2.text()) }
}

/// The inputs of the timeline as text, one per line, oldest changes first, then the serial texts (the tooltip of the Inputs menu).
pub fn inputs_text(sim: &Sim, run_end: u64) -> String {
    let late = |t: u64| if t > run_end { " (after the run length: not simulated)" } else { "" };
    sim.timeline.changes.iter().map(|c| format!("{} {}={}{}", fmt_ns(c.t_ns), c.bit, c.value as u8, late(c.t_ns)))
        .chain(sim.sends.iter().map(|(t, s)| format!("{} serial \"{s}\"{}", fmt_ns(*t), late(*t))))
        .chain(sim.timeline.temp.iter().map(|(t, c)| format!("{} temperature {c:.1} °C{}", fmt_ns(*t), late(*t))))
        .chain(sim.timeline.tilt.iter().map(|(t, r, pi)| format!("{} tilt roll {r:+.0}° pitch {pi:+.0}°{}", fmt_ns(*t), late(*t))))
        .chain(sim.timeline.ps2.iter().map(|e| format!("{}{}", ps2_ev_text(e), late(e.0))))
        .chain(sim.timeline.gens.iter().map(|g| format!("{} clock {}{}", fmt_ns(g.start_ns), g.text(&g.bit), late(g.start_ns))))
        .chain(sim.timeline.xadc.iter().map(|e| format!("{}{}", xadc_ev_text(e), late(e.0))))
        .chain(mic_rows(&sim.timeline.mic).into_iter().map(|(t, r)| format!("{r}{}", late(t))))
        .collect::<Vec<_>>().join("\n")
}

/// The tooltip lines of a Pmod pin's dot (report 63 section 3.2): its level (or why it is not recorded) and, for an input, its generator and
/// that the real pin floats when nothing drives it.
fn pin_tip(m: &BoardMap, res: &str, d: &PinShow, sim: &Sim) -> String {
    let mut s = match d {
        PinShow::Lvl(Bit4::H) => format!("\nlevel 1 at {}", fmt_ns(sim.cursor_ns)),
        PinShow::Lvl(Bit4::L) => format!("\nlevel 0 at {}", fmt_ns(sim.cursor_ns)),
        PinShow::Lvl(Bit4::Z) => format!("\nlevel Z at {} (released, no pull-up)", fmt_ns(sim.cursor_ns)),
        PinShow::Lvl(_) => format!("\nlevel X at {} (unknown)", fmt_ns(sim.cursor_ns)),
        PinShow::Unrecorded(why) => format!("\n{why}"),
    };
    if boardsim::parts::analog(m, res) { s.push_str("\nanalog: an input of the XADC; its voltage is set in the XADC section"); return s; }
    if let Some(b) = m.by_res(res).filter(|b| b.input) {
        if let Some(g) = sim.timeline.gen_of(&b.bit) { s.push_str(&format!("\nclock generator {}", g.text(res))); }
        s.push_str(&format!("\nstarts at {} ({}); on the board an unconnected pin floats", boardsim::idle_level(m, res) as u8, if boardsim::pulled_up(m, &b.bit) { "PULLUP in the XDC" } else { "no PULLUP in the XDC" }));
        s.push_str("\nSet inputs on: a click toggles it; right-click: clock generator");
    }
    s
}

/// The clock generator dialog (report 63 section 3.4): period (a time or a frequency), duty cycle, start and stop; the values rounded to whole
/// board-clock cycles are shown before Apply.
fn gen_dialog(ctx: &egui::Context, p: &Palette, st: &mut State, m: &BoardMap) {
    let Some(mut d) = st.gen_dlg.clone() else { return };
    let pin = boardsim::parts::pmod_pin(m, &d.res).map_or(d.res.clone(), |x| x.0);
    let bit = m.by_res(&d.res).map(|b| b.bit.clone()).unwrap_or_default();
    let (mut apply, mut close) = (false, false);
    egui::Window::new(format!("Clock generator on {pin} ({bit})")).id(egui::Id::new("board_gen_dlg")).collapsible(false).resizable(false).show(ctx, |ui| {
        egui::Grid::new("gen_fields").num_columns(3).show(ui, |ui| {
            ui.label("Period"); ui.add(egui::TextEdit::singleline(&mut d.period).desired_width(90.0)); ui.label(RichText::new("a time (1us, 40ns) or a frequency (25MHz)").small().color(p.dim)); ui.end_row();
            ui.label("Duty"); ui.add(egui::TextEdit::singleline(&mut d.duty).desired_width(90.0)); ui.label(RichText::new("% of the period high").small().color(p.dim)); ui.end_row();
            ui.label("Start"); ui.add(egui::TextEdit::singleline(&mut d.start).desired_width(90.0)); ui.label(RichText::new("earliest: one board-clock cycle").small().color(p.dim)); ui.end_row();
            ui.label("Stop"); ui.add(egui::TextEdit::singleline(&mut d.stop).desired_width(90.0)); ui.label(RichText::new("empty: to the end of the run").small().color(p.dim)); ui.end_row();
        });
        // what Apply would store, on a copy of the timeline
        let mut tl = Timeline::default();
        let preview = boardsim::parse_gen(&d.text()).and_then(|(r, per, duty, s, e)| tl.set_gen(m, &r, per, duty, s, e));
        match &preview {
            Ok((g, notes)) => {
                ui.label(RichText::new(format!("{}: period {}, high {}, from {}{}", if notes.is_empty() { "Stored as typed" } else { "Rounded to whole board-clock cycles" }, fmt_ns(g.period_ns), fmt_ns(g.high_ns), fmt_ns(g.start_ns), g.stop_ns.map_or(" to the end".to_string(), |e| format!(" to {}", fmt_ns(e))))).small());
                if st.sim.live() { ui.label(RichText::new("A live run keeps the generators it started with: this applies from the next run.").small().color(p.warn)); }
            }
            Err(e) => { ui.label(RichText::new(e).small().color(p.warn)); }
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(preview.is_ok(), egui::Button::new("Apply")).clicked() { apply = true; }
            if ui.button("Cancel").clicked() { close = true; }
        });
    });
    if apply { match st.sim.set_gen_text(m, &d.text()) { Ok(s) => { st.sim.status = s; close = true; } Err(e) => st.sim.status = e } }
    st.gen_dlg = if close { None } else { Some(d) };
}

/// The status row under the drawing, always one row (so the drawing does not move): the selection (GS-20b) with Clear, then the run's status,
/// cut to the row's width (the whole text on hover). What to do first is in the banner and the problems in the check row (U-1).
fn status_row(ui: &mut Ui, p: &Palette, st: &mut State, map: Option<&BoardMap>, sel_text: &str) {
    ui.horizontal(|ui| {
        if !sel_text.is_empty() {
            ui.label(RichText::new(format!("Selected: {sel_text}")).color(if st.sel.is_empty() || (st.probe.res.is_some() && st.probe.bit.is_none()) { p.warn } else { p.accent }));
            if st.probe.pins_dirty { ui.label(RichText::new("(Pin Assignment not written yet: the board follows the constraints file)").color(p.dim).small()); }
            if ui.small_button("Clear").on_hover_text("Clear the selection").clicked() { st.probe = Probe { pins_dirty: st.probe.pins_dirty, ..Default::default() }; }
            ui.separator();
        }
        if !st.note.is_empty() { ui.label(RichText::new(&st.note).color(p.warn).small()); ui.separator(); }
        let _ = map;
        let sim = &st.sim;
        let (text, color) = if let Some(t) = run_text(ui.ctx(), sim, p) { t
        } else if let Some(t) = first_hint(sim).filter(|_| !sim.blocked) { (t, p.accent)
        } else if sel_text.is_empty() {
            ("Click a part to find its port bit; nothing is sent to a board.".to_string(), p.dim)
        } else {
            (String::new(), p.dim)
        };
        ui.add(egui::Label::new(RichText::new(&text).color(color).small()).truncate()).on_hover_text(text);
    });
}

// ------------------------------------------------------------------------------------------------- report 63 step B: the logic-analyser strip
/// Default length of the strip's window, the shortest one, the height of a row and of the time ruler, rows shown before the scroll bar.
pub const STRIP_SPAN_NS: u64 = 10_000;
pub const STRIP_MIN_NS: u64 = 100;
pub const STRIP_ROW_H: f32 = 16.0;
pub const STRIP_RULER_H: f32 = 14.0;
pub const STRIP_ROWS: usize = 8;
const STRIP_LABEL_W: f32 = 132.0;
const STRIP_BAR_W: f32 = 9.0;
/// Each wheel notch over the strip zooms its window by this factor.
pub const STRIP_ZOOM: f64 = 1.25;

/// The strip's window and rows. The window is `span_ns` long, centred on the cursor, until a drag or a zoom gives it a start of its own
/// (`start`: the start and the cursor then); it keeps that start while the cursor stays where it was (a click in the strip moves both), so
/// Play, Step or the slider bring it back around the cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip { pub span_ns: u64, pub start: Option<(u64, u64)>, pub first_row: usize }
impl Default for Strip { fn default() -> Self { Strip { span_ns: STRIP_SPAN_NS, start: None, first_row: 0 } } }
impl Strip {
    /// The window (from, to) in ns. In a live run with Follow on it ends at the live end `end`.
    pub fn window(&self, cursor: u64, end: u64, follow_live: bool) -> (u64, u64) {
        let span = self.span_ns.max(STRIP_MIN_NS);
        let from = if follow_live { end.saturating_sub(span) } else {
            match self.start { Some((s, c)) if c == cursor => s, _ => cursor.saturating_sub(span / 2) }
        };
        (from, from + span)
    }
    /// Zoom by `notches` (positive: in) about the time `at`, which keeps its place in the window; from 100 ns to the run's length.
    pub fn zoom(&mut self, notches: f32, at: u64, cursor: u64, end: u64, follow_live: bool) {
        let (from, to) = self.window(cursor, end, follow_live);
        let span = (self.span_ns as f64 / STRIP_ZOOM.powf(notches as f64)).round().clamp(STRIP_MIN_NS as f64, end.max(STRIP_MIN_NS) as f64) as u64;
        let frac = (at.clamp(from, to) - from) as f64 / (to - from).max(1) as f64;
        self.span_ns = span;
        self.start = Some(((at as f64 - frac * span as f64).max(0.0).round() as u64, cursor));
    }
    /// Move the window by `dt_ns` (positive: later).
    pub fn pan(&mut self, dt_ns: i64, cursor: u64, end: u64, follow_live: bool) {
        let (from, _) = self.window(cursor, end, follow_live);
        self.start = Some(((from as i64).saturating_add(dt_ns).max(0) as u64, cursor));
    }
}

/// One row of the strip: a port bit on a Pmod pin; `why` says why it has no trace (not recorded, or no run yet).
#[derive(Clone, Debug, PartialEq)]
pub struct StripRow { pub res: String, pub label: String, pub dir: &'static str, pub why: Option<String> }

/// The strip's rows: the design's port bits on Pmod pins (the ones with a dot), JA1..JA10, JB.., JC.., JD.., JXADC.. (report 63 section 4).
pub fn strip_rows(m: &BoardMap, r: Option<&Replay>) -> Vec<StripRow> {
    let mut v: Vec<(usize, StripRow)> = m.bits.iter().filter(|b| pmod_dot(m, &b.res).is_some()).filter_map(|b| {
        let (pin, key) = boardsim::parts::pmod_pin(m, &b.res)?;
        let why = match r { None => Some("no run yet: Simulate to see it".to_string()), Some(r) if !r.has(b) => Some(unrecorded_why(m, b)), _ => None };
        Some((key, StripRow { res: b.res.clone(), label: format!("{pin} {}", b.name), dir: if boardsim::parts::analog(m, &b.res) { "analog" } else if b.inout { "io" } else if b.input { "in" } else { "out" }, why }))
    }).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// A pixel column of a strip row: the level all through it, the level after its one change, or more than one change (both levels seen;
/// drawn as a full-height bar) and the level after them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Col { Lvl(Bit4), Edge(Bit4), Busy(Bit4) }

/// A row's level changes (`Replay::edges`) in `w` columns over the window `from`..`to`: the level at `from` and the columns, each covering
/// (its start, its end]. Each column searches on from the last one (galloping, then a binary search in the span found), so the cost follows
/// the width and stays near the previous column's changes in memory, whatever the number of changes.
pub fn strip_cols(edges: &[(u64, Bit4)], from: u64, to: u64, w: usize) -> (Bit4, Vec<Col>) {
    // the first index at or after `k` whose time is after `t`
    fn after(edges: &[(u64, Bit4)], k: usize, t: u64) -> usize {
        if k >= edges.len() || edges[k].0 > t { return k; }
        let (mut lo, mut step) = (k, 1usize);
        let mut hi = k + 1;
        while hi < edges.len() && edges[hi].0 <= t { lo = hi; step *= 2; hi = lo + step; }
        let hi = hi.min(edges.len());
        lo + 1 + edges[lo + 1..hi].partition_point(|e| e.0 <= t)
    }
    let span = to.saturating_sub(from).max(1) as f64;
    let mut k = edges.partition_point(|e| e.0 <= from);
    let start = if k == 0 { Bit4::X } else { edges[k - 1].1 };
    let mut cur = start;
    let mut out = Vec::with_capacity(w);
    for c in 0..w {
        let t1 = from + ((c + 1) as f64 * span / w.max(1) as f64) as u64;
        let k1 = after(edges, k, t1);
        if k1 > k { cur = edges[k1 - 1].1; }
        out.push(match k1 - k { 0 => Col::Lvl(cur), 1 => Col::Edge(cur), _ => Col::Busy(cur) });
        k = k1;
    }
    (start, out)
}

/// Wheel notches of this frame (a line is one, 40 points are one, a page four), as the board's zoom counts them.
pub fn wheel_notches(i: &egui::InputState) -> f32 {
    let raw: f32 = i.events.iter().map(|e| match e {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y * 40.0,
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => delta.y * 160.0,
        egui::Event::MouseWheel { delta, .. } => delta.y,
        _ => 0.0 }).sum();
    if raw > 0.0 { (raw / 40.0).round().clamp(1.0, 4.0) } else if raw < 0.0 { (raw / 40.0).round().clamp(-4.0, -1.0) } else { 0.0 }
}

/// Height the strip takes under the drawing: `strip_h`, or one slim line when it is folded (author 2026-12-11: more height for the board).
pub fn strip_space(n: usize, shown: bool) -> f32 { if n == 0 { 0.0 } else if shown { strip_h(n) } else { STRIP_RULER_H + 4.0 } }

/// Height of the strip for `n` rows (0: no strip).
pub fn strip_h(n: usize) -> f32 { if n == 0 { 0.0 } else { STRIP_RULER_H + n.min(STRIP_ROWS) as f32 * STRIP_ROW_H + 4.0 } }

/// The strip under the board drawing (report 63 section 4): one row per Pmod port bit, the window around the cursor. The wheel zooms it
/// (over the names: scrolls the rows), a drag pans it, a click moves the cursor; with more than eight rows a scroll bar on the right.
fn strip_ui(ui: &mut Ui, p: &Palette, st: &mut State, rows: &[StripRow]) {
    // folded: one line that names the strip; a click unfolds it (the choice is saved in the settings)
    if !st.sim.strip {
        st.strip_rect = None;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), strip_space(rows.len(), false)), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show the Pmod strip: the levels of the design's Pmod pins around the cursor");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Show Pmod pins"));
        ui.painter().rect_filled(r, CornerRadius::same(3), if resp.hovered() { p.hover } else { p.wave.ruler_bg });
        crate::icons::paint(ui.painter(), pos2(r.left() + 9.0, r.center().y), 4.0, Icon::ChevRight, p.wave.dim_text);
        ui.painter().text(pos2(r.left() + 18.0, r.center().y), egui::Align2::LEFT_CENTER, format!("Pmod pins ({} rows, folded: click to show)", rows.len()), egui::FontId::monospace(10.0), p.wave.dim_text);
        if resp.clicked() { st.sim.strip = true; st.sim.live_cfg_changed = true; }
        return;
    }
    let n = rows.len().min(STRIP_ROWS);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), strip_h(rows.len())), Sense::click_and_drag());
    st.strip_rect = Some(rect);
    let wv = &p.wave;
    let bar = rows.len() > STRIP_ROWS;
    let (x0, x1) = (rect.left() + STRIP_LABEL_W, rect.right() - if bar { STRIP_BAR_W + 2.0 } else { 0.0 });
    let w = (x1 - x0).max(1.0);
    let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
    let follow = st.sim.live() && st.sim.follow;
    let cursor = st.sim.cursor_ns;
    st.strip.first_row = st.strip.first_row.min(rows.len().saturating_sub(n));
    // input
    let ptr = resp.hover_pos();
    let notches = if resp.hovered() { ui.input(wheel_notches) } else { 0.0 };
    if notches != 0.0 {
        if let Some(q) = ptr {
            if q.x >= x0 {
                let (from, to) = st.strip.window(cursor, end, follow);
                let at = from + (((q.x - x0) / w).clamp(0.0, 1.0) as f64 * (to - from) as f64) as u64;
                st.strip.zoom(notches, at, cursor, end, follow);
            } else {
                st.strip.first_row = (st.strip.first_row as i64 - notches as i64).clamp(0, rows.len().saturating_sub(n) as i64) as usize;
            }
        }
    }
    let origin = ui.input(|i| i.pointer.press_origin());
    let on_bar = bar && origin.map_or(false, |o| o.x > x1);
    if resp.dragged() {
        if on_bar {
            if let Some(q) = resp.interact_pointer_pos() {
                let f = ((q.y - rect.top() - STRIP_RULER_H) / (n as f32 * STRIP_ROW_H)).clamp(0.0, 1.0);
                st.strip.first_row = ((f * rows.len() as f32) as usize).saturating_sub(n / 2).min(rows.len() - n);
            }
        } else if origin.map_or(false, |o| o.x >= x0) {
            let (from, to) = st.strip.window(cursor, end, follow);
            let dt = -(resp.drag_delta().x / w) as f64 * (to - from) as f64;
            if dt != 0.0 { st.sim.follow = false; st.strip.pan(dt.round() as i64, cursor, end, false); }
        }
    }
    if resp.clicked() {
        if let Some(q) = resp.interact_pointer_pos().filter(|q| q.x >= x0 && q.x <= x1) {
            let (from, to) = st.strip.window(cursor, end, follow);
            let t = (from + (((q.x - x0) / w).clamp(0.0, 1.0) as f64 * (to - from) as f64) as u64).min(end);
            st.sim.follow = false; st.sim.playing = false;
            st.sim.cursor_ns = t;
            st.strip.start = Some((from, t));
        }
    }
    let follow = st.sim.live() && st.sim.follow;
    let (from, to) = st.strip.window(st.sim.cursor_ns, end, follow);
    // drawing
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(3), wv.bg);
    painter.rect_filled(Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + STRIP_RULER_H)), CornerRadius::ZERO, wv.ruler_bg);
    let small = egui::FontId::monospace(10.0);
    painter.text(pos2(x0 + 2.0, rect.top() + 1.0), egui::Align2::LEFT_TOP, fmt_ns(from), small.clone(), wv.ruler_text);
    painter.text(pos2(x1 - 2.0, rect.top() + 1.0), egui::Align2::RIGHT_TOP, fmt_ns(to), small.clone(), wv.ruler_text);
    painter.text(pos2((x0 + x1) / 2.0, rect.top() + 1.0), egui::Align2::CENTER_TOP, format!("{} window", fmt_ns(to - from)), small.clone(), wv.dim_text);
    // the strip's name folds it (a click on it, left of the time ruler)
    let fold_r = Rect::from_min_size(rect.min, vec2(STRIP_LABEL_W - 4.0, STRIP_RULER_H));
    let fold = ui.interact(fold_r, resp.id.with("fold"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Fold the Pmod strip to one line: the board drawing gets its height");
    fold.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Fold Pmod pins"));
    if fold.hovered() { painter.rect_filled(fold_r, CornerRadius::ZERO, p.hover); }
    crate::icons::paint(&painter, pos2(rect.left() + 9.0, rect.top() + STRIP_RULER_H / 2.0), 4.0, Icon::ChevDown, wv.dim_text);
    painter.text(pos2(rect.left() + 18.0, rect.top() + 1.0), egui::Align2::LEFT_TOP, "Pmod pins", small.clone(), wv.dim_text);
    if fold.clicked() { st.sim.strip = false; st.sim.live_cfg_changed = true; }
    let x_of = |t: u64| x0 + ((t.saturating_sub(from)) as f64 / (to - from).max(1) as f64) as f32 * w;
    // the part after the run's end is shaded
    if end < to { painter.rect_filled(Rect::from_min_max(pos2(x_of(end.max(from)), rect.top() + STRIP_RULER_H), pos2(x1, rect.bottom())), CornerRadius::ZERO, wv.end_shade); }
    let cols_n = (w * ui.ctx().pixels_per_point()).round().max(1.0) as usize;
    let px = w / cols_n as f32;
    for (i, row) in rows.iter().enumerate().skip(st.strip.first_row).take(n) {
        let top = rect.top() + STRIP_RULER_H + (i - st.strip.first_row) as f32 * STRIP_ROW_H;
        painter.line_segment([pos2(rect.left(), top), pos2(x1, top)], Stroke::new(1.0, wv.row_line));
        painter.text(pos2(rect.left() + 4.0, top + STRIP_ROW_H / 2.0), egui::Align2::LEFT_CENTER, format!("{:<4} {}", row.dir, row.label), small.clone(), wv.signal_name_text);
        let (yh, yl) = (top + 3.0, top + STRIP_ROW_H - 3.0);
        let ym = (yh + yl) / 2.0;
        if let Some(why) = &row.why { painter.text(pos2(x0 + 4.0, ym), egui::Align2::LEFT_CENTER, why, small.clone(), wv.dim_text); continue; }
        let Some(edges) = st.sim.replay.as_mut().and_then(|r| r.edges(&row.res)) else { continue };
        let trace = match row.dir { "in" => wv.trace_input, "out" => wv.trace_output, _ => wv.trace_level };
        let (start, cols) = strip_cols(edges, from, to, cols_n);
        let y_of = |b: Bit4| match b { Bit4::H => yh, Bit4::L => yl, _ => ym };
        let run = |a: f32, b: f32, lvl: Bit4| {
            if b <= a { return; }
            match lvl {
                Bit4::H | Bit4::L => { painter.line_segment([pos2(a, y_of(lvl)), pos2(b, y_of(lvl))], Stroke::new(1.5, trace)); }
                Bit4::Z => { painter.line_segment([pos2(a, ym), pos2(b, ym)], Stroke::new(1.5, wv.z_line)); }
                _ => { let r = Rect::from_min_max(pos2(a, yh), pos2(b, yl)); painter.rect_filled(r, CornerRadius::ZERO, wv.x_fill); painter.line_segment([pos2(a, yh), pos2(b, yh)], Stroke::new(1.0, wv.x_stroke)); painter.line_segment([pos2(a, yl), pos2(b, yl)], Stroke::new(1.0, wv.x_stroke)); }
            }
        };
        let (mut cur, mut xa) = (start, x0);
        for (c, col) in cols.iter().enumerate() {
            let x = x0 + c as f32 * px;
            match *col {
                Col::Lvl(_) => {}
                Col::Edge(v) => { run(xa, x + px, cur); painter.line_segment([pos2(x + px, y_of(cur)), pos2(x + px, y_of(v))], Stroke::new(1.5, trace)); cur = v; xa = x + px; }
                Col::Busy(v) => { run(xa, x, cur); painter.rect_filled(Rect::from_min_max(pos2(x, yh), pos2(x + px, yl)), CornerRadius::ZERO, trace); cur = v; xa = x + px; }
            }
        }
        run(xa, x_of(end.min(to)).max(xa), cur);
    }
    // the cursor
    if (from..=to).contains(&st.sim.cursor_ns) {
        let x = x_of(st.sim.cursor_ns);
        painter.line_segment([pos2(x, rect.top() + STRIP_RULER_H), pos2(x, rect.bottom())], Stroke::new(1.5, wv.cursor_a));
    }
    // the scroll bar
    if bar {
        let track = Rect::from_min_max(pos2(x1 + 2.0, rect.top() + STRIP_RULER_H), pos2(rect.right() - 1.0, rect.top() + STRIP_RULER_H + n as f32 * STRIP_ROW_H));
        painter.rect_filled(track, CornerRadius::same(3), wv.row_line);
        let (a, b) = (st.strip.first_row as f32 / rows.len() as f32, (st.strip.first_row + n) as f32 / rows.len() as f32);
        painter.rect_filled(Rect::from_min_max(pos2(track.left(), track.top() + a * track.height()), pos2(track.right(), track.top() + b * track.height())), CornerRadius::same(3), wv.dim_text);
    }
    resp.on_hover_text("Pmod pins of the design around the cursor. Wheel: zoom (over the names: scroll the rows); drag: move the window; click: move the cursor");
}

/// The Board pane for the project `proj` (its part picks the board; its constraints file maps port bits to parts for the cross-probe and the
/// simulation). All state is in `st`, the selection shared with Pin Assignment in `st.probe`; Run is returned in `Out` (the shell has the tools).
/// How long the first runnable button stays outlined after the pane was opened (U-1).
pub const FLASH_S: f32 = 1.5;

/// Where a check-row item leads (U-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump { DevicePacks, Constraints, AddSource, Pins, RunSettings }

/// One item of the check row (U-1): an Error blocks the run; a Warning does not.
#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub error: bool, pub text: String, pub tip: String, pub jump: Option<Jump> }

fn has_xdc(proj: &Project) -> bool { proj.docs.iter().any(|d| d.kind == similera_core::project::Kind::Constraint) }

/// The map notes the check row shows: the missing PULLUPs (PS/2 lines, Pmod inouts) and the problems of reading the XDC (PIN-004, PIN-005).
fn check_note(n: &str) -> bool { n.starts_with("warning:") || n.contains("no PULLUP") || n.starts_with("PIN-") }

/// The check row's items (U-1), from the board pack, the project and its map, and the last run.
pub fn checks(st: &State, proj: &Project, map: Option<&BoardMap>) -> Vec<Check> {
    let mut v = vec![];
    let mut c = |error: bool, text: String, tip: &str, jump: Option<Jump>| v.push(Check { error, text, tip: tip.to_string(), jump });
    if st.pack.is_none() {
        let what = if proj.part.trim().is_empty() { "the project (it has no part)".to_string() } else { format!("the part {}", proj.part) };
        c(true, format!("No board pack for {what}: there is no board to simulate"),
          "Board Simulation draws and simulates the board of the project's part, from a board pack. Click: Settings > Device packs, which lists the packs and boards found on this PC.", Some(Jump::DevicePacks));
    }
    let xdc = has_xdc(proj);
    if !xdc {
        c(true, "No constraints file (.xdc): no port is on a board pin".into(),
          "Board Simulation puts the top module's ports on the board's pins through the constraints file. Click: Add Sources, to add one (Pin Assignment can also write it).", Some(Jump::AddSource));
    }
    if let (Some(m), true) = (map, xdc) {
        if !m.unmapped.is_empty() {
            let n = m.unmapped.len();
            let list = if n <= 6 { m.unmapped.join(", ") } else { format!("{} and {} more", m.unmapped[..6].join(", "), n - 6) };
            c(false, format!("Not on a board pin: {list}"), &format!("These ports of the top module have no pin in the constraints file, so the board does not show or drive them:\n{}\nClick: Pin Assignment.", m.unmapped.join("\n")), Some(Jump::Pins));
        }
        if m.clock.is_none() {
            c(false, "No port is on the board's clock pin".into(), "No port of the top module is on the board's clock oscillator pin, so the simulation drives no clock (fine for logic without a clock). Click: Pin Assignment.", Some(Jump::Pins));
        }
        for n in m.notes.iter().filter(|n| check_note(n)) {
            c(false, n.trim_start_matches("warning:").trim().to_string(), "From the constraints file. Click: open it.", Some(Jump::Constraints));
        }
        // SIMILERA Web (author 2026-12-23): the parts the browser does not simulate, in one line (WEB-002; empty on the desktop)
        if let Some(t) = boardsim::left_out_text(m) {
            c(false, format!("[{}] {}", crate::web::BOARD_CODE, t.split(". ").next().unwrap_or(&t)), &t, None);
        }
    }
    let sim = &st.sim;
    let vlt = sim.engine == boardsim::Engine::Verilator;
    let src_changed = !sim.running() && sim.ran_src.as_ref().map_or(false, |k| !st.src_key.is_empty() && *k != st.src_key);
    if src_changed {
        c(false, format!("The design or the constraints changed since this run: {}", if vlt { "Build, then Simulate again" } else { "Simulate again" }),
          "A source file or the constraints file differs from the one the last run used (edited, saved or not). Simulate saves the files and runs them.", None);
    }
    if sim.stale() {
        c(false, format!("Inputs, parameters or run length changed since this run: {}", if vlt && matches!(sim.vlt, VltState::Needed { changed: true }) { "Build, then Simulate again" } else { "Simulate again" }),
          "The inputs in the timeline, the parameters or the run length differ from the ones the shown run used. Click: show the run settings.", Some(Jump::RunSettings));
    }
    if vlt && !src_changed && matches!(sim.vlt, VltState::Needed { changed: true }) {
        c(false, "Verilator: the design or a parameter changed since the last build: Build again".into(), "The built program is of an older design or other parameters. Build compiles it again (about 10 s).", None);
    }
    v
}

/// The start of a frame, the same for this pane and the Breadboard tab (both show one run): the news of a run, the project's board, map and parameters.
pub fn begin(st: &mut State, ctx: &egui::Context, proj: &Project, out: &mut Out) -> Option<BoardMap> {
    if let Some((msgs, toast)) = st.sim.poll() { out.msgs = msgs; out.toast = Some(toast); }
    st.sim.live_tick(ctx);
    st.side.vga.poll(st.sim.running() && !st.sim.building(), st.sim.live());
    st.load_for_part(&proj.part);
    st.sim.load_params(proj);
    // the project's folder (Reset flash and the file dialogs need it before the first run)
    if !st.sim.running() && st.sim.proj_dir != proj.dir { st.sim.proj_dir = proj.dir.clone(); }
    st.map_for(proj)
}
/// Play: the cursor moves by the chosen speed; in a live run it waits at the live end for more (it does not stop).
pub fn advance(sim: &mut Sim, ctx: &egui::Context) {
    if !sim.playing { return; }
    let end = sim.replay.as_ref().map_or(0, |r| r.end_ns);
    let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
    sim.cursor_ns = (sim.cursor_ns + (SPEEDS[sim.speed] as f64 * dt) as u64).min(end);
    if sim.cursor_ns >= end && !sim.live() { sim.playing = false; } else { ctx.request_repaint(); }
}
/// What the run does or did, in one line; `None`: nothing to say yet.
pub fn run_text(ctx: &egui::Context, sim: &Sim, p: &Palette) -> Option<(String, Color32)> {
    if let Some(j) = &sim.job {
        ctx.request_repaint_after(std::time::Duration::from_millis(if j.live.is_some() { sim.live_interval_ms().max(250) } else { 250 }));
        Some(if j.live.is_some() { (format!("{}  Simulated {} in {:.0} s.", sim.status, fmt_ns(sim.replay.as_ref().map_or(0, |r| r.end_ns)), j.started.elapsed().as_secs_f64()), p.dim) }
            else { (format!("{} {:.0} s of about {:.0} s{}", sim.status, j.started.elapsed().as_secs_f64(), j.est_s.max(1.0), sim.log.last().map_or(String::new(), |l| format!("  ({})", l.trim()))), p.dim) })
    } else if !sim.status.is_empty() {
        Some((sim.status.clone(), if sim.status.starts_with("The board simulation") || sim.status.starts_with("The Verilator build") { p.warn } else { p.dim }))
    } else { None }
}

/// What to press first, and that nothing goes to a board (U-1): in the status row until the first run. A run that cannot start has it as a banner.
fn first_hint(sim: &Sim) -> Option<String> {
    if sim.ran_with.is_some() || sim.running() { return None; }
    Some( if sim.blocked { "Board Simulation cannot run yet: an Error below says why (click it to go there).".to_string() } else {
        let vlt = sim.engine == boardsim::Engine::Verilator;
        match (&sim.vlt, vlt) {
            (_, false) if sim.netlist_cmp => "No simulation yet. Press Simulate: it runs the design in Icarus Verilog and, with Compare with netlist on, also synthesizes it with Yosys and compares the netlist's outputs. Nothing is sent to a board.".to_string(),
            (_, false) => "No simulation yet. Press Simulate: it runs the design in Icarus Verilog (no synthesis needed). Nothing is sent to a board.".to_string(),
            (VltState::Built(..), true) => "No simulation yet. Press Simulate: it runs the built Verilator program. Nothing is sent to a board.".to_string(),
            (VltState::NoTools(_), true) => "Verilator is not available on this PC (hover Verilator for why): choose Icarus to simulate.".to_string(),
            _ => "No simulation yet. Press Build: Verilator compiles the design (about 10 s); then Simulate and Live run it. Nothing is sent to a board.".to_string(),
        }
    })
}
fn banner(ui: &mut Ui, p: &Palette, sim: &Sim) {
    let Some(text) = first_hint(sim) else { return };
    egui::Frame::new().fill(p.accent_soft).corner_radius(4.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
    });
}

/// The check row under the banner (U-1): each Error (blocks the run) and Warning; a click goes to its cause (`Out::jump`).
pub fn check_row(ui: &mut Ui, p: &Palette, items: &[Check], sim: &mut Sim, out: &mut Out) {
    if items.is_empty() { return; }
    ui.horizontal_wrapped(|ui| {
        for c in items {
            let (mark, col) = if c.error { ("Error:", p.err) } else { ("Warning:", p.warn) };
            let sense = if c.jump.is_some() { Sense::click() } else { Sense::hover() };
            let mut r = ui.add(egui::Label::new(RichText::new(format!("{mark} {}", c.text)).small().color(col)).sense(sense)).on_hover_text(&c.tip);
            if c.jump.is_some() { r = r.on_hover_cursor(egui::CursorIcon::PointingHand); }
            if r.clicked() { match c.jump { Some(Jump::RunSettings) => sim.show_settings = true, j => out.jump = j } }
        }
    });
}

/// Open in Waveform: the strip's window of the run (`rows`), without a strip a fixed length around the cursor.
fn wave_request(st: &mut State, rows: &[StripRow], out: &mut Out) {
    if !std::mem::take(&mut st.sim.want_wave) { return; }
    let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
    let (from, to) = if rows.is_empty() { let f = st.sim.cursor_ns.saturating_sub(WAVE_WINDOW_NS / 2).min(end.saturating_sub(WAVE_WINDOW_NS)); (f, f + WAVE_WINDOW_NS) }
                     else { st.strip.window(st.sim.cursor_ns, end, st.sim.live() && st.sim.follow) };
    match st.sim.wave_window(from, to) { Ok(w) => out.open_wave = Some(w), Err(e) => st.sim.status = e }
}
/// The pane with the breadboard: its control row, why a run is blocked, and the Force row. False: this frame is drawn again.
pub fn head(ui: &mut Ui, p: &Palette, st: &mut State, map: Option<&BoardMap>, proj: &Project, out: &mut Out) -> bool {
    st.sim.keyboard(ui.ctx(), map);
    let uart = map.map_or(false, |m| boardsim::parts::has(m, "uart"));
    let ps2 = map.map_or(false, |m| boardsim::parts::first(m, "ps2-hid").is_some());
    controls(ui, p, st, map, proj, out, uart, ps2);
    if ui.ctx().will_discard() { return false; }
    wave_request(st, &[], out);
    if st.sim.blocked { banner(ui, p, &st.sim); }
    if st.sim.show_force { force_row(ui, p, &mut st.sim, proj); }
    true
}
/// Show breadboard, Hide breadboard: true when it is pressed.
pub fn bread_button(ui: &mut Ui, p: &Palette, shown: bool) -> bool {
    icon_button(ui, p, Icon::Holes, p.accent, if shown { "Hide breadboard" } else { "Show breadboard" }, None, true,
                "The breadboard beside the board: LEDs, buttons, displays and coloured wires on the board's pins. Simulate and Live run your design together with them.")
}
/// The board's own button or slide switch at a place of the drawing (board units), for the breadboard.
pub fn button_at(layout: &Layout, x: f32, y: f32) -> Option<&LShape> {
    layout.shapes.iter().filter(|s| matches!(s.kind.as_str(), "button" | "switch")).find(|s| touch_box(s).is_some_and(|(bx, by, w, h)| x >= bx && x <= bx + w && y >= by && y <= by + h))
}
/// Flip the switch, or press the button: the cap goes down, and the port on it gets the press at the cursor or, in a live run, now. What to say about it.
pub fn press_button(st: &mut State, sh: &LShape, map: Option<&BoardMap>) -> String {
    let (key, slide) = (touch_key(sh).unwrap_or_default(), sh.kind == "switch");
    if !slide { st.touch.pos.insert(key.clone(), 1.0); st.touch.held = Some(key.clone()); }
    let Some((m, b)) = sh.res.first().and_then(|r| map.and_then(|m| m.by_res(r).map(|b| (m, b)))) else {
        if slide && !st.touch.loose_sw.remove(&key) { st.touch.loose_sw.insert(key); }
        return format!("{}: no port of the design is on this {}", sh.label, if slide { "switch" } else { "button" });
    };
    let (t, w, idle) = (st.sim.input_time(), st.sim.press_ns(), boardsim::idle_level(m, &b.res));
    if slide {
        let up = !st.sim.timeline.level_at(&b.bit, t, idle);
        return match st.sim.timeline.set(m, &b.res, t, up) {
            Ok(()) => format!("{} {} at {}{}", sh.label, if up { "up" } else { "down" }, fmt_ns(t), if st.sim.live() { "" } else { ": noted as an input. Simulate shows what it does; Live lets you flip it while it runs." }),
            Err(e) => e,
        };
    }
    match st.sim.timeline.press(m, &b.res, t, w, idle) {
        Ok(()) if st.sim.live() => format!("{} at {}", sh.label, fmt_ns(t)),
        Ok(()) => format!("{} at {}: noted as an input. Simulate shows what it does; Live lets you press while it runs.", sh.label, fmt_ns(t)),
        Err(e) => e,
    }
}

impl State {
    /// Can the project's board stand beside a breadboard (a Tang Nano by its pin rows, a Nexys A7 by its Pmod connectors)?
    pub fn takes_bread(&self) -> bool { self.pack.as_ref().is_some_and(|b| b.breadboard) }
    pub fn bread_shown(&self) -> bool { self.bread && self.takes_bread() }
    /// The pane was opened (Act::Board): outline the first runnable button for `FLASH_S`; no run starts (U-1).
    pub fn opened(&mut self) { self.sim.flash = Some(Instant::now()); }
    /// The shell calls this in every frame, whichever views are shown: a live run goes on while its pane is hidden, and someone has to read its
    /// waveform and delete its old VGA pictures (about 18 MB a second in Celox, measured 2027-01-01). Both calls limit themselves to their interval.
    pub fn keep_live(&mut self, ctx: &egui::Context) {
        if !self.sim.live() { return; }
        self.sim.live_tick(ctx);
        self.side.vga.poll(!self.sim.building(), true);
    }
}

pub fn panel(ui: &mut Ui, p: &Palette, st: &mut State, proj: &Project) -> Out {
    let t0 = Instant::now();
    st.frames += 1;
    let mut out = Out::default();
    let map = begin(st, ui.ctx(), proj, &mut out);
    let (sel, _) = st.resolve(map.as_ref(), &proj.top);
    st.sel = sel;
    st.sim.keyboard(ui.ctx(), map.as_ref());
    st.sim.mouse(ui.ctx());
    // Play: the cursor moves by the chosen speed; in a live run it waits at the live end for more (it does not stop)
    advance(&mut st.sim, ui.ctx());
    // one row of controls (author 2026-12-31), the run settings in a pop-up; the selection, the status and the first hint are in one row under the
    // drawing, the other hints in tooltips, the serial text in its own pane
    let items = checks(st, proj, map.as_ref());
    st.sim.blocked = items.iter().any(|c| c.error);
    let has_board = st.layout.is_some() && st.pack.is_some();
    let uart = map.as_ref().map_or(false, |m| boardsim::parts::has(m, "uart"));
    let ps2 = map.as_ref().map_or(false, |m| boardsim::parts::first(m, "ps2-hid").is_some());
    if has_board { controls(ui, p, st, map.as_ref(), proj, &mut out, uart, ps2); if ui.ctx().will_discard() { return out; } }
    else {
        // without a drawing there is nothing to press: only the reason of a design that cannot run is shown
        ui.label(RichText::new(st.pack.as_ref().map_or("Board".to_string(), |b| b.title.trim().to_string())).strong());
        if st.layout.is_some() || st.sim.blocked { banner(ui, p, &st.sim); }
        check_row(ui, p, &items, &mut st.sim, &mut out);
        if !st.note.is_empty() { ui.label(RichText::new(&st.note).color(p.warn).small()); }
        return out;
    }
    // report 63 step B: the strip's rows (none: no strip); Open in Waveform takes its window
    let rows = map.as_ref().map_or(vec![], |m| strip_rows(m, st.sim.replay.as_ref()));
    wave_request(st, &rows, &mut out);
    if st.sim.blocked { banner(ui, p, &st.sim); }
    check_row(ui, p, &items, &mut st.sim, &mut out);
    if has_board && st.sim.show_force { force_row(ui, p, &mut st.sim, proj); }
    let (Some(layout), Some(pack)) = (st.layout.clone(), st.pack.clone()) else { return out; };
    // what the dynamic layer shows: the run at the cursor, else idle or demo values; the inputs come from the timeline
    let mut shown = match &st.sim.replay {
        Some(r) => picture(r, &layout, st.sim.cursor_ns, st.sim.window_ns, st.sim.threshold, p),
        None if st.demo => BoardState::demo(&layout, &pack),
        None => st.show.clone(),
    };
    if let Some(m) = &map { if st.sim.replay.is_some() || !st.sim.timeline.changes.is_empty() || st.sim.set_inputs { inputs_at(&st.sim.timeline, m, st.sim.cursor_ns, &mut shown); } }
    if let Some(m) = &map { pmod_inputs_at(&st.sim.timeline, m, st.sim.cursor_ns, &mut shown); }
    // report 68: the PHY's LEDs from its log at the cursor (LD24 link, off for a moment per frame; LD23 100 Mb/s), keyed by their reference
    if st.sim.replay.is_some() && map.as_ref().map_or(false, |m| boardsim::parts::has(m, "eth-rmii")) {
        if let Some(s) = st.sim.eth_state() { if s.ld24 { shown.lit.insert("LD24".into()); } if s.ld23 { shown.lit.insert("LD23".into()); } }
    }
    // the power switch off: nothing on the board is lit (the switches and buttons keep their place)
    if st.touch.power_off { shown.dark(); }
    // the drawing takes all the height but one row (the status row under it)
    let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let avail = ui.available_size();
    let (whole, _) = ui.allocate_exact_size(vec2(avail.x, avail.y - row_h - strip_space(rows.len(), st.sim.strip)).max(vec2(100.0, 100.0)), Sense::hover());
    // the sensor panel beside the drawing (a design with a port on a modelled sensor or the audio output, in a pane wide enough)
    // (two columns of it when the pane is short and wide)
    let sw = crate::ui_sensors::SIDE_W;
    let cols = if whole.height() < 560.0 && whole.width() >= 2.0 * sw + 400.0 { 2 } else { 1 };
    // (in the browser only for the VGA monitor: the other parts are not simulated there, boardsim::basic)
    let side_rect = (map.as_ref().map_or(false, |m| !crate::web::WEB && st.sim.all_parts || crate::ui_sensors::wanted(m)) && whole.width() >= 2.4 * sw)
        .then(|| Rect::from_min_max(pos2(whole.right() - sw * cols as f32, whole.top()), whole.max));
    st.side_shown = side_rect.is_some();
    let rect = match side_rect { Some(sr) => Rect::from_min_max(whole.min, pos2(sr.left() - 4.0, whole.bottom())), None => whole };
    let resp = ui.interact(rect, ui.scope_id().with("board_drawing"), Sense::click_and_drag());
    let area = rect;
    // zoom about the pointer, pan by dragging, double-click fits
    let fit = ((area.width() / (layout.size[0] + 2.0 * PAD)).min(area.height() / (layout.size[1] + 2.0 * PAD))).max(0.01);
    if resp.hovered() {
        // zoom in steps of 1.2 per wheel notch (about 40 points of wheel each), so the static layer is rebuilt once per notch, not every frame
        // wheel in notches: a line is one notch, 40 points are one notch, a page four
        let (raw, pinch) = ui.input(|i| (i.events.iter().map(|e| match e {
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y * 40.0,
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => delta.y * 160.0,
            egui::Event::MouseWheel { delta, .. } => delta.y,
            _ => 0.0 }).sum::<f32>(), i.zoom_delta()));
        let steps = if raw > 0.0 { (raw / 40.0).round().clamp(1.0, 4.0) } else if raw < 0.0 { (raw / 40.0).round().clamp(-4.0, -1.0) } else { 0.0 };
        let factor = 1.2f32.powf(steps) * pinch;
        if (factor - 1.0).abs() > 1e-4 {
            let old = st.zoom; st.zoom = (st.zoom * factor).clamp(0.5, 8.0);
            if let Some(ptr) = resp.hover_pos() { let c = area.center() + st.pan; st.pan += (ptr - c) * (1.0 - st.zoom / old); }
        }
    }
    // a drag that starts on a button or a switch holds the part; elsewhere it moves the board
    if resp.dragged() && st.touch.held.is_none() { st.pan += resp.drag_delta(); }
    if resp.double_clicked() { st.zoom = 1.0; st.pan = egui::Vec2::ZERO; }
    let s = fit * st.zoom;
    let full = vec2((layout.size[0] + 2.0 * PAD) * s, (layout.size[1] + 2.0 * PAD) * s);
    let o = area.center() + st.pan - full / 2.0;
    let ppp = ui.ctx().pixels_per_point();
    st.view = (o.x, o.y, s);
    // the part under a pointer press is held until the button is released; every part moves towards its place (Touch::animate)
    let touch_at = |q: Pos2| -> Option<&LShape> {
        let (bx, by) = ((q.x - o.x) / s - PAD, (q.y - o.y) / s - PAD);
        layout.shapes.iter().filter_map(|sh| touch_box(sh).map(|bb| (sh, bb))).filter(|(_, (x, y, w, h))| bx >= *x && bx <= x + w && by >= *y && by <= y + h)
            .min_by(|a, b| (a.1 .2 * a.1 .3).total_cmp(&(b.1 .2 * b.1 .3))).map(|(sh, _)| sh)
    };
    let (press, down, origin) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.press_origin()));
    if press && resp.hovered() { st.touch.held = origin.and_then(touch_at).and_then(touch_key); }
    else if !down { st.touch.held = None; }
    if st.touch.animate(&layout, &shown, ui.input(|i| i.stable_dt).clamp(0.0, 0.05)) { ui.ctx().request_repaint(); }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, p.editor);
    // static layer: rebuilt only when the key changes
    let key = ((s * 10000.0) as i32, (ppp * 100.0) as i32, p.editor.to_array().iter().fold(0u32, |a, &c| a.wrapping_mul(31).wrapping_add(c as u32)), p.dark);
    if st.cache.as_ref().map_or(true, |c| c.key != key) {
        let tb = Instant::now();
        let mut pt = Pt { painter: &painter, o, s, ppp, bg: p.editor, out: Vec::with_capacity(1400), text: 0, hidden_text: 0 };
        for sh in layout.shapes.iter().filter(|x| !x.is_hidden()) { draw_static(&mut pt, sh); }
        st.stats.static_shapes = pt.out.len(); st.stats.static_text = pt.text; st.stats.hidden_text = pt.hidden_text;
        st.cache = Some(Cache { key, origin: o, shapes: pt.out });
        st.stats.build_us = tb.elapsed().as_micros(); st.stats.builds += 1;
    }
    if let Some(c) = &mut st.cache {
        // a pan or a resize that keeps the scale moves the cached shapes once and keeps them at the new place
        let d = o - c.origin;
        if d.length_sq() > 0.0 { for sh in c.shapes.iter_mut() { sh.translate(d); } c.origin = o; }
        painter.extend(c.shapes.iter().cloned());
    }
    // dynamic layer
    let mut pt = Pt { painter: &painter, o, s, ppp, bg: p.editor, out: Vec::with_capacity(200), text: 0, hidden_text: 0 };
    for sh in &layout.shapes { draw_dynamic(&mut pt, sh, &shown, &st.touch); }
    // GS-20b: the selected part(s), a tinted box (the theme's selection colour) and a thick accent outline (eight digits for a shared segment
    // cathode); thicker than the hover outline, and at least 2 points wide at any zoom
    for id in &st.sel {
        for sh in layout.shapes_of(id).into_iter().filter(|x| !x.is_hidden()) {
            if let Some((x, y, w, h)) = hit_box(sh) {
                pt.rect(x - 7.0, y - 7.0, w + 14.0, h + 14.0, p.sel, 4.0);
                pt.rect_o(x - 7.0, y - 7.0, w + 14.0, h + 14.0, p.accent, 4.0, (5.0f32).max(2.0 / s));
            }
        }
    }
    // hover: outline and tooltip; a click selects the part (and its port bit) for Pin Assignment, a click on the bare board clears
    st.hover = None;
    let to_board = |q: Pos2| ((q.x - o.x) / s - PAD, (q.y - o.y) / s - PAD);
    // smallest box under the pointer wins (a LED inside the switch row, a button inside a block)
    let hit_at = |q: Pos2| {
        let (bx, by) = to_board(q);
        layout.shapes.iter().filter_map(|sh| hit_box(sh).map(|bb| (sh, bb))).filter(|(_, (x, y, w, h))| bx >= *x && bx <= x + w && by >= *y && by <= y + h)
            .min_by(|a, b| (a.1 .2 * a.1 .3).total_cmp(&(b.1 .2 * b.1 .3)))
    };
    if let Some(ptr) = resp.hover_pos() {
        if let Some((sh, (x, y, w, h))) = hit_at(ptr) {
            pt.rect_o(x - 3.0, y - 3.0, w + 6.0, h + 6.0, p.accent, 3.0, 2.5);
            st.hover = sh.res.first().cloned();
            let mut tip = tooltip(sh, &pack);
            let bits: Vec<String> = sh.res.iter().filter_map(|r| map.as_ref().and_then(|m| m.by_res(r)).map(|b| format!("port bit {} on pin {}", b.name, b.pin))).collect();
            tip.push_str(&if bits.is_empty() { format!("\nnot connected to a port of {}", if proj.top.is_empty() { "the top module" } else { &proj.top }) } else { format!("\n{}", bits.join("\n")) });
            if let (Some(m), Some(r)) = (map.as_ref(), sh.res.first()) { if let Some(d) = shown.pins.get(r) { tip.push_str(&pin_tip(m, r, d, &st.sim)); } }
            tip.push_str("\nclick: select in Pin Assignment");
            resp.clone().on_hover_ui_at_pointer(|ui| { ui.label(RichText::new(tip).monospace()); });
        } else if let Some(sh) = touch_at(ptr) {
            // the power switch and PROG have no resource: an outline and a line of help
            if let Some((x, y, w, h)) = touch_box(sh) { pt.rect_o(x - 3.0, y - 3.0, w + 6.0, h + 6.0, p.accent, 3.0, 2.5); }
            let tip = if sh.kind == "power_switch" { "Power switch: click to show the board on or off (drawing only; the simulation is not changed)" } else { "PROG button: it moves on the drawing; it is not part of the board simulation" };
            resp.clone().on_hover_ui_at_pointer(|ui| { ui.label(tip); });
        }
        if touch_at(ptr).is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    }
    // a click on a part that moves (polish 2026-12-07): the power switch turns the drawing on or off, PROG and the parts no port is on move on
    // the drawing only (and say so), a connected part records its change at the cursor with Set inputs (GS-21), else it is selected (GS-20b)
    let mut handled = false;
    if resp.clicked() {
        if let Some(sh) = resp.interact_pointer_pos().and_then(touch_at) {
            let key = touch_key(sh).unwrap_or_default();
            let res = sh.res.first().cloned();
            let bit = res.as_ref().and_then(|r| map.as_ref().and_then(|m| m.by_res(r))).map(|b| b.bit.clone());
            let top = if proj.top.is_empty() { "the top module".to_string() } else { proj.top.clone() };
            // a quick click shows the whole press: the cap goes down at once and comes back up
            if sh.kind == "button" { st.touch.pos.insert(key.clone(), 1.0); }
            match (sh.kind.as_str(), &bit) {
                ("power_switch", _) => {
                    handled = true;
                    st.touch.power_off = !st.touch.power_off;
                    st.sim.status = if st.touch.power_off { "Power switch off: the drawing shows the board dark. The simulated design is not changed; switch it on to see the run again.".into() } else { "Power switch on: the drawing shows the run again.".into() };
                }
                ("button", None) if res.is_none() => { handled = true; st.sim.status = format!("{}: pressed on the drawing; this button is not part of the board simulation", sh.label); }
                ("switch", None) => {
                    if !st.touch.loose_sw.remove(&key) { st.touch.loose_sw.insert(key.clone()); }
                    handled = st.sim.set_inputs;
                    st.sim.status = format!("{}: no port of {top} is on it, so it moves on the drawing only", sh.label);
                }
                (_, None) => { handled = st.sim.set_inputs; st.sim.status = format!("{}: no port of {top} is on it, so the press changes nothing in the simulation", sh.label); }
                (_, Some(b)) if st.sim.set_inputs => {
                    handled = true;
                    if let Some(m) = map.as_ref() {
                        let (res, t) = (res.clone().unwrap_or_default(), st.sim.input_time());
                        let idle = boardsim::idle_level(m, &res);
                        let r = if sh.kind == "switch" { let cur = st.sim.timeline.level_at(b, t, idle); st.sim.timeline.set(m, &res, t, !cur) } else { let w = st.sim.press_ns(); st.sim.timeline.press(m, &res, t, w, idle) };
                        st.sim.status = match r {
                            Ok(()) if st.sim.live() => format!("{} at {}, the live end: the running simulation takes it at its next poll", sh.label, fmt_ns(t)),
                            Ok(()) => format!("{} at {}: recorded in the timeline (Simulate to see it)", sh.label, fmt_ns(t)),
                            Err(e) => e,
                        };
                    }
                }
                (_, Some(b)) => { st.sim.status = format!("{} ({b}): selected. Turn on Set inputs to {} it in the simulation at the cursor", sh.label, if sh.kind == "switch" { "flip" } else { "press" }); }
            }
        }
    }
    // report 63: with Set inputs on, a click on a Pmod pin toggles an input or says why it cannot (before the cross-probe below)
    let top = if proj.top.is_empty() { "the top module".to_string() } else { proj.top.clone() };
    let pmod_at = |q: Pos2| hit_at(q).filter(|(sh, _)| sh.kind == "pin").and_then(|(sh, _)| sh.res.first().cloned()).filter(|r| map.as_ref().map_or(false, |m| boardsim::parts::pmod_pin(m, r).is_some()));
    if resp.clicked() && !handled && st.sim.set_inputs {
        if let (Some(res), Some(m)) = (resp.interact_pointer_pos().and_then(pmod_at), map.as_ref()) { st.sim.status = st.sim.pmod_click(m, &res, &top); handled = true; }
    }
    // right-click on a Pmod input: Toggle, Clock generator..., Remove generator
    if resp.secondary_clicked() {
        st.menu_pin = resp.interact_pointer_pos().and_then(pmod_at).filter(|r| map.as_ref().and_then(|m| pmod_dot(m, r)).map_or(false, |b| b.input));
        if st.menu_pin.is_none() { if let (Some(r), Some(m)) = (resp.interact_pointer_pos().and_then(pmod_at), map.as_ref()) { st.sim.status = format!("{}: only a Pmod input of the design has a clock generator", boardsim::parts::pmod_pin(m, &r).map_or(r.clone(), |p| p.0)); } }
    }
    if let Some(m) = map.as_ref() {
        resp.context_menu(|ui| {
            let Some(res) = st.menu_pin.clone() else { ui.close(); return };
            let pin = boardsim::parts::pmod_pin(m, &res).map_or(res.clone(), |p| p.0);
            let bit = m.by_res(&res).map(|b| b.bit.clone()).unwrap_or_default();
            ui.label(RichText::new(format!("{pin} ({bit})")).strong());
            if ui.button("Toggle").on_hover_text(if st.sim.live() { "Change its level at the live end" } else { "Change its level at the cursor (Set inputs need not be on)" }).clicked() { st.sim.status = st.sim.pmod_click(m, &res, &top); ui.close(); }
            if ui.button("Clock generator...").on_hover_text("A clock on this input: period, duty cycle, start and stop, in whole board-clock cycles").clicked() {
                let g = st.sim.timeline.gen_of(&bit).cloned();
                st.gen_dlg = Some(match g {
                    Some(g) => GenDlg { res: res.clone(), period: boardsim::ns_text(g.period_ns), duty: format!("{}", (g.high_ns as f64 * 1000.0 / g.period_ns.max(1) as f64).round() / 10.0), start: boardsim::ns_text(g.start_ns), stop: g.stop_ns.map_or(String::new(), boardsim::ns_text) },
                    None => GenDlg { res: res.clone(), period: "1us".into(), duty: "50".into(), start: boardsim::ns_text(st.sim.input_time()), stop: String::new() },
                });
                ui.close();
            }
            let has = st.sim.timeline.gen_of(&bit).is_some();
            if ui.add_enabled(has, egui::Button::new("Remove generator")).clicked() {
                st.sim.timeline.remove_gen(&bit);
                st.sim.status = format!("{pin} ({bit}): clock generator removed{}", if st.sim.live() { " (applies from the next run, not in this live run)" } else { "" });
                ui.close();
            }
        });
        gen_dialog(ui.ctx(), p, st, m);
    }
    if resp.clicked() && !handled {
        if let Some(ptr) = resp.interact_pointer_pos() {
            match hit_at(ptr).and_then(|(sh, _)| click_res(sh, map.as_ref())) {
                Some(res) => {
                    let bit = map.as_ref().and_then(|m| m.by_res(&res)).map(|b| b.bit.clone());
                    st.probe = Probe { scroll: bit.is_some(), bit, res: Some(res), text: String::new(), pins_dirty: st.probe.pins_dirty };
                    let (sel, text) = st.resolve(map.as_ref(), &proj.top);
                    st.sel = sel; st.probe.text = text;
                }
                None => { st.probe = Probe { pins_dirty: st.probe.pins_dirty, ..Default::default() }; st.sel.clear(); }
            }
        }
    }
    st.stats.dynamic_shapes = pt.out.len();
    painter.extend(pt.out);
    // in the corner of the drawing, where the row of the breadboard begins when it is shown: the control row above keeps its room
    if st.takes_bread() {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(rect.min + vec2(4.0, 2.0), vec2(200.0, 28.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if bread_button(&mut c, p, false) { out.bread = true; }
    }
    st.shown = shown;
    if let (Some(sr), Some(m)) = (side_rect, map.as_ref()) {
        ui.painter().rect_filled(sr, CornerRadius::same(4), p.panel);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink(6.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        egui::ScrollArea::vertical().id_salt("board_sensors").auto_shrink([false, false]).show(&mut cui, |ui| crate::ui_sensors::side_panel(ui, p, &mut st.sim, &mut st.side, m, cols));
    }
    // the strip under the drawing (report 63 step B)
    if rows.is_empty() { st.strip_rect = None; } else { strip_ui(ui, p, st, &rows); }
    // the status row under the drawing (the selection as it is after this frame's click)
    let (_, sel_now) = st.resolve(map.as_ref(), &proj.top);
    status_row(ui, p, st, map.as_ref(), &sel_now);
    // the VGA video window (Show Video, or a double-click on the small monitor)
    if map.as_ref().map_or(false, |m| boardsim::parts::has(m, "vga")) { crate::ui_vga::window(ui.ctx(), p, &mut st.side.vga, &st.sim); } else { st.side.vga.big = false; }
    st.stats.frame_us = t0.elapsed().as_micros();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Nexys A7's LEDs as bits (bit i = `ledi`); the tests only: the pane reads no id's spelling (report 61 L1).
    fn leds(v: &BoardState) -> u16 { (0..16).filter(|i| v.lit.contains(&format!("led{i}"))).fold(0, |m, i| m | 1 << i) }
    /// The Nexys A7's digits, index = anode number (`an0` = rightmost).
    fn digits8(v: &BoardState) -> [u8; 8] { core::array::from_fn(|d| v.digits.get(&format!("an{d}")).copied().unwrap_or(0)) }

    /// Option Keyboard (not live): ArrowUp down records one BTNU press at the cursor (held over frames: still one); off records nothing; a key
    /// for a button no port is on (BTNL) says so; Space presses BTNC only when a port is on it.
    #[test]
    fn the_arrow_keys_press_the_buttons_when_keyboard_is_on() {
        let mut proj = fixture("vga-paddle");
        let ctx = egui::Context::default();
        let mut st = State::default();
        let key = |k: egui::Key, pressed: bool| egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, true)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, false)]);
        assert!(st.sim.timeline.changes.is_empty(), "off: the keys press nothing");
        st.test_cmd("keys=on", None);
        st.sim.cursor_ns = 5_000_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, true)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, false)]);
        let ch: Vec<(u64, String, bool)> = st.sim.timeline.changes.iter().map(|c| (c.t_ns, c.bit.clone(), c.value)).collect();
        assert_eq!(ch, vec![(5_000_000, "btnu".to_string(), true), (6_000_000, "btnu".to_string(), false)], "one press of the press length (1 ms)");
        assert!(st.sim.status.starts_with("BTNU at 5 ms"), "{}", st.sim.status);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowLeft, true)]);
        assert!(st.sim.status.starts_with("BTNL: no port"), "{}", st.sim.status);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowLeft, false), key(egui::Key::Space, true)]);
        assert_eq!(st.sim.timeline.changes.len(), 2, "no port on BTNC in this design");
        assert!(st.state_line().contains("board_keys=1"));
    }

    /// Report 62 (B3): on the ps2-keys fixture the panel shows the USB keyboard section; with Keyboard on, A records a PS/2 key at the cursor
    /// (make, then break after the press length), Shift follows the modifier, Ctrl+A stays a shortcut; the arrows press the buttons until
    /// "Arrows: PS/2" is chosen, then ArrowUp is E0 75; Type gives Shift around capitals; the Inputs list names the keys.
    #[test]
    fn the_pc_keys_type_on_the_ps2_keyboard_and_the_arrows_follow_the_choice() {
        let mut proj = fixture("ps2-keys");
        let ctx = egui::Context::default();
        let mut st = State::default();
        let key = |k: egui::Key, pressed: bool, modifiers: egui::Modifiers| egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers };
        let none = egui::Modifiers::NONE;
        let mut shapes = vec![];
        for _ in 0..3 { shapes = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.side_shown && has_text(&shapes, "USB keyboard (PS/2)").is_some() && has_text(&shapes, "Plugged in").is_some());
        assert!(has_text(&shapes, "Arrows:").is_none(), "the arrow choice is shown only with Keyboard on");
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, true, none), key(egui::Key::A, false, none)]);
        assert!(st.sim.timeline.ps2.is_empty(), "Keyboard off: nothing");
        st.test_cmd("keys=on", None);
        st.sim.cursor_ns = 2_000_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, true, none)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, false, none)]);
        assert_eq!(st.sim.timeline.ps2_packets(), vec![(2_000_000, vec![0x1C]), (3_000_000, vec![0xF0, 0x1C])]);
        assert!(st.sim.status.starts_with("PS/2 key A at 2 ms"), "{}", st.sim.status);
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, true, ctrl), key(egui::Key::A, false, ctrl)]);
        assert_eq!(st.sim.timeline.ps2_packets().len(), 2, "Ctrl+A is the window's");
        // the arrows: buttons first (no port on BTNU in this design), then PS/2
        st.sim.cursor_ns = 5_000_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, true, none)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, false, none)]);
        assert!(st.sim.status.starts_with("BTNU: no port"), "{}", st.sim.status);
        assert_eq!(st.sim.timeline.ps2_packets().len(), 2);
        st.sim.arrows_ps2 = true;
        shapes = frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, true, none)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::ArrowUp, false, none)]);
        assert!(has_text(&shapes, "Arrows: PS/2").is_some());
        assert_eq!(&st.sim.timeline.ps2_packets()[2..], &[(5_000_000, vec![0xE0, 0x75]), (6_000_000, vec![0xE0, 0xF0, 0x75])]);
        // Shift: its make and break follow the modifier
        st.sim.cursor_ns = 8_000_000;
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        frame_mods(&ctx, &mut st, &mut proj, vec![key(egui::Key::A, true, shift)], shift);
        frame_mods(&ctx, &mut st, &mut proj, vec![key(egui::Key::A, false, none)], none);
        assert_eq!(st.sim.timeline.ps2_packets()[4..].iter().map(|x| x.1.clone()).collect::<Vec<_>>(), vec![vec![0x12], vec![0x1C], vec![0xF0, 0x12], vec![0xF0, 0x1C]], "Shift then A, each held 1 ms");
        // Type: Shift around the capital, one packet after another
        st.sim.timeline = Timeline::default();
        st.sim.cursor_ns = 1_000_000;
        assert!(st.sim.ps2_type("Hi").is_ok());
        assert_eq!(st.sim.timeline.ps2_packets().into_iter().map(|x| x.1).collect::<Vec<_>>(), vec![vec![0x12], vec![0x33], vec![0xF0, 0x33], vec![0xF0, 0x12], vec![0x43], vec![0xF0, 0x43]]);
        let txt = inputs_text(&st.sim, 10_000_000);
        assert!(txt.contains("1 ms PS/2 key 12 (make LSHIFT)") && txt.contains("PS/2 key F0 43 (break I)"), "{txt}");
        assert!(st.sim.ps2_type("€").is_err());
        // the test hook's commands
        st.sim.timeline = Timeline::default();
        for c in ["ps2key=b@4ms+2ms", "ps2=off@9ms", "ps2=fast@0ms", "arrows=buttons", "ps2type=x@10ms"] { assert!(!st.sim.test_cmd(c, None)); }
        assert_eq!(st.sim.timeline.ps2_packets(), vec![(4_000_000, vec![0x32]), (6_000_000, vec![0xF0, 0x32]), (10_000_000, vec![0x22]), (10_400_000, vec![0xF0, 0x22])]);
        assert_eq!((st.sim.timeline.ps2_mode_at(1), st.sim.timeline.ps2_mode_at(9_000_000), st.sim.arrows_ps2), (2, 0, false));
    }

    /// The PS/2 keyboard from the pane in Icarus (needs SIMILERA_BUNDLE): A at 2 ms and BTNC at 6 ms on ps2-keys; the section's log shows AA,
    /// make A, break A, then ED 04 from the design each answered FA, and the Caps LED is lit at the end.
    #[test]
    fn a_run_from_the_pane_shows_the_ps2_bytes_and_the_lock_leds() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = std::env::temp_dir().join(format!("similera-paneps2-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work); similera_core::fsx::create_dir_all(&work).unwrap();
        for e in similera_core::fsx::read_dir(core_fixture("ps2-keys")).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), work.join(e.file_name())).unwrap(); } }
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj);
        st.sim.timeline.ps2_key(2_000_000, "a", 1_000_000).unwrap();
        for c in ["set=btnc=1@6ms", "set=btnc=0@7ms", "run=12ms"] { assert!(!st.sim.test_cmd(c, m.as_ref())); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 300 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.replay.is_some() && st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        st.sim.test_cmd("end", None);
        let bytes = st.sim.ps2_bytes().cloned().unwrap();
        let lines = crate::ui_sensors::ps2_log_lines(&bytes);
        let want = ["kbd->FPGA AA  self-test passed", "kbd->FPGA 1C  make A", "kbd->FPGA F0", "kbd->FPGA 1C  break A", "FPGA->kbd ED  set LEDs", "kbd->FPGA FA  ack", "FPGA->kbd 04  LEDs: Scroll 0, Num 0, Caps 1", "kbd->FPGA FA  ack"];
        assert_eq!(lines.len(), want.len(), "{lines:#?}");
        for (l, w) in lines.iter().zip(want) { assert!(l.ends_with(w), "{l} / {w}"); }
        assert_eq!(boardsim::ps2::leds(&bytes, st.sim.cursor_ns), Some(0b100));
        let mut shapes = vec![];
        for _ in 0..2 { shapes = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(has_text(&shapes, "Caps 1").is_some(), "the log is drawn");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// Report 72 (B4): on ps2-mouse with the device switched to the mouse, the section is the mouse's (wheel option, pad, Move); the hooks
    /// record the device, the wheel and moves; the PC's keys no longer go to the PS/2 lines; the pad does not bind outside a live run.
    #[test]
    fn the_mouse_section_records_moves_and_the_keys_leave_the_mouse_alone() {
        let mut proj = fixture("ps2-mouse");
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut shapes = vec![];
        for _ in 0..3 { shapes = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(has_text(&shapes, "USB keyboard (PS/2)").is_some(), "the keyboard first");
        for c in ["ps2dev=mouse@0ms", "ps2wheel=on@0ms", "ps2move=10,-5,L,1@2ms", "ps2move=300,0@4ms", "ps2move=x,1@5ms"] { assert!(!st.sim.test_cmd(c, None)); }
        assert!(st.sim.status.contains("not a whole number"), "{}", st.sim.status);
        assert_eq!(st.sim.timeline.ps2_mode_at(0), 13, "plugged, mouse, wheel");
        let mv: Vec<String> = st.sim.timeline.ps2.iter().filter(|e| e.1.is_packet()).map(ps2_ev_text).collect();
        assert_eq!(mv, ["2 ms PS/2 move dx +10, dy -5, wheel +1, buttons L", "4 ms PS/2 move dx +255, dy +0", "4.4 ms PS/2 move dx +45, dy +0"]);
        for _ in 0..2 { shapes = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        for s in ["USB mouse (PS/2)", "Wheel (not the board)", "Mouse pad: works in a Live run", "3 move(s) in the inputs"] { assert!(has_text(&shapes, s).is_some(), "{s}"); }
        // the keys: not to the mouse
        st.test_cmd("keys=on", None);
        st.sim.cursor_ns = 6_000_000;
        let key = |k: egui::Key, pressed: bool| egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, true)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, false)]);
        assert!(st.sim.timeline.ps2_packets().is_empty());
        // Move at the cursor, and the pad outside Live
        st.sim.mouse_move_txt = "1,2,RM".into();
        assert_eq!(st.sim.mouse_move("1,2,RM"), Ok(6_000_000));
        assert_eq!(st.sim.timeline.ps2_buttons_at(6_000_000), 6);
        st.sim.test_cmd("mousebind=on", None);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(!st.sim.mouse_bound && st.sim.status.contains("live run ended"), "{}", st.sim.status);
        // back to the keyboard at 7 ms: the keys go to it again from there
        st.sim.test_cmd("ps2dev=keyboard@7ms", None);
        st.sim.cursor_ns = 8_000_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![key(egui::Key::A, true)]);
        assert_eq!(st.sim.timeline.ps2_packets(), vec![(8_000_000, vec![0x1C]), (9_000_000, vec![0xF0, 0x1C])]);
    }

    /// The mouse pad in a live run (needs SIMILERA_BUNDLE; Icarus): bound by the hook, raw motion of the PC becomes a packet the ps2-mouse
    /// fixture receives (seen in the section's log), and Esc releases the mouse.
    #[test]
    fn the_pc_mouse_moves_the_board_mouse_in_a_live_run() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = scratch_copy("ps2-mouse", "panemouse");
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj);
        for c in ["ps2dev=mouse@0ms", "ps2=fast@0ms", "live"] { st.sim.test_cmd(c, m.as_ref()); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        let end = |st: &State| st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
        // the fixture's set-up ends before 8 ms (core test `ps2_mouse_talks_to_the_fixture_in_icarus`)
        while st.sim.running() && end(&st) < 8_000_000 && t0.elapsed().as_secs() < 300 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.live() && end(&st) >= 8_000_000, "{} {:?}", st.sim.status, st.sim.log);
        st.sim.test_cmd("mousebind=on", None);
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::MouseMoved(vec2(4.0, -3.0))]); }
        assert!(st.sim.mouse_bound, "{}", st.sim.status);
        // the moves at the live end (merged while still ahead of it): 3 x (4, 3), dY up positive
        let sum = st.sim.timeline.ps2.iter().fold((0, 0), |a, e| if let boardsim::Ps2Ev::Move { dx, dy, .. } = e.1 { (a.0 + dx, a.1 + dy) } else { a });
        assert_eq!(sum, (12, 9));
        frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        assert!(!st.sim.mouse_bound && st.sim.status.contains("released"), "{}", st.sim.status);
        let t1 = Instant::now();
        let mut lines: Vec<String> = vec![];
        // the sum of the packets' moves in the log
        let packets = |lines: &[String]| lines.iter().filter_map(|l| l.split_once("packet: dx ")).fold((0, 0), |a, (_, r)| {
            let mut f = r.split(", ");
            let dx: i32 = f.next().unwrap().parse().unwrap();
            let dy: i32 = f.next().unwrap().trim_start_matches("dy ").parse().unwrap();
            (a.0 + dx, a.1 + dy)
        });
        while t1.elapsed().as_secs() < 300 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            st.sim.cursor_ns = end(&st);
            lines = crate::ui_sensors::ps2_log_lines_of(&st.sim.ps2_bytes().cloned().unwrap_or_default(), true);
            if packets(&lines) == (12, 9) { break; }
        }
        st.sim.stop();
        while st.sim.running() && t1.elapsed().as_secs() < 330 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        println!("mouse live: {} ms wall; {:?}", t0.elapsed().as_millis(), lines.iter().rev().take(4).collect::<Vec<_>>());
        assert_eq!(packets(&lines), (12, 9), "{lines:#?}");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }
    /// The time beside the controls keeps three decimals, so it does not change width while a live run grows.
    #[test]
    fn the_time_beside_the_controls_has_three_decimals() {
        assert_eq!([500, 1_500, 10_000_000, 10_200_000, 144_250_000, 2_000_000_000].map(fmt_ns_fixed), ["500 ns", "1.500 us", "10.000 ms", "10.200 ms", "144.250 ms", "2.000 s"]);
        assert_eq!(fmt_ns_fixed(10_000_000).len(), fmt_ns_fixed(10_234_000).len());
    }

    /// The speed shown beside LIVE (report 78 section 12): simulated time per second, two significant digits.
    #[test]
    fn live_speed_reads_as_simulated_time_per_second() {
        assert_eq!(live_speed_text(1_234_000.0), "simulated 1.2 ms per second");
        assert_eq!(live_speed_text(2_990_000.0), "simulated 3.0 ms per second");
        assert_eq!(live_speed_text(45_000_000.0), "simulated 45 ms per second");
        assert_eq!(live_speed_text(870_000.0), "simulated 870 us per second");
        assert_eq!(live_speed_text(1.5e9), "simulated 1.5 s per second");
    }

    #[test]
    fn the_live_hint_names_only_what_the_board_has() {
        let f = |id| live_hint(&BoardPack::builtin(id).unwrap());
        assert!(f("nexys_a7_100").contains("Change the temperature, the tilt, the switches or the buttons (Set"));
        assert!(f("tang_nano_9k").contains("Change the buttons (Set"));
    }

    /// Live options: Auto refresh follows the frame cost (at most LIVE_AUTO_SHARE of one core); a chosen rate is kept; the hooks set both
    /// options and ask the shell to save them.
    #[test]
    fn live_refresh_follows_the_frame_cost_or_the_choice() {
        let mut s = Sim::default();
        assert_eq!((s.live_refresh, s.live_low_prio), (0, true));
        for (cpu, want) in [(0.0, 100), (5.0, 100), (15.0, 100), (20.0, 200), (60.0, 500), (100.0, 1000), (400.0, 1000)] {
            s.frame_cpu_ms = cpu;
            assert_eq!(s.live_interval_ms(), want, "frame {cpu} ms");
        }
        assert!(!s.test_cmd("refresh=500", None) && s.live_cfg_changed);
        assert_eq!(s.live_interval_ms(), 500);
        assert!(!s.test_cmd("lowprio=off", None) && !s.live_low_prio);
        // the fast engine of SIMILERA Web is off until it is switched on
        assert!(!s.fast && !s.test_cmd("fast=on", None) && s.fast && s.live_cfg_changed);
        assert!(!s.test_cmd("refresh=auto", None));
        assert_eq!(s.live_interval_ms(), 1000);
    }

    /// A live run whose pane is hidden (only the shell's `keep_live` runs): its waveform is read, its old VGA pictures are deleted, the next frame is asked for.
    #[test]
    fn a_hidden_live_run_is_still_read_and_keeps_few_pictures() {
        let d = std::env::temp_dir().join(format!("similera-hidden-live-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
        let (proj, mut st) = (led4(), State::default()); let map = boardsim::map(&proj, &BoardPack::builtin("nexys_a7_100").unwrap()); let ctx = egui::Context::default();
        let index = (0..5).map(|n| { std::fs::write(boardsim::vga_file(&d, n), "x").unwrap(); format!("frame {n} {} 0\n", 1000 * n) }).collect::<String>(); std::fs::write(d.join(boardsim::VGA_INDEX), index).unwrap();
        let vcd = d.join("board.vcd"); std::fs::write(&vcd, "$timescale 1ps $end\n$scope module similera_board_tb $end\n$var wire 4 ! led [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\nb0 !\n#5000000\nb1 !\n#9000000\n").unwrap();
        st.side.vga.reset(Some(d.clone())); st.side.vga.keep_bytes = 2 * 480 * (3 * 640 + 1);
        st.keep_live(&ctx); assert!(st.sim.replay.is_none() && boardsim::vga_file(&d, 0).exists(), "nothing to do without a live run");
        let fields = boardsim::live_fields(&map); let (_tx, rx) = std::sync::mpsc::channel();
        let live = LiveJob { ctl: d.join("ctl.txt"), vcd, map, fields, seq: 1, sent: String::new(), read_at: None, gens: vec![], off: 0, buf: vec![], rd: None, force_paths: vec![], force_file: d.join("force.txt"), force_seq: 0, force_sent: String::new(), speed0: None, rate: None, head: vec![] };
        st.sim.job = Some(SimJob { rx, cancel: Default::default(), started: Instant::now(), est_s: 0.0, live: Some(live), build: false });
        let out = ctx.run_ui(Default::default(), |ui| st.keep_live(ui.ctx()));
        assert_eq!(st.sim.replay.as_ref().map(|r| r.end_ns), Some(5000), "the VCD up to its last whole time");
        assert_eq!((0..5).filter(|n| boardsim::vga_file(&d, *n).exists()).collect::<Vec<_>>(), [3, 4]);
        assert!(out.viewport_output.values().any(|v| v.repaint_delay <= std::time::Duration::from_secs(1)), "the next frame is asked for");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A project with no sources on `part` (the pane only needs the part).
    fn proj_of(part: &str) -> Project { Project { name: "t".into(), dir: std::path::PathBuf::new(), part: part.into(), top: String::new(), format: 0, extra: vec![], docs: vec![] } }
    /// The led4 fixture of the core crate (led[0..3] on H17, K15, J13, N14 and clk on E3 in its XDC).
    fn led4() -> Project { Project::load(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4")).expect("led4 fixture loads") }

    /// One frame of the Board pane or, if `pins` is given, of Pin Assignment (both share `st.probe`, as in the program).
    fn frame2(ctx: &egui::Context, st: &mut State, pins: Option<&mut crate::ui_pins::State>, proj: &mut Project, ev: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
        let p = crate::theme::palette(true);
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 900.0)));
        input.events = ev;
        let mut pins = pins;
        let mut out = ctx.run_ui(input, |ui| {
            match pins.as_deref_mut() {
                Some(ps) => { let _ = crate::ui_pins::panel(ui, &p, ps, proj, &mut st.probe); }
                None => { let _ = panel(ui, &p, st, proj); }
            }
        });
        out.textures_delta.clear();
        out.shapes
    }

    /// One frame of the Board pane with the keyboard's modifiers held (egui reads Shift from a ModifiersChanged event, not from the key events).
    fn frame_mods(ctx: &egui::Context, st: &mut State, proj: &mut Project, ev: Vec<egui::Event>, mods: egui::Modifiers) {
        let p = crate::theme::palette(true);
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 900.0)));
        input.events = std::iter::once(egui::Event::ModifiersChanged(mods)).chain(ev).collect();
        let _ = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, st, proj); });
    }

    /// A click (pointer moved, pressed, released: one frame each) at `at`.
    fn click(ctx: &egui::Context, st: &mut State, mut pins: Option<&mut crate::ui_pins::State>, proj: &mut Project, at: Pos2) {
        let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame2(ctx, st, pins.as_deref_mut(), proj, vec![egui::Event::PointerMoved(at)]);
        frame2(ctx, st, pins.as_deref_mut(), proj, vec![b(true)]);
        frame2(ctx, st, pins.as_deref_mut(), proj, vec![b(false)]);
    }

    fn fixture(name: &str) -> Project { Project::load(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures").join(name)).expect("fixture loads") }

    /// Q1 to Q3 (polish 2026-12-07): the sensor panel is beside the board for a design on the sensors (not for led4); the test hook sets the
    /// temperature, the tilt and the microphone in the timeline, and the Inputs list names them.
    #[test]
    fn the_sensor_panel_is_shown_for_the_sensor_demo_and_records_its_settings() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(!st.side_shown);
        let mut p = fixture("sensor-demo");
        let mut st = State::default();
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(st.side_shown);
        let m = st.map_of(&p);
        // report 71: the microphone hooks take the CLI's --mic texts (the old `tone:<hz>:<level>` too), one setting each
        for c in ["temp=31.5@2ms", "tilt=-30,10@3ms", "mic=tone:1500:0.5", "mic=hold:2000@3ms", "mic=ramp:4000,2ms,log@5ms", "side=3d"] { assert!(!st.test_cmd(c, m.as_ref())); }
        assert_eq!((st.sim.timeline.temp_at(2_000_000), st.sim.timeline.tilt_at(3_000_000)), (31.5, (-30.0, 10.0)));
        use boardsim::Seg;
        assert_eq!(st.sim.timeline.mic, boardsim::Mic::Synth { square: false, level: 0.5, freq: vec![(0, Seg::Hold(1500.0)), (3_000_000, Seg::Hold(2000.0)), (5_000_000, Seg::Ramp { to_hz: 4000.0, dur_ns: 2_000_000, log: true })] });
        assert_eq!(st.side.tilt_view, crate::ui_sensors::TILT_3D);
        let mut s = vec![];
        for _ in 0..2 { s = frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(has_text(&s, "Generator").is_some() && has_text(&s, "Ramp to").is_some(), "the generator's controls are drawn");
        assert!(has_text(&s, "PC microphone").is_none() && has_text(&s, "Record").is_none(), "no recording from the PC's microphone");
        // one row per frequency setting in the Inputs list
        let txt = inputs_text(&st.sim, 10_000_000);
        assert!(txt.contains("2 ms temperature 31.5 °C") && txt.contains("3 ms tilt roll -30° pitch +10°"), "{txt}");
        assert!(txt.contains("0 ns mic sine 50 %, 1500 Hz") && txt.contains("3 ms mic 2000 Hz") && txt.contains("5 ms mic ramp to 4000 Hz in 2 ms (log)"), "{txt}");
        // a WAV file is one row; a hook text that is not a setting is refused with the CLI's message
        assert!(!st.test_cmd("mic=wav:sound/a.wav", m.as_ref()));
        assert_eq!(st.sim.timeline.mic, boardsim::Mic::Wav { path: "sound/a.wav".into() });
        assert!(inputs_text(&st.sim, 10_000_000).contains("0 ns mic WAV file sound/a.wav"));
        assert!(!st.test_cmd("mic=noise", m.as_ref()));
        assert!(st.sim.status.starts_with("--mic noise: expected"), "{}", st.sim.status);
        let line = st.state_line();
        assert!(line.contains("board_side=3d") && line.contains("board_side_shown=1"), "{line}");
    }

    /// All parts (2026-12-08): the panel is shown for a design on none of the parts (led4), its unused parts greyed out; drawing them changes
    /// no input; off again, the panel goes. The option is saved with the settings (`live_cfg_changed`).
    #[test]
    fn all_parts_shows_the_unused_parts_greyed_out() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let m = st.map_of(&p);
        assert!(!st.test_cmd("allparts=on", m.as_ref()));
        assert!(st.sim.all_parts && st.sim.live_cfg_changed);
        let before = st.sim.timeline.clone();
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(st.side_shown, "the panel lists the unused parts");
        assert_eq!(st.sim.timeline, before, "a greyed part sets nothing");
        assert!(!st.test_cmd("allparts=off", m.as_ref()));
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(!st.side_shown);
    }

    /// Report 61 A3 and L4: with a board pack that declares no parts, the sensor demo binds no part, so the panel is not shown; with All parts
    /// it says the pack declares none and lists no part.
    #[test]
    fn a_pack_without_parts_shows_the_note_and_no_part() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = Project::load(&core_fixture("sensor-demo")).expect("sensor-demo fixture loads");
        st.load_for_part(&p.part);
        let mut v: serde_json::Value = serde_json::from_str(similera_core::board::NEXYS_A7_100).unwrap();
        v.as_object_mut().unwrap().remove("parts");
        st.pack = Some(BoardPack::parse(&v.to_string()).unwrap());
        st.map = None;
        let m = st.map_of(&p).unwrap();
        assert!(m.parts.is_empty() && !crate::ui_sensors::wanted(&m));
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(!st.side_shown, "no part: no panel");
        st.test_cmd("allparts=on", Some(&m));
        let mut shapes = vec![];
        for _ in 0..3 { shapes = frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(st.side_shown);
        assert!(has_text(&shapes, "declares no parts").is_some(), "the note is drawn");
        for name in ["Temperature", "Tilt", "VGA monitor"] { assert!(has_text(&shapes, name).is_none(), "{name} is not listed"); }
    }

    /// Screen position (points) of the centre of the hover box of resource `id`, from the last frame's view.
    fn screen_of(st: &State, id: &str) -> Pos2 {
        let l = st.layout.clone().unwrap();
        let (x, y, w, h) = hit_box(l.shapes_of(id)[0]).unwrap();
        let (ox, oy, s) = st.view;
        pos2(ox + (x + w / 2.0 + PAD) * s, oy + (y + h / 2.0 + PAD) * s)
    }

    /// Centre of the first text shape that reads `text` (a Pin Assignment row's port bit).
    fn text_at(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<Pos2> {
        fn find(s: &Shape, text: &str) -> Option<Pos2> {
            match s {
                Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
                Shape::Vec(v) => v.iter().find_map(|x| find(x, text)),
                _ => None,
            }
        }
        shapes.iter().find_map(|c| find(&c.shape, text))
    }

    /// GS-20 acceptance 3 (GS-20b): for the led4 fixture, selecting `led[0]` in Pin Assignment outlines LD0 on the board, and a click on LD0
    /// selects the `led[0]` row (the reverse); a click on LD5, which no port bit of led4 is on, says "not connected".
    #[test]
    fn gs20_acceptance_3_led4_led0_cross_probes_ld0_both_ways() {
        let mut proj = led4();
        let (ctx_b, ctx_p) = (egui::Context::default(), egui::Context::default());
        let mut st = State::default();
        let mut pins = crate::ui_pins::State::default();
        // Pin Assignment: a click on the row's port bit `led[0]`
        let shapes = frame2(&ctx_p, &mut st, Some(&mut pins), &mut proj, vec![]);
        let at = text_at(&shapes, "led[0]").expect("the led[0] row is drawn");
        click(&ctx_p, &mut st, Some(&mut pins), &mut proj, at);
        assert_eq!(st.probe.bit.as_deref(), Some("led[0]"));
        assert_eq!(st.probe.res, None, "a row click selects the bit, the board finds its part");
        // Board: LD0 is outlined, and only LD0
        frame2(&ctx_b, &mut st, None, &mut proj, vec![]);
        assert_eq!(st.sel, vec!["led0".to_string()]);
        let l = Layout::builtin("nexys_a7_100").unwrap();
        assert_eq!(l.shapes_of("led0")[0].label, "LD0");
        assert!(st.state_line().contains("board_sel=led0 board_sel_bit=led[0]"), "{}", st.state_line());
        // reverse: clear, then a click on LD0 on the board selects led[0] and asks Pin Assignment to scroll to its row
        st.probe = Probe::default();
        frame2(&ctx_b, &mut st, None, &mut proj, vec![]);
        assert!(st.sel.is_empty());
        let ld0 = screen_of(&st, "led0");
        click(&ctx_b, &mut st, None, &mut proj, ld0);
        assert_eq!(st.probe.bit.as_deref(), Some("led[0]"));
        assert_eq!(st.probe.res.as_deref(), Some("led0"));
        assert!(st.probe.scroll && st.probe.text.contains("LD0 (pin H17): port bit led[0]"), "{:?}", st.probe);
        assert_eq!(st.sel, vec!["led0".to_string()]);
        // Pin Assignment marks the row and takes the scroll request
        frame2(&ctx_p, &mut st, Some(&mut pins), &mut proj, vec![]);
        assert!(st.probe.is_selected("led[0]") && !st.probe.scroll, "{:?}", st.probe);
        // a part with no port bit: LD5
        let ld5 = screen_of(&st, "led5");
        click(&ctx_b, &mut st, None, &mut proj, ld5);
        assert_eq!(st.probe.bit, None);
        assert_eq!(st.probe.res.as_deref(), Some("led5"));
        assert!(st.probe.text.contains("LD5") && st.probe.text.contains("not connected"), "{:?}", st.probe);
        assert!(!st.probe.scroll);
        // a click on the bare board (outside every part) clears the selection
        let (ox, oy, s) = st.view;
        click(&ctx_b, &mut st, None, &mut proj, pos2(ox + (PAD + 20.0) * s, oy + (PAD + 20.0) * s));
        assert_eq!(st.probe, Probe::default());
    }

    /// The outline follows the constraints text: a moved pin moves it, a removed pin removes it and the line says why.
    #[test]
    fn the_outline_follows_the_constraints_text() {
        let mut proj = led4();
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.probe.select_bit("led[3]");
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(st.sel, vec!["led3".to_string()]);
        let x = proj.docs.iter_mut().find(|d| d.name.ends_with(".xdc")).unwrap();
        x.text = x.text.replace("PACKAGE_PIN N14", "PACKAGE_PIN V11"); // led[3] -> LD15 (pin V11 on the Nexys A7-100T)
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(st.sel, vec!["led15".to_string()], "the map follows the constraints text");
        let x = proj.docs.iter_mut().find(|d| d.name.ends_with(".xdc")).unwrap();
        x.text = x.text.lines().filter(|l| !l.contains("led[3]")).collect::<Vec<_>>().join("\n");
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.sel.is_empty());
        let (_, t) = st.resolve(st.map.as_ref().map(|m| &m.1), &proj.top);
        assert!(t.contains("no pin in the constraints file"), "{t}");
    }

    // ----------------------------------------------------------------------------------------------------------------------- B3 replay
    fn core_fixture(name: &str) -> std::path::PathBuf { std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures").join(name) }
    fn mini() -> Project { Project::load(&core_fixture("mini-cpu")).expect("mini-cpu fixture loads") }
    /// A stored run (`core/tests/fixtures/board-vcd`, written by `similera-cli board-sim --run-sim`) loaded into the pane as if it had just run.
    fn load_replay(st: &mut State, proj: &Project, vcd: &str, run_ns: u64) -> String {
        let text = similera_core::fsx::read_to_string(core_fixture("board-vcd").join(vcd)).unwrap();
        let m = boardsim::map(proj, &BoardPack::builtin("nexys_a7_100").unwrap());
        st.sim.set_replay(Replay::from_text(m, &text, run_ns).unwrap());
        text
    }

    /// GS-21 acceptance 1 and 5: led4 with its XDC, the replay of a 0.9 s run: the picture's LD0 to LD3 equal the VCD's samples of `led` at five
    /// cursor times (read with the VCD reader, independently of the replay), count 0, 1, 2, 3, 5, and carry the stamp "Simulation, not the board".
    /// Phase 5 of 2.0.0-alpha: the Tang Nano 9K is drawn, its LEDs light when they are driven low, its buttons go down where they are drawn, and
    /// its names stay readable in a small pane (hidden, never smeared).
    #[test]
    fn the_tang_nano_shows_a_run_and_takes_the_buttons() {
        use similera_core::project::{Doc, Kind};
        let doc = |name: &str, kind, text: &str| Doc { name: name.into(), path: name.into(), lang: if kind == Kind::Constraint { similera_core::lang::Lang::Xdc } else { similera_core::lang::Lang::Verilog }, kind, text: text.into(), saved: text.into() };
        let mut proj = proj_of("GW1NR-LV9QN88PC6/I5");
        proj.top = "mini_tang_top".into();
        proj.docs = vec![doc("top.v", Kind::Design, "module mini_tang_top(input clk, input btn_s1, input btn_s2, output [5:0] led);\nassign led = {4'b1111, btn_s2, btn_s1};\nendmodule\n"),
            doc("mini_tang.cst", Kind::Constraint, include_str!("../../core/examples/tang_nano_9k/mini-cpu/mini_tang.cst"))];
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let l = st.layout.as_ref().expect("the board has a drawing").clone();
        assert!(st.stats.static_shapes > 600, "{}", st.stats.static_shapes);
        // low = lit
        let m = boardsim::map(&proj, st.pack.as_ref().unwrap());
        let vcd = "$timescale 1ps $end\n$scope module similera_board_tb $end\n$var wire 6 ! led [5:0] $end\n$upscope $end\n$enddefinitions $end\n#0\nb111111 !\n#500000\nb110101 !\n#900000\nb11111x !\n";
        let r = Replay::from_text(m, vcd, 1000).unwrap();
        let pal = crate::theme::palette(true);
        let lit = |t| picture(&r, &l, t, 1000, 0.05, &pal);
        assert!(lit(100).lit.is_empty());
        assert_eq!(lit(600).lit.iter().map(|s| s.as_str()).collect::<Vec<_>>(), ["led1", "led3"]);
        assert_eq!((lit(950).led_x.len(), lit(950).lit.len()), (1, 0), "an unknown value is not shown as light");
        // the button under the pointer goes down, and only that one
        st.sim.set_inputs = true;
        let at = screen_of(&st, "btn_s1");
        let press = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE };
        frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(at)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![press]);
        assert_eq!(st.touch.held.as_deref(), Some("btn_s1"));
        for id in ["led0", "btn_s2", "clk", "p25", "p47", "uart_tx"] { assert!(l.shapes_of(id).iter().all(|s| hit_box(s).is_some()), "{id} can be pointed at"); }
        assert_eq!(led_col(l.shapes_of("led0")[0]), LED_ORANGE);
    }
    /// Phase 8: the pictures of the Tang Nano 20K, 4K and 1K show a run: LEDs lit at the board's own level, the three colours in one LED, a button
    /// that reads 1 (20K) or 0 (4K, 1K) while pressed goes down where it is drawn.
    #[test]
    fn the_other_tang_nano_boards_show_a_run_and_take_the_buttons() {
        use similera_core::project::{Doc, Kind};
        let doc = |name: &str, kind, text: &str| Doc { name: name.into(), path: name.into(), lang: if kind == Kind::Constraint { similera_core::lang::Lang::Xdc } else { similera_core::lang::Lang::Verilog }, kind, text: text.into(), saved: text.into() };
        let pal = crate::theme::palette(true);
        for (part, top, v, cst, sig, dark, lit_v, ids, btn) in [
            ("GW2AR-LV18QN88C8/I7", "t", "module t(input clk, input btn_s1, input btn_s2, output [5:0] led);\nassign led = {4'b1111, ~btn_s2, ~btn_s1};\nendmodule\n", include_str!("../../core/examples/tang_nano_20k/mini-cpu/mini_tang.cst"), "6 ! led [5:0]", "b111111 !", "b110101 !", vec!["led1", "led3"], "btn_s1"),
            ("GW1NSR-LV4CQN48PC6/I5", "NAME", "module NAME(input clk, input btn_s1, input btn_s2, output led);\nassign led = ~btn_s1;\nendmodule\n", include_str!("../../core/examples/tang_nano_4k/blink/NAME.cst"), "1 ! led", "0!", "1!", vec!["led0"], "btn_s2"),
            ("GW1NZ-LV1QN48C6/I5", "NAME", "module NAME(input clk, output led_r, output led_g, output led_b);\nassign {led_r, led_g, led_b} = 3'b111;\nendmodule\n", include_str!("../../core/examples/tang_nano_1k/rgb3/NAME.cst"), "1 ! led_g", "1!", "0!", vec!["led_g"], "btn_a"),
        ] {
            let mut proj = proj_of(part);
            proj.top = top.into();
            proj.docs = vec![doc("top.v", Kind::Design, v), doc("t.cst", Kind::Constraint, cst)];
            let ctx = egui::Context::default();
            let mut st = State::default();
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let l = st.layout.as_ref().expect("the board has a drawing").clone();
            assert!(st.stats.static_shapes > 400, "{part}: {}", st.stats.static_shapes);
            let m = boardsim::map(&proj, st.pack.as_ref().unwrap());
            let vcd = format!("$timescale 1ps $end\n$scope module similera_board_tb $end\n$var wire {sig} $end\n$upscope $end\n$enddefinitions $end\n#0\n{dark}\n#500000\n{lit_v}\n#900000\n{dark}\n");
            let r = Replay::from_text(m, &vcd, 1000).unwrap();
            let pic = |t| picture(&r, &l, t, 1000, 0.05, &pal);
            if part.starts_with("GW1NZ") {
                assert_ne!(format!("{:?}", pic(600).rgb), format!("{:?}", pic(100).rgb), "the colour LED changes");
            } else {
                assert!(pic(100).lit.is_empty(), "{part}");
                assert_eq!(pic(600).lit.iter().map(|s| s.as_str()).collect::<Vec<_>>(), ids, "{part}");
            }
            for id in ids.iter().chain([&btn]) { assert!(l.shapes_of(id).iter().all(|s| hit_box(s).is_some()), "{part}: {id} can be pointed at"); }
            if part.starts_with("GW1NZ") { continue; } // its buttons are not used by the example
            st.sim.set_inputs = true;
            let at = screen_of(&st, btn);
            frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(at)]);
            frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
            assert_eq!(st.touch.held.as_deref(), Some(btn), "{part}");
        }
    }
    #[test]
    fn gs21_acceptance_1_and_5_led4_picture_equals_the_vcd_at_five_cursor_times() {
        let mut proj = led4();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.shown.stamp.is_empty(), "no stamp before a run: {:?}", st.shown.stamp);
        let text = load_replay(&mut st, &proj, "led4-900ms.vcd", 900_000_000);
        let v = similera_core::vcd::parse(&text).unwrap();
        let led = v.find("led", None).unwrap();
        let mut seen = vec![];
        for t_ms in [100usize, 250, 400, 600, 850] {
            st.sim.cursor_ns = t_ms as u64 * 1_000_000;
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let want = v.sample(led, 1_000_000, t_ms + 1)[t_ms].as_u64().unwrap();
            assert_eq!(leds(&st.shown) as u64, want, "t = {t_ms} ms");
            assert_eq!(st.shown.stamp, SIM_STAMP, "acceptance 5");
            assert_eq!(leds(&st.shown) & !0xf, 0, "only LD0 to LD3 are led4's");
            seen.push(leds(&st.shown));
        }
        assert_eq!(seen, vec![0, 1, 2, 3, 5]);
        assert!(st.state_line().contains("board_sim_stamp=1"), "{}", st.state_line());
    }

    /// GS-21 acceptance 2: MINI-CPU (SLOW_BITS 8, DEBOUNCE_CYCLES 16, 2 ms, stored run): stepping through the output changes, the picture's
    /// LD7..LD0 show 5, 9, 12, 14, 15 in this order, and the halt LED (LD12) lights only once 15 is shown and stays lit.
    #[test]
    fn gs21_acceptance_2_mini_cpu_shows_5_9_12_14_15_then_halt() {
        let mut proj = mini();
        let ctx = egui::Context::default();
        let mut st = State::default();
        load_replay(&mut st, &proj, "mini-cpu-2ms.vcd", 2_000_000);
        let mut outs: Vec<u16> = vec![];
        let mut halt_at: Option<usize> = None;
        let mut steps = 0;
        loop {
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            assert_eq!(st.shown.stamp, SIM_STAMP);
            let (out, halt) = (leds(&st.shown) & 0xff, leds(&st.shown) >> 12 & 1 == 1);
            if outs.last() != Some(&out) { outs.push(out); }
            if halt && halt_at.is_none() { halt_at = Some(outs.len() - 1); }
            if halt_at.is_some() { assert!(halt, "the halt LED stays lit"); }
            steps += 1;
            if !st.sim.step(true) || steps > 10_000 { break; }
        }
        let want = [5u16, 9, 12, 14, 15];
        let pos: Vec<usize> = want.iter().map(|w| outs.iter().position(|o| o == w).unwrap_or_else(|| panic!("{w} not shown: {outs:?}"))).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "in order: {outs:?}");
        let h = halt_at.expect("the halt LED lights");
        assert!(h >= pos[4] && outs[h] == 15, "halt after 15: {outs:?}, halt at {h}");
        println!("LD7..LD0 values in order: {outs:?}; halt from value index {h}; {steps} steps");
    }

    /// The persistence model on the picture: two digits multiplexed every 1 ms (active low, as the layout's polarity says) show "1" and "7"; with
    /// a threshold above their 50 % share nothing is lit.
    #[test]
    fn a_multiplexed_display_shows_its_digits_by_persistence() {
        let dir = std::env::temp_dir().join(format!("similera-seg7-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&dir); similera_core::fsx::create_dir_all(&dir).unwrap();
        similera_core::fsx::write(dir.join("d.v"), "module d (input wire clk, output wire [6:0] seg, output wire [7:0] an);\nendmodule\n").unwrap();
        let mut x = String::from("set_property PACKAGE_PIN E3 [get_ports clk]\n");
        for (i, pin) in ["T10", "R10", "K16", "K13", "P15", "T11", "L18"].iter().enumerate() { x.push_str(&format!("set_property PACKAGE_PIN {pin} [get_ports {{seg[{i}]}}]\n")); }
        for (i, pin) in ["J17", "J18", "T9", "J14", "P14", "T14", "K2", "U13"].iter().enumerate() { x.push_str(&format!("set_property PACKAGE_PIN {pin} [get_ports {{an[{i}]}}]\n")); }
        similera_core::fsx::write(dir.join("d.xdc"), x).unwrap();
        similera_core::fsx::write(dir.join("similera.proj"), "format=1\nname=d\ntop=d\npart=xc7a100tcsg324-1\n").unwrap();
        let mut proj = Project::load(&dir).unwrap();
        let mut vcd = String::from("$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 7 ! seg [6:0] $end\n$var wire 8 \" an [7:0] $end\n$upscope $end\n$enddefinitions $end\n");
        for k in 0..20u64 {
            let (an, mask) = if k % 2 == 0 { (0b1111_1110u8, digit_mask('1')) } else { (0b1111_1101u8, digit_mask('7')) };
            vcd.push_str(&format!("#{}\nb{:07b} !\nb{:08b} \"\n", k * 1_000_000, !mask & 0x7f, an));
        }
        vcd.push_str("#20000000\n");
        let m = boardsim::map(&proj, &BoardPack::builtin("nexys_a7_100").unwrap());
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.sim.set_replay(Replay::from_text(m.clone(), &vcd, 20_000_000).unwrap());
        st.sim.cursor_ns = 20_000_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(digits8(&st.shown), [digit_mask('1'), digit_mask('7'), 0, 0, 0, 0, 0, 0]);
        // the segment is judged against the digit's own share: a threshold of 1.0 (more than all of it) lights nothing
        st.sim.threshold = 1.0;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(digits8(&st.shown), [0; 8]);
        // eight digits scanned 10 us each (each on 1/8 of the time) show "01234567" right after the scan (polish 2026-12-07; the old model,
        // a fixed share of a 16 ms window, lit none of them)
        let mut vcd8 = String::from("$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 7 ! seg [6:0] $end\n$var wire 8 \" an [7:0] $end\n$upscope $end\n$enddefinitions $end\n");
        for k in 0..80u64 {
            let d = (k % 8) as u8;
            vcd8.push_str(&format!("#{}\nb{:07b} !\nb{:08b} \"\n", k * 10_000, !digit_mask((b'0' + d) as char) & 0x7f, !(1u8 << d)));
        }
        vcd8.push_str("#800000\n");
        st.sim.threshold = boardsim::PERSIST_THRESHOLD;
        st.sim.set_replay(Replay::from_text(m.clone(), &vcd8, 800_000).unwrap());
        st.sim.cursor_ns = 800_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(digits8(&st.shown), core::array::from_fn(|d| digit_mask((b'0' + d as u8) as char)));
        let _ = similera_core::fsx::remove_dir_all(&dir);
    }

    /// With "Click sets inputs", a click on SW0 toggles it at the cursor and a click on BTNC records a press (two changes); the switch is drawn up.
    /// Without it, the same click cross-probes (GS-20b).
    #[test]
    fn clicks_on_switches_and_buttons_record_the_timeline() {
        let mut proj = mini();
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.sim.set_inputs = true;
        st.sim.cursor_ns = 250_000;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let sw0 = screen_of(&st, "sw0");
        click(&ctx, &mut st, None, &mut proj, sw0);
        assert_eq!(st.sim.timeline.changes, vec![boardsim::Change { t_ns: 250_000, bit: "sw[0]".into(), value: true }], "{}", st.sim.status);
        let btnc = screen_of(&st, "btnc");
        click(&ctx, &mut st, None, &mut proj, btnc);
        assert_eq!(st.sim.timeline.changes.len(), 3, "{} / {:?}", st.sim.status, st.probe);
        assert_eq!(st.sim.timeline.changes[2].t_ns, 250_000 + boardsim::DEFAULT_PRESS_NS);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.shown.on.contains("sw0"), "SW0 drawn up at the cursor");
        assert!(st.shown.on.contains("btnc") && st.shown.on.len() == 2, "BTNC held at the cursor");
        assert_eq!(st.probe, Probe::default(), "no cross-probe while clicks set inputs");
        st.sim.set_inputs = false;
        click(&ctx, &mut st, None, &mut proj, sw0);
        assert_eq!(st.probe.bit.as_deref(), Some("sw[0]"));
        assert_eq!(st.sim.timeline.changes.len(), 3);
    }

    /// Q7 (author 2026-12-09): an RGB LED driven by PWM shows its duty cycle (red at 25 % -> sRGB 137), a steady channel its level (green 255),
    /// and an inactive one nothing (blue 0).
    #[test]
    fn a_pwm_rgb_led_shows_its_time_averaged_brightness() {
        let dir = std::env::temp_dir().join(format!("similera-guipwm-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&dir); similera_core::fsx::create_dir_all(&dir).unwrap();
        similera_core::fsx::write(dir.join("d.v"), "module d (input wire clk, output wire r, output wire g, output wire b);\nendmodule\n").unwrap();
        similera_core::fsx::write(dir.join("d.xdc"), "set_property PACKAGE_PIN N15 [get_ports r]\nset_property PACKAGE_PIN M16 [get_ports g]\nset_property PACKAGE_PIN R12 [get_ports b]\nset_property PACKAGE_PIN E3 [get_ports clk]\n").unwrap();
        similera_core::fsx::write(dir.join("similera.proj"), "format=1\nname=d\ntop=d\npart=xc7a100tcsg324-1\n").unwrap();
        let m = boardsim::map(&Project::load(&dir).unwrap(), &BoardPack::builtin("nexys_a7_100").unwrap());
        let mut vcd = String::from("$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 1 ! r $end\n$var wire 1 \" g $end\n$var wire 1 # b $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n1\"\n0#\n");
        for k in 0..10u64 { vcd += &format!("#{}\n1!\n#{}\n0!\n", 4000 * k + 1000, 4000 * k + 2000); }
        vcd += "#40000\n";
        let r = Replay::from_text(m, &vcd, 40_000).unwrap();
        let l = Layout::builtin("nexys_a7_100").unwrap();
        let v = picture(&r, &l, 36_500, boardsim::PERSIST_WINDOW_NS, boardsim::PERSIST_THRESHOLD, &crate::theme::palette(true));
        assert_eq!(duty_to_screen(0.25), 137);
        assert_eq!(v.rgb.get("led16_r").copied(), Some(rgb(137, 255, 0)));
        // at 33.5 us the red bit is high, but it is pulsing: still the average, not full red
        let v = picture(&r, &l, 33_500, boardsim::PERSIST_WINDOW_NS, boardsim::PERSIST_THRESHOLD, &crate::theme::palette(true));
        assert_eq!(v.rgb.get("led16_r").copied(), Some(rgb(137, 255, 0)));
        let _ = similera_core::fsx::remove_dir_all(&dir);
    }

    /// Centre on screen of a part a click moves (`touch_key`), e.g. "prog" or "power".
    fn screen_of_touch(st: &State, key: &str) -> Pos2 {
        let l = Layout::builtin("nexys_a7_100").unwrap();
        let (x, y, w, h) = l.shapes.iter().find(|s| touch_key(s).as_deref() == Some(key)).and_then(touch_box).unwrap();
        let (ox, oy, s) = st.view;
        pos2(ox + (x + w / 2.0 + PAD) * s, oy + (y + h / 2.0 + PAD) * s)
    }

    /// Polish 2026-12-07: every push button (CPU RESET and PROG too), every slide switch and the power switch move on a click, whether or not a port
    /// of the design is on them, and the movement is animated; the power switch off shows the board dark.
    #[test]
    fn every_button_switch_and_the_power_switch_move_on_a_click() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.demo = true;
        let mut proj = led4();
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        let btn = |at: Pos2, pressed: bool| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        // BTNU (no port of led4 on it) stays down while the pointer holds it, then comes back up
        let at = screen_of(&st, "btnu");
        frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(at)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![btn(at, true)]);
        assert_eq!(st.touch.held.as_deref(), Some("btnu"));
        for _ in 0..10 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert_eq!(st.touch.at("btnu"), 1.0, "held down");
        frame2(&ctx, &mut st, None, &mut proj, vec![btn(at, false)]);
        assert!(st.touch.held.is_none() && st.sim.status.contains("no port of"), "{}", st.sim.status);
        let mid = { frame2(&ctx, &mut st, None, &mut proj, vec![]); st.touch.at("btnu") };
        assert!(mid > 0.0 && mid < 1.0, "on its way up: {mid}");
        for _ in 0..10 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert_eq!(st.touch.at("btnu"), 0.0);
        // SW3 (no port on it) slides up on the drawing
        { let q = screen_of(&st, "sw3"); click(&ctx, &mut st, None, &mut proj, q); }
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let a = st.touch.at("sw3");
        assert!(a > 0.0 && a < 1.0 && st.touch.loose_sw == BTreeSet::from(["sw3".to_string()]), "sliding: {a}");
        for _ in 0..20 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert_eq!(st.touch.at("sw3"), 1.0);
        // CPU RESET and PROG answer a click too (a quick click still shows the whole press)
        { let q = screen_of(&st, "cpu_resetn"); click(&ctx, &mut st, None, &mut proj, q); }
        assert!(st.sim.status.starts_with("CPU RESET") && st.touch.at("cpu_resetn") > 0.5, "{}", st.sim.status);
        { let q = screen_of_touch(&st, "prog"); click(&ctx, &mut st, None, &mut proj, q); }
        assert!(st.sim.status.contains("PROG") && st.touch.at("prog") > 0.5, "{}", st.sim.status);
        // the power switch: off shows nothing lit, on shows the values again
        assert!(leds(&st.shown) != 0);
        { let q = screen_of_touch(&st, "power"); click(&ctx, &mut st, None, &mut proj, q); }
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.touch.power_off && leds(&st.shown) == 0 && digits8(&st.shown) == [0; 8], "{}", st.sim.status);
        { let q = screen_of_touch(&st, "power"); click(&ctx, &mut st, None, &mut proj, q); }
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(!st.touch.power_off && leds(&st.shown) != 0);
    }
    /// D1: a Pmod pin and a VGA signal each have their own hover box and tooltip; the Pmod pins are inside the header's drawing.
    #[test]
    fn d1_each_pin_has_its_own_box_and_tooltip() {
        let l = Layout::builtin("nexys_a7_100").unwrap();
        let pack = BoardPack::builtin("nexys_a7_100").unwrap();
        let ja1 = l.shapes_of("ja1")[0];
        let t = tooltip(ja1, &pack);
        assert!(t.starts_with("Pmod JA pin 1\nja[1]  pin C17"), "{t}");
        let (a, b) = (hit_box(ja1).unwrap(), hit_box(l.shapes_of("ja7")[0]).unwrap());
        assert!((a.1 - b.1).abs() < 0.1 && (a.0 - b.0).abs() > 30.0, "pins 1 and 7 side by side: {a:?} {b:?}");
        assert!(tooltip(l.shapes_of("vga_hs")[0], &pack).contains("only divides the part's area"));
    }
    /// Report 63 3.1: each Pmod connector's pins as in the reference manual's Figure 10.1 (front view: pin 1 top right, 6 top left, 7 bottom
    /// right, 12 bottom left). Seen from outside the board's edge, "right" is the top of the drawing on the right edge and its bottom on the
    /// left edge; so pins 1-4 run away from pin 1's end in one column, 7-10 beside them, and the 3V3 and GND labels are at the other end.
    #[test]
    fn pmod_pins_follow_figure_10_1() {
        let l = Layout::builtin("nexys_a7_100").unwrap();
        let pack = BoardPack::builtin("nexys_a7_100").unwrap();
        let pmods: Vec<_> = pack.parts.iter().filter(|d| d.model == "pmod").collect();
        assert_eq!(pmods.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(), vec!["JA", "JB", "JC", "JD", "JXADC"]);
        for d in pmods {
            let h = l.shapes.iter().find(|s| s.kind == "pmod" && s.label == d.label).unwrap_or_else(|| panic!("no header {}", d.label));
            let left = st(h, "side") == "left";
            let c = |n: &str| { let r = d.roles.get(n).unwrap().list()[0].to_string(); let s = l.shapes_of(&r)[0];
                assert_eq!(st(s, "on"), format!("Pmod {} pin {n}", d.label)); assert!(st(s, "note").contains("Figure 10.1"));
                (s.x + s.w / 2.0, s.y + s.h / 2.0) };
            let (p1, p7) = (c("1"), c("7"));
            assert!((p1.1 - p7.1).abs() < 0.1, "{}: pins 1 and 7 in one line", d.label);
            // the pin 1 column is the one next to the header's body (the square pad)
            assert!(if left { p1.0 < p7.0 } else { p1.0 > p7.0 }, "{}", d.label);
            let step = if left { -1.0 } else { 1.0 };
            for (row, first) in [(["1", "2", "3", "4"], p1), (["7", "8", "9", "10"], p7)] {
                for (i, n) in row.iter().enumerate() {
                    let q = c(n);
                    assert!((q.0 - first.0).abs() < 0.1 && (q.1 - (first.1 + step * 29.0 * i as f32)).abs() < 0.1, "{} pin {n}: {q:?}", d.label);
                }
            }
            // pin 1 at the header's top on the right edge, at its bottom on the left edge; the 3V3 and GND labels at the other end
            let (top, bottom) = (h.y + 20.0, h.y + 165.0);
            assert!((p1.1 - if left { bottom } else { top }).abs() < 0.1, "{}: pin 1 at {}", d.label, p1.1);
            let mut names = strs(h, "names"); names.sort();
            assert_eq!(names, vec!["3V3", "GND"], "{}", d.label);
        }
    }

    /// Report 63 acceptance 3: with Set inputs on, a click on JB1 (an input) toggles it at the cursor; JA1 (an output), JC1 and JC2 (inouts,
    /// with and without PULLUP) and JD1 (no port) are refused with their reason and record nothing; with Set inputs off the click selects the
    /// pin's port bit. The clock generator hook rounds to whole cycles and the Inputs list names it.
    #[test]
    fn pmod_clicks_toggle_inputs_and_refuse_the_rest() {
        let mut proj = fixture("pmod-demo");
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.sim.set_inputs = true;
        st.sim.cursor_ns = 3_000;
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        let jb1 = screen_of(&st, "jb1");
        click(&ctx, &mut st, None, &mut proj, jb1);
        assert!(st.sim.timeline.level_at("jb1", 3_000, false) && st.sim.status.contains("(jb1) = 1 at 3 us"), "{}", st.sim.status);
        click(&ctx, &mut st, None, &mut proj, jb1);
        assert!(!st.sim.timeline.level_at("jb1", 3_000, false) && st.sim.status.contains("(jb1) = 0 at 3 us"), "{}", st.sim.status);
        for (res, why) in [("ja1", "an output of the design"), ("jc1", "its pull-up comes from PULLUP in the XDC"), ("jc2", "it has no PULLUP in the XDC: released, it reads Z in Icarus and 0 in Verilator"), ("jd1", "no port of pmod_demo is on it")] {
            let before = st.sim.timeline.clone();
            let q = screen_of(&st, res);
            click(&ctx, &mut st, None, &mut proj, q);
            assert!(st.sim.status.contains(why), "{res}: {}", st.sim.status);
            assert_eq!(st.sim.timeline, before, "{res}: nothing recorded");
        }
        assert_eq!(st.probe, Probe::default(), "no cross-probe while clicks set inputs");
        // a live run takes a click at its live end, not at the cursor
        assert_eq!(st.sim.input_time(), 3_000);
        // Set inputs off: the click selects the pin
        st.sim.set_inputs = false;
        click(&ctx, &mut st, None, &mut proj, jb1);
        assert_eq!(st.probe.bit.as_deref(), Some("jb1"));
        // the clock generator (the dialog's Apply and --gen take the same text)
        let m = st.map_of(&proj).unwrap();
        assert!(!st.test_cmd("gen=jb2=1us,50%@10us-110us", Some(&m)));
        assert!(st.sim.status.contains("clock generator 1 us, high 500 ns, from 10 us to 110 us"), "{}", st.sim.status);
        let g = st.sim.timeline.gen_of("jb2").cloned().unwrap();
        assert_eq!((g.period_ns, g.high_ns, g.start_ns, g.stop_ns), (1_000, 500, 10_000, Some(110_000)));
        let txt = inputs_text(&st.sim, 200_000);
        assert!(txt.contains("10 us clock jb2=1us,50%@10us-110us"), "{txt}");
        assert!(!st.test_cmd("gen=jb2=33ns", Some(&m)));
        assert!(st.sim.status.contains("rounded to 30ns"), "{}", st.sim.status);
        assert_eq!(st.sim.timeline.gens.len(), 1, "one generator per bit");
        assert!(!st.test_cmd("gen=ja1=1us", Some(&m)));
        assert_eq!(st.sim.timeline.gens.len(), 1, "an output gets no generator: {}", st.sim.status);
        assert!(!st.test_cmd("nogen=jb2", Some(&m)));
        assert!(st.sim.timeline.gens.is_empty());
    }

    /// Report 63 acceptance 4, 7 and 8: the stored run of pmod-demo (jb1 = 1 from 0, 200 us). At 20.5 us the dots of JA1..JA4 show the
    /// counter's bits as the VCD has them (20 steps of 1 us: 4); JC2 (inout, no PULLUP) shows Z; JC1 is 1 at 10 us and 0 at 25 us (the design
    /// drives it low for cycles 2000 to 2999). Open in Waveform cuts the strip's window (10 us around the cursor), at a grid of 10 ns or
    /// finer, with ja_cnt's changes at the VCD's times less the window's start. led4 (no Pmod port) shows no dot and no strip (B5).
    #[test]
    fn pmod_dots_show_the_run_and_open_in_waveform_cuts_a_window() {
        let mut proj = fixture("pmod-demo");
        let ctx = egui::Context::default();
        let mut st = State::default();
        let text = load_replay(&mut st, &proj, "pmod-demo-jb1.vcd", 200_000);
        let v = similera_core::vcd::parse(&text).unwrap();
        let cnt = v.find("ja_cnt", None).unwrap();
        let at = |t_ns: u64| v.ch[cnt].iter().take_while(|c| c.0 as f64 * v.ps_per_unit / 1000.0 <= t_ns as f64).last().unwrap().1.as_u64().unwrap();
        st.sim.cursor_ns = 20_500;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let want = at(20_500);
        assert_eq!(want, 4, "the fixture's counter at 20.5 us");
        for i in 0..4 {
            let lvl = if want >> i & 1 == 1 { Bit4::H } else { Bit4::L };
            assert_eq!(st.shown.pins.get(&format!("ja{}", i + 1)), Some(&PinShow::Lvl(lvl)), "JA{}", i + 1);
        }
        assert_eq!(st.shown.pins.get("jc2"), Some(&PinShow::Lvl(Bit4::Z)));
        assert_eq!(st.shown.pins.get("jb1"), Some(&PinShow::Lvl(Bit4::H)), "an input shows what the run drove");
        assert!(st.shown.pins.get("jd1").is_none(), "no port on JD1: no dot");
        for (t, lvl) in [(10_000, Bit4::H), (25_000, Bit4::L)] {
            st.sim.cursor_ns = t;
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            assert_eq!(st.shown.pins.get("jc1"), Some(&PinShow::Lvl(lvl)), "JC1 at {t} ns");
        }
        // Open in Waveform (acceptance 7)
        let m = boardsim::map(&proj, &BoardPack::builtin("nexys_a7_100").unwrap());
        st.sim.last = Some(boardsim::BoardRun { map: m, tb: Default::default(), vcd: core_fixture("board-vcd").join("pmod-demo-jb1.vcd"), vcd_bytes: 0, compile_s: 0.0, sim_s: 0.0,
            cycles: 20_000, rate: None, stopped: None, msgs: vec![], run_dir: None, exit: 0, sd: None, qspi: None, eth: None });
        st.sim.cursor_ns = 20_500;
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let (from, to) = st.strip.window(st.sim.cursor_ns, 200_000, false);
        assert_eq!((from, to), (15_500, 25_500), "the strip's default window: 10 us around the cursor");
        let (cut, says, grid) = st.sim.wave_window(from, to).unwrap();
        assert!(says.contains("from 15.5 us to 25.5 us"), "{says}");
        let grid = grid.unwrap();
        assert_eq!(grid, 5, "half a board clock");
        let w = similera_core::vcd::parse(&cut).unwrap();
        assert!(w.end_ns() <= (to - from) as f64, "{}", w.end_ns());
        // the Waveform tab as main.rs loads it: grid of at most one clock, JA1 (ja_cnt[0]) changes at the window's times
        let mut wave = crate::wave::Wave::new("Simulation", false);
        wave.load_vcd_with(&w, Some(grid));
        assert!(wave.sigs.len() >= 7, "every signal of the board run");
        assert!(wave.grid_ns <= 10, "grid {}", wave.grid_ns);
        let wc = w.find("ja_cnt", None).unwrap();
        let sig = wave.sigs.iter().find(|s| s.name == "ja_cnt").unwrap();
        let ja1_wave: Vec<u64> = sig.v.windows(2).enumerate().filter(|(_, p)| p[0].bit(0) != p[1].bit(0)).map(|(i, _)| (i as u64 + 1) * wave.grid_ns as u64).collect();
        let ja1_vcd: Vec<u64> = w.ch[wc].windows(2).filter(|p| p[0].1.bit(0) != p[1].1.bit(0)).map(|p| (p[1].0 as f64 * w.ps_per_unit / 1000.0).round() as u64).collect();
        assert!(ja1_vcd.len() >= 9, "{ja1_vcd:?}");
        assert_eq!(ja1_wave, ja1_vcd, "JA1's edges in the Waveform tab");
        let ns = |vv: &similera_core::vcd::Vcd, t: u64| (t as f64 * vv.ps_per_unit / 1000.0).round() as u64;
        let orig: Vec<(u64, u64)> = v.ch[cnt].iter().map(|c| (ns(&v, c.0), c.1.as_u64().unwrap())).filter(|c| c.0 > from && c.0 <= to).map(|c| (c.0 - from, c.1)).collect();
        let cut_ch: Vec<(u64, u64)> = w.ch[wc].iter().map(|c| (ns(&w, c.0), c.1.as_u64().unwrap())).filter(|c| c.0 > 0).collect();
        assert!(!orig.is_empty());
        assert_eq!(cut_ch, orig, "the window's changes are the run's, less its start");
        assert_eq!(w.ch[wc].first().map(|c| (c.0, c.1.as_u64().unwrap())), Some((0, at(from))), "the value at the window's start at its time 0");
        // a window longer than 16000 half clocks gets the Waveform tab's own grid, and the line says how to see every edge
        let (_, says, g) = st.sim.wave_window(0, 200_000).unwrap();
        assert!(g.is_none() && says.contains("Zoom the strip to 80 us or less"), "{says}");
        // with no board run the button's action says so
        st.sim.last = None;
        assert!(st.sim.wave_window(from, to).unwrap_err().contains("Simulate first"));
        // acceptance 8: a design with no Pmod port has no dot
        let mut p4 = led4();
        let mut s4 = State::default();
        load_replay(&mut s4, &p4, "led4-900ms.vcd", 900_000_000);
        s4.sim.cursor_ns = 100_000_000;
        frame2(&ctx, &mut s4, None, &mut p4, vec![]);
        assert!(s4.shown.pins.is_empty(), "{:?}", s4.shown.pins);
        assert!(s4.strip_rect.is_none(), "no Pmod port: no strip (B5)");
        assert!(st.strip_rect.is_some(), "pmod-demo has the strip");
    }

    /// Report 63 B1: the strip's rows for pmod-demo (jb1 = 1 from 0, 200 us), from the Icarus and the Verilator run: JA1..JA4 at the cursor
    /// (the centre of the window) read the counter, (t / 1 us) mod 16 (± 1 for the start), at 5.5, 20.5, 50.5, 100.5 and 150.5 us; the column
    /// at the cursor agrees with the edge list; over the whole run (2 us a column) JA1's columns are full-height bars.
    #[test]
    fn strip_b1_rows_equal_the_counter_in_icarus_and_verilator() {
        let proj = fixture("pmod-demo");
        for vcd in ["pmod-demo-jb1.vcd", "pmod-demo-jb1-vlt.vcd"] {
            let mut st = State::default();
            load_replay(&mut st, &proj, vcd, 200_000);
            let r = st.sim.replay.as_mut().unwrap();
            let rows = strip_rows(&r.map.clone(), Some(&*r));
            let labels: Vec<String> = rows.iter().map(|x| format!("{} {}", x.dir, x.label)).collect();
            assert_eq!(labels, ["out JA1 ja_cnt[0]", "out JA2 ja_cnt[1]", "out JA3 ja_cnt[2]", "out JA4 ja_cnt[3]", "out JA7 ja_ext[0]", "out JA8 ja_ext[1]", "out JA9 ja_ext[2]",
                                "out JA10 ja_ext[3]", "in JB1 jb1", "in JB2 jb2", "io JC1 jc1", "io JC2 jc2"], "{vcd}");
            assert!(rows.iter().all(|x| x.why.is_none()), "{vcd}: every Pmod port is recorded");
            let mut seen = vec![];
            for t in [5_500u64, 20_500, 50_500, 100_500, 150_500] {
                let (from, to) = st.strip.window(t, 200_000, false);
                let mut v = 0u64;
                for i in 0..4 {
                    let e = r.edges(&format!("ja{}", i + 1)).unwrap();
                    let lvl = boardsim::level_in(e, t);
                    let (_, cols) = strip_cols(e, from, to, 1000);
                    let c = match cols[499] { Col::Lvl(b) | Col::Edge(b) | Col::Busy(b) => b };
                    assert_eq!(c, lvl, "{vcd} JA{} at {t}: the column at the cursor", i + 1);
                    if lvl == Bit4::H { v |= 1 << i; }
                }
                let want = t / 1000 % 16;
                assert!(v == want || (v + 1) % 16 == want || v == (want + 1) % 16, "{vcd} at {t} ns: {v}, want {want} ± 1");
                seen.push(v);
            }
            println!("{vcd}: ja_cnt at 5.5, 20.5, 50.5, 100.5, 150.5 us from the strip's rows: {seen:?}");
            let e = r.edges("ja1").unwrap();
            let (_, cols) = strip_cols(e, 0, 200_000, 100);
            assert!(cols[5..95].iter().all(|c| matches!(c, Col::Busy(_))), "{vcd}: two changes in every 2 us column");
            // the dots and the strip read the same edges
            assert_eq!(e.len(), r.res_changes_of("ja1").unwrap().len());
        }
    }

    /// Report 63 B2: a pin toggling every clock for 10 ms (one million changes): the edge cache is built once, then a strip frame (twelve rows
    /// of 1200 columns) in the default window and over the whole run. Measured and printed; the target is under 5 ms a frame.
    #[test]
    fn strip_b2_a_pin_toggling_every_clock_for_10ms() {
        let proj = fixture("pmod-demo");
        let m = boardsim::map(&proj, &BoardPack::builtin("nexys_a7_100").unwrap());
        let mut text = String::with_capacity(16 << 20);
        text.push_str("$timescale 1ps $end\n$scope module similera_board_tb $end\n$var wire 1 ! jb1 $end\n$upscope $end\n$enddefinitions $end\n");
        for k in 0..1_000_000u64 { text.push_str(&format!("#{}\n{}!\n", k * 10_000, k & 1)); }
        text.push_str("#10000000000\n");
        let t0 = Instant::now();
        let mut r = Replay::from_text(m, &text, 10_000_000).unwrap();
        let parse_ms = t0.elapsed().as_secs_f64() * 1e3;
        let t0 = Instant::now();
        let n = r.edges("jb1").unwrap().len();
        let cache_ms = t0.elapsed().as_secs_f64() * 1e3;
        assert_eq!(n, 1_000_000);
        let frame = |r: &mut Replay, from: u64, to: u64| {
            let t0 = Instant::now();
            let mut busy = 0;
            for _ in 0..12 { let e = r.edges("jb1").unwrap(); busy += strip_cols(e, from, to, 1200).1.iter().filter(|c| matches!(c, Col::Busy(_))).count(); }
            (t0.elapsed().as_secs_f64() * 1e3, busy)
        };
        let (win_ms, _) = frame(&mut r, 5_000_000 - STRIP_SPAN_NS / 2, 5_000_000 + STRIP_SPAN_NS / 2);
        let (all_ms, busy) = frame(&mut r, 0, 10_000_000);
        assert_eq!(busy, 12 * 1200, "over the whole run every column has both levels");
        println!("B2: VCD parse {parse_ms:.1} ms; edge cache {cache_ms:.1} ms (1,000,000 changes); strip frame of 12 rows x 1200 columns: 10 us window {win_ms:.3} ms, whole 10 ms run {all_ms:.3} ms");
        // the target is 5 ms (measured alone: 0.07-0.09 ms and 2.1-2.4 ms on this PC, 2026-12-08); the guard on the whole run leaves room for
        // the other tests running beside this one
        assert!(win_ms < 5.0 && all_ms < 20.0, "target under 5 ms: {win_ms:.3} / {all_ms:.3} ms");
    }

    /// Folding the Pmod strip (author 2026-12-11): a click on its name folds it to one line, so the drawing gets the height; a click on that
    /// line unfolds it. The choice is marked for saving.
    #[test]
    fn pmod_strip_toggle_hides_and_shows_the_strip() {
        let mut proj = fixture("pmod-demo");
        let ctx = egui::Context::default();
        let mut st = State::default();
        load_replay(&mut st, &proj, "pmod-demo-jb1.vcd", 200_000);
        st.sim.cursor_ns = 20_500;
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        let rect = st.strip_rect.expect("shown at first");
        let name = pos2(rect.left() + 30.0, rect.top() + STRIP_RULER_H / 2.0);
        let cursor = st.sim.cursor_ns;
        click(&ctx, &mut st, None, &mut proj, name);
        assert!(!st.sim.strip && st.sim.live_cfg_changed && st.sim.cursor_ns == cursor, "folded; the cursor stays");
        let mut shapes = vec![];
        for _ in 0..2 { shapes = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.strip_rect.is_none() && has_text(&shapes, "Pmod pins (12 rows, folded: click to show)").is_some());
        assert_eq!(strip_space(12, false), STRIP_RULER_H + 4.0);
        // the drawing took the height: the folded line ends where the strip ended
        click(&ctx, &mut st, None, &mut proj, pos2(rect.left() + 30.0, rect.bottom() - strip_space(12, false) / 2.0));
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.strip, "unfolded");
        assert_eq!(st.strip_rect.map(|r| r.height()), Some(strip_h(12)));
    }

    /// Report 63 B3 to B5: two wheel notches over the strip zoom its window about the pointer (10 us, 8 us, 6.4 us) and leave the board's
    /// zoom alone; a drag of 100 points to the left moves it later by 100 points' worth; a click moves the cursor and keeps the window; the
    /// wheel over the names scrolls the rows. In a live run with Follow on the window ends at the live end (B4).
    #[test]
    fn strip_b3_zoom_pan_and_click() {
        let mut proj = fixture("pmod-demo");
        let ctx = egui::Context::default();
        let mut st = State::default();
        load_replay(&mut st, &proj, "pmod-demo-jb1.vcd", 200_000);
        st.sim.cursor_ns = 20_500;
        for _ in 0..2 { frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        let rect = st.strip_rect.expect("the strip is drawn");
        assert_eq!(rect.height(), strip_h(12));
        let (x0, x1) = (rect.left() + STRIP_LABEL_W, rect.right() - STRIP_BAR_W - 2.0);
        let w = x1 - x0;
        let mid = pos2((x0 + x1) / 2.0, rect.top() + STRIP_RULER_H + 20.0);
        let (zoom, pan) = (st.zoom, st.pan);
        let wheel = || egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(mid)]);
        frame2(&ctx, &mut st, None, &mut proj, vec![wheel()]);
        assert_eq!(st.strip.span_ns, 8_000);
        frame2(&ctx, &mut st, None, &mut proj, vec![wheel()]);
        assert_eq!(st.strip.span_ns, 6_400);
        let (from, to) = st.strip.window(st.sim.cursor_ns, 200_000, false);
        assert!((from as i64 - 17_300).abs() <= 2 && to - from == 6_400, "zoomed about the pointer (the cursor): {from}..{to}");
        assert_eq!((st.zoom, st.pan), (zoom, pan), "the board's zoom is unchanged");
        // a drag 100 points to the left shows later times
        let btn = |at: Pos2, pressed: bool| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let to_pt = mid - vec2(100.0, 0.0);
        frame2(&ctx, &mut st, None, &mut proj, vec![btn(mid, true)]);
        for k in 1..=4 { frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(mid - vec2(25.0 * k as f32, 0.0))]); }
        frame2(&ctx, &mut st, None, &mut proj, vec![btn(to_pt, false)]);
        let (f2, t2) = st.strip.window(st.sim.cursor_ns, 200_000, false);
        let want = from as f64 + 100.0 / w as f64 * 6_400.0;
        assert!((f2 as f64 - want).abs() <= 4.0 && t2 - f2 == 6_400, "after the drag: {f2}, want {want:.0}");
        assert_eq!(st.sim.cursor_ns, 20_500, "a drag does not move the cursor");
        assert_eq!((st.zoom, st.pan), (zoom, pan));
        // a click a quarter into the window moves the cursor there; the window stays
        let q = pos2(x0 + w / 4.0, mid.y);
        click(&ctx, &mut st, None, &mut proj, q);
        let t = f2 + 6_400 / 4;
        assert!((st.sim.cursor_ns as i64 - t as i64).abs() <= 20, "cursor {} want {t}", st.sim.cursor_ns);
        assert_eq!(st.strip.window(st.sim.cursor_ns, 200_000, false), (f2, t2), "the window stays");
        // the cursor moved elsewhere (Step, the slider): the window is centred on it again
        assert_eq!(st.strip.window(100_000, 200_000, false), (100_000 - 3_200, 100_000 + 3_200));
        // the wheel over the names scrolls the rows (twelve rows, eight shown)
        let names = pos2(rect.left() + 20.0, mid.y);
        frame2(&ctx, &mut st, None, &mut proj, vec![egui::Event::PointerMoved(names)]);
        let down = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -3.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        frame2(&ctx, &mut st, None, &mut proj, vec![down]);
        assert_eq!(st.strip.first_row, 3);
        assert_eq!(st.strip.span_ns, 6_400, "over the names the wheel does not zoom");
        // B4: live with Follow on, the window ends at the live end, also after a zoom
        let mut s = Strip::default();
        assert_eq!(s.window(5_000, 123_456, true), (123_456 - 10_000, 123_456));
        s.zoom(1.0, 120_000, 5_000, 123_456, true);
        assert_eq!(s.window(5_000, 123_456, true), (123_456 - 8_000, 123_456));
        // the zoom stops at 100 ns and at the run's length
        for _ in 0..40 { s.zoom(4.0, 100, 100, 123_456, false); }
        assert_eq!(s.span_ns, STRIP_MIN_NS);
        for _ in 0..40 { s.zoom(-4.0, 100, 100, 123_456, false); }
        assert_eq!(s.span_ns, 123_456);
    }

    /// Any text shape of the frame that contains `needle`.
    fn has_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<String> {
        fn find(s: &Shape, n: &str) -> Option<String> {
            match s { Shape::Text(t) if t.galley.text().contains(n) => Some(t.galley.text().to_string()), Shape::Vec(v) => v.iter().find_map(|x| find(x, n)), _ => None }
        }
        shapes.iter().find_map(|c| find(&c.shape, needle))
    }
    fn uart_hi() -> Project { Project::load(&core_fixture("uart-hi")).expect("uart-hi fixture loads") }

    /// One frame of the Serial Monitor (Simulation) pane (`width` x 700 points); returns its shapes and what it asked for.
    fn frame_serial(ctx: &egui::Context, st: &mut State, proj: &Project, width: f32) -> (Vec<egui::epaint::ClippedShape>, bool) {
        let p = crate::theme::palette(true);
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 700.0)));
        let mut run = false;
        let mut out = ctx.run_ui(input, |ui| { run = serial_monitor(ui, &p, st, proj).run; });
        out.textures_delta.clear();
        (out.shapes, run)
    }

    /// GS-21u acceptance (report 55 slice U), in the Serial Monitor (Simulation) pane since the polish of 2026-12-07: the stored run of the
    /// `uart-hi` fixture (own code; "ok" sent at 300 us) shows "HI" once both bytes have ended, then "HIok"; at 9600 baud the same run reads as no
    /// frame. The board pane no longer has a serial row (it has a Serial button) and draws no "not the board" stamp.
    #[test]
    fn gs21u_the_serial_monitor_shows_hi_then_the_echo_up_to_the_cursor() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut proj = uart_hi();
        let p = crate::theme::palette(true);
        let board = |st: &mut State, proj: &Project| { let mut input = egui::RawInput::default(); input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 900.0)));
            let mut o = false; let mut out = ctx.run_ui(input, |ui| { o |= panel(ui, &p, st, proj).open_serial; }); out.textures_delta.clear(); (out.shapes, o) }; // a discarded first pass (rows measured) counts too
        let (s, open1) = board(&mut st, &proj);
        let (_, open2) = board(&mut st, &proj);
        assert!(!open1 && !open2, "the pane does not open the monitor itself (the shell shows it with Board Simulation)");
        assert!(row_nodes(&ctx, &mut st, &proj, 1500.0).iter().any(|x| x.0 == "Serial"), "the board pane has a Serial button, not the serial row");
        let (s, _) = frame_serial(&ctx, &mut st, &proj, 500.0);
        assert!(has_text(&s, "8N1").is_some() && has_text(&s, "Nothing yet").is_some());
        load_replay(&mut st, &proj, "uart-hi-700us.vcd", 700_000);
        assert!(has_text(&board(&mut st, &proj).0, "not the board").is_none(), "no stamp on the board");
        assert_eq!(st.shown.stamp, SIM_STAMP, "the picture is still marked as simulated");
        let mut at = |st: &mut State, t: u64| { st.sim.cursor_ns = t; frame_serial(&ctx, st, &proj, 500.0).0 };
        let s = at(&mut st, 0);
        assert!(has_text(&s, "Nothing before the cursor").is_some() && has_text(&s, "1 more line(s) after the cursor").is_some());
        // "H" starts at 5 ns (the first clock edge) and ends one frame (86.8 us) later
        let s = at(&mut st, 200_000);
        assert!(has_text(&s, "HI").is_some() && has_text(&s, "HIok").is_none());
        let s = at(&mut st, 700_000);
        assert!(has_text(&s, "HIok").is_some() && has_text(&s, "4 bytes received").is_some(), "{:?}", has_text(&s, "received"));
        assert!(st.state_line().contains("board_serial_rx=48496f6b"), "{}", st.state_line());
        // at 9600 baud one frame (1.04 ms) is longer than the run, so nothing is read; at 57600 the same line reads other bytes
        st.sim.test_cmd("baud=9600", None);
        assert!(has_text(&at(&mut st, 700_000), "No complete frame although uart_rxd_out changes").is_some());
        st.sim.test_cmd("baud=57600", None);
        assert!(has_text(&at(&mut st, 700_000), "1 bytes received").is_some(), "half the baud rate reads other bytes");
        // a design without the UART pins: no Serial button, and the monitor says why it is empty
        let mut led = led4();
        let mut st2 = State::default();
        frame2(&ctx, &mut st2, None, &mut led, vec![]);
        assert!(has_text(&frame2(&ctx, &mut st2, None, &mut led, vec![]), "Serial").is_none());
        assert!(has_text(&frame_serial(&ctx, &mut st2, &led, 500.0).0, "has no port on the board's USB-UART pins").is_some());
    }

    /// The log: sent and received lines in time order, cut at new lines (a \r dropped), up to the cursor; a text not in the run is queued, last.
    #[test]
    fn the_serial_log_orders_and_cuts_the_lines() {
        let b = |t: u64, c: u8, ok: bool| boardsim::SerialByte { t_ns: t, end_ns: t + 10, byte: c, ok };
        let rx = vec![b(0, b'R', true), b(10, b'\r', true), b(20, b'\n', true), b(100, b'1', true), b(110, b'4', false), b(120, b'\n', true), b(200, b'x', true)];
        let sends = vec![(50, "12\\n".to_string()), (300, "hi\\n".to_string())];
        let in_run = |s: &(u64, String)| s.0 == 50;
        let all = serial_log(&sends, &in_run, Some(&rx), None);
        let v: Vec<(u64, bool, &str, LineState)> = all.iter().map(|l| (l.t_ns, l.sent, l.text.as_str(), l.state)).collect();
        assert_eq!(v, vec![(0, false, "R", LineState::Done), (50, true, "12", LineState::Done), (100, false, "14", LineState::Bad), (200, false, "x", LineState::Partial), (300, true, "hi", LineState::Queued)]);
        let early = serial_log(&sends, &in_run, Some(&rx), Some(115));
        let v: Vec<(&str, LineState)> = early.iter().map(|l| (l.text.as_str(), l.state)).collect();
        assert_eq!(v, vec![("R", LineState::Done), ("12", LineState::Done), ("1", LineState::Partial), ("hi", LineState::Queued)]);
    }

    /// Icarus runs at once; Verilator asks for a build first (Simulate and Live wait for the program), checks its state at once after a switch,
    /// and the hook's `build` asks the shell to start the build.
    #[test]
    fn verilator_asks_for_a_build_before_simulate_and_live() {
        let mut s = Sim::default();
        assert!(s.can_run() && !s.vlt_check_due());
        s.test_cmd("engine=verilator", None);
        assert!(!s.can_run() && s.vlt_check_due() && s.live_cfg_changed);
        s.vlt = VltState::Needed { changed: true };
        assert!(!s.can_run());
        s.vlt = VltState::Built("sim.exe".into(), similera_core::vlt::Kind::Harness);
        assert!(s.can_run());
        assert!(s.test_cmd("build", None) && s.want_build);
        s.test_cmd("engine=icarus", None);
        assert!(s.can_run() && !s.vlt_check_due());
    }

    /// The names of the controls that can be clicked or typed in, with their places, after the row has settled at this width.
    fn row_nodes(ctx: &egui::Context, st: &mut State, proj: &Project, w: f32) -> Vec<(String, Rect)> {
        ctx.enable_accesskit();
        let p = crate::theme::palette(true);
        let mut v = vec![];
        for _ in 0..4 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, st, proj); });
            out.textures_delta.clear();
            v = out.platform_output.accesskit_update.map(|u| u.nodes.iter().filter_map(|(_, n)| { let b = n.bounds()?; n.label().or(n.value()).map(|l| (l.to_string(), Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))) }).collect()).unwrap_or(v);
        }
        v
    }

    /// Author 2026-12-31: one row of controls at every width; what does not fit is behind "...", and every control is in the row or there.
    #[test]
    fn the_controls_take_one_row_and_the_rest_is_behind_more() {
        const ALL: [&str; 13] = ["Fit", "Icarus", "Simulate", "Live", "Settings", "Start", "Previous change", "Next change", "End", "Set inputs", "Keyboard", "Serial", "Force"];
        let proj = uart_hi();
        for w in [1900.0, 1398.0, 1170.0, 800.0, 530.0] {
            let (ctx, mut st) = (egui::Context::default(), State::default());
            let find = |v: &[(String, Rect)], n: &str| v.iter().find(|x| x.0 == n).map(|x| x.1);
            let v = row_nodes(&ctx, &mut st, &proj, w);
            let row = find(&v, "Simulate").expect("Simulate");
            for n in ALL { if let Some(r) = find(&v, n) { assert!((r.center().y - row.center().y).abs() < 6.0 && r.right() <= w, "{n} is not in the row at {w}: {r:?} {row:?}"); } }
            for n in ["Simulate", "Live", "Replay"] { assert!(find(&v, n).is_some(), "{n} is always in the row ({w})"); }
            if w > 1100.0 { for n in ["Icarus", "Settings", "Start", "Next change", "Set inputs"] { assert!(find(&v, n).is_some(), "{n} is in the row at {w}: {v:?}"); } }
            assert_eq!(find(&v, "More controls").is_none(), w > 1390.0, "the ... button at {w}");
            assert!(find(&v, "Run for").is_none(), "the settings are closed");
            st.sim.more = true;
            let v = row_nodes(&ctx, &mut st, &proj, w);
            for n in ALL { assert!(find(&v, n).is_some(), "{n} cannot be reached at {w}"); }
        }
    }

    /// The Settings pop-up opens from the ribbon's command also when its button is behind "...", and it stays until a click outside it.
    #[test]
    fn the_settings_open_in_a_popup() {
        let proj = uart_hi();
        for w in [1398.0, 530.0] {
            let (ctx, mut st) = (egui::Context::default(), State::default());
            row_nodes(&ctx, &mut st, &proj, w);
            let _ = board_cmd(&mut st, BoardCmd::RunSettings);
            let v = row_nodes(&ctx, &mut st, &proj, w);
            for n in ["Run for", "Button press", "Live options"] { assert!(v.iter().any(|x| x.0 == n && x.1.right() <= w), "{n} at {w}: {v:?}"); }
            assert!(st.sim.show_settings);
        }
    }

    #[test]
    fn a_run_that_starts_pushes_no_button_out_of_the_row() {
        let has = [It::Fit, It::Engine, It::Settings, It::StepBack, It::StepOn, It::SetInputs, It::Keys];
        let (w, gap) = (It::START_W, 8.0);
        assert!(row_hides(&has, &w, 500.0, 2000.0, gap).is_empty());
        assert_eq!(row_hides(&has, &w, 640.0, 1200.0, gap), [It::Fit, It::Keys], "the least important ones leave, with room for the ... button");
        assert!(!row_hides(&has, &w, 640.0, 800.0, gap).contains(&It::SetInputs), "Set inputs leaves last");
        assert_eq!(row_hides(&has, &w, 640.0, 300.0, gap).len(), has.len());
    }

    /// Text sent at the cursor is checked against the map, joins the inputs line and the stimulus (8N1 frames on `uart_txd_in`), and makes the
    /// shown run stale; a design without `uart_txd_in` refuses it.
    #[test]
    fn a_serial_send_joins_the_stimulus_and_makes_the_run_stale() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut proj = uart_hi();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        load_replay(&mut st, &proj, "uart-hi-700us.vcd", 700_000);
        st.sim.ran_with = Some(st.sim.ran_key());
        assert!(!st.sim.stale());
        let m = st.map_of(&proj).unwrap();
        assert!(!st.sim.test_cmd("send=ok@300us", Some(&m)));
        assert_eq!(st.sim.sends, vec![(300_000, "ok".to_string())], "{}", st.sim.status);
        assert!(st.sim.stale());
        let tl = st.sim.stimulus(&m).unwrap();
        assert!(!tl.changes.is_empty() && tl.changes.iter().all(|c| c.bit == "uart_txd_in" && c.t_ns >= 300_000));
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "Inputs (1)").is_some(), "the Inputs menu counts the text");
        assert_eq!(inputs_text(&st.sim, 700_000), "300 us serial \"ok\"", "the menu and its tooltip list it");
        assert_eq!(inputs_text(&st.sim, 200_000), "300 us serial \"ok\" (after the run length: not simulated)");
        assert!(st.state_line().contains("board_serial_sends=1"));
        // the monitor shows it as queued; the next text goes after it (2 bytes of 10 bits and 2 bit times of gap at 115200 baud), with a \n
        assert!(has_text(&frame_serial(&ctx, &mut st, &proj, 500.0).0, "next run").is_some());
        st.sim.cursor_ns = 0;
        assert_eq!(st.sim.next_send_ns(), 300_000 + 22 * 8_680);
        st.sim.send_txt = "12".into();
        assert_eq!(st.sim.send_text(), "12\\n");
        let mut led = led4();
        let mut st2 = State::default();
        frame2(&ctx, &mut st2, None, &mut led, vec![]);
        let m2 = st2.map_of(&led).unwrap();
        st2.sim.test_cmd("send=x@1ms", Some(&m2));
        assert!(st2.sim.sends.is_empty() && st2.sim.status.contains("not connected"), "{}", st2.sim.status);
    }

    /// A run from the pane with text sent: Icarus simulates the `uart-hi` fixture, and the serial line reads "HI" and the echo.
    #[test]
    fn a_run_from_the_pane_sends_and_receives_serial_text_in_icarus() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = std::env::temp_dir().join(format!("similera-paneu-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work); similera_core::fsx::create_dir_all(&work).unwrap();
        for e in similera_core::fsx::read_dir(core_fixture("uart-hi")).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), work.join(e.file_name())).unwrap(); } }
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj).unwrap();
        for c in ["run=800us", "send=hey\\n@300us"] { assert!(!st.sim.test_cmd(c, Some(&m))); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.replay.is_some() && st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        let got: Vec<u8> = st.sim.received().unwrap().iter().map(|b| b.byte).collect();
        // "hey\n" is 4 bytes back to back; the design holds one byte while sending, so all four come back
        assert_eq!(boardsim::escape(&got), "HIhey\\n");
        assert!(!st.sim.stale());
        println!("pane run: {} (wall {:.1} s)", st.sim.status, t0.elapsed().as_secs_f64());
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// The whole loop from the pane (needs SIMILERA_BUNDLE; skipped without it): MINI-CPU with the two parameter overrides typed, 2 ms, Run on a
    /// worker thread, the result read back, Step to the end: halt and output 15 under the stamp.
    #[test]
    fn a_run_from_the_pane_simulates_mini_cpu_in_icarus() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = std::env::temp_dir().join(format!("similera-paneb3-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work); similera_core::fsx::create_dir_all(&work).unwrap();
        for e in similera_core::fsx::read_dir(core_fixture("mini-cpu")).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), work.join(e.file_name())).unwrap(); } }
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!(st.sim.params.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), vec!["SLOW_BITS", "DEBOUNCE_CYCLES"]);
        for c in ["param=SLOW_BITS=8", "param=DEBOUNCE_CYCLES=16", "run=2ms"] { assert!(!st.sim.test_cmd(c, None)); }
        assert!(st.sim.test_cmd("go", None));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 300 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(!st.sim.running(), "the run ends");
        assert!(st.sim.replay.is_some() && st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        assert!(!st.sim.stale());
        st.sim.test_cmd("end", None);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert_eq!((leds(&st.shown) & 0xff, leds(&st.shown) >> 12 & 1), (15, 1), "led {:016b}", leds(&st.shown));
        assert_eq!(st.shown.stamp, SIM_STAMP);
        st.sim.test_cmd("run=3ms", None);
        assert!(st.sim.stale(), "a changed run length makes the shown run stale");
        println!("pane run: {} (wall {:.1} s)", st.sim.status, t0.elapsed().as_secs_f64());
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// The VGA monitor from the pane (needs SIMILERA_BUNDLE): the VGA demo, 34 ms; the sensor panel shows the monitor; after the run the frame
    /// at the end is frame 0 (640x480); before it there is none; Show Video opens the window with the same frame.
    #[test]
    fn a_run_from_the_pane_shows_the_vga_frame_in_the_monitor() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = std::env::temp_dir().join(format!("similera-panevga-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work); similera_core::fsx::create_dir_all(&work).unwrap();
        for e in similera_core::fsx::read_dir(core_fixture("vga-demo")).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), work.join(e.file_name())).unwrap(); } }
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.side_shown, "the sensor panel holds the VGA monitor");
        st.sim.test_cmd("run=34ms", None);
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 300 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        st.sim.test_cmd("end", None);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let line = st.state_line();
        assert!(line.contains("board_vga_frames=1 board_vga_small=0 board_vga_big=- board_vga_open=0 board_vga_skip=2,1 board_vga_loads=1"), "{line}");
        st.test_cmd("vga=show", None);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.state_line().contains("board_vga_small=0 board_vga_big=0 board_vga_open=1"), "{}", st.state_line());
        assert!(st.state_line().contains("board_vga_loads=1"), "the window uses the small monitor's texture: {}", st.state_line());
        st.sim.test_cmd("cursor=30ms", None);
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(st.state_line().contains("board_vga_small=- board_vga_big=-"), "{}", st.state_line());
        println!("pane VGA run: {} (wall {:.1} s)", st.sim.status, t0.elapsed().as_secs_f64());
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    #[test]
    fn a_click_on_a_digit_picks_its_enable_first() {
        let l = Layout::builtin("nexys_a7_100").unwrap();
        assert_eq!(click_res(l.shapes_of("an0")[0], None).as_deref(), Some("an0"));
    }

    fn run(st: &mut State, dark: bool, size: egui::Vec2, ppp: f32, frames: usize) -> (egui::Context, Vec<egui::epaint::ClippedShape>) {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let p = crate::theme::palette(dark);
        let mut shapes = vec![];
        for _ in 0..frames {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), size));
            let mut out = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, st, &proj_of("xc7a100tcsg324-1")); });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        (ctx, shapes)
    }

    #[test]
    fn the_pane_draws_the_board_with_its_name_and_caches_the_static_layer() {
        let mut st = State::default();
        let (_, shapes) = run(&mut st, true, vec2(1200.0, 900.0), 1.0, 3);
        assert_eq!(st.pack.as_ref().map(|b| b.display_name()).as_deref(), Some("Nexys A7-100T (Digilent)"));
        assert!(st.stats.static_shapes > 900, "{:?}", st.stats);
        assert!(st.stats.dynamic_shapes >= 16 * 2 + 8 * 8, "{:?}", st.stats);
        assert_eq!(st.stats.builds, 1, "the static layer is built once for three equal frames");
    }

    #[test]
    fn one_wheel_notch_zooms_one_step_and_rebuilds_once() {
        let mut st = State::default();
        let ctx = egui::Context::default();
        let p = crate::theme::palette(true);
        let frame = |st: &mut State, ev: Vec<egui::Event>| {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0)));
            input.events = ev;
            let mut out = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, st, &proj_of("xc7a100tcsg324-1")); });
            out.textures_delta.clear();
        };
        frame(&mut st, vec![]);
        frame(&mut st, vec![egui::Event::PointerMoved(pos2(600.0, 600.0))]);
        assert_eq!(st.stats.builds, 1);
        frame(&mut st, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        frame(&mut st, vec![]); frame(&mut st, vec![]);
        assert!((st.zoom - 1.2).abs() < 1e-4, "zoom {}", st.zoom);
        assert_eq!(st.stats.builds, 2, "one rebuild for the zoom step, none for the frames after it");
    }

    #[test]
    fn small_text_is_hidden_and_a_bigger_scale_shows_it() {
        let mut a = State::default(); let _ = run(&mut a, true, vec2(900.0, 700.0), 1.0, 2);
        let mut b = State::default(); let _ = run(&mut b, true, vec2(900.0, 700.0), 1.75, 2);
        assert!(a.stats.hidden_text > 0, "{:?}", a.stats);
        assert!(b.stats.hidden_text < a.stats.hidden_text, "{:?} vs {:?}", b.stats, a.stats);
    }

    #[test]
    fn the_light_theme_rebuilds_the_static_layer() {
        let mut st = State::default();
        let ctx = egui::Context::default();
        for dark in [true, false] {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0)));
            let p = crate::theme::palette(dark);
            let mut out = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, &mut st, &proj_of("xc7a100tcsg324-1")); });
            out.textures_delta.clear();
        }
        assert_eq!(st.stats.builds, 2);
        // D7 (U-1): no project part, no board (no fallback to the Nexys A7-100T)
        let mut st = State::default();
        st.load_for_part("");
        assert!(st.pack.is_none() && st.layout.is_none());
    }

    #[test]
    fn tooltips_name_label_pin_and_standard() {
        let l = Layout::builtin("nexys_a7_100").unwrap(); let b = BoardPack::builtin("nexys_a7_100").unwrap();
        let led0 = l.shapes_of("led0")[0];
        let t = tooltip(led0, &b);
        assert!(t.starts_with("LD0") && t.contains("pin H17") && t.contains("LVCMOS33"), "{t}");
        let d = l.shapes_of("an0")[0];
        let t = tooltip(d, &b);
        assert!(t.lines().nth(1).unwrap().contains("pin J17"), "digit enable first: {t}");
        assert_eq!(t.lines().count(), 1 + 9);
        // every drawn resource shape can be hovered
        for s in l.shapes.iter().filter(|s| !s.res.is_empty() && !s.is_hidden()) { assert!(hit_box(s).is_some(), "{} {:?}", s.kind, s.res); }
    }

    #[test]
    fn demo_values_light_the_parts_and_carry_their_stamp() {
        assert_eq!(digit_mask('8'), 0x7f);
        assert_eq!(digit_mask('1'), 0b110);
        let (l, b) = (Layout::builtin("nexys_a7_100").unwrap(), BoardPack::builtin("nexys_a7_100").unwrap());
        let d = BoardState::demo(&l, &b);
        assert_eq!(digits8(&d), [5, 2, 2, 1, 6, 2, 0, 2].map(|n: u8| digit_mask((b'0' + n) as char)), "20261225 from AN7 to AN0");
        assert_eq!((leds(&d) as u64, d.led_bits(&l)), (0b1011_0010_1100_0101, 0b1011_0010_1100_0101));
        assert!(d.on.contains("sw0") && !d.on.contains("sw1") && d.on.contains("btnc"), "{:?}", d.on);
        assert!(d.rgb.contains_key("led16_r") && d.rgb.contains_key("led17_r"));
        assert!(d.stamp.contains("not the board"), "the demo still marks its picture (not drawn since 2026-12-07)");
        // a pack without the arrow keys presses its first button
        let mut b2 = b.clone(); b2.parts.retain(|p| p.model != "arrow-keys");
        assert!(BoardState::demo(&l, &b2).on.contains("btnu"));
    }

    /// Report 61 L1, L2: the pane draws from the shapes' kinds and the order of their resources, not from the ids' spelling: a drawing whose
    /// resources all have other names shows the same values the same way.
    #[test]
    fn renamed_resources_draw_the_same() {
        let l = Layout::builtin("nexys_a7_100").unwrap();
        let ren = |id: &str| format!("x_{id}");
        let mut l2 = l.clone(); for s in &mut l2.shapes { for r in &mut s.res { *r = ren(r); } }
        let fill = |f: &dyn Fn(&str) -> String| { let mut v = BoardState::default();
            v.lit.insert(f("led3")); v.led_x.insert(f("led4")); v.digits.insert(f("an2"), 0x7f); v.rgb.insert(f("led16_r"), C::RED); v.on.insert(f("sw5")); v.on.insert(f("btnl")); v };
        let (v, v2) = (fill(&|s| s.to_string()), fill(&ren));
        let ctx = egui::Context::default();
        let paint = |l: &Layout, v: &BoardState| {
            let mut out = vec![];
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                let painter = ui.painter().clone();
                let mut t = Touch::default(); t.animate(l, v, 0.0);
                let mut pt = Pt { painter: &painter, o: Pos2::ZERO, s: 1.0, ppp: 1.0, bg: C::BLACK, out: vec![], text: 0, hidden_text: 0 };
                for s in &l.shapes { draw_dynamic(&mut pt, s, v, &t); }
                out = pt.out.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
            });
            out
        };
        let (a, b, idle) = (paint(&l, &v), paint(&l2, &v2), paint(&l, &BoardState::default()));
        assert_eq!(a, b);
        assert_ne!(a, idle, "the values are drawn");
    }

    /// Frame cost [M]: the pane's code plus egui's tessellation of everything it painted, at 1600 x 1000 points, 1.0 and 1.75 pixels per point.
    /// Printed, not asserted (one run, debug or release as the test is built); run with `cargo test --release -p similera --bin similera ui_board::tests::frame_cost -- --nocapture`.
    #[test]
    fn frame_cost() {
        for ppp in [1.0f32, 1.75] {
            let mut st = State::default(); st.demo = true;
            let (ctx, _) = run(&mut st, true, vec2(1600.0, 1000.0), ppp, 2);
            let p = crate::theme::palette(true);
            let n = 20;
            let (mut pane, mut tess, mut verts) = (0u128, 0u128, 0usize);
            for _ in 0..n {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 1000.0)));
                let mut out = ctx.run_ui(input, |ui| { let _ = panel(ui, &p, &mut st, &proj_of("xc7a100tcsg324-1")); });
                out.textures_delta.clear();
                pane += st.stats.frame_us;
                let t = Instant::now();
                let prims = ctx.tessellate(out.shapes, ppp);
                tess += t.elapsed().as_micros();
                verts = prims.iter().map(|c| match &c.primitive { egui::epaint::Primitive::Mesh(m) => m.vertices.len(), _ => 0 }).sum();
            }
            println!("board frame cost ppp={ppp}: static {} shapes ({} text, {} hidden), dynamic {}, static build {} us, pane {} us/frame, tessellate {} us/frame, {} vertices",
                st.stats.static_shapes, st.stats.static_text, st.stats.hidden_text, st.stats.dynamic_shapes, st.stats.build_us, pane / n as u128, tess / n as u128, verts);
        }
    }

    /// Where a text is drawn (the first text shape that contains `needle`).
    fn text_rect(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<Rect> {
        fn find(s: &Shape, n: &str) -> Option<Rect> {
            match s { Shape::Text(t) if t.galley.text().contains(n) => Some(t.visual_bounding_rect()), Shape::Vec(v) => v.iter().find_map(|x| find(x, n)), _ => None }
        }
        shapes.iter().find_map(|c| find(&c.shape, needle))
    }
    /// A fresh copy of a core fixture (with its sub-folders) in the temp folder.
    fn scratch_copy(name: &str, tag: &str) -> std::path::PathBuf {
        fn copy(from: &std::path::Path, to: &std::path::Path) {
            similera_core::fsx::create_dir_all(to).unwrap();
            for e in similera_core::fsx::read_dir(from).unwrap().flatten() {
                let (s, d) = (e.path(), to.join(e.file_name()));
                if s.fs_is_dir() { if e.file_name() != "build" && e.file_name() != "runs" { copy(&s, &d); } } else { similera_core::fsx::copy(&s, &d).unwrap(); }
            }
        }
        let work = std::env::temp_dir().join(format!("similera-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&work);
        copy(&core_fixture(name), &work);
        work
    }

    /// Report 65 acceptance 8 (no run): the microSD section is shown for `sd-demo` and not for `led4`; the hooks `sd=`, `sdtype=` and `sdins=`
    /// set the card; the Inserted toggle records an event at the cursor; the Inputs list names the card and its events.
    #[test]
    fn the_microsd_section_is_shown_for_sd_demo_and_records_the_card() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut led = led4();
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut led, vec![]); }
        assert!(!st.side_shown);
        let mut proj = fixture("sd-demo");
        let mut st = State::default();
        let mut s = vec![];
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.side_shown && has_text(&s, "microSD card").is_some() && has_text(&s, "Project default").is_some(), "the section");
        assert!(has_text(&s, "SD_CD is simulated as 1").is_some(), "the map note on the detect switch");
        // the Inserted toggle at the cursor
        st.sim.cursor_ns = 1_500_000;
        let at = text_rect(&s, "Inserted").expect("the Inserted toggle").center();
        click(&ctx, &mut st, None, &mut proj, at - vec2(14.0, 0.0));
        assert_eq!(st.sim.timeline.sd.as_ref().map(|c| c.inserted.clone()), Some(vec![(1_500_000, false)]), "{}", st.sim.status);
        assert!(st.sim.status.starts_with("microSD card removed at 1.5 ms"), "{}", st.sim.status);
        // the hooks
        let m = st.map_of(&proj).unwrap();
        for c in ["sd=blank:8MiB", "sdtype=sc", "sdins=1@2ms"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        let card = st.sim.timeline.sd.clone().unwrap();
        assert_eq!((card.src, card.hc, card.inserted), (Some(boardsim::SdSrc::Blank(8 << 20)), false, vec![(1_500_000, false), (2_000_000, true)]));
        assert!(st.sim.status.starts_with("microSD card: blank:8MiB: from the next run"), "{}", st.sim.status);
        st.sim.test_cmd("sd=no-such-folder", Some(&m));
        assert!(st.sim.status.contains("neither a folder nor a file"), "{}", st.sim.status);
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "Inputs (3)").is_some(), "the card and its two events");
        assert!(has_text(&s, "Blank").is_some(), "the source menu follows the timeline");
    }

    /// Report 65 acceptance 8 (needs SIMILERA_BUNDLE): a run of `sd-demo` from the pane; the log up to the cursor is the log file's lines up to
    /// that time; Save card image (hook `sdsave=`) writes the merged image; a live run started by hook writes the log while it runs.
    #[test]
    fn a_run_from_the_pane_shows_the_card_log_and_saves_the_card() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = scratch_copy("sd-demo", "panesd");
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj).unwrap();
        assert!(!st.sim.test_cmd("run=3ms", Some(&m)));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        let file = similera_core::fsx::read_to_string(work.join("build").join(boardsim::SD_LOG)).unwrap();
        assert!(file.lines().count() >= 15, "{file}");
        // the log up to the cursor: the file's lines up to that time
        for t in [0u64, 1_000_000, 2_000_000, 3_000_000] {
            st.sim.cursor_ns = t;
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);   // the log scrolls to its bottom in the second frame
            let want = file.lines().filter(|l| l.split('\t').next().unwrap().parse::<u64>().unwrap() <= t * 1000).count();
            let shown = crate::ui_sensors::sd_log_lines(st.sim.sd_log_text().unwrap(), t);
            assert_eq!(shown.len(), want, "at {t} ns");
            // the newest line is drawn (truncated to the panel's width: its time is checked)
            if let Some(last) = shown.last() { let time = last.trim().split(" ms ").next().unwrap(); assert!(has_text(&s, time).is_some(), "at {t} ns the panel shows {last:?}"); }
        }
        assert!(has_text(&frame2(&ctx, &mut st, None, &mut proj, vec![]), "Last run: SDHC, folder sdcard/").is_some());
        // Save card image
        let out = work.join("saved.img");
        st.sim.test_cmd(&format!("sdsave={}", out.display()), Some(&m));
        assert!(st.sim.status.starts_with("Saved the card image") && st.sim.status.contains("1 block(s)"), "{}", st.sim.status);
        let saved = similera_core::fsx::read(&out).unwrap();
        assert_eq!(&saved[100 * 512..100 * 512 + 4], &[0x5A, 0x5B, 0x58, 0x59], "block 100 is the pattern i ^ 5A");
        // a live run: the log grows while it runs
        assert!(st.sim.test_cmd("live", Some(&m)));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let (t0, mut lens) = (Instant::now(), vec![]);
        while t0.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let n = st.sim.sd_log_text().map_or(0, |l| l.lines().count());
            if lens.last() != Some(&n) { lens.push(n); }
            if n >= 15 { break; }
        }
        assert!(st.sim.live(), "still running");
        st.sim.stop();
        while st.sim.running() && t0.elapsed().as_secs() < 90 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(lens.len() >= 2 && *lens.last().unwrap() >= 15, "the log grows while the live run runs: {lens:?}");
        println!("live log lengths {lens:?}");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    // ------------------------------------------------------------------------------------------------ U-2: one rule for the pane and the ribbon
    /// The pane's run buttons (as drawn this frame) and the ribbon's Board Sim commands are enabled or disabled together, in five states.
    #[test]
    fn u2_board_tab_commands_match_pane_enablement() {
        fn agree(mut st: State, mut p: Project, what: &str, want_sim: bool) -> Vec<CmdState> {
            let ctx = egui::Context::default();
            frames(&ctx, &mut st, &mut p, 2);
            ctx.data_mut(|d| d.remove_temp::<Vec<(String, bool)>>(egui::Id::new("board_buttons")));
            frame2(&ctx, &mut st, None, &mut p, vec![]);
            let shown = ctx.data(|d| d.get_temp::<Vec<(String, bool)>>(egui::Id::new("board_buttons"))).unwrap_or_default();
            let m = st.map_of(&p);
            let cmds = board_commands(&st, &p, m.as_ref());
            let mut n = 0;
            for (label, cmd) in [("Simulate", BoardCmd::Simulate), ("Build", BoardCmd::Build), ("Live", BoardCmd::Live), ("Stop", BoardCmd::Stop), ("Replay", BoardCmd::Replay)] {
                if let Some((_, en)) = shown.iter().find(|(l, _)| l == label) { assert_eq!(*en, cmd_of(&cmds, cmd).enabled, "{what}: {label}"); n += 1; }
            }
            assert_eq!(cmd_of(&cmds, BoardCmd::Simulate).enabled, want_sim, "{what}: Simulate");
            assert!(n >= 2 || st.pack.is_none(), "{what}: the pane drew {shown:?}");
            for c in &cmds { assert!(!c.tip.is_empty() && !c.label.is_empty(), "{what}: {:?}", c.cmd); }
            cmds
        }
        let c = agree(State::default(), led4(), "led4 in Icarus", true);
        assert!(cmd_of(&c, BoardCmd::Live).enabled && !cmd_of(&c, BoardCmd::Build).enabled && !cmd_of(&c, BoardCmd::Stop).enabled);
        let mut p = led4(); p.docs.retain(|d| d.kind != similera_core::project::Kind::Constraint);
        let c = agree(State::default(), p, "no XDC", false);
        assert_eq!(cmd_of(&c, BoardCmd::Simulate).tip, BLOCKED, "the reason is the pane's");
        assert_eq!(cmd_of(&c, BoardCmd::Checks).label, "1 error");
        let mut p = led4(); p.part = "xc7z999clg400-1".into();
        let c = agree(State::default(), p, "no board pack", false);
        assert!(cmd_of(&c, BoardCmd::Simulate).tip.contains("needs a board pack"));
        let mut st = State::default(); st.sim.engine = boardsim::Engine::Verilator; st.sim.vlt = VltState::NoTools("no compiler".into());
        let c = agree(st, led4(), "Verilator without its tools", false);
        assert!(!cmd_of(&c, BoardCmd::Build).enabled && cmd_of(&c, BoardCmd::Build).tip.contains("no compiler"));
        let mut st = State::default(); st.sim.engine = boardsim::Engine::Verilator; st.sim.vlt = VltState::Needed { changed: false };
        let c = agree(st, led4(), "Verilator before its build", false);
        assert!(cmd_of(&c, BoardCmd::Build).enabled && !cmd_of(&c, BoardCmd::Live).enabled && cmd_of(&c, BoardCmd::Verilator).on);
    }

    // ------------------------------------------------------------------------------------------------ U-1: banner, check row, sources key
    fn frames(ctx: &egui::Context, st: &mut State, p: &mut Project, n: usize) -> Vec<egui::epaint::ClippedShape> {
        let mut s = vec![];
        for _ in 0..n { s = frame2(ctx, st, None, p, vec![]); }
        s
    }

    #[test]
    fn u1_banner_shows_until_the_first_run() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let s = frames(&ctx, &mut st, &mut p, 3);
        assert!(has_text(&s, "No simulation yet. Press Simulate").is_some(), "the banner before a run");
        assert!(!st.sim.blocked);
        st.sim.netlist_cmp = true;
        let s = frames(&ctx, &mut st, &mut p, 2);
        assert!(has_text(&s, "also synthesizes it with Yosys").is_some(), "Compare with netlist is named");
        st.sim.ran_with = Some(st.sim.ran_key());
        let s = frames(&ctx, &mut st, &mut p, 2);
        assert!(has_text(&s, "No simulation yet").is_none(), "no banner after a run");
        assert!(has_text(&s, "Click a part to find its port bit").is_some(), "the status row has the click hint then");
    }

    #[test]
    fn u1_banner_names_build_under_verilator_unbuilt() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        st.sim.engine = boardsim::Engine::Verilator;
        st.sim.vlt = VltState::Needed { changed: false };
        let s = frames(&ctx, &mut st, &mut p, 3);
        assert!(has_text(&s, "No simulation yet. Press Build").is_some());
        st.sim.vlt = VltState::Built(std::path::PathBuf::from("sim.exe"), similera_core::vlt::Kind::Harness);
        let s = frames(&ctx, &mut st, &mut p, 2);
        assert!(has_text(&s, "runs the built Verilator program").is_some());
    }

    #[test]
    fn u1_no_board_pack_is_an_error_and_disables_simulate() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        p.part = "xc7z999clg400-1".into();
        let s = frames(&ctx, &mut st, &mut p, 3);
        assert!(has_text(&s, "Error: No board pack for the part xc7z999clg400-1").is_some(), "the error");
        assert!(has_text(&s, "cannot run yet").is_some(), "the banner says why");
        assert!(st.sim.blocked && st.pack.is_none(), "no fallback board (D7)");
        assert!(text_at(&s, "Simulate").is_none(), "no Simulate without a board");
        let it = checks(&st, &p, None);
        assert_eq!(it[0].jump, Some(Jump::DevicePacks));
    }

    #[test]
    fn u1_missing_xdc_is_an_error() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        p.docs.retain(|d| d.kind != similera_core::project::Kind::Constraint);
        let s = frames(&ctx, &mut st, &mut p, 3);
        assert!(has_text(&s, "Error: No constraints file (.xdc)").is_some());
        assert!(st.sim.blocked, "Simulate is disabled");
        assert!(has_text(&s, "Not on a board pin").is_none(), "no second item for the same cause");
        let m = st.map_of(&p);
        let it = checks(&st, &p, m.as_ref());
        assert_eq!(it.iter().filter(|c| c.error).map(|c| c.jump).collect::<Vec<_>>(), vec![Some(Jump::AddSource)]);
        let mut st2 = State::default();
        st2.load_for_part(&p.part);
        let tools = Tools::from_bundle(std::path::Path::new("none"));
        assert!(start_run(&mut st2, &ctx, &mut p, tools).unwrap_err().contains("no constraints file"), "start_run refuses too");
    }

    #[test]
    fn u1_unmapped_ports_listed_by_name() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let d = p.docs.iter_mut().find(|d| d.name == "led4.v").unwrap();
        d.text = d.text.replace("(input wire clk,", "(input wire clk, input wire extra_a, input wire extra_b,");
        let s = frames(&ctx, &mut st, &mut p, 3);
        assert!(has_text(&s, "Warning: Not on a board pin: extra_a, extra_b").is_some(), "by name");
        assert!(!st.sim.blocked, "a warning does not block");
        let m = st.map_of(&p);
        assert_eq!(checks(&st, &p, m.as_ref()).iter().find(|c| c.text.starts_with("Not on a board pin")).unwrap().jump, Some(Jump::Pins));
    }

    /// 1.0.2: after a run, the first digit typed into W made the line "parameters changed since this run" appear, and the field lost the
    /// keyboard: 20 became 2. The value is kept with the project and is there when it is opened again; another project does not take it over.
    #[test]
    fn w_keeps_the_keyboard_and_its_value() {
        let d = std::env::temp_dir().join(format!("similera-w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut p = Project::create(&d, "led4").unwrap();
        let mut other = Project::create(&d.join("b"), "led4").unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        st.sim.show_settings = true;
        frames(&ctx, &mut st, &mut p, 3);
        load_replay(&mut st, &p, "led4-900ms.vcd", 900_000_000);
        st.sim.ran_with = Some(st.sim.ran_key());
        frames(&ctx, &mut st, &mut p, 2);
        let id = egui::Id::new(("board_param", "W"));
        ctx.memory_mut(|m| m.request_focus(id));
        frame2(&ctx, &mut st, None, &mut p, vec![]);
        for c in ["2", "0"] {
            frame2(&ctx, &mut st, None, &mut p, vec![egui::Event::Text(c.into())]);
            frame2(&ctx, &mut st, None, &mut p, vec![]);
            assert!(ctx.memory(|m| m.has_focus(id)), "the field keeps the keyboard after {c}");
        }
        assert!(st.sim.stale(), "the line above the row is shown");
        assert_eq!(st.sim.overrides(), vec![("W".to_string(), "20".to_string())]);
        // opened again
        let mut st2 = State::default(); st2.sim.load_params(&p);
        assert_eq!(st2.sim.overrides(), vec![("W".to_string(), "20".to_string())]);
        st.sim.load_params(&other);
        assert!(st.sim.overrides().is_empty(), "another project with the same top module");
        frames(&ctx, &mut st, &mut other, 1);
        st.sim.load_params(&p);
        assert_eq!(st.sim.overrides().len(), 1);
        // emptied: nothing is kept
        st.sim.params[0].2.clear(); st.sim.save_params(&p);
        assert!(!params_file(&p.dir).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn u1_editing_a_source_shows_sources_changed() {
        let ctx = egui::Context::default();
        for vlt in [false, true] {
            let mut st = State::default();
            let mut p = led4();
            if vlt { st.sim.engine = boardsim::Engine::Verilator; st.sim.vlt = VltState::Built(std::path::PathBuf::from("sim.exe"), similera_core::vlt::Kind::Harness); }
            frames(&ctx, &mut st, &mut p, 2);
            st.sim.ran_src = Some(st.src_key.clone());
            st.sim.ran_with = Some(st.sim.ran_key());
            let s = frames(&ctx, &mut st, &mut p, 2);
            assert!(has_text(&s, "changed since this run").is_none(), "nothing changed (vlt {vlt})");
            p.docs.iter_mut().find(|d| d.name == "led4.v").unwrap().text.push_str("\n// edited\n");
            let s = frames(&ctx, &mut st, &mut p, 2);
            let want = if vlt { "The design or the constraints changed since this run: Build, then Simulate again" } else { "The design or the constraints changed since this run: Simulate again" };
            assert!(has_text(&s, want).is_some(), "vlt {vlt}");
        }
    }

    #[test]
    fn u1_act_board_starts_no_job() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        st.opened();
        frames(&ctx, &mut st, &mut p, 3);
        assert!(st.sim.job.is_none() && st.sim.ran_with.is_none(), "opening the pane starts no run");
        assert_eq!(ctx.data(|d| d.get_temp::<String>(egui::Id::new("board_flash"))).as_deref(), Some("Simulate"), "Simulate is outlined");
        ctx.data_mut(|d| d.remove::<String>(egui::Id::new("board_flash")));
        st.sim.flash = Some(Instant::now() - std::time::Duration::from_secs(2));
        frames(&ctx, &mut st, &mut p, 2);
        assert!(ctx.data(|d| d.get_temp::<String>(egui::Id::new("board_flash"))).is_none(), "not after 1.5 s");
    }

    /// U-9a: the info button's titles drawn in the last frame (the list is cleared first).
    fn info_titles(ctx: &egui::Context, st: &mut State, p: &mut Project) -> (Vec<String>, Vec<egui::epaint::ClippedShape>) {
        ctx.data_mut(|d| d.remove::<Vec<String>>(egui::Id::new("sensor_info_buttons")));
        let s = frame2(ctx, st, None, p, vec![]);
        (ctx.data_mut(|d| d.get_temp::<Vec<String>>(egui::Id::new("sensor_info_buttons")).unwrap_or_default()), s)
    }

    /// U-9a: with All parts on, the unused parts are drawn without any "no port" or "Not used" line in the panel; every heading, used or
    /// unused, has its info button.
    #[test]
    fn u9_unused_part_draws_no_port_text() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let m = st.map_of(&p);
        assert!(!st.test_cmd("allparts=on", m.as_ref()));
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        let (_, s) = info_titles(&ctx, &mut st, &mut p);
        assert!(st.side_shown);
        for n in ["no port on", "no port is on", "Not used by this design", "has no XADC instance"] { assert!(has_text(&s, n).is_none(), "{n} is drawn in the panel"); }
    }

    #[test]
    fn u9_every_heading_has_info_button() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let m = st.map_of(&p);
        assert!(!st.test_cmd("allparts=on", m.as_ref()));
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        let (titles, s) = info_titles(&ctx, &mut st, &mut p);
        for t in ["Temperature", "Tilt", "Microphone", "Speaker (audio out)", "VGA monitor"] {
            assert!(has_text(&s, t).is_some(), "{t} heading");
            assert!(titles.iter().any(|x| x == t), "{t} has an info button: {titles:?}");
        }
        // a used part too: the XADC of xadc-demo
        let mut x = fixture("xadc-demo");
        let mut st = State::default();
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut x, vec![]); }
        let (titles, _) = info_titles(&ctx, &mut st, &mut x);
        assert!(titles.iter().any(|t| t == "XADC (analog)"), "{titles:?}");
    }

    /// U-9a: an unused part's popup starts with "Not used by this design." and says what to connect; the part's text follows.
    #[test]
    fn u9_info_popup_starts_with_not_used() {
        let lines = crate::ui_sensors::info_lines("about", &[], Some("TMP_SCL and TMP_SDA"));
        assert_eq!(lines, vec!["Not used by this design.".to_string(), "To use it: put ports on TMP_SCL and TMP_SDA.".into(), "about".into()]);
        assert_eq!(crate::ui_sensors::info_lines("x", &[], Some("I2C: TMP_SCL and TMP_SDA"))[1], "To use it: put ports on its I2C lines (TMP_SCL and TMP_SDA).");
        assert_eq!(crate::ui_sensors::info_lines("x", &[], Some("an XADC instance in the design"))[1], "To use it: add an XADC instance in the design.");
        assert_eq!(crate::ui_sensors::info_lines("x", &["n".into()], None), vec!["x".to_string(), "n".into()]);
        // drawn: open the temperature popup of led4 (All parts) and find its lines
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut p = led4();
        let m = st.map_of(&p);
        assert!(!st.test_cmd("allparts=on", m.as_ref()));
        for _ in 0..3 { frame2(&ctx, &mut st, None, &mut p, vec![]); }
        egui::Popup::open_id(&ctx, crate::ui_sensors::info_id("Temperature"));
        let mut s = vec![];
        for _ in 0..2 { s = frame2(&ctx, &mut st, None, &mut p, vec![]); }
        assert!(has_text(&s, "Not used by this design.").is_some(), "the popup's first line");
        assert!(has_text(&s, "To use it: put ports on").is_some(), "how to use it");
        assert!(has_text(&s, "ADT7420").is_some(), "the part's text");
    }

    /// U-9a: the XADC's fixed supplies are no longer a line in the panel; its info popup has them.
    #[test]
    fn u9_xadc_supplies_in_popup() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut x = fixture("xadc-demo");
        let mut s = vec![];
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut x, vec![]); }
        assert!(has_text(&s, crate::ui_sensors::XADC_SUPPLIES).is_none(), "not in the panel");
        egui::Popup::open_id(&ctx, crate::ui_sensors::info_id("XADC (analog)"));
        for _ in 0..2 { s = frame2(&ctx, &mut st, None, &mut x, vec![]); }
        assert!(has_text(&s, crate::ui_sensors::XADC_SUPPLIES).is_some(), "in the popup");
    }

    /// Report 66 acceptance 10 (no run): the XADC section is shown for `xadc-demo` and not for `led4`; the hooks `xadc=` and `dietemp=` record
    /// waves and refuse a channel with no pair; the Inputs list names them; the JXADC pins are analog (click, strip, generator); the DRP
    /// list's units, order, cut at the cursor and bipolar reading.
    #[test]
    fn the_xadc_section_is_shown_for_xadc_demo_and_records_the_inputs() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut led = led4();
        let mut s = vec![];
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut led, vec![]); }
        assert!(has_text(&s, "XADC (analog)").is_none());
        let mut proj = fixture("xadc-demo");
        let mut st = State::default();
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        // the fixed supplies moved into the section's info popup (U-9a; `u9_xadc_supplies_in_popup`)
        assert!(st.side_shown && has_text(&s, "XADC (analog)").is_some(), "the section");
        for l in ["A3", "A10", "A2", "A11", "die", "Die temperature", "25.0°C"] { assert!(has_text(&s, l).is_some(), "{l}"); }
        let m = st.map_of(&proj).unwrap();
        for c in ["xadc=vaux3:0.5@1ms", "xadc=vaux10:sine:0.5,0.4,1ms@0", "dietemp=85@2ms"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        assert!(st.sim.status.starts_with("2 ms XADC die temperature 85 °C: recorded in the timeline"), "{}", st.sim.status);
        assert_eq!(st.sim.timeline.xadc_at(3, 1_000_000), boardsim::Wave::dc(0.5));
        assert_eq!(st.sim.timeline.xadc_at(10, 0).text(), "sine:0.5,0.4,1ms");
        assert_eq!(st.sim.timeline.xadc_at(similera_core::xprims::XADC_DIE, 3_000_000), boardsim::Wave::dc(85.0));
        st.sim.test_cmd("xadc=vaux5:0.1@0", Some(&m));
        assert!(st.sim.status.starts_with("VAUX5 has no pair on this board (the board's: vaux3 (JXADC1/7)"), "{}", st.sim.status);
        assert_eq!(st.sim.timeline.xadc.len(), 3);
        // the panel shows the setting at the cursor
        st.sim.cursor_ns = 2_500_000;
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "Inputs (3)").is_some() && has_text(&s, "85.0°C").is_some() && has_text(&s, "0.500V").is_some(), "Inputs and the values at the cursor");
        assert!(inputs_text(&st.sim, u64::MAX).contains("1 ms XADC VAUX3 0.5 V\n"), "{}", inputs_text(&st.sim, u64::MAX));
        // the JXADC pins: analog
        let res = m.bits.iter().find(|b| b.port == "vauxp3").map(|b| b.res.clone()).unwrap();
        assert!(st.sim.pmod_click(&m, &res, "xadc_demo").contains("analog, an input of the XADC"));
        assert!(strip_rows(&m, None).iter().any(|r| r.res == res && r.dir == "analog"));
        assert!(st.sim.set_gen_text(&m, &format!("{res}=1us,50%@0")).unwrap_err().contains("an analog input of the XADC"));
        // the DRP list
        use crate::ui_sensors::{xadc_log_lines, xadc_units};
        assert_eq!((xadc_units(0x00, 0x9773, false).unwrap(), xadc_units(0x01, 0x5555, false).unwrap()), ("25.0 °C".to_string(), "1.000 V".to_string()));
        assert_eq!((xadc_units(0x13, 0x8000, false).unwrap(), xadc_units(0x13, 0x8000, true).unwrap()), ("0.500 V".to_string(), "-0.500 V".to_string()));
        let log = "0\tinit 40h 0013h 41h 310fh 42h 0400h 4ch 0000h 4dh 0000h\n1000000\tdrp rd 13h 8000h\n2000000\tdrp wr 40h 0413h\n3000000\tdrp rd 13h 8000h\n4000000\twarn a write\n5000000\tdrp rd 00h 9773h\n";
        let l = xadc_log_lines(log, 4_000, 200);
        assert_eq!(l.len(), 4, "{l:?}");
        assert!(l[0].contains("warning: a write") && l[1].contains("rd 13h VAUX3") && l[1].ends_with("8000h  -0.500 V (bipolar)") && l[3].ends_with("8000h  0.500 V"), "{l:?}");
        assert!(l[2].contains("wr 40h Config 0"), "{l:?}");
        assert_eq!(xadc_log_lines(log, 10_000, 2).len(), 2);
        assert!(xadc_log_lines(log, 10_000, 1)[0].ends_with("9773h  25.0 °C") && xadc_units(0x00, 0, false).unwrap() == "no result yet");
        // a live run: the file grows, cut mid-line; read in steps, the rows are those of the whole log (report 69 section 5)
        let f = std::env::temp_dir().join(format!("similera-xadc-rows-{}.log", std::process::id()));
        let mut x = crate::ui_sensors::XadcRows::default();
        for n in (0..log.len()).step_by(7).chain([log.len()]) { similera_core::fsx::write(&f, &log[..n]).unwrap(); x.update_from(&f); }
        assert_eq!(x.lines_at(10_000, 200), xadc_log_lines(log, 10_000, 200));
        assert_eq!(x.lines_at(4_000, 2), xadc_log_lines(log, 4_000, 2));
        let _ = similera_core::fsx::remove_file(&f);
    }

    /// Report 66 acceptance 10 (needs SIMILERA_BUNDLE): a run of `xadc-demo` (MODE 1, VAUX3 at 0.5 V) from the pane; the DRP list up to the
    /// cursor shows VAUX3's reads in volts; a live run takes a slider move at the live end (the reads change to C000h).
    #[test]
    fn a_run_from_the_pane_shows_the_drp_list_and_a_live_slider_move() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = scratch_copy("xadc-demo", "panexadc");
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj).unwrap();
        for c in ["run=200us", "param=MODE=1", "xadc=vaux3:0.5@0"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        let file = similera_core::fsx::read_to_string(work.join("build").join(similera_core::xprims::XADC_LOG_BOARD)).unwrap();
        st.sim.cursor_ns = 100_000;
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let shown = st.sim.xadc_lines(100_000, 200);
        let want = file.lines().filter(|l| l.split('\t').next().unwrap().parse::<u64>().unwrap() <= 100_000_000 && !l.contains("\tinit ")).count();
        assert!(want > 10 && shown.len() == want, "{} shown, {want} in the file", shown.len());
        assert!(shown.iter().any(|l| l.contains("rd 13h VAUX3") && l.ends_with("8000h  0.500 V")), "{shown:?}");
        let time = shown[0].trim().split(" us ").next().unwrap();
        assert!(has_text(&s, time).is_some(), "the newest line is drawn: {:?}", shown[0]);
        // a live run: move VAUX3 at the live end
        assert!(st.sim.test_cmd("live", Some(&m)));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        let mut moved = None;
        while t0.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
            if moved.is_none() && st.sim.shown_live && end > 50_000 { let t = st.sim.input_time(); st.sim.status = st.sim.set_xadc(t, 3, boardsim::Wave::dc(0.75)); moved = Some(t); }
            // the model flushes its log every 256 lines: run on until the reads after the move are in the file
            if moved.is_some() && similera_core::fsx::read_to_string(work.join("build").join(similera_core::xprims::XADC_LOG_BOARD)).map_or(false, |l| l.contains("drp rd 13h c000h")) { break; }
        }
        assert!(st.sim.live() && moved.is_some(), "still running, the slider moved: {:?}", st.sim.status);
        st.sim.stop();
        while st.sim.running() && t0.elapsed().as_secs() < 90 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        let log = similera_core::fsx::read_to_string(work.join("build").join(similera_core::xprims::XADC_LOG_BOARD)).unwrap();
        let first = log.lines().find(|l| l.ends_with("drp rd 13h c000h")).map(|l| l.split('\t').next().unwrap().parse::<u64>().unwrap() / 1000);
        assert!(log.contains("drp rd 13h 8000h") && first.map_or(false, |f| f >= moved.unwrap()), "the live run reads 0.5 V, then 0.75 V after the move at {moved:?} (first at {first:?})");
        println!("live: moved at {moved:?} ns, first C000h read at {first:?} ns");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// Report 67 acceptance (no run): the Quad-SPI flash section is shown for `qspi-demo` and not for `led4`; the hooks set the source, the
    /// chip, the timing and the registers for Reset; Reset flash makes the project's flash state; another chip than the state's is flagged.
    #[test]
    fn the_qspi_section_is_shown_for_qspi_demo_and_records_the_settings() {
        use boardsim::qspi::{Chip, FlashSrc, Timing};
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut led = led4();
        let mut s = vec![];
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut led, vec![]); }
        assert!(has_text(&s, "Quad-SPI flash").is_none());
        let work = scratch_copy("qspi-demo", "qspisect");
        let mut proj = Project::load(&work).unwrap();
        let mut st = State::default();
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        for l in ["Quad-SPI flash", "S25FL128S", "S25FL127S", "Scaled times", "Reset flash", "Simulate to see the flash as at the cursor."] { assert!(has_text(&s, l).is_some(), "{l}"); }
        let m = st.map_of(&proj).unwrap();
        assert!(st.sim.qspi_save(&work.join("x.bin"), false).contains("no simulation run has used the Quad-SPI flash yet"));
        for c in ["flash=files", "flashfile=0x400000=pattern.bin", "flashchip=fl127s", "flashtiming=datasheet", "flashsr1=00", "flashcr1=02", "flashaddr=400000"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        let cfg = st.sim.timeline.qspi.clone().unwrap();
        assert!(matches!(&cfg.src, FlashSrc::Files(f) if f.len() == 1 && f[0].0 == 0x400000) && cfg.chip == Chip::Fl127s && cfg.timing == Timing::Datasheet && (cfg.sr1, cfg.cr1) == (0, 2), "{cfg:?}");
        st.sim.test_cmd("flashfile=0x0=missing.bin", Some(&m));
        assert!(st.sim.status.starts_with("file not found"), "{}", st.sim.status);
        st.sim.test_cmd("flashreset", Some(&m));
        assert!(st.sim.status.starts_with("Reset flash: the project's flash state is the files"), "{}", st.sim.status);
        let r = boardsim::qspi::state_regs(&work).unwrap();
        assert!(r.chip == Chip::Fl127s && r.cr1 == 2, "{r:?}");
        let img = similera_core::fsx::read(work.join("board-state").join("qspi.bin")).unwrap();
        assert!(img.len() == boardsim::qspi::SIZE && img[0x400000..0x400010] == (0u8..16).collect::<Vec<_>>()[..] && img[0x400010] == 0xFF);
        // another chip than the state's: the section says so
        st.sim.test_cmd("flashchip=fl128s", Some(&m));
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "belongs to the S25FL127S").is_some(), "the chip warning");
        // the hex view's lines
        let l = crate::ui_sensors::hex_lines(0x400000, &[0x41, 0x42, 0x00, 0xFF]);
        assert_eq!(l, vec!["400000  41 42 00 FF  AB..".to_string()]);
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// Report 67 acceptance (needs SIMILERA_BUNDLE): a run of `qspi-demo` (MODE 2: a page program at 400100h) from the pane with the source
    /// `pattern.bin` at 400000h; the flash as at the cursor: FFh before the program ends, A5h after; the log up to the cursor; Save flash image
    /// at the cursor; the project's flash state keeps the program after the run.
    #[test]
    fn a_run_from_the_pane_shows_the_flash_at_the_cursor() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = scratch_copy("qspi-demo", "paneqspi");
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj).unwrap();
        for c in ["run=200us", "param=MODE=2", "flash=files", "flashfile=0x400000=pattern.bin", "flashaddr=400100"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        let log = st.sim.qspi_log_text().unwrap().to_string();
        let at = |ev: &str| log.lines().find(|l| l.split_once('\t').map_or(false, |x| x.1.starts_with(ev))).map(|l| l.split('\t').next().unwrap().parse::<u64>().unwrap() / 1000).unwrap_or_else(|| panic!("{ev} in\n{log}"));
        let (pp, done) = (at("cmd 02h 400100h pp"), at("done pp 400100h"));
        assert!(pp < done, "{pp} {done}");
        // before the program (its journal record is timed at its start, CS# high after the page): erased; after: A5h; the pattern at
        // 400000h from the source
        st.sim.cursor_ns = pp - 1;
        let (v, _) = st.sim.qspi_at_cursor().unwrap();
        assert!(v[..16].iter().all(|x| *x == 0xFF), "{v:?}");
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "400100  FF FF").is_some() && has_text(&s, "WEL 1").is_some(), "the view before the end of the program");
        st.sim.cursor_ns = done;
        let (v, regs) = st.sim.qspi_at_cursor().unwrap();
        assert!(v[..16].iter().all(|x| *x == 0xA5) && v[16] == 0xFF && regs.map_or(false, |r| r.0 & 3 == 0), "{v:?} {regs:?}");
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "400100  A5 A5").is_some(), "the view after the program");
        let shown = crate::ui_sensors::sd_log_lines(st.sim.qspi_log_text().unwrap(), done);
        assert!(shown.iter().any(|l| l.contains("done pp 400100h")), "{shown:?}");
        st.sim.test_cmd("flashaddr=400000", Some(&m));
        assert_eq!(st.sim.qspi_at_cursor().unwrap().0[..16], (0u8..16).collect::<Vec<_>>()[..]);
        // Save flash image at the cursor (before the program: erased at 400100h)
        st.sim.cursor_ns = pp - 1;
        let out = work.join("at-pp.bin");
        st.sim.test_cmd(&format!("flashsave={}", out.display()), Some(&m));
        assert!(st.sim.status.starts_with("Saved the flash image"), "{}", st.sim.status);
        let img = similera_core::fsx::read(&out).unwrap();
        assert!(img.len() == boardsim::qspi::SIZE && img[0x400100] == 0xFF && img[0x400000..0x400010] == (0u8..16).collect::<Vec<_>>()[..]);
        // the project's state keeps the program
        let state = similera_core::fsx::read(work.join("board-state").join("qspi.bin")).unwrap();
        assert!(state[0x400100..0x400110].iter().all(|x| *x == 0xA5));
        // a live run (after Reset flash: 400100h erased again) shows the program's bytes at the live end while it runs
        st.sim.test_cmd("flashreset", Some(&m));
        st.sim.test_cmd("flashaddr=400100", Some(&m));
        assert!(st.sim.test_cmd("live", Some(&m)));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        let mut seen = None;
        while t0.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
            if st.sim.shown_live && end > 20_000 {
                st.sim.cursor_ns = end;
                if let Some((v, _)) = st.sim.qspi_at_cursor() { if v[..16].iter().all(|x| *x == 0xA5) { seen = Some(end); break; } }
            }
        }
        assert!(st.sim.live() && seen.is_some(), "the live run shows A5h at 400100h: {:?}", st.sim.status);
        st.sim.stop();
        while st.sim.running() && t0.elapsed().as_secs() < 90 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        println!("pp at {pp} ns, done at {done} ns; live: A5h seen at the live end {seen:?} ns");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// Report 68 acceptance 11 (no run): the Ethernet section is shown for `eth-demo` and not for `led4`; the hooks set the settings and
    /// record frames from the PC; their errors; the frame list, hex and state texts.
    #[test]
    fn the_eth_section_is_shown_for_eth_demo_and_records_the_settings() {
        use boardsim::eth::{self, Partner, Timing};
        let ctx = egui::Context::default();
        let mut st = State::default();
        let mut led = led4();
        let mut s = vec![];
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut led, vec![]); }
        assert!(has_text(&s, "Ethernet").is_none());
        let work = scratch_copy("eth-demo", "ethsect");
        let mut proj = Project::load(&work).unwrap();
        let mut st = State::default();
        for _ in 0..3 { s = frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        for l in ["Ethernet", "Cable in", "Scaled times", "Replies", "Send", "Simulate to see the PHY's state.", "Simulate to see the frames."] { assert!(has_text(&s, l).is_some(), "{l}"); }
        let m = st.map_of(&proj).unwrap();
        assert!(st.sim.eth_save(&work.join("x.pcap")).contains("no simulation run has used the Ethernet PHY yet"));
        for c in ["ethpartner=10fd", "ethtiming=realistic", "ethpc=02:00:00:00:00:07,10.0.0.1", "ethboard=02:00:00:00:00:08,10.0.0.2", "ethreplies=off", "ethcable=1ms,out", "ethsend=200us,arp", "ethsend=300us,ping,2,50us", "ethsel=1"] {
            assert!(!st.sim.test_cmd(c, Some(&m)), "{c}");
        }
        let c = st.sim.timeline.eth.clone().unwrap();
        assert_eq!((c.partner, c.timing, c.pc_ip, c.board_ip, c.replies, c.cable_at(2_000_000), st.sim.eth_sel), (Partner::Fd10, Timing::Realistic, [10, 0, 0, 1], [10, 0, 0, 2], false, false, Some(1)));
        assert_eq!(c.frames.iter().map(|f| f.t_ns).collect::<Vec<_>>(), [200_000, 300_000, 350_000]);
        // the ARP request asks for the board's address from the PC's
        assert_eq!((&c.frames[0].bytes[28..32], &c.frames[0].bytes[38..42]), (&[10u8, 0, 0, 1][..], &[10u8, 0, 0, 2][..]));
        // a frame is never put before the last one queued (the RX file is read in order)
        st.sim.test_cmd("ethsend=100us,arp", Some(&m));
        assert!(st.sim.status.starts_with("Ethernet: 1 frame(s) from the PC at 350.000 us") || st.sim.status.contains("at 350"), "{}", st.sim.status);
        for (c, e) in [("ethsend=1us,foo", "unknown frame kind 'foo'"), ("ethpartner=1000fd", "expected 100fd"), ("ethpc=1:2,1.2.3.4", "bad MAC address"), ("ethsel=x", "a frame number")] {
            st.sim.test_cmd(c, Some(&m));
            assert!(st.sim.status.contains(e), "{c}: {}", st.sim.status);
        }
        s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        assert!(has_text(&s, "Realistic times: the link comes up 1.5 s after reset").is_some());
        // the texts of the list, the hex view and the state
        let f = eth::JFrame { t0: 5_000_000, t1: 10_000_000, dir: 1, flags: eth::F_RXER, bytes: c.frames[0].bytes.clone() };
        let l = crate::ui_sensors::eth_frame_lines(&[f.clone()], 5_000_000);
        assert!(l.len() == 1 && l[0].1.contains("PC -> board") && l[0].1.contains("ARP") && l[0].1.contains("64 B") && l[0].1.contains("[FCS right; RXER]"), "{l:?}");
        assert!(crate::ui_sensors::eth_frame_lines(&[f], 4_999_999).is_empty());
        assert_eq!(crate::ui_sensors::eth_hex_lines(&[0xFF; 18]), vec!["0000  FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF".to_string(), "0010  FF FF".to_string()]);
        let ps = eth::state_at(&eth::log_lines("0\tinit timing scaled partner 100fd\n10\treset low\n20\treset high mode 111 phyad 1\n30\tlink up 100fd\n40\tsmi rd 01h 01h 782dh\n"), 100_000_000);
        assert_eq!(crate::ui_sensors::eth_state_text(&ps), "Link up, 100fd; cable in, energy on, nINT high\nLD24 on, LD23 on\nRegisters (last read or written): 01h=782Dh");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }

    /// Report 68 acceptance 9 and 11 (needs SIMILERA_BUNDLE): a run of `eth-demo` (MODE 2: answers ARP and ping) from the pane; the frames up
    /// to the cursor, the decode of the selected one, the PHY's state and LEDs at the cursor, Save capture; then a live run where a ping sent
    /// from the panel reaches the design and its reply appears.
    #[test]
    fn the_bridge_carries_a_udp_datagram_from_a_pc_program_to_the_design_and_its_echo_back() {
        // report 73, acceptance 1 and 2: eth-demo MODE 3 echoes UDP sent to port 5000 (it swaps the ports and addresses); Icarus, then
        // Verilator (built first, as the Build button does)
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let port = 5000u16;
        if std::net::UdpSocket::bind((boardsim::bridge::ADDR, port)).is_err() { println!("skipped: 127.0.0.2:5000 is in use"); return; }
        for engine in ["icarus", "verilator"] {
            if engine == "verilator" && similera_core::vlt::find(&b).is_err() { println!("verilator: skipped (not found)"); continue; }
            let work = scratch_copy("eth-demo", &format!("panebridge-{engine}"));
            let mut proj = Project::load(&work).unwrap();
            let ctx = egui::Context::default();
            let mut st = State::default();
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let m = st.map_of(&proj).unwrap();
            for c in ["param=MODE=3", "ethbridge=on", &format!("ethbridgeports={port}"), &format!("engine={engine}")] { st.sim.test_cmd(c, Some(&m)); }
            let t0 = Instant::now();
            if engine == "verilator" {
                assert!(st.sim.test_cmd("build", Some(&m)));
                start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
                while st.sim.running() && t0.elapsed().as_secs() < 300 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
                assert!(st.sim.can_run(), "{engine}: built; {}", st.sim.status);
            }
            assert!(st.sim.test_cmd("live", Some(&m)));
            start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
            assert_eq!(proj.get(boardsim::bridge::PORTS_KEY), Some(port.to_string().as_str()), "the ports are saved in the project");
            assert_eq!(st.sim.eth_bridge.as_ref().map(|x| x.ports()), Some(vec![port]));
            let prog = std::net::UdpSocket::bind((boardsim::bridge::ADDR, 0)).unwrap();
            prog.set_nonblocking(true).unwrap();
            let t1 = Instant::now();
            let (mut sent, mut got) = (None, None);
            let mut buf = [0u8; 256];
            while t1.elapsed().as_secs() < 120 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                frame2(&ctx, &mut st, None, &mut proj, vec![]);
                let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
                if sent.is_none() && st.sim.shown_live && end > 140_000 { prog.send_to(b"SIMILERA", (boardsim::bridge::ADDR, port)).unwrap(); sent = Some((end, Instant::now())); }
                if let Ok((n, from)) = prog.recv_from(&mut buf) { got = Some((buf[..n].to_vec(), from.port(), sent.map(|s| s.1.elapsed().as_millis()))); break; }
            }
            let br = st.sim.eth_bridge.as_ref().map(|x| (x.n_in, x.n_out, x.notes.clone()));
            st.sim.stop();
            while st.sim.running() && t1.elapsed().as_secs() < 150 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
            println!("bridge {engine}: sent at the live end {:?} ns; reply {got:?} (data, from port, wall ms); bridge {br:?}", sent.map(|s| s.0));
            let (data, from, _) = got.unwrap_or_else(|| panic!("{engine}: the design's echo comes back to the program; {}", st.sim.status));
            assert_eq!((data.as_slice(), from), (&b"SIMILERA"[..], port));
            assert!(st.sim.eth_bridge.is_none(), "the bridge closes when the run ends");
            let fs = st.sim.eth_frames().cloned().unwrap_or_default();
            assert!(fs.iter().any(|f| f.dir == 1) && fs.iter().any(|f| f.dir == 0), "{engine}: both frames are in the journal");
            let _ = similera_core::fsx::remove_dir_all(&work);
        }
    }
    #[test]
    fn a_run_from_the_pane_shows_the_frames_and_a_live_ping_is_answered() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = std::path::PathBuf::from(b);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = scratch_copy("eth-demo", "paneeth");
        let mut proj = Project::load(&work).unwrap();
        let ctx = egui::Context::default();
        let mut st = State::default();
        frame2(&ctx, &mut st, None, &mut proj, vec![]);
        let m = st.map_of(&proj).unwrap();
        for c in ["run=400us", "param=MODE=2", "ethsend=200us,arp", "ethsend=250us,ping,3,50us"] { assert!(!st.sim.test_cmd(c, Some(&m)), "{c}"); }
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        assert!(st.sim.status.starts_with("Simulated"), "{} {:?}", st.sim.status, st.sim.log);
        assert_eq!(st.sim.eth_frames().map(|v| v.len()), Some(8));
        // before the link: LEDs off; after: LD24 and LD23 on
        st.sim.cursor_ns = 100_000;
        let s0 = st.sim.eth_state().unwrap();
        st.sim.cursor_ns = 150_000;
        let s1 = st.sim.eth_state().unwrap();
        assert!(!s0.ld24 && s1.ld24 && s1.ld23 && s1.link.as_deref() == Some("100fd"), "{s0:?} {s1:?}");
        // at 210 us: the ARP request and its answer
        st.sim.cursor_ns = 210_000;
        st.sim.test_cmd("ethsel=1", Some(&m));
        let s = frame2(&ctx, &mut st, None, &mut proj, vec![]);
        for l in ["Frames up to the cursor: 2", "operation 2 (reply)", "sender 02:00:00:00:00:0a 192.168.1.10", "Link up, 100fd"] { assert!(has_text(&s, l).is_some(), "{l}"); }
        st.sim.cursor_ns = 400_000;
        let out = work.join("cap.pcap");
        st.sim.test_cmd(&format!("ethsave={}", out.display()), Some(&m));
        assert!(st.sim.status.starts_with("Saved 8 frame(s)"), "{}", st.sim.status);
        assert_eq!(boardsim::eth::read_pcap(&out).unwrap().0.len(), 8);
        // live: a ping from the panel after the link is up is answered
        st.sim.timeline.eth = None;
        assert!(st.sim.test_cmd("live", Some(&m)));
        start_run(&mut st, &ctx, &mut proj, Tools::from_bundle(&b)).unwrap();
        let t0 = Instant::now();
        let (mut sent, mut answered) = (None, None);
        while t0.elapsed().as_secs() < 90 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame2(&ctx, &mut st, None, &mut proj, vec![]);
            let end = st.sim.replay.as_ref().map_or(0, |r| r.end_ns);
            if sent.is_none() && st.sim.shown_live && end > 140_000 { st.sim.test_cmd("ethsend=@,ping", Some(&m)); sent = Some(end); assert!(st.sim.status.contains("1 frame(s) from the PC"), "{}", st.sim.status); }
            if let Some(ts) = sent {
                if let Some(f) = st.sim.eth_frames().and_then(|v| v.iter().find(|f| f.dir == 0 && f.bytes.len() > 34 && f.bytes[23] == 1 && f.bytes[34] == 0).cloned()) { answered = Some((ts, f.t0 / 1000)); break; }
            }
        }
        assert!(st.sim.live() && answered.is_some(), "the design answers the live ping: sent {sent:?}; {}", st.sim.status);
        st.sim.stop();
        while st.sim.running() && t0.elapsed().as_secs() < 120 { std::thread::sleep(std::time::Duration::from_millis(100)); frame2(&ctx, &mut st, None, &mut proj, vec![]); }
        println!("live: ping sent at the live end {sent:?} ns, answered {answered:?}");
        let _ = similera_core::fsx::remove_dir_all(&work);
    }
}
