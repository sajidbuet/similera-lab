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
            Need::Bit => "fpga-as (and Yosys and nextpnr before it)",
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

/// The explanation: the tooltip line of a disabled action and the text of its WEB-001 message.
pub fn text(n: Need) -> String { format!("{} is not available in SIMILERA Web: it needs {}, part of the desktop SIMILERA. {TAKE_IT}", n.what(), n.tool()) }

/// A tooltip: the action's own tip with the explanation after it.
pub fn tip(own: &str, n: Need) -> String { if own.is_empty() { text(n) } else { format!("{own}\n\n{}", text(n)) } }

/// The WEB-001 message for a click on the action (`t`: the time stamp).
pub fn msg(n: Need, t: &str) -> Msg { messages::from_code(CODE, "web", text(n), t) }

// ------------------------------------------------------------------------------------------------- board simulation (author 2026-12-23)
/// The message code of the line that names the parts the browser's board simulation leaves out (`boardsim::left_out_text`).
pub const BOARD_CODE: &str = "WEB-002";

/// The board simulation's map: in the browser only the LEDs, the seven-segment display, the buttons and the slide switches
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
    }

    /// A Live click in a page that is not cross-origin isolated gives WEB-003 with the browser's reason; on the desktop Live is never blocked.
    #[test]
    fn live_without_shared_memory_explains_itself_with_web_003() {
        let m = live_msg("the page is not cross-origin isolated", "12:00:00");
        assert_eq!((m.id.as_str(), m.key.as_str()), ("WEB-003", "live-not-in-this-page"));
        assert!(m.text.contains("not cross-origin isolated") && m.text.contains("Simulate") && m.text.contains("Archive Project"), "{}", m.text);
        assert_eq!(live_blocked(), None);
    }

    /// The browser's board drawing hides the parts it does not simulate (RGB LEDs, VGA, Pmod, sensors) and keeps the LEDs, the digits, the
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
        for r in ["led0", "led15", "sw0", "sw15", "btnc", "btnu", "cpu_resetn", "an0", "ca"] { assert!(shown(&h, r), "{r} shown"); }
        for r in ["led16_r", "led17_g", "ja1"] { assert!(!shown(&h, r), "{r} hidden"); }
        assert!(h.shapes.iter().filter(|s| s.res.is_empty()).all(|s| !s.is_hidden() || l.shapes.iter().any(|o| o.is_hidden() && o.x == s.x && o.y == s.y)), "decoration stays");
    }
}
