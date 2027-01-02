// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// D2XX backend of the programmer (docs/research/54-d2xx-loader.md, DEC-103): implements the same `hw::Loader` seam as openFPGALoader, so
// `hw::detect`, `hw::program`, the part guard, the run folder log, the GUI hardware window and the CLI work with either backend unchanged.
// It answers `--scan-usb`, `--detect` and a load in openFPGALoader-shaped text (`idcode 0x3631093`, `family ...`, the final `ir: ... done 1`
// line) so that `hw::classify` and `hw::done_flag` read it; failures carry a message id (LDR-002..LDR-010) and a hint that never asks for a
// driver change. Nothing in this file has been run against a board.
use crate::cmdlog::CmdRecord;
use crate::exec;
use crate::hw::{self, Loader, LoaderRun};
use crate::runlog::Run;
use crate::timeutil;
use similera_loader::{bitfile, gowin};
use similera_loader::d2xx::{self, D2xxTransport};
use similera_loader::jtag::Cable;
use similera_loader::programmer::{JtagProgrammer, Phase, Programmer, DEFAULT_TCK_HZ};
use similera_loader::sim::{SimCfg, SimFpga};
use similera_loader::LdrError;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration; use web_time::Instant;

enum Source {
    /// the real chip through `ftd2xx.dll`, opened for every run and closed after it
    Hardware,
    /// the model of the chip: nothing is loaded on any board (CLI `--backend d2xx-sim`, tests)
    Model(Box<dyn Programmer>),
}

pub struct D2xxLoader { source: Source, pub tck_hz: u32, pub calls: Vec<Vec<String>>, /** the project's part; empty: not known */ part: String }

/// `family` text printed for the known part (as openFPGALoader prints it for `--detect`, k1/detect-after.txt).
fn family_of(part: &str) -> &'static str { match part { "xc7a100t" => "artix a7 100t", "GW1N-9C" => "Gowin GW1N-9C", _ => "" } }

/// One line that `hw::classify` and `BoardState::hint` understand: `Error: LDR-00x: <what> -- <hint>`.
pub fn error_line(e: &LdrError) -> String { format!("Error: {e} -- {}", e.hint()) }

impl D2xxLoader {
    pub fn hardware() -> D2xxLoader { D2xxLoader { source: Source::Hardware, tck_hz: DEFAULT_TCK_HZ, calls: vec![], part: String::new() } }
    pub fn model(cfg: SimCfg) -> D2xxLoader {
        let cable = if cfg.gowin.is_some() { Cable::Sipeed } else { Cable::Digilent };
        D2xxLoader { source: Source::Model(Box::new(JtagProgrammer::with_cable(SimFpga::new(cfg), cable, DEFAULT_TCK_HZ, "d2xx-sim"))), tck_hz: DEFAULT_TCK_HZ, calls: vec![], part: String::new() }
    }

    /// The board a run is for. One board: that one. Several: the one whose chip is the project's (each is asked for its number, which writes nothing);
    /// when none has it, the first that answers, and the part guard names the difference.
    fn open(&self) -> Result<JtagProgrammer<D2xxTransport>, LdrError> {
        let prog = |t: D2xxTransport| { let c = if d2xx::is_sipeed(&t.info) { Cable::Sipeed } else { Cable::Digilent }; JtagProgrammer::with_cable(t, c, self.tck_hz, "d2xx") };
        let kind = (!self.part.is_empty()).then(|| crate::pack::gowin_chip(&self.part).is_some());
        let first = D2xxTransport::open_nth(kind, 0);
        if matches!(&first, Ok((_, 1))) || self.part.is_empty() { return first.map(|x| prog(x.0)); }
        let (want, mut answered, mut err, mut next, mut k) = (hw::chip_of(&self.part), None, None, Some(first), 0);
        while let Some(r) = next.take() {
            match r {
                Ok((t, n)) => {
                    let mut p = prog(t);
                    match p.detect() {
                        Ok(d) if hw::part_of_idcode(d.idcode) == Some(want.as_str()) => return Ok(p),
                        Ok(_) => { drop(p); if answered.is_none() { answered = Some(k); } }
                        Err(e) => { drop(p); if err.is_none() { err = Some(e); } }
                    }
                    k += 1;
                    if k < n { next = Some(D2xxTransport::open_nth(kind, k)); }
                }
                // the first one is held by another program, or is gone
                Err(e) => { if err.is_none() { err = Some(e); } k += 1; if k < 8 { let r = D2xxTransport::open_nth(kind, k); if !matches!(r, Err(LdrError::NoDevice { .. })) { next = Some(r); } } }
            }
        }
        match (answered, err) { (Some(k), _) => D2xxTransport::open_nth(kind, k).map(|x| prog(x.0)), (None, Some(e)) => Err(e), _ => Err(LdrError::NoDevice { listed: vec![], other_driver: false }) }
    }

