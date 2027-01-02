// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Programmer, library side (spec 43, block GB-P1, section 4.1): board detection through openFPGALoader, a classifier for its text,
// the part guard, the SRAM-only load command and the load runner. No window code; the GUI and `similera-cli` call these functions.
//
// Message ids: OFL-001 no-board, OFL-002 wrong-driver, OFL-003 unknown come from the table of spec 9.4. The ids HW-001..HW-005 below are
// PROVISIONAL (the table has no row for them yet; a note to the author is in the block report): HW-001 part mismatch (refused),
// HW-002 board cannot be verified (refused unless confirmed), HW-003 bitstream file missing or not a file, HW-004 the load failed,
// HW-005 a flash option was refused (flash is version 2), HW-006 the cable opened but no FPGA answers on the JTAG chain (`NoFpgaOnChain`).
//
// The loader is reached through the `Loader` trait so that the guard and the command order can be tested without hardware
// (`FakeLoader`, spec 2.2 "fake-ofl"); `RealLoader` runs openFPGALoader.exe with the same minimal environment as `flow::run_cmd`.
use crate::fsx::PathExt as _;
use crate::bundle::Tools;
use crate::cmdlog::{command_line, CmdRecord};
use crate::exec;
use crate::runlog::Run;
use crate::timeutil;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Cable name of the Nexys A7 (FT2232 with the Digilent JTAG layout), `gate:M3` command class.
pub const CABLE: &str = "digilent";
/// The same for a Tang Nano.
pub const CABLE_TANG: &str = "ft2232";
/// `idcode -> part` (spec 4.1). Only IDCODEs that were read from a board are listed. The xc7a50t IDCODE is **Could not verify** (no 50T
/// board exists, decision 5 of `41`): it must not be added from memory.
pub const IDCODES: &[(u32, &str)] = &[(0x0363_1093, "xc7a100t"), (0x0100_481b, "Gowin GW1N-9C"), (0x0000_081b, "Gowin GW2A-18"), (0x0100_981b, "Gowin GW1NSR-4C"), (0x0100_681b, "Gowin GW1NZ-1")];
/// Time the loader may take before it is stopped: a detect or scan returns at once, a load of this FPGA takes seconds.
pub const DETECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq)]
pub enum BoardState {
    /// nothing answers on USB or JTAG: cable, power, port (OFL-001)
    NoBoard,
    /// a device is there but the FTDI driver is bound instead of WinUSB: the driver step (OFL-002)
    WrongDriver,
    /// `--detect` printed an IDCODE
    Ready { idcode: u32, family: String, cable: String },
    /// the loader could not open a device that is there: `unable to open ftdi device: -4 (usb_open() failed)`. Measured when a second load
    /// ran while the first held the device (`load_busy_2026-12-03.txt`); the same text may also come from a wrong driver (the real
    /// wrong-driver text has not been captured). Same message family as OFL-002, with a hint that names both causes.
    CannotOpen,
    /// the cable opened (the loader printed its `Jtag frequency` line) but no device answered on the JTAG chain: no IDCODE, no error. Measured
    /// 2026-12-04 (`detect_nofpga_2026-12-04.txt`, exit code 0): the board's power (switch, power-source jumper) is the usual
    /// cause, then the USB cable. The USB chip is listed by `--scan-usb`, so this is not NoBoard (HW-006).
    NoFpgaOnChain,
    /// anything else, with the line that says what went wrong (OFL-003)
    Unknown(String),
}

impl BoardState {
    pub fn id(&self) -> &'static str {
        match self { BoardState::NoBoard => "OFL-001", BoardState::WrongDriver | BoardState::CannotOpen => "OFL-002", BoardState::NoFpgaOnChain => "HW-006", BoardState::Ready { .. } => "", BoardState::Unknown(l) => ldr_id(l).unwrap_or("OFL-003") }
    }
    pub fn name(&self) -> &'static str {
        match self { BoardState::NoBoard => "NoBoard", BoardState::WrongDriver => "WrongDriver", BoardState::CannotOpen => "CannotOpen", BoardState::NoFpgaOnChain => "NoFpgaOnChain", BoardState::Ready { .. } => "Ready", BoardState::Unknown(_) => "Unknown" }
    }
    /// One line for the student: what happened and what to do. No board and wrong driver have different fixes.
    pub fn hint(&self) -> String {
        match self {
            BoardState::NoBoard => "No board found. Check the USB cable, the power switch (if the board has one) and the port, then try again.".into(),
            BoardState::WrongDriver => "A board is plugged in but the programmer cannot open it: the USB driver of the JTAG interface is not the one the loader needs. Run the driver step of the first-run guide.".into(),
            BoardState::CannotOpen => "The board could not be opened. Close any other program that uses it (a second load, a terminal on the same port) and try again; if nothing else is running, the USB driver of the JTAG interface is wrong: run the driver step of the first-run guide.".into(),
            BoardState::NoFpgaOnChain => "The board's USB chip answers, but no FPGA answers on the JTAG chain. Check that the board's power switch is on and its power light is lit, and that its power-source jumper, if it has one, fits the way it is powered (USB). Check the USB cable, then try again. (On the Nexys A7 the programming-mode jumper does not matter for this.)".into(),
            BoardState::Ready { idcode, family, cable } => format!("Ready: {} (IDCODE 0x{idcode:07x}, cable {cable})", if family.is_empty() { "device" } else { family }),
            BoardState::Unknown(l) => match l.split_once(" -- ") { Some((_, hint)) if l.contains("LDR-") => hint.to_string(), _ => format!("The loader said something this program does not know: {l}") },
        }
    }
}

