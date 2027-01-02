// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! Loader backend choice (DEC-103, DEC-105; Settings > Tools and paths > Loader backend): which program talks to the board's USB chip.
//! `Auto` (default) looks at what answers: a board whose JTAG interface is on FTDI's driver is reached through the D2XX loader, a board on a
//! libusb/WinUSB-type driver through openFPGALoader. Nothing here changes a driver: it only reads what each loader reports.
//!
//! `BackendLoader` is a `hw::Loader`, so `hw::detect`, `hw::program`, the guard and the run folder work unchanged. It decides once, on the
//! first call, and records the decision in the run folder (`commands.jsonl`, tool `backend`).
use crate::cmdlog::CmdRecord;
use crate::hw::{self, Loader, LoaderRun};
use crate::runlog::Run;
use crate::timeutil;
use std::time::Duration;

/// The status text shown wherever the D2XX loader is chosen, until the author's hardware test (`tests/hw/d2xx-loader.md`) has passed.
/// One constant: delete the text here (set it to "") when the test passes.
// Emptied 2026-12-14: the author's board run passed (CLI steps 2, 4, 7 and GUI rows B1, B2, B3 on a Nexys A7-100T; tests/hw/results/SUMMARY-20261214.md).
pub const D2XX_UNVERIFIED: &str = "";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Choice { #[default] Auto, Ftdi, Ofl }

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Auto, Choice::Ftdi, Choice::Ofl];
    /// The stored value (gui.cfg key `loader_backend`).
    pub fn as_str(self) -> &'static str { match self { Choice::Auto => "auto", Choice::Ftdi => "ftdi", Choice::Ofl => "ofl" } }
    /// An unknown or empty text means `Auto` (a settings file from another version never breaks the Hardware window).
    pub fn parse(s: &str) -> Choice { match s.trim().to_ascii_lowercase().as_str() { "ftdi" | "d2xx" => Choice::Ftdi, "ofl" | "openfpgaloader" => Choice::Ofl, _ => Choice::Auto } }
    pub fn title(self) -> &'static str { match self { Choice::Auto => "Auto", Choice::Ftdi => "FTDI driver (D2XX)", Choice::Ofl => "openFPGALoader (libusb/WinUSB)" } }
    pub fn blurb(self) -> &'static str {
        match self {
            Choice::Auto => "Picks per board: the FTDI driver loader when the board's JTAG interface is on FTDI's driver, openFPGALoader when it is on a libusb/WinUSB-type driver. Recommended.",
            Choice::Ftdi => "Always uses FTDI's driver library (ftd2xx.dll). No driver change is needed. Checked on a Nexys A7-100T and a Tang Nano 9K (detect and SRAM load).",
            Choice::Ofl => "Always uses the openFPGALoader tool of the bundle. It needs the board's JTAG interface on a libusb/WinUSB-type driver (see Help > Help Topics > USB driver for the board).",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend { D2xx, Ofl }

impl Backend {
    pub fn label(self) -> &'static str { match self { Backend::D2xx => "FTDI driver loader (D2XX)", Backend::Ofl => "openFPGALoader" } }
    pub fn tag(self) -> &'static str { match self { Backend::D2xx => "d2xx", Backend::Ofl => "ofl" } }
}

/// What the probes found. `ofl_sees_board` is only meaningful when `ofl_available`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Probes { pub dll_present: bool, pub d2xx_sees_board: bool, pub ofl_available: bool, pub ofl_sees_board: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection { pub backend: Backend, pub reason: String }

impl Selection {
    /// One line for the Hardware window and the Tools view: which loader, whether it is verified, why.
    pub fn status_line(&self) -> String {
        let un = if self.backend == Backend::D2xx && !D2XX_UNVERIFIED.is_empty() { format!(" ({D2XX_UNVERIFIED})") } else { String::new() };
        format!("Loader used: {}{un}. {}", self.backend.label(), self.reason)
    }
}

/// True when `Auto` still needs to ask openFPGALoader (the D2XX loader did not find the board and openFPGALoader exists).
pub fn needs_ofl_probe(choice: Choice, dll_present: bool, d2xx_sees_board: bool, ofl_available: bool) -> bool {
    choice == Choice::Auto && !(dll_present && d2xx_sees_board) && ofl_available
}

/// The decision (pure). When nothing answers, `Auto` picks the D2XX loader: its own text then names the problem (LDR-010 when the library is
/// missing, NoBoard / NoFpgaOnChain / the wrong-driver hint otherwise).
pub fn select(choice: Choice, p: &Probes) -> Selection {
    match choice {
        Choice::Ftdi => Selection { backend: Backend::D2xx, reason: "Chosen in Settings.".into() },
        Choice::Ofl => Selection { backend: Backend::Ofl, reason: "Chosen in Settings.".into() },
        Choice::Auto => {
            if p.dll_present && p.d2xx_sees_board {
                Selection { backend: Backend::D2xx, reason: "Auto: the board's JTAG interface is on FTDI's driver.".into() }
            } else if p.ofl_available && p.ofl_sees_board {
                Selection { backend: Backend::Ofl, reason: "Auto: the board answers on a libusb/WinUSB-type driver.".into() }
            } else if !p.dll_present {
                Selection { backend: Backend::D2xx, reason: "Auto: FTDI's driver library was not found and no board answers on a libusb/WinUSB-type driver; the answer below is LDR-010.".into() }
            } else {
                Selection { backend: Backend::D2xx, reason: "Auto: no board answered on either driver; the answer below names the state.".into() }
            }
        }
    }
}

/// True when `ftd2xx.dll` can be loaded (run-time load, nothing is opened).
pub fn dll_present() -> bool { similera_loader::d2xx::Api::load().is_ok() }

/// A D2XX scan text that lists an FTDI FT2232 (Digilent boards: 0x0403:0x6010) or a Digilent device.
pub fn scan_lists_board(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("0x0403:0x6010") || t.contains("digilent")
}

pub struct BackendLoader {
    choice: Choice,
    d2xx: Box<dyn Loader>,
    ofl: Option<Box<dyn Loader>>,
    dll: bool,
    chosen: Option<Selection>,
    recorded: bool,
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

impl BackendLoader {
    /// `dll` is `dll_present()` in the program and a fixed value in tests.
    pub fn new(choice: Choice, d2xx: Box<dyn Loader>, ofl: Option<Box<dyn Loader>>, dll: bool) -> BackendLoader { BackendLoader { choice, d2xx, ofl, dll, chosen: None, recorded: false } }

    /// The decision, once a call has been made (`None` before).
    pub fn chosen(&self) -> Option<&Selection> { self.chosen.as_ref() }

    fn decide(&mut self) -> Selection {
        if let Some(s) = &self.chosen { return s.clone(); }
        let mut p = Probes { dll_present: self.dll, ofl_available: self.ofl.is_some(), ..Default::default() };
        if self.choice == Choice::Auto {
            if self.dll { let r = self.d2xx.run(&hw::scan_args(), PROBE_TIMEOUT, &mut None); p.d2xx_sees_board = r.rc == Some(0) && scan_lists_board(&r.text); }
            if needs_ofl_probe(self.choice, p.dll_present, p.d2xx_sees_board, p.ofl_available) {
                if let Some(o) = self.ofl.as_mut() {
                    let r = o.run(&hw::detect_args(hw::CABLE), PROBE_TIMEOUT, &mut None);
                    p.ofl_sees_board = matches!(hw::classify(&r.text, ""), hw::BoardState::Ready { .. } | hw::BoardState::NoFpgaOnChain);
                }
            }
        }
        let s = select(self.choice, &p);
        self.chosen = Some(s.clone());
        s
    }
}

impl Loader for BackendLoader {
    fn for_part(&mut self, part: &str) { self.d2xx.for_part(part); if let Some(o) = self.ofl.as_mut() { o.for_part(part); } }
    /// The loader that ran (after the first call has decided); before that, the openFPGALoader name as the other loaders.
    fn exe_label(&self) -> &'static str {
        match self.chosen.as_ref().map(|s| s.backend) {
            Some(Backend::D2xx) => self.d2xx.exe_label(),
            _ => self.ofl.as_ref().map_or("openFPGALoader.exe", |o| o.exe_label()),
        }
    }
    fn run(&mut self, args: &[String], timeout: Duration, run: &mut Option<Run>) -> LoaderRun {
        let s = self.decide();
        if !self.recorded {
            self.recorded = true;
            if let Some(r) = run.as_ref() {
                let a = vec![format!("setting={}", self.choice.as_str()), format!("used={}", s.backend.tag()), s.reason.clone(), if s.backend == Backend::D2xx { D2XX_UNVERIFIED.to_string() } else { String::new() }];
                r.record(&CmdRecord { format: 1, t: timeutil::now().iso(), tool: "backend".into(), exe: "loader-backend".into(), args: a, cwd: ".".into(), rc: Some(0), secs: 0.0, env: "minimal".into() });
            }
        }
        match s.backend {
            Backend::D2xx => self.d2xx.run(args, timeout, run),
            Backend::Ofl => match self.ofl.as_mut() {
                Some(o) => o.run(args, timeout, run),
                None => LoaderRun { rc: None, text: "FLW-001: openFPGALoader.exe was not found in the tool folder. Set the tool folder in Tools > Settings, or choose another Loader backend.".into(), secs: 0.0, started: false, timed_out: false },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hw::FakeLoader;

    const SCAN_FTDI: &str = "Bus device vid:pid       probe type      manufacturer serial               product\n000 000 0x0403:0x6010 FTDI D2XX 210292A9B5E5 Digilent USB Device A\n";
    const SCAN_NONE: &str = "Bus device vid:pid       probe type      manufacturer serial               product\n";
    const READY: &str = "Jtag frequency : requested 6.00MHz -> real 6.00MHz\nindex 0:\n\tidcode 0x3631093\n\tfamily artix a7 100t\n";
    const NOTHING: &str = "unable to open ftdi device: -3 (device not found)\n";

    fn p(dll: bool, d2xx: bool, ofl_av: bool, ofl: bool) -> Probes { Probes { dll_present: dll, d2xx_sees_board: d2xx, ofl_available: ofl_av, ofl_sees_board: ofl } }

    #[test]
    fn the_choice_texts_round_trip_and_an_unknown_one_is_auto() {
        for c in Choice::ALL { assert_eq!(Choice::parse(c.as_str()), c); }
        for bad in ["", "banana", "AUTO ", "1"] { assert_eq!(Choice::parse(bad), Choice::Auto, "{bad}"); }
        assert_eq!(Choice::default(), Choice::Auto);
    }

    #[test]
    fn auto_selection_table() {
        // (dll, d2xx sees, ofl available, ofl sees) -> backend
        let rows = [
            (true, true, true, true, Backend::D2xx),     // FTDI driver: D2XX even if openFPGALoader would also answer
            (true, true, false, false, Backend::D2xx),
            (true, false, true, true, Backend::Ofl),      // board on a WinUSB-type driver
            (false, false, true, true, Backend::Ofl),     // no DLL, but the board is on WinUSB: openFPGALoader still works
            (false, false, true, false, Backend::D2xx),   // no DLL, nothing on WinUSB: D2XX reports LDR-010
            (false, false, false, false, Backend::D2xx),  // no DLL, no openFPGALoader: LDR-010
            (true, false, true, false, Backend::D2xx),    // nothing answers: D2XX names the state
            (true, false, false, false, Backend::D2xx),
        ];
        for (dll, d, oa, o, want) in rows { assert_eq!(select(Choice::Auto, &p(dll, d, oa, o)).backend, want, "dll={dll} d2xx={d} ofl_av={oa} ofl={o}"); }
        assert!(select(Choice::Auto, &p(false, false, false, false)).reason.contains("LDR-010"));
        assert!(!select(Choice::Auto, &p(true, false, true, false)).reason.contains("LDR-010"));
    }

    #[test]
    fn explicit_choices_ignore_the_probes() {
        for probes in [p(true, true, true, true), p(false, false, false, false), p(true, false, true, true)] {
            assert_eq!(select(Choice::Ftdi, &probes).backend, Backend::D2xx);
            assert_eq!(select(Choice::Ofl, &probes).backend, Backend::Ofl);
        }
    }

    #[test]
    fn the_ofl_probe_is_only_needed_when_d2xx_found_nothing() {
        assert!(!needs_ofl_probe(Choice::Auto, true, true, true));
        assert!(needs_ofl_probe(Choice::Auto, true, false, true));
        assert!(needs_ofl_probe(Choice::Auto, false, false, true));
        assert!(!needs_ofl_probe(Choice::Auto, true, false, false));
        assert!(!needs_ofl_probe(Choice::Ftdi, false, false, true));
        assert!(!needs_ofl_probe(Choice::Ofl, false, false, true));
    }

    #[test]
    fn the_unverified_note_is_in_the_status_line_for_d2xx_only() {
        let d = Selection { backend: Backend::D2xx, reason: "x".into() };
        let o = Selection { backend: Backend::Ofl, reason: "x".into() };
        assert!(d.status_line().contains(D2XX_UNVERIFIED) && d.status_line().contains("D2XX"));
        assert!(!o.status_line().contains("not yet verified"));
    }

    fn fake(scan: &str, det: &str) -> Box<dyn Loader> { Box::new(FakeLoader::new(scan, det)) }
    fn args(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn scan_lists_board_reads_the_ftdi_line() {
        assert!(scan_lists_board(SCAN_FTDI));
        assert!(!scan_lists_board(SCAN_NONE));
    }

    #[test]
    fn auto_uses_d2xx_for_a_board_on_the_ftdi_driver() {
        let mut l = BackendLoader::new(Choice::Auto, fake(SCAN_FTDI, READY), Some(fake(SCAN_NONE, NOTHING)), true);
        let d = hw::detect(&mut l, &mut None);
        assert!(matches!(d.state, hw::BoardState::Ready { .. }), "{:?}", d.state);
        assert_eq!(l.chosen().unwrap().backend, Backend::D2xx);
    }

    #[test]
    fn auto_uses_openfpgaloader_for_a_board_on_a_libusb_driver() {
        // the D2XX side sees nothing (a WinUSB-bound interface is invisible to FTDI's library); openFPGALoader reads the IDCODE
        let mut l = BackendLoader::new(Choice::Auto, fake(SCAN_NONE, NOTHING), Some(fake(SCAN_NONE, READY)), true);
        let d = hw::detect(&mut l, &mut None);
        assert!(matches!(d.state, hw::BoardState::Ready { .. }), "{:?}", d.state);
        assert_eq!(l.chosen().unwrap().backend, Backend::Ofl);
    }

    #[test]
    fn auto_without_the_dll_and_without_a_libusb_board_ends_on_the_d2xx_message() {
        let mut l = BackendLoader::new(Choice::Auto, fake(SCAN_NONE, "Error: LDR-010: cannot load ftd2xx.dll -- steps\n"), Some(fake(SCAN_NONE, NOTHING)), false);
        let d = hw::detect(&mut l, &mut None);
        assert_eq!(l.chosen().unwrap().backend, Backend::D2xx);
        assert!(l.chosen().unwrap().reason.contains("LDR-010"));
        assert!(!matches!(d.state, hw::BoardState::Ready { .. }));
    }

    #[test]
    fn explicit_choice_runs_no_probe() {
        let mut l = BackendLoader::new(Choice::Ftdi, fake(SCAN_NONE, READY), Some(fake(SCAN_NONE, READY)), true);
        let _ = l.run(&args(&["--detect"]), Duration::from_secs(1), &mut None);
        assert_eq!(l.chosen().unwrap().backend, Backend::D2xx);
        assert_eq!(l.chosen().unwrap().reason, "Chosen in Settings.");
    }

    #[test]
    fn openfpgaloader_chosen_but_missing_says_so_and_does_not_start() {
        let mut l = BackendLoader::new(Choice::Ofl, fake(SCAN_FTDI, READY), None, true);
        let r = l.run(&args(&["--detect"]), Duration::from_secs(1), &mut None);
        assert!(!r.started && r.text.contains("FLW-001") && r.text.contains("Loader backend"), "{}", r.text);
    }

    #[test]
    fn the_run_folder_records_the_setting_and_the_backend_used() {
        let d = crate::fsx::temp_dir().join(format!("similera-backend-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let mut run = Run::create(&d, "Detect Board", "t").ok();
        assert!(run.is_some());
        let mut l = BackendLoader::new(Choice::Auto, fake(SCAN_FTDI, READY), Some(fake(SCAN_NONE, NOTHING)), true);
        let _ = hw::detect(&mut l, &mut run);
        let dir = run.as_ref().unwrap().dir.clone();
        let t = crate::fsx::read_to_string(dir.join("commands.jsonl")).unwrap();
        let first = t.lines().next().unwrap();
        assert!(first.contains("\"backend\"") && first.contains("setting=auto") && first.contains("used=d2xx") && first.contains(D2XX_UNVERIFIED), "{first}");
        assert_eq!(t.matches("loader-backend").count(), 1, "recorded once per job");
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