    fn with_programmer<R>(&mut self, f: impl FnOnce(&mut dyn Programmer) -> R) -> Result<R, LdrError> {
        if let Source::Model(p) = &mut self.source { return Ok(f(p.as_mut())); }
        match &self.source {
            Source::Model(_) => unreachable!(),
            Source::Hardware => { let mut p = self.open()?; Ok(f(&mut p)) }
        }
    }

    fn scan_text(&mut self) -> Result<String, LdrError> {
        match &self.source {
            Source::Model(_) => Ok("Bus device vid:pid       probe type      manufacturer serial               product\n000 000 0x0403:0x6010 FTDI2232 Digilent SIMULATED Digilent USB Device (model, no hardware)\n".to_string()),
            Source::Hardware => {
                let api = d2xx::Api::load()?;
                let list = api.list()?;
                let mut s = String::from("Bus device vid:pid       probe type      manufacturer serial               product\n");
                for (i, n) in list.iter().enumerate() {
                    s.push_str(&format!("{i:03} {i:03} 0x{:04x}:0x{:04x} FTDI D2XX {} {}\n", n.id >> 16, n.id & 0xFFFF, if n.serial().is_empty() { "-".to_string() } else { n.serial().replace(' ', "_") }, n.description()));
                }
                Ok(s)
            }
        }
    }

    fn detect_text(&mut self) -> String {
        let tck = self.tck_hz;
        match self.with_programmer(|p| p.detect()) {
            Ok(Ok(d)) => {
                let mut s = format!("Jtag frequency : requested {:.2}MHz -> real {:.2}MHz\nindex 0:\n\tidcode 0x{:x}\n\t(raw IDCODE read 0x{:08x}, revision {})\n", tck as f64 / 1e6, d.tck_hz as f64 / 1e6, d.idcode, d.raw_idcode, d.raw_idcode >> 28);
                if let Some(p) = d.part { let f = family_of(p); if !f.is_empty() { s.push_str(&format!("\tfamily {f}\n")); } }
                s
            }
            Ok(Err(e)) | Err(e) => no_device_text(&e, tck),
        }
    }

    /// A Gowin chip and its `.fs` file.
    fn load_fs_text(&mut self, file: &Path) -> (String, i32) {
        let fs = match gowin::read(file) { Ok(f) => f, Err(e) => return (format!("{}\n", error_line(&e)), 1) };
        let (mut out, mut last, cancel) = (String::from("load program\n"), 101usize, AtomicBool::new(false));
        let r = self.with_programmer(|p| p.load_gowin(&fs, &mut |pr| {
            if pr.phase != Phase::Sending || pr.bytes_total == 0 { return; }
            let pct = pr.bytes_done * 100 / pr.bytes_total / 10 * 10;
            if pct != last { last = pct; out.push_str(&format!("Load SRAM: {pct}%\n")); }
        }, &cancel));
        match r {
            Ok(Ok(rep)) => {
                out.push_str(&format!("ir: gowin status 0x{:08x}, the design has started, done 1\n", rep.ir_status));
                out.push_str(&format!("Done ({} bytes, {:.1} s, backend {})\n", rep.bytes, rep.secs, if matches!(self.source, Source::Model(_)) { "d2xx-sim: SIMULATED, nothing was loaded on any board" } else { "d2xx" }));
                (out, 0)
            }
            Ok(Err(e)) | Err(e) => { out.push_str(&format!("{}\n", error_line(&e))); (out, 1) }
        }
    }

    fn load_text(&mut self, bit: &Path) -> (String, i32) {
        if bit.extension().is_some_and(|x| x.eq_ignore_ascii_case("fs")) { return self.load_fs_text(bit); }
        let b = match bitfile::read(bit) { Ok(b) => b, Err(e) => return (format!("{}\n", error_line(&e)), 1) };
        let mut out = String::from("load program\n");
        let mut last_pct = 101usize;
        let cancel = AtomicBool::new(false);
        let r = self.with_programmer(|p| {
            // the file's own part must be the board's part (an old .bit of another part is refused before anything is sent)
            let d = p.detect()?;
            let file_part = hw::base_part(&b.part);
            if let Some(bp) = d.part { if !file_part.is_empty() && file_part != bp { return Err(LdrError::BitfileInvalid(format!("the bitstream is for {file_part} but the board is an {bp}: nothing was sent"))); } }
            let mut lines = String::new();
            let rep = p.load(&b, &mut |pr| {
                if pr.phase == Phase::Sending && pr.bytes_total > 0 {
                    let pct = pr.bytes_done * 100 / pr.bytes_total / 10 * 10;
                    if pct != last_pct { last_pct = pct; lines.push_str(&format!("Load SRAM: {pct}%\n")); }
                }
            }, &cancel)?;
            Ok((lines, rep))
        });
        match r {
            Ok(Ok((lines, rep))) => {
                out.push_str(&lines);
                let ir = rep.ir_status;
                out.push_str(&format!("ir: {:x} isc_done {:x} isc_ena {:x} init {:x} done {:x}\n", ir & 3, (ir >> 2) & 1, (ir >> 3) & 1, (ir >> 4) & 1, (ir >> 5) & 1));
                out.push_str(&format!("Done ({} bytes, {:.1} s, TCK {:.2} MHz, backend {})\n", rep.bytes, rep.secs, rep.tck_hz as f64 / 1e6, if matches!(self.source, Source::Model(_)) { "d2xx-sim: SIMULATED, nothing was loaded on any board" } else { "d2xx" }));
                (out, 0)
            }
            Ok(Err(e)) | Err(e) => { out.push_str(&format!("{}\n", error_line(&e))); (out, 1) }
        }
    }
}