/// One USB device of `openFPGALoader --scan-usb`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UsbDev { pub bus: String, pub device: String, pub vid_pid: String, pub probe: String, pub manufacturer: String, pub serial: String, pub product: String }

/// Rows of the `--scan-usb` table (header and unknown lines are skipped). Columns are separated by blanks; the product is the rest.
pub fn parse_scan(text: &str) -> Vec<UsbDev> {
    let mut v = Vec::new();
    for l in text.lines() {
        let t: Vec<&str> = l.split_whitespace().collect();
        if t.len() < 3 || !t[0].chars().all(|c| c.is_ascii_digit()) || !t[1].chars().all(|c| c.is_ascii_digit()) || !t[2].starts_with("0x") { continue; }
        v.push(UsbDev {
            bus: t[0].into(), device: t[1].into(), vid_pid: t[2].into(),
            probe: t.get(3).unwrap_or(&"").to_string(), manufacturer: t.get(4).unwrap_or(&"").to_string(), serial: t.get(5).unwrap_or(&"").to_string(),
            product: t.get(6..).map(|r| r.join(" ")).unwrap_or_default(),
        });
    }
    v
}

/// The line that says what went wrong: the first line holding `Error`/`error`, else the first non-empty line (the loader starts every
/// run with an `Jtag frequency` line that says nothing about the failure).
fn first_line(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    lines.iter().find(|l| l.contains("Error") || l.contains("error")).or(lines.first()).map(|l| l.to_string()).unwrap_or_default()
}

/// IDCODE of the first `idcode 0x...` line of a `--detect` text, with the `family` line if present.
pub fn parse_idcode(text: &str) -> Option<(u32, String)> {
    let mut id = None;
    let mut fam = String::new();
    for l in text.lines() {
        let l = l.trim();
        if id.is_none() { if let Some(h) = l.strip_prefix("idcode") { let h = h.trim().trim_start_matches("0x").trim_start_matches("0X"); if let Ok(x) = u32::from_str_radix(h, 16) { id = Some(x); } } }
        else if fam.is_empty() { if let Some(f) = l.strip_prefix("family") { fam = f.trim().to_string(); } }
    }
    id.map(|x| (x, fam))
}

/// True when every non-empty, non-comment line of a `--detect` text is the loader's `Jtag frequency` line (at least one): the cable opened and
/// nothing answered. A line with `Error`, `error`, `failed` or an `idcode` is a different case and keeps its own state.
fn only_frequency_lines(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    !lines.is_empty() && lines.iter().all(|l| l.starts_with("Jtag frequency"))
}

/// The D2XX loader's own message id in an `Unknown` line (`Error: LDR-003: ...`), so the card shows LDR-003 rather than OFL-003 (board run 2026-12-14).
fn ldr_id(line: &str) -> Option<&'static str> {
    ["LDR-002", "LDR-003", "LDR-004", "LDR-005", "LDR-006", "LDR-007", "LDR-008", "LDR-009", "LDR-010"].into_iter().find(|id| line.contains(id))
}

/// Classifies the text of `--detect` (and optionally of `--scan-usb`).
/// Order: an IDCODE means `Ready`; a driver failure means `WrongDriver` (a bound FTDI driver also hides the device from the scan);
/// `-3 (device not found)` or an empty scan means `NoBoard`; anything else is `Unknown`.
pub fn classify(detect_text: &str, scan_text: &str) -> BoardState {
    if let Some((idcode, family)) = parse_idcode(detect_text) { return BoardState::Ready { idcode, family, cable: if maker(idcode) == Some(GOWIN) { CABLE_TANG } else { CABLE }.into() }; }
    let both = format!("{detect_text}\n{scan_text}");
    // D2XX backend (DEC-103): its own ids; no-FPGA-on-chain keeps the frequency-line state, everything else is shown with its own hint (`Unknown`)
    if detect_text.contains("LDR-005") { return BoardState::NoFpgaOnChain; }
    if both.contains("Entity not found") || both.contains("usb_open() failed -4") { return BoardState::WrongDriver; }
    if both.contains("usb_open() failed") { return BoardState::CannotOpen; }
    if detect_text.contains("unable to open ftdi device: -3") || (detect_text.trim().is_empty() && !scan_text.trim().is_empty() && parse_scan(scan_text).is_empty()) {
        return BoardState::NoBoard;
    }
    if detect_text.trim().is_empty() && scan_text.trim().is_empty() { return BoardState::Unknown("the loader printed nothing".into()); }
    if only_frequency_lines(detect_text) { return BoardState::NoFpgaOnChain; }
    BoardState::Unknown(first_line(if detect_text.trim().is_empty() { scan_text } else { detect_text }))
}

