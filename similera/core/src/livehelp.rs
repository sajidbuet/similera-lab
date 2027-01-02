// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The help topic "Live board runs and their speed" (Help menu, both editions). Celox (reports 82 to 84) is in both
//! editions; the browser's has no Verilator and fewer board parts.
use crate::drivers::HelpSection;

pub const LIVE_HELP_TITLE: &str = "Live board runs and their speed";

/// The topic, in the order shown; `web`: in the browser edition.
pub fn live_help(web: bool) -> Vec<HelpSection> {
    let mut v = vec![HelpSection { heading: "What a live run is", body: "In Board Simulation, Live runs your design until you press Stop. While it runs, click the switches and buttons of the board picture: the running design takes them, and the LEDs and the display follow. Simulate runs a fixed time instead (Run for).\n\
The text beside Stop shows how much board time is simulated in one second. A real board does 1 s per second; a simulation is usually much slower.".into() }];
    if !web {
        v.push(HelpSection { heading: "If a live run is slow", body: "- Choose Celox in place of Icarus. Live then starts at once and is much faster for many lab designs.\n\
- Choose Verilator for a design that Celox does not run. It builds the design first and then runs faster than Icarus.\n\
- Give the design a smaller divider for simulation. A top-level parameter can be changed in the run settings without editing the source.\n\
- Live options: fewer refreshes a second leave more of the PC to the simulation.".into() });
    }
    let (count, load, others) = if web { ("Two simulators: Icarus and Celox", " It is loaded in the background after SIMILERA Web has started; until then it is grey, with a line under its name that shows how much has arrived.", "Simulate and testbenches always use Icarus Verilog. Verilator is in SIMILERA Lab only.") }
        else { ("Three simulators: Icarus, Celox and Verilator", "", "With Icarus or Celox chosen, Simulate uses Icarus Verilog. Verilator needs a build of some seconds after each change of the design; Celox and Icarus need none. Testbenches always use Icarus Verilog.") };
    v.push(HelpSection { heading: count, body: format!("Choose the simulator at the start of the row above the board, or in the ribbon's Board Sim tab. Icarus is Icarus Verilog, the usual one. Celox is a second, much faster open-source simulator, used here for live runs.{load} Many lab designs then run at or near the board's speed; the speed depends on the design and on your computer.\n\
Beside Stop you see which one runs your design: \"Celox\", or \"Icarus (Celox not used)\". Point at the text to read the reason.\n\
{others}") });
    v.push(HelpSection { heading: "Which designs Celox runs", body: "Before each run your design is checked, and Celox is used only for the kinds of design it was compared with Icarus Verilog for. Every other design runs in Icarus as before, so you lose nothing by leaving Celox chosen. Usual reasons for Icarus:\n\
- an unknown value (x) can appear while the design runs, for example a memory address or a bit select that can be out of range, or a division by a value that can be 0\n\
- the design uses a # delay or an inout port\n\
- a clocked block uses = where <= belongs, or a combinational block reads a signal before it is set\n\
- a signal is held with Force\n\
- the design does not use the board clock\n\n\
".to_string() + if web { "The browser simulates the LEDs, the RGB LEDs, the seven-segment display, the buttons, the switches, the serial lines and the VGA picture. Other parts, such as sensors, audio and the SD card, are left out in both simulators, and a message names them." }
        else { "Celox simulates the LEDs, the RGB LEDs, the seven-segment display, the buttons, the switches, the serial lines and the VGA picture. A design that uses another part, such as a sensor, audio or the SD card, runs in Icarus; Verilator runs it too." } });
    v.push(HelpSection { heading: "Good to know", body: "- The run is never faster than the real board, so a design that blinks once a second blinks once a second.\n\
- A design that changes its outputs all the time (a very fast display scan, PWM) runs slower, because every change is recorded. {limit}\n\
- A simulation is not a test on the board. Timing, contact bounce and the wiring are checked on the board only.\n\
- If a live run looks wrong, choose Icarus and run it again. If the two differ, please report it with your project.".replace("{limit}", if web { "Such a run can reach the size limit of the waveform file after a few minutes and then stops with message SIM-004. Press Live to start again." }
        else { "When the waveform file of such a run reaches its size limit, Celox starts the file again and the run goes on; the part before is gone. With Icarus and Verilator the run stops with message SIM-004." }) });
    v.push(HelpSection { heading: "Who made it", body: "Celox is an open-source simulator by the Celox project (https://github.com/celox-sim/celox, MIT or Apache-2.0). SIMILERA uses a slightly changed copy of its version 0.19.0 and adds the check of the design, the loop that drives the clock, and the board: switches, LEDs, serial lines and VGA picture. If a live run looks wrong, please report it to SIMILERA first. The licences of all its packages and the source of those under the Mozilla Public License 2.0 are delivered with SIMILERA".to_string() + if web { " Web, in the folder flow/fast." } else { ", in the folder celox of its tools." } });
    v
}

