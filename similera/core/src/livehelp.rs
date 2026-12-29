// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The help topic "Live board runs and their speed" (Help menu, both editions). The part on SimileraWeb (the fast engine of reports 82
//! and 83) is about SIMILERA Web, so it is shown there only.
use crate::drivers::HelpSection;

pub const LIVE_HELP_TITLE: &str = "Live board runs and their speed";

/// The topic, in the order shown; `web`: in the browser edition.
pub fn live_help(web: bool) -> Vec<HelpSection> {
    let mut v = vec![HelpSection { heading: "What a live run is", body: "In Board Simulation, Live runs your design until you press Stop. While it runs, click the switches and buttons of the board picture: the running design takes them, and the LEDs and the display follow. Simulate runs a fixed time instead (Run for).\n\
The text beside Stop shows how much board time is simulated in one second. A real board does 1 s per second; a simulation is usually much slower.".into() }];
    if !web {
        v.push(HelpSection { heading: "If a live run is slow", body: "- Give the design a smaller divider for simulation. A top-level parameter can be changed in the run settings without editing the source.\n\
- Choose Verilator in place of Icarus. It builds the design first and then runs faster.\n\
- Live options: fewer refreshes a second leave more of the PC to the simulation.".into() });
        return v;
    }
    v.push(HelpSection { heading: "Two simulators: Icarus and SimileraWeb", body: "Choose the simulator at the start of the row above the board, or in the ribbon's Board Sim tab. Icarus is Icarus Verilog, the usual one. SimileraWeb is a second, much faster simulator for live runs. It is loaded in the background after SIMILERA Web has started; until then it is grey, with a line under its name that shows how much has arrived. Many lab designs then run at or near the board's speed; the speed depends on the design and on your computer.\n\
Beside Stop you see which one runs your design: \"SimileraWeb\", or \"Icarus (SimileraWeb not used)\". Point at the text to read the reason.\n\
Simulate and testbenches always use Icarus Verilog. Verilator is in SIMILERA Lab only.".into() });
    v.push(HelpSection { heading: "Which designs SimileraWeb runs", body: "Before each run your design is checked, and SimileraWeb is used only for the kinds of design it was compared with Icarus Verilog for. Every other design runs in Icarus as before, so you lose nothing by leaving SimileraWeb chosen. Usual reasons for Icarus:\n\
- an unknown value (x) can appear while the design runs, for example a memory address or a bit select that can be out of range, or a division by a value that can be 0\n\
- the design uses a # delay, an inout port, or a board part such as a sensor or the SD card\n\
- a clocked block uses = where <= belongs, or a combinational block reads a signal before it is set\n\
- a signal is held with Force\n\
- the design does not use the board clock".into() });
    v.push(HelpSection { heading: "Good to know", body: "- The run is never faster than the real board, so a design that blinks once a second blinks once a second.\n\
- A design that changes its outputs all the time (a very fast display scan, PWM) runs slower, because every change is recorded. Such a run can reach the size limit of the waveform file after a few minutes and then stops with message SIM-004. Press Live to start again.\n\
- A simulation is not a test on the board. Timing, contact bounce and the wiring are checked on the board only.\n\
- If a live run looks wrong, choose Icarus and run it again. If the two differ, please report it with your project.".into() });
    v.push(HelpSection { heading: "What it is made from", body: "SimileraWeb uses Celox (https://github.com/celox-sim/celox, MIT or Apache-2.0), changed for SIMILERA. The licences of all its packages and the source of those under the Mozilla Public License 2.0 are delivered with SIMILERA Web, in the folder flow/fast.".into() });
    v
}

/// The whole topic as plain text.
pub fn live_help_text(web: bool) -> String {
    let mut s = format!("{LIVE_HELP_TITLE}\n\n");
    for sec in live_help(web) { s.push_str(sec.heading); s.push('\n'); s.push_str(&sec.body); s.push_str("\n\n"); }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browser edition explains the trial switch, its limits and the fallback; the desktop does not name a switch it does not have.
    #[test]
    fn the_fast_engine_is_explained_only_where_it_exists() {
        let w = live_help_text(true);
        for must in ["SimileraWeb", "in the background", "Icarus (SimileraWeb not used)", "unknown value (x)", "Force", "SIM-004", "Celox", "Mozilla Public License 2.0"] { assert!(w.contains(must), "missing `{must}`"); }
        let d = live_help_text(false);
        assert!(d.contains("Verilator") && !d.contains("SimileraWeb") && !d.contains("Celox"));
        assert!(w.contains("Verilator is in SIMILERA Lab only"));
    }
}
