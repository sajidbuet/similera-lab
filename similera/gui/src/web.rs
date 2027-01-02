// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web (report 78, EW-4): what the browser build does with an action that needs a desktop program. Every such action shows the same
//! explanation: in its tooltip (`tip`) and, when clicked, as the message WEB-001 in Messages (`msg`), naming the desktop SIMILERA and the way
//! to take the project there (a zip from File > Archive Project, or the Vivado export). The inventory is in
//! `docs/research/measurements/web-plan/ew4-actions.md`. On the desktop `WEB` is false and nothing here is used.

use eframe::egui;
use similera_core::messages::{self, Msg};

/// True in the browser build (wasm32), false on the desktop.
pub const WEB: bool = cfg!(target_arch = "wasm32");

/// The message code of an action the browser version does not have (`core/src/messages.rs` CODE_ROWS, `core/explanations.md`).
pub const CODE: &str = "WEB-001";

/// How the project reaches the desktop SIMILERA (one place, so the wording follows the File menu).
pub const TAKE_IT: &str = "Save the project as a zip (File > Archive Project...) and open it in the desktop SIMILERA, or use File > Export Project for Vivado.";

/// Below this width (points) the window is laid out for viewing (phones, W-6): the side panes start folded.
pub const NARROW_W: f32 = 700.0;

/// An action of the desktop version that needs a program a browser does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need { Synth, Impl, Bit, Lint, Schematic, SimNet, BoardSim, Program, Device, Cause, CheckEnv, LineCov, CheckLab }

impl Need {
    /// The action, as the menus name it.
    pub fn what(self) -> &'static str {
        match self {
            Need::Synth => "Run Synthesis", Need::Impl => "Run Implementation", Need::Bit => "Generate Bitstream", Need::Lint => "Check Design (Lint)",
            Need::Schematic => "Show Schematic", Need::SimNet => "Simulate Mapped Netlist", Need::BoardSim => "The Verilator Build of the board simulation",
            Need::Program => "Detect Board and Program Device", Need::Device => "Device View", Need::Cause => "Why this value? (Cause)",
            Need::CheckEnv => "Check Environment", Need::LineCov => "Line coverage", Need::CheckLab => "Check Lab",
        }
    }
    /// The desktop program it needs.
    pub fn tool(self) -> &'static str {
        match self {
            Need::Synth | Need::Lint | Need::Schematic | Need::Cause => "Yosys",
            Need::Impl | Need::Device => "nextpnr",
            Need::Bit => "the bitstream writer of the chip (and Yosys and nextpnr before it)",
            Need::SimNet => "Yosys and Icarus Verilog on the desktop",
            Need::BoardSim => "Verilator and a C++ compiler (the browser simulates the board with Icarus Verilog)",
            Need::Program => "the USB loader and a board on a USB port",
            Need::CheckEnv => "the desktop tool bundle, which is what it checks",
            Need::LineCov => "Verilator and a C++ compiler",
            // the practice run calls the simulator from the page; the browser runs Icarus Verilog only in the simulation worker (ew9)
            Need::CheckLab => "Icarus Verilog run on your saved files outside the simulation worker (the browser runs Icarus only for Run Simulation and the board simulation)",
        }
    }
}

/// The simulator Celox of Board Simulation, for live runs (reports 82 to 84; on the desktop since phase 9h).
pub const CELOX: &str = "Celox";
const CELOX_TIP: &str = "Celox, with SIMILERA's live board loop: fast live runs, for the kinds of design it was compared with Icarus Verilog for; many lab designs then run at or near the board's speed. Every other design runs in Icarus, and the reason is shown beside Stop. Simulate always uses Icarus. More: Help > Help Topics > Live board runs and their speed.";
pub const VERILATOR_TIP: &str = "Verilator is not available in SIMILERA Web: it compiles the design into a Windows program, which the browser cannot do. It is in SIMILERA Lab.";

/// Celox's button: can it be chosen, the part that has been loaded (0 to 1, while it is loading) and its tip. It loads in the background
/// after the window has started. Its name stays the same meanwhile, so that the buttons after it do not move.
pub struct CeloxButton { pub ready: bool, pub loading: Option<f32>, pub tip: String }
/// `here`: the desktop's program is installed (not used in the browser).
pub fn celox(here: bool) -> CeloxButton {
    #[cfg(target_arch = "wasm32")]
    { let _ = here; use similera_core::webclient::{fast_load, FastLoad}; return match fast_load() { FastLoad::Ready => celox_of(None, None), FastLoad::Loading(n) => celox_of(Some(n), None), FastLoad::Absent => celox_of(None, Some("this copy of SIMILERA Web was built without it")), FastLoad::Failed(e) => celox_of(None, Some(&format!("it could not be loaded ({e}); reload the page to try again"))) }; }
    #[cfg(not(target_arch = "wasm32"))]
    celox_of(None, (!here).then_some("its program (similera-celox.exe) is not in this installation"))
}
fn celox_of(loading: Option<u8>, missing: Option<&str>) -> CeloxButton {
    match (loading, missing) {
        (Some(n), _) => CeloxButton { ready: false, loading: Some(n as f32 / 100.0), tip: format!("{CELOX} is being loaded in the background ({n} %); you can work meanwhile. Icarus is ready.") },
        (_, Some(why)) => CeloxButton { ready: false, loading: None, tip: format!("{CELOX} is not available: {why}.") },
        _ => CeloxButton { ready: true, loading: None, tip: CELOX_TIP.into() },
    }
}