pub const BREADBOARD_HELP_TITLE: &str = "The virtual breadboard";

/// The help topic of the Breadboard tab, the same in both editions.
pub fn breadboard_help() -> Vec<HelpSection> {
    let s = |heading, body: &str| HelpSection { heading, body: body.to_string() };
    vec![
        s("What it is for", "Draw the circuit you are going to build on the desk: a breadboard, parts and coloured wires. SIMILERA checks the wiring and shows what the circuit does. There are two ways to use it:\n\
- With 74-series chips and a 5 V supply. No FPGA board is needed.\n\
- Beside your board (Tang Nano or Nexys A7): the parts are joined to the pins of your design. In Board Simulation, click Show breadboard."),
        s("Drawing", "- Choose a part in the Parts list and click on the breadboard. Click again for another one; Esc ends.\n\
- For a wire, choose a colour and drag from hole to hole. A click on both holes does the same.\n\
- Drag a part to move it. Drag the end of a wire or the leg of a selected LED or resistor to another hole. R turns an LED round.\n\
- Right-click a part for its name, its value or its colour, and a wire for its colour. Ctrl or Shift and a click select several.\n\
- Delete removes what is selected, Ctrl+Z brings it back. Every change is saved at once in breadboard.json in the project folder.\n\
- Turn the wheel to zoom, and drag an empty place to move the drawing."),
        s("How a breadboard is joined inside", "The five holes a to e of a column are one piece of metal, and so are f to j. The long rows beside + and - are the rails; the upper and the lower ones are not joined to each other. Point at a hole or a wire: everything joined to it lights up."),
        s("Checks", "The Checks page names what to correct before you build the real circuit, for example a short circuit, an LED without a resistor or a chip without supply. Click a finding to see its place, and Why? for the reason and what to do."),
        s("Chips and the same circuit in Verilog", "Without an FPGA board the circuit follows each click on a switch. The Truth table page shows the LEDs for every position of the switches. Give the switches and LEDs the names of the ports of your Verilog module (right-click, Name) and press Compare with the Verilog: rows that differ are marked. The example Full adder on a breadboard shows it."),
        s("Beside your board", "Drag wires from the pins of the board: the pin rows of a Tang Nano, or the Pmod connectors JA to JD of the Nexys A7 (pins 5 and 11 are GND, 6 and 12 are 3.3 V; JXADC is for analog signals and is not used here). On the Pins page, choose the port for each wired pin or accept the proposal; SIMILERA writes the project's pin file. Simulate and Live run your design together with the parts: click the buttons on the breadboard and watch the LEDs. A slow counter needs Speed up (in the simulation settings), or nothing changes in the first milliseconds. The example 3 LEDs on a breadboard shows it."),
        s("What it does not do", "It works with the levels 0 and 1 only. Currents, voltages, heat and the delay of the chips are not calculated, and no wiring from here was checked on a board for you. Look over the real wiring before you switch on the supply."),
    ]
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

    /// The names of the tab's pages and of the examples in the help are the ones of the program.
    #[test]
    fn the_breadboard_help_names_what_exists() {
        let t: String = breadboard_help().iter().map(|s| format!("{}\n{}\n", s.heading, s.body)).collect();
        for ex in ["fulladder", "count3"] { let e = crate::newproject::example(ex).unwrap(); let name = e.title.split(':').next().unwrap(); assert!(t.contains(name), "{name}"); }
        for must in ["Parts list", "Checks page", "Truth table page", "Pins page", "Compare with the Verilog", crate::breadboard::FILE, "Speed up"] { assert!(t.contains(must), "{must}"); }
    }

    /// Both editions explain Celox, its limits and the fallback; each names the other simulators it has.
    #[test]
    fn celox_is_explained_in_both_editions() {
        let w = live_help_text(true);
        for must in ["Celox", "in the background", "Icarus (Celox not used)", "unknown value (x)", "Force", "SIM-004", "Celox", "Mozilla Public License 2.0"] { assert!(w.contains(must), "missing `{must}`"); }
        let d = live_help_text(false);
        for must in ["Three simulators", "Icarus (Celox not used)", "unknown value (x)", "runs in Icarus; Verilator runs it too", "folder celox", "Mozilla Public License 2.0"] { assert!(d.contains(must), "missing `{must}`"); }
        assert!(d.contains("starts the file again") && !d.contains("{limit}") && !w.contains("{limit}"));
        assert!(!d.contains("flow/fast") && !d.contains("in the background") && !w.contains("{load}") && !d.contains("{others}"));
        assert!(w.contains("Verilator is in SIMILERA Lab only"));
    }
}