// ---- part guard ---------------------------------------------------------------------------------------------------------------

/// `xc7a100tcsg324-1` -> `xc7a100t` (the device without package and speed grade).
pub fn base_part(part: &str) -> String {
    let p = part.trim().to_ascii_lowercase();
    for pk in ["csg", "cpg", "fgg", "ftg", "sbg", "fbg", "clg", "-"] { if let Some(i) = p.find(pk) { if i > 0 { return p[..i].to_string(); } } }
    p
}

pub fn part_of_idcode(idcode: u32) -> Option<&'static str> { IDCODES.iter().find(|(i, _)| *i == idcode).map(|(_, p)| *p) }

/// The name of a project part's chip in `IDCODES`.
pub fn chip_of(part: &str) -> String { crate::pack::gowin_chip(part).map_or_else(|| base_part(part), |c| format!("Gowin {c}")) }

/// openFPGALoader's name of the USB chip on the board of a part.
pub fn cable_of(part: &str) -> &'static str { if crate::pack::gowin_chip(part).is_some() { CABLE_TANG } else { CABLE } }

/// The maker's code in an IDCODE (bits 11 to 1; IEEE 1149.1). `None`: not a chip's answer (bit 0 is always 1, and all ones is an open line).
fn maker(idcode: u32) -> Option<u32> { let m = idcode >> 1 & 0x7ff; if idcode & 1 == 0 || m == 0x7ff { None } else { Some(m) } }
/// AMD (Xilinx): the maker of every `xc7` part.
const AMD: u32 = 0x049;
/// Gowin.
const GOWIN: u32 = 0x40d;