/// What is shown beside Stop while a live run goes: whether the fast engine runs the design (`None`: the switch is off).
pub fn fast_note(on: bool) -> Option<(String, String)> {
    #[cfg(target_arch = "wasm32")]
    if on { return fast_text(match similera_core::webclient::fast_state() { similera_core::webclient::FastState::None => None, similera_core::webclient::FastState::On => Some(None), similera_core::webclient::FastState::Off(why) => Some(Some(why)) }); }
    #[cfg(not(target_arch = "wasm32"))]
    if on { use similera_core::celox::State; return fast_text(match similera_core::celox::state() { State::None | State::Asked(_) => None, State::On => Some(None), State::Off(why) => Some(Some(why)) }); }
    None
}
/// The text of `fast_note`: `Some(None)` in the fast engine, `Some(Some(reason))` in Icarus, `None` not known yet.
fn fast_text(state: Option<Option<String>>) -> Option<(String, String)> {
    Some(match state? {
        None => (CELOX.into(), "Celox runs this live run.".into()),
        Some(why) => (format!("Icarus ({CELOX} not used)"), format!("{CELOX} does not run this design, so Icarus Verilog does, at its usual speed. Reason: {why}.")),
    })
}

/// The explanation: the tooltip line of a disabled action and the text of its WEB-001 message.
pub fn text(n: Need) -> String { format!("{} is not available in SIMILERA Web: it needs {}, part of the desktop SIMILERA. {TAKE_IT}", n.what(), n.tool()) }

/// A tooltip: the action's own tip with the explanation after it.
pub fn tip(own: &str, n: Need) -> String { if own.is_empty() { text(n) } else { format!("{own}\n\n{}", text(n)) } }

/// The WEB-001 message for a click on the action (`t`: the time stamp).
pub fn msg(n: Need, t: &str) -> Msg { messages::from_code(CODE, "web", text(n), t) }

// ------------------------------------------------------------------------------------------------- board simulation (author 2026-12-23)
/// The message code of the line that names the parts the browser's board simulation leaves out (`boardsim::left_out_text`).
pub const BOARD_CODE: &str = "WEB-002";

/// The board simulation's map: in the browser only the LEDs, the RGB LEDs, the seven-segment display, the buttons and the slide switches
/// (`boardsim::basic`); unchanged on the desktop.
pub fn board_map(m: similera_core::boardsim::BoardMap, pack: &similera_core::board::BoardPack) -> similera_core::boardsim::BoardMap {
    if WEB { similera_core::boardsim::basic(&m, pack) } else { m }
}

/// The board drawing: in the browser the parts it does not simulate are not drawn (a shape whose resources are all outside
/// `boardsim::BASIC_GROUPS`; the board's outline, labels and the parts without a resource stay); unchanged on the desktop.
pub fn board_layout(mut l: similera_core::boardlayout::Layout, pack: &similera_core::board::BoardPack) -> similera_core::boardlayout::Layout {
    if WEB { hide_left_out(&mut l, pack); }
    l
}

/// `board_layout`'s work (tested on the desktop).
pub fn hide_left_out(l: &mut similera_core::boardlayout::Layout, pack: &similera_core::board::BoardPack) {
    let basic = |r: &str| pack.by_id(r).map_or(true, |x| similera_core::boardsim::BASIC_GROUPS.contains(&x.group.as_str()));
    for s in l.shapes.iter_mut().filter(|s| !s.res.is_empty() && !s.res.iter().any(|r| basic(r))) { s.kind = "hidden".into(); }
}

/// The WEB-002 message of a map with left-out parts (None: none left out, or the desktop).
pub fn left_out_msg(m: &similera_core::boardsim::BoardMap, t: &str) -> Option<Msg> {
    similera_core::boardsim::left_out_text(m).map(|x| messages::from_code(BOARD_CODE, "web", x, t))
}

// ------------------------------------------------------------------------------------------- live board simulation (report 78 section 12)
/// The message code of a Live click in a page that cannot run it (no SharedArrayBuffer: not cross-origin isolated).
pub const LIVE_CODE: &str = "WEB-003";

/// The WEB-003 text for the browser's reason `why`.
pub fn live_text(why: &str) -> String {
    format!("Live board simulation cannot run in this page: {why}. Simulate (a run of fixed length) works here; the desktop SIMILERA runs Live without this need. {TAKE_IT}")
}