/// Text for a failed detect that `hw::classify` maps: no listed channel -> NoBoard, no FPGA on the chain -> NoFpgaOnChain (frequency line only),
/// everything else -> Unknown with the `Error: LDR-00x` line (its hint is shown to the student).
fn no_device_text(e: &LdrError, tck: u32) -> String {
    match e {
        LdrError::NoFpgaOnChain { .. } => format!("Jtag frequency : requested {:.2}MHz -> real {:.2}MHz\nLDR-005 raw {}\n", tck as f64 / 1e6, tck as f64 / 1e6, e),
        // channel B is there but not A: the board is plugged in, so not "no board"; the hint names the other driver
        LdrError::NoDevice { other_driver: true, .. } => format!("{}\n", error_line(e)),
        LdrError::NoDevice { .. } => format!("unable to open ftdi device: -3 (device not found)\n{}\n", error_line(e)),
        _ => format!("{}\n", error_line(e)),
    }
}

impl Loader for D2xxLoader {
    fn exe_label(&self) -> &'static str { "similera-loader (d2xx)" }
    fn for_part(&mut self, part: &str) { self.part = part.to_string(); }
    fn run(&mut self, args: &[String], _timeout: Duration, run: &mut Option<Run>) -> LoaderRun {
        self.calls.push(args.to_vec());
        let t0 = Instant::now();
        let (text, rc) = if args.iter().any(|a| a == "--scan-usb") {
            match self.scan_text() { Ok(t) => (t, 0), Err(e) => (format!("{}\n", error_line(&e)), 1) }
        } else if args.iter().any(|a| a == "--detect") {
            let t = self.detect_text();
            let rc = if hw::parse_idcode(&t).is_some() { 0 } else { 1 };
            (t, rc)
        } else {
            match args.iter().rev().find(|a| !a.starts_with('-')) {
                Some(f) if Path::new(f).extension().map_or(false, |x| x.eq_ignore_ascii_case("bit") || x.eq_ignore_ascii_case("fs")) => self.load_text(Path::new(f)),
                _ => ("Error: LDR-007: no bitstream file (.bit or .fs) named in the load command -- Generate the bitstream and load the file of the project's build folder.\n".to_string(), 1),
            }
        };
        let secs = t0.elapsed().as_secs_f32();
        let exe = PathBuf::from("similera-loader (d2xx)");
        let cwd = PathBuf::from(".");
        let slog = run.as_mut().and_then(|r| { r.write_step_script(r.steps.len() as u32 + 1, "d2xx", &exec::step_script(&exe, args, &cwd, None, None)); r.begin_step("d2xx").ok() });
        if let Some(l) = slog.as_ref() { l.push_raw(text.as_bytes(), false); }
        if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) { r.end_step(l, Some(rc), secs); }
        if let Some(r) = run.as_ref() { r.record(&CmdRecord { format: 1, t: timeutil::now().iso(), tool: "d2xx".into(), exe: "similera-loader (d2xx)".into(), args: args.to_vec(), cwd: ".".into(), rc: Some(rc), secs: (secs * 10.0).round() / 10.0, env: "minimal".into() }); }
        LoaderRun { rc: Some(rc), text, secs, started: true, timed_out: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use similera_loader::bitfile as bf;

    fn temp_bit(tag: &str, part: &str) -> PathBuf {
        let d = crate::fsx::temp_dir().join(format!("similera-d2xx-{tag}-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let p = d.join("t.bit");
        crate::fsx::write(&p, bf::build("t", part, "d", "t", &bf::fake_config_data(3000))).unwrap();
        p
    }

    #[test]
    fn model_detect_is_classified_ready() {
        let mut l = D2xxLoader::model(SimCfg::default());
        let d = hw::detect(&mut l, &mut None);
        assert!(matches!(d.state, hw::BoardState::Ready { idcode: 0x0363_1093, .. }), "{:?}\n{}", d.state, d.detect_text);
        assert_eq!(d.devices.len(), 1);
        assert_eq!(hw::guard(&d.state, "xc7a100tcsg324-1"), hw::Guard::Match { part: "xc7a100t".into() });
    }

    #[test]
    fn model_program_loads_and_reports_done() {
        let bit = temp_bit("ok", "xc7a100tcsg324-1");
        let mut l = D2xxLoader::model(SimCfg::default());
        let r = hw::program(&mut l, &mut None, &bit, "xc7a100tcsg324-1", false);
        assert_eq!(r.outcome, hw::Outcome::Loaded { done: true }, "{:?}", r.load.map(|x| x.text));
        assert!(r.load.unwrap().text.contains("SIMULATED"));
    }

    #[test]
    fn a_bit_file_for_another_part_is_refused_before_anything_is_sent() {
        let bit = temp_bit("part", "xc7a35tcsg324-1");
        let mut l = D2xxLoader::model(SimCfg::default());
        let r = hw::program(&mut l, &mut None, &bit, "xc7a100tcsg324-1", false);
        match r.outcome { hw::Outcome::LoadFailed { rc: Some(1), .. } => {} other => panic!("{other:?}") }
        assert!(r.load.unwrap().text.contains("nothing was sent"));
    }

    #[test]
    fn no_fpga_and_no_device_map_to_the_existing_states() {
        let mut l = D2xxLoader::model(SimCfg { no_fpga: true, stuck_tdo: false, ..SimCfg::default() });
        let d = hw::detect(&mut l, &mut None);
        assert_eq!(d.state, hw::BoardState::NoFpgaOnChain, "{}", d.detect_text);
        let t = no_device_text(&LdrError::NoDevice { listed: vec![], other_driver: false }, DEFAULT_TCK_HZ);
        assert_eq!(hw::classify(&t, ""), hw::BoardState::NoBoard);
    }

    #[test]
    fn dll_missing_and_other_errors_reach_the_student_with_their_hint_and_no_driver_step() {
        let t = no_device_text(&LdrError::DllMissing { tried: "ftd2xx.dll".into(), why: "not found".into() }, DEFAULT_TCK_HZ);
        let s = hw::classify(&t, "");
        let hint = s.hint();
        assert!(matches!(s, hw::BoardState::Unknown(_)), "{s:?}");
        assert!(hint.contains("ftd2xx.dll") && !hint.to_lowercase().contains("driver step") && !hint.to_lowercase().contains("zadig"), "{hint}");
        assert!(s.hint().starts_with("FTDI's driver library"), "the LDR hint is shown as written: {hint}");
    }

    #[test]
    fn the_tang_nano_takes_its_own_file_and_no_other() {
        use similera_loader::sim::GowinSim;
        let d = crate::fsx::temp_dir().join(format!("similera-d2xx-fs-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap();
        let (t, fs) = (gowin::fake_fs(0x1100_481b, 40, 32), d.join("t.fs"));
        crate::fsx::write(&fs, &t).unwrap();
        let model = || D2xxLoader::model(SimCfg { idcode: 0x1100_481b, expect: Some(gowin::parse(&t).unwrap().data), gowin: Some(GowinSim { checksum: 0xBEEF, ..Default::default() }), ..SimCfg::default() });
        let part = "GW1NR-LV9QN88PC6/I5";
        let r = hw::program(&mut model(), &mut None, &fs, part, false);
        assert_eq!(r.outcome, hw::Outcome::Loaded { done: true }, "{:?}", r.load.map(|x| x.text));
        // a Nexys project with the Tang board connected, and the Tang project with a Nexys
        let bit = temp_bit("tang", "xc7a100tcsg324-1");
        assert!(matches!(hw::program(&mut model(), &mut None, &bit, "xc7a100tcsg324-1", true).outcome, hw::Outcome::Refused { id: "HW-001", .. }));
        assert!(matches!(hw::program(&mut D2xxLoader::model(SimCfg::default()), &mut None, &fs, part, true).outcome, hw::Outcome::Refused { id: "HW-001", .. }));
        // a cut-off file and a .bit of the other family
        crate::fsx::write(&fs, &t[..t.len() / 2]).unwrap();
        for f in [&fs, &bit] { let r = hw::program(&mut model(), &mut None, f, part, false); assert!(matches!(r.outcome, hw::Outcome::LoadFailed { .. }), "{:?}", r.outcome); }
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn missing_bit_file_and_bad_file() {
        let mut l = D2xxLoader::model(SimCfg::default());
        let r = l.run(&["-c".into(), "digilent".into(), "C:/no/such/file.bit".into()], Duration::from_secs(1), &mut None);
        assert_eq!(r.rc, Some(1));
        assert!(r.text.contains("LDR-007"));
    }
}