/// Why a design for this part cannot be loaded into a board by this version; `None`: it can.
pub fn no_load(part: &str) -> Option<String> {
    if crate::pack::can_load(part) { return None; }
    let b = crate::board::BoardPack::for_part(part);
    Some(format!("SIMILERA builds the bitstream for the {}, but cannot load it into the board yet", b.map_or(part.to_string(), |b| b.title)))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Guard {
    /// the board's part equals the project's part
    Match { part: String },
    /// the board is a known part and it is not the project's part: refuse (gate:M8)
    Mismatch { detected: String, project: String },
    /// the check cannot be made (no `Ready` state, or an IDCODE that is not in the table, such as every 50T board): refuse unless the
    /// student confirms "I know this is the right board"
    CannotCheck { reason: String },
}

pub fn guard(state: &BoardState, project_part: &str) -> Guard {
    let want = chip_of(project_part);
    match state {
        BoardState::Ready { idcode, .. } => match part_of_idcode(*idcode) {
            Some(p) if p == want => Guard::Match { part: p.into() },
            Some(p) => Guard::Mismatch { detected: p.into(), project: want },
            // a chip of another maker is never the right board, so "I know this is the right board" is not offered for it
            None if want.starts_with("xc7") && maker(*idcode).is_some_and(|m| m != AMD) => Guard::Mismatch { detected: format!("chip of another maker (IDCODE 0x{idcode:07x})"), project: want },
            None => Guard::CannotCheck { reason: format!("the board's IDCODE 0x{idcode:07x} is not in the table of verified IDCODEs (the xc7a50t IDCODE is Could not verify: no 50T board has been read)") },
        },
        other => Guard::CannotCheck { reason: format!("no verified board state ({})", other.name()) },
    }
}

// ---- commands -----------------------------------------------------------------------------------------------------------------

pub fn scan_args() -> Vec<String> { vec!["--scan-usb".into()] }
pub fn detect_args(cable: &str) -> Vec<String> { vec!["-c".into(), cable.into(), "--detect".into()] }
/// `.bit` to SRAM: with no memory option openFPGALoader writes the FPGA's configuration memory (`gate:M3` class). The flash options
/// are not built here (version 2).
pub fn load_args(cable: &str, bit: &Path) -> Vec<String> { vec!["-c".into(), cable.into(), bit.display().to_string()] }

/// True when no argument selects flash or any other non-volatile memory (`-f`, `--write-flash`, `-b`/`--bulk-erase`, `--flash-sector`,
/// `-o`/`--offset`, `--unprotect-flash`, `-r`/`--reset` are not flash but are not needed either and are refused to keep the class small).
pub fn is_sram_only(args: &[String]) -> bool {
    const BAD: &[&str] = &["-f", "--write-flash", "-b", "--bulk-erase", "-e", "--erase-flash", "--flash-sector", "-o", "--offset", "--unprotect-flash", "-m", "--write-sram-flash", "--spi"];
    !args.iter().any(|a| BAD.contains(&a.as_str()) || a.starts_with("--write-flash") || a.starts_with("--flash"))
}

pub use crate::exec::cmd_safe;

// ---- loader trait, real and fake ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct LoaderRun { pub rc: Option<i32>, pub text: String, pub secs: f32, pub started: bool, pub timed_out: bool }

pub trait Loader {
    /// Runs the loader with `args`; every call is one logged step (step log, `commands.jsonl`, step script) when `run` is `Some`.
    fn run(&mut self, args: &[String], timeout: Duration, run: &mut Option<Run>) -> LoaderRun;
    /// The program named in the command line shown after a load (board run 2026-12-14: a D2XX load printed `openFPGALoader.exe`).
    fn exe_label(&self) -> &'static str { "openFPGALoader.exe" }
    /// The project's part, said before a detect or a load: with several boards connected the one with that chip is used.
    fn for_part(&mut self, _part: &str) {}
}

pub(crate) fn step_script(exe: &Path, args: &[String], cwd: &Path) -> String { exec::step_script(exe, args, cwd, None, None) }

fn fwd(p: &Path) -> String { exec::fwd(p) }

pub(crate) fn record(run: &Option<Run>, exe_name: &str, args: &[String], cwd: &Path, rc: Option<i32>, secs: f32) {
    if let Some(r) = run.as_ref() {
        r.record(&CmdRecord { format: 1, t: timeutil::now().iso(), tool: "ofl".into(), exe: exe_name.into(), args: args.to_vec(), cwd: fwd(cwd), rc, secs: (secs * 10.0).round() / 10.0, env: "minimal".into() });
    }
}

pub struct RealLoader { pub exe: PathBuf, pub cwd: PathBuf }

impl Loader for RealLoader {
    /// One step through the shared runner (`exec::run`); the text of both streams is collected for the classifier.
    fn run(&mut self, args: &[String], timeout: Duration, run: &mut Option<Run>) -> LoaderRun {
        let text = Arc::new(Mutex::new(String::new()));
        let t2 = text.clone();
        let make = move |_stderr: bool| -> exec::LineSink {
            let t = t2.clone();
            Box::new(move |line: &str, _n| { let mut g = t.lock().unwrap(); g.push_str(line); if !g.ends_with('\n') { g.push('\n'); } })
        };
        let x = exec::Exec { tool: "ofl", exe: &self.exe, args, cwd: &self.cwd, stdin: None, stdout_file: None, timeout: Some(timeout), cancel: None, low_priority: false, env: &[] };
        let r = exec::run(run, &x, &make);
        let mut out = text.lock().unwrap().clone();
        if let Some(e) = r.error { out = e; }
        LoaderRun { rc: r.info.rc, text: out, secs: r.info.secs, started: r.started, timed_out: r.timed_out }
    }
}
/// `fake-ofl` (spec 2.2): answers from stored texts and logs the calls exactly like the real loader, so the guard and the command order
/// are testable without a board and `commands.jsonl` can be asserted.
pub struct FakeLoader { pub scan_text: String, pub detect_text: String, pub load_text: String, pub load_rc: i32, pub calls: Vec<Vec<String>> }

impl FakeLoader {
    pub fn new(scan: &str, detect: &str) -> FakeLoader { FakeLoader { scan_text: scan.into(), detect_text: detect.into(), load_text: "load program\nDone\n".into(), load_rc: 0, calls: vec![] } }
}

impl Loader for FakeLoader {
    fn run(&mut self, args: &[String], _timeout: Duration, run: &mut Option<Run>) -> LoaderRun {
        self.calls.push(args.to_vec());
        let (text, rc) = if args.iter().any(|a| a == "--scan-usb") { (self.scan_text.clone(), 0) }
            else if args.iter().any(|a| a == "--detect") { (self.detect_text.clone(), if parse_idcode(&self.detect_text).is_some() { 0 } else { 1 }) }
            else { (self.load_text.clone(), self.load_rc) };
        let exe = PathBuf::from("openFPGALoader.exe");
        let cwd = PathBuf::from(".");
        let slog = run.as_mut().and_then(|r| { r.write_step_script(r.steps.len() as u32 + 1, "ofl", &step_script(&exe, args, &cwd)); r.begin_step("ofl").ok() });
        if let Some(l) = slog.as_ref() { l.push_raw(text.as_bytes(), false); }
        if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) { r.end_step(l, Some(rc), 0.0); }
        record(run, "openFPGALoader.exe", args, &cwd, Some(rc), 0.0);
        LoaderRun { rc: Some(rc), text, secs: 0.0, started: true, timed_out: false }
    }
}

// ---- detect and program -------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Detect { pub state: BoardState, pub devices: Vec<UsbDev>, pub detect_text: String, pub scan_text: String }

/// `--scan-usb` then `--detect`; both are loader runs that write nothing to the device.
pub fn detect(loader: &mut dyn Loader, run: &mut Option<Run>) -> Detect { detect_at(loader, run, CABLE) }

/// `detect` for the board of a project's part.
pub fn detect_for(loader: &mut dyn Loader, run: &mut Option<Run>, part: &str) -> Detect { loader.for_part(part); detect_at(loader, run, cable_of(part)) }