/// Why Live cannot start in this page (None: it can, or the desktop): the browser's reason (`core::webclient::live_support`).
pub fn live_blocked() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    { return similera_core::webclient::live_support().err(); }
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// The WEB-003 message for a Live click with the reason `why` (`t`: the time stamp).
pub fn live_msg(why: &str, t: &str) -> Msg { messages::from_code(LIVE_CODE, "web", live_text(why), t) }

/// The widest a dialog may be: the window's width less a margin in the browser (a phone is narrower than most dialogs), no limit on the desktop.
pub fn fit_w(ctx: &egui::Context) -> f32 { if WEB { (ctx.content_rect().width() - 16.0).max(200.0) } else { f32::INFINITY } }

/// Opens `url` in a new browser tab (SIMILERA Web); false on the desktop, where the caller opens it its own way.
pub fn open_tab(url: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    { return web_sys::window().map_or(false, |w| w.open_with_url_and_target(url, "_blank").is_ok()); }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = url; false }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every need names its action and a program, the text points at the desktop SIMILERA and the zip, and the message carries WEB-001.
    #[test]
    fn every_need_explains_itself_with_web_001() {
        use Need::*;
        for n in [Synth, Impl, Bit, Lint, Schematic, SimNet, BoardSim, Program, Device, Cause, CheckEnv, LineCov, CheckLab] {
            let t = text(n);
            assert!(t.starts_with(n.what()) && t.contains(n.tool()), "{t}");
            assert!(t.contains("desktop SIMILERA") && t.contains("Archive Project"), "{t}");
            let m = msg(n, "12:00:00");
            assert_eq!((m.id.as_str(), m.key.as_str()), ("WEB-001", "not-in-browser"));
            assert_eq!(m.text, t);
        }
        assert!(tip("Run Synthesis (F6)", Synth).starts_with("Run Synthesis (F6)\n\n"));
        assert!(!WEB, "the tests run on the desktop");
        // the fast engine's note: nothing on the desktop; in the browser the engine, or Icarus with the reason
        assert_eq!(fast_note(false), None);
        assert_eq!(fast_text(None), None);
        assert_eq!(fast_text(Some(None)).unwrap().0, "Celox");
        // its button: chosen only once it has arrived; the desktop has none
        assert!(!celox(false).ready && celox(false).loading.is_none() && celox(true).ready);
        let (l, r, f) = (celox_of(Some(42), None), celox_of(None, None), celox_of(None, Some("x")));
        assert!(!l.ready && l.loading == Some(0.42) && l.tip.contains("in the background (42 %)"));
        assert!(r.ready && r.loading.is_none() && !f.ready && f.loading.is_none() && f.tip.contains("not available: x."));
        assert!(fast_text(Some(Some("a latch".into()))).unwrap().1.contains("Reason: a latch."));
    }

    /// A Live click in a page that is not cross-origin isolated gives WEB-003 with the browser's reason; on the desktop Live is never blocked.
    #[test]
    fn live_without_shared_memory_explains_itself_with_web_003() {
        let m = live_msg("the page is not cross-origin isolated", "12:00:00");
        assert_eq!((m.id.as_str(), m.key.as_str()), ("WEB-003", "live-not-in-this-page"));
        assert!(m.text.contains("not cross-origin isolated") && m.text.contains("Simulate") && m.text.contains("Archive Project"), "{}", m.text);
        assert_eq!(live_blocked(), None);
    }

    /// The browser's board drawing hides the parts it does not simulate (Pmod, sensors) and keeps the LEDs, the RGB LEDs, the USB port, VGA, the digits, the
    /// buttons and the switches; on the desktop the map and the drawing are unchanged (author 2026-12-23).
    #[test]
    fn board_view_keeps_only_the_basic_parts_in_the_browser() {
        use similera_core::{board::BoardPack, boardlayout::Layout};
        let pack = BoardPack::builtin("nexys_a7_100").unwrap();
        let l = Layout::for_board(&pack).unwrap().unwrap();
        let shown = |l: &Layout, r: &str| l.shapes.iter().any(|s| !s.is_hidden() && s.res.iter().any(|x| x == r));
        assert!(shown(&l, "led16_r") && shown(&l, "led0"));
        let n = l.shapes.iter().filter(|s| !s.is_hidden()).count();
        assert_eq!(board_layout(l.clone(), &pack).shapes.iter().filter(|s| !s.is_hidden()).count(), n, "the desktop drawing is unchanged");
        let mut h = l.clone();
        hide_left_out(&mut h, &pack);
        for r in ["led0", "led15", "led16_r", "led17_g", "sw0", "sw15", "btnc", "btnu", "cpu_resetn", "an0", "ca"] { assert!(shown(&h, r), "{r} shown"); }
        for r in ["ja1", "jd10"] { assert!(!shown(&h, r), "{r} hidden"); }
        assert!(h.shapes.iter().filter(|s| s.res.is_empty()).all(|s| !s.is_hidden() || l.shapes.iter().any(|o| o.is_hidden() && o.x == s.x && o.y == s.y)), "decoration stays");
    }
}