fn detect_at(loader: &mut dyn Loader, run: &mut Option<Run>, cable: &str) -> Detect {
    let scan = loader.run(&scan_args(), DETECT_TIMEOUT, run);
    let det = loader.run(&detect_args(cable), DETECT_TIMEOUT, run);
    let mut state = classify(&det.text, &scan.text);
    if det.timed_out { state = BoardState::Unknown("the loader did not answer within 15 s".into()); }
    if !det.started && !scan.started { state = BoardState::Unknown(first_line(&det.text)); }
    Detect { state, devices: parse_scan(&scan.text), detect_text: det.text, scan_text: scan.text }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// the loader returned 0; `done` is the `done 1` flag the loader prints at the end of a load
    Loaded { done: bool },
    /// stopped before any bitstream-writing command was started
    Refused { id: &'static str, why: String },
    /// the load command ran and failed (or could not start)
    LoadFailed { rc: Option<i32>, state: BoardState },
}

#[derive(Debug, Clone)]
pub struct ProgramResult { pub detect: Option<Detect>, pub guard: Option<Guard>, pub outcome: Outcome, pub load: Option<LoaderRun>, pub command: Option<String> }

/// `done 1` in the last status line of a load (`ir: 1 isc_done 1 isc_ena 0 init 1 done 1`, `k1/load-native.log`).
pub fn done_flag(text: &str) -> bool { text.lines().rev().find(|l| l.trim_start().starts_with("ir:")).map_or(false, |l| l.trim_end().ends_with("done 1")) }

/// Loads `bit` into the SRAM of the connected board. Order (spec 4.1): the file must exist; `--scan-usb` and `--detect` run first and are
/// logged; the part guard decides; only then the load command is started. `allow_unverified` is the "I know this is the right board" box.
pub fn program(loader: &mut dyn Loader, run: &mut Option<Run>, bit: &Path, project_part: &str, allow_unverified: bool) -> ProgramResult {
    program_at(loader, run, bit, project_part, allow_unverified, crate::verbosity::Level::Normal)
}

/// As `program`, with the loader's verbosity level (GS-12: `--verbose-level 1|2` in front of the load command; `normal` adds nothing). The scan and
/// detect commands keep their arguments: their text is what the classifier reads.
pub fn program_at(loader: &mut dyn Loader, run: &mut Option<Run>, bit: &Path, project_part: &str, allow_unverified: bool, level: crate::verbosity::Level) -> ProgramResult {
    let refuse = |det: Option<Detect>, g: Option<Guard>, id: &'static str, why: String| ProgramResult { detect: det, guard: g, outcome: Outcome::Refused { id, why }, load: None, command: None };
    if let Some(why) = no_load(project_part) { return refuse(None, None, "HW-007", why); }
    if !bit.fs_is_file() { return refuse(None, None, "HW-003", format!("the bitstream file {} does not exist or is not a file", bit.display())); }
    let mut args = crate::verbosity::args("openfpgaloader", level);
    args.extend(load_args(cable_of(project_part), bit));
    loader.for_part(project_part);
    if !is_sram_only(&args) { return refuse(None, None, "HW-005", "a flash option was refused: flash programming is version 2".into()); }
    let det = detect_at(loader, run, cable_of(project_part));
    if !matches!(det.state, BoardState::Ready { .. }) {
        let id = det.state.id();
        let why = det.state.hint();
        let g = guard(&det.state, project_part);
        return ProgramResult { detect: Some(det), guard: Some(g), outcome: Outcome::Refused { id: if id.is_empty() { "OFL-003" } else { id }, why }, load: None, command: None };
    }
    let g = guard(&det.state, project_part);
    match &g {
        Guard::Mismatch { detected, project } => {
            let why = format!("the chip of the connected board is not the project's (found: {detected}; the project is for {project}): nothing was loaded");
            return refuse(Some(det), Some(g.clone()), "HW-001", why);
        }
        Guard::CannotCheck { reason } if !allow_unverified => {
            let why = format!("this board cannot be verified ({reason}); load only if you know it is the right board (--allow-unverified)");
            return refuse(Some(det), Some(g.clone()), "HW-002", why);
        }
        _ => {}
    }
    let r = loader.run(&args, LOAD_TIMEOUT, run);
    let exe_line = command_line(loader.exe_label(), &args);
    let outcome = if r.rc == Some(0) { Outcome::Loaded { done: done_flag(&r.text) } } else { Outcome::LoadFailed { rc: r.rc, state: classify(&r.text, "") } };
    ProgramResult { detect: Some(det), guard: Some(g), outcome, load: Some(r), command: Some(exe_line) }
}

/// Convenience for the CLI and the GUI: the real loader of a bundle.
pub fn real_loader(t: &Tools, cwd: &Path) -> RealLoader { RealLoader { exe: t.loader.clone(), cwd: cwd.to_path_buf() } }

#[cfg(test)]
mod tests {
    use super::*;
    const READY: &str = include_str!("../tests/fixtures/hw/detect_ready_2026-12-03.txt");
    const READY_K1: &str = include_str!("../tests/fixtures/hw/detect_ready_k1.txt");
    const SCAN_READY: &str = include_str!("../tests/fixtures/hw/scan_ready_2026-12-03.txt");
    const NOBOARD: &str = include_str!("../tests/fixtures/hw/detect_noboard.txt");
    const SCAN_EMPTY: &str = include_str!("../tests/fixtures/hw/scan_empty.txt");
    const WRONG: &str = include_str!("../tests/fixtures/hw/detect_wrongdriver.txt");
    const UNKNOWN_ID: &str = include_str!("../tests/fixtures/hw/detect_unknown_idcode.txt");
    const LOAD_OK: &str = include_str!("../tests/fixtures/hw/load_ok_k1.txt");

    /// "I know this is the right board" is for a chip nobody could check, never for a chip of another maker, and a board without a loader is refused
    /// before anything is started.
    #[test]
    fn a_chip_of_another_family_is_never_loaded() {
        let ready = |id: u32| BoardState::Ready { idcode: id, family: String::new(), cable: CABLE.into() };
        for id in [0x0100_481b, 0x1100_481b, 0x020f_30dd] { assert!(matches!(guard(&ready(id), "xc7a100tcsg324-1"), Guard::Mismatch { .. }), "{id:08x}"); assert!(matches!(guard(&ready(id), "xc7a50tcsg324-1"), Guard::Mismatch { .. })); }
        for id in [0, 0xffff_ffff, 0x0362_d093] { assert!(matches!(guard(&ready(id), "xc7a50tcsg324-1"), Guard::CannotCheck { .. }), "{id:08x}"); }
        let d = std::env::temp_dir().join(format!("similera-hwfam-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let bit = d.join("x.bit"); std::fs::write(&bit, "x").unwrap();
        let gowin = READY.replace("0x3631093", "0x100481b");
        assert_ne!(gowin, READY);
        let mut l = FakeLoader::new(SCAN_READY, &gowin);
        assert!(matches!(program(&mut l, &mut None, &bit, "xc7a50tcsg324-1", true).outcome, Outcome::Refused { id: "HW-001", .. }));
        assert!(l.calls.iter().all(|c| c.iter().any(|a| a == "--scan-usb" || a == "--detect")), "{:?}", l.calls);
        // a Tang Nano nobody has loaded yet: refused before the loader is called at all, with the reason
        let mut l = FakeLoader::new(SCAN_READY, &gowin);
        let r = program(&mut l, &mut None, &bit, "GW2AR-LV18QN88C8/I7", true);
        assert!(matches!(&r.outcome, Outcome::Refused { id: "HW-007", why } if why.contains("Tang Nano 20K")) && l.calls.is_empty(), "{:?}", r.outcome);
        // the 9K is loaded, and a Nexys A7 in its place is refused
        let r = program(&mut l, &mut None, &bit, "GW1NR-LV9QN88PC6/I5", false);
        assert!(matches!(r.outcome, Outcome::Loaded { .. }) && r.command.as_ref().is_some_and(|c| c.contains("ft2232")), "{:?}", r);
        let mut l = FakeLoader::new(SCAN_READY, READY);
        assert!(matches!(program(&mut l, &mut None, &bit, "GW1NR-LV9QN88PC6/I5", true).outcome, Outcome::Refused { id: "HW-001", .. }));
        assert!(no_load("xc7a100tcsg324-1").is_none() && no_load("xc7a50tcsg324-1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn classify_real_captures() {
        assert_eq!(classify(READY, SCAN_READY), BoardState::Ready { idcode: 0x0363_1093, family: "artix a7 100t".into(), cable: "digilent".into() });
        assert_eq!(classify(READY_K1, ""), BoardState::Ready { idcode: 0x0363_1093, family: "artix a7 100t".into(), cable: "digilent".into() });
        assert_eq!(classify(NOBOARD, SCAN_EMPTY), BoardState::NoBoard);
        assert_eq!(classify("", SCAN_EMPTY), BoardState::NoBoard);
    }
    #[test]
    fn classify_hand_made_and_garbage() {
        assert_eq!(classify(WRONG, ""), BoardState::WrongDriver);
        assert_eq!(classify("", "can't open device ... Error code -5 Entity not found"), BoardState::WrongDriver);
        assert_eq!(classify("Error: something new\nmore", ""), BoardState::Unknown("Error: something new".into()));
        // a real failure text (non-bitstream file, captured 2026-12-03): the error line is reported, not the frequency line
        let bad = include_str!("../tests/fixtures/hw/load_badfile_2026-12-03.txt");
        assert!(matches!(classify(bad, ""), BoardState::Unknown(l) if l.starts_with("BitParser") || l.starts_with("Error")));
        assert!(matches!(classify("", ""), BoardState::Unknown(_)));
        // ids and the three states are distinct messages with distinct hints
        assert_eq!(BoardState::NoBoard.id(), "OFL-001");
        assert_eq!(BoardState::WrongDriver.id(), "OFL-002");
        assert_eq!(BoardState::Unknown("x".into()).id(), "OFL-003");
        // measured 2026-12-03: a second load while the first holds the device prints `-4 (usb_open() failed)`, not the hand-made text
        let busy = include_str!("../tests/fixtures/hw/load_busy_2026-12-03.txt");
        assert_eq!(classify(busy, ""), BoardState::CannotOpen);
        assert_eq!(BoardState::CannotOpen.id(), "OFL-002");
        assert_ne!(BoardState::CannotOpen.hint(), BoardState::WrongDriver.hint());
        assert_ne!(BoardState::NoBoard.hint(), BoardState::WrongDriver.hint());
    }
    #[test]
    fn usb_chip_answers_but_no_fpga_on_the_chain() {
        // real capture 2026-12-04: the scan lists the Digilent FTDI, --detect prints only the frequency line (exit 0)
        let det = include_str!("../tests/fixtures/hw/detect_nofpga_2026-12-04.txt");
        let scan = include_str!("../tests/fixtures/hw/scan_nofpga_2026-12-04.txt");
        assert_eq!(parse_scan(scan).len(), 1, "the USB chip is listed");
        assert_eq!(classify(det, scan), BoardState::NoFpgaOnChain);
        assert_eq!(classify(det, ""), BoardState::NoFpgaOnChain, "the frequency line alone is enough: the cable opened");
        assert_eq!(BoardState::NoFpgaOnChain.id(), "HW-006");
        assert_eq!(BoardState::NoFpgaOnChain.name(), "NoFpgaOnChain");
        let h = BoardState::NoFpgaOnChain.hint();
        assert!(h.contains("power switch") && h.contains("JTAG") && h.contains("USB cable"), "{h}");
        for other in [BoardState::NoBoard, BoardState::WrongDriver, BoardState::CannotOpen] { assert_ne!(other.hint(), h); }
        // a frequency line followed by an error or an IDCODE keeps its own state
        assert!(matches!(classify("Jtag frequency : requested 6.00MHz -> real 6.00MHz\nError: x", ""), BoardState::Unknown(l) if l.starts_with("Error")));
        assert!(matches!(classify(READY, SCAN_READY), BoardState::Ready { .. }));
        // the guard cannot check a board that is not there, and a load is refused with HW-006 before any bitstream command starts
        assert!(matches!(guard(&BoardState::NoFpgaOnChain, "xc7a100tcsg324-1"), Guard::CannotCheck { .. }));
        let d = crate::fsx::temp_dir().join(format!("similera-hw006-{}", std::process::id()));
        crate::fsx::create_dir_all(&d).unwrap();
        let bit = d.join("x.bit");
        crate::fsx::write(&bit, b"x").unwrap();
        let mut fake = FakeLoader::new(scan, det);
        let r = program(&mut fake, &mut None, &bit, "xc7a100tcsg324-1", false);
        assert!(matches!(r.outcome, Outcome::Refused { id: "HW-006", .. }), "{:?}", r.outcome);
        assert!(!fake.calls.iter().any(|c| c.iter().any(|a| a.ends_with("x.bit"))), "no bitstream command was started");
        let _ = crate::fsx::remove_dir_all(&d);
    }
    #[test]
    fn scan_table() {
        let d = parse_scan(SCAN_READY);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].vid_pid, "0x0403:0x6010");
        assert_eq!(d[0].probe, "FTDI2232");
        assert_eq!(d[0].product, "Digilent USB Device");
        assert!(parse_scan(SCAN_EMPTY).is_empty());
    }
    #[test]
    fn base_part_strips_package() {
        assert_eq!(base_part("xc7a100tcsg324-1"), "xc7a100t");
        assert_eq!(base_part("xc7a50tcsg324-1"), "xc7a50t");
        assert_eq!(base_part("XC7A100T"), "xc7a100t");
    }
    #[test]
    fn guard_cases() {
        let ready = classify(READY, SCAN_READY);
        assert_eq!(guard(&ready, "xc7a100tcsg324-1"), Guard::Match { part: "xc7a100t".into() });
        assert_eq!(guard(&ready, "xc7a50tcsg324-1"), Guard::Mismatch { detected: "xc7a100t".into(), project: "xc7a50t".into() });
        // the 50T case without a 50T board: an IDCODE that is not in the table cannot be checked
        assert!(matches!(guard(&classify(UNKNOWN_ID, ""), "xc7a50tcsg324-1"), Guard::CannotCheck { .. }));
        assert!(matches!(guard(&BoardState::NoBoard, "xc7a100tcsg324-1"), Guard::CannotCheck { .. }));
        assert!(part_of_idcode(0x0362_D093).is_none(), "the xc7a50t IDCODE is Could not verify and must not be in the table");
    }
    #[test]
    fn load_command_is_sram_only() {
        let a = load_args("digilent", Path::new("C:/p/build/top.bit"));
        assert_eq!(a, vec!["-c", "digilent", "C:/p/build/top.bit"]);
        assert!(is_sram_only(&a));
        for bad in ["-f", "--write-flash", "-b", "-o", "--flash-sector"] { assert!(!is_sram_only(&["-c".into(), "digilent".into(), bad.into(), "x.bit".into()]), "{bad}"); }
    }
    #[test]
    fn done_flag_from_real_load() { assert!(done_flag(LOAD_OK)); assert!(!done_flag("Done\n")); }
    #[test]
    fn cmd_quote_rule() { assert!(cmd_safe("C:/a b/c.bit")); assert!(cmd_safe("a&b")); assert!(!cmd_safe("a\"b")); }

    fn temp(tag: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-hw-{tag}-{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }
    fn commands(d: &Path) -> Vec<CmdRecord> {
        let mut v: Vec<PathBuf> = crate::fsx::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().path()).collect();
        v.sort();
        let t = crate::fsx::read_to_string(v.pop().unwrap().join("commands.jsonl")).unwrap();
        t.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn program_loads_when_part_matches_and_records_commands() {
        let d = temp("ok");
        let bit = d.join("top.bit"); crate::fsx::write(&bit, b"x").unwrap();
        let mut run = Some(Run::create(&d, "program", "top").unwrap());
        let mut fl = FakeLoader::new(SCAN_READY, READY);
        fl.load_text = LOAD_OK.into();
        let r = program(&mut fl, &mut run, &bit, "xc7a100tcsg324-1", false);
        assert_eq!(r.outcome, Outcome::Loaded { done: true });
        assert_eq!(fl.calls.len(), 3);
        assert_eq!(fl.calls[0], vec!["--scan-usb"]);
        assert_eq!(fl.calls[1], vec!["-c", "digilent", "--detect"]);
        assert_eq!(fl.calls[2][..2], ["-c", "digilent"]);
        let c = commands(&d);
        assert_eq!(c.len(), 3);
        assert!(c[2].args.last().unwrap().ends_with("top.bit"));
        assert!(c.iter().all(|r| r.tool == "ofl" && r.exe == "openFPGALoader.exe"));
    }
    #[test]
    fn program_refuses_a_part_mismatch_without_any_load_command() {
        let d = temp("mismatch");
        let bit = d.join("top.bit"); crate::fsx::write(&bit, b"x").unwrap();
        let mut run = Some(Run::create(&d, "program", "top").unwrap());
        let mut fl = FakeLoader::new(SCAN_READY, READY);
        let r = program(&mut fl, &mut run, &bit, "xc7a50tcsg324-1", false);
        assert!(matches!(r.outcome, Outcome::Refused { id: "HW-001", .. }), "{:?}", r.outcome);
        // acceptance (3): the command log holds the detect lines and no line with a bitstream argument
        let c = commands(&d);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|r| !r.args.iter().any(|a| a.ends_with(".bit"))));
        assert!(c.iter().any(|r| r.args.iter().any(|a| a == "--detect")));
    }
    #[test]
    fn program_refuses_unverifiable_board_unless_confirmed() {
        let d = temp("unverified");
        let bit = d.join("top.bit"); crate::fsx::write(&bit, b"x").unwrap();
        let mut run = None;
        let mut fl = FakeLoader::new(SCAN_READY, UNKNOWN_ID);
        let r = program(&mut fl, &mut run, &bit, "xc7a50tcsg324-1", false);
        assert!(matches!(r.outcome, Outcome::Refused { id: "HW-002", .. }));
        assert_eq!(fl.calls.len(), 2, "scan and detect only");
        let mut fl = FakeLoader::new(SCAN_READY, UNKNOWN_ID);
        let r = program(&mut fl, &mut run, &bit, "xc7a50tcsg324-1", true);
        assert!(matches!(r.outcome, Outcome::Loaded { .. }));
        assert_eq!(fl.calls.len(), 3);
    }
    #[test]
    fn program_stops_on_no_board_wrong_driver_and_missing_file() {
        let d = temp("states");
        let bit = d.join("top.bit"); crate::fsx::write(&bit, b"x").unwrap();
        let mut run = None;
        let mut fl = FakeLoader::new(SCAN_EMPTY, NOBOARD);
        assert!(matches!(program(&mut fl, &mut run, &bit, "xc7a100tcsg324-1", false).outcome, Outcome::Refused { id: "OFL-001", .. }));
        let mut fl = FakeLoader::new("", WRONG);
        assert!(matches!(program(&mut fl, &mut run, &bit, "xc7a100tcsg324-1", false).outcome, Outcome::Refused { id: "OFL-002", .. }));
        let mut fl = FakeLoader::new(SCAN_READY, READY);
        let r = program(&mut fl, &mut run, &d.join("missing.bit"), "xc7a100tcsg324-1", false);
        assert!(matches!(r.outcome, Outcome::Refused { id: "HW-003", .. }));
        assert!(fl.calls.is_empty(), "a missing file must not start the loader");
    }
    #[test]
    fn program_reports_a_failed_load() {
        let d = temp("fail");
        let bit = d.join("top.bit"); crate::fsx::write(&bit, b"not a bitstream").unwrap();
        let mut run = None;
        let mut fl = FakeLoader::new(SCAN_READY, READY);
        fl.load_rc = 1; fl.load_text = "Error: unknown file type\n".into();
        let r = program(&mut fl, &mut run, &bit, "xc7a100tcsg324-1", false);
        assert!(matches!(r.outcome, Outcome::LoadFailed { rc: Some(1), .. }));
    }
    #[test]
    fn step_script_refuses_metacharacters() {
        let s = step_script(Path::new("o.exe"), &["a\"b".into()], Path::new("."));
        assert!(s.contains("FLW-002") && !s.contains("a\"b"));
    }
}
