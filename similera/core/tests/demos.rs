// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The all-features demos of report 69 (`fixtures/logo-breaker`, `fixtures/lab-station`), run through the CLI as a student's project would be:
// the logo is read from the FAT16 card, the game plays, the logos alternate per level, the high score and the calibration are kept in the flash
// across runs, the dashboard draws (at half size in the 320x240 simulation mode, 640x480 with SIM = 0), keys and buttons work, ping and the UDP status and commands work.
// The runs need the tool bundle (SIMILERA_BUNDLE) and, except the Icarus check, Verilator; without them they say "skipped".
use similera_core::boardsim::{self, VgaEvent};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() { if !["build", "runs", "board-state"].iter().any(|x| e.file_name() == *x) { copy_dir(&s, &d); } } else { std::fs::copy(&s, &d).unwrap(); }
    }
}
/// A fresh copy of `fixture` in the temp folder. The samples ask for a profile-guided build (board_pgo=1); the copy builds plainly (about
/// 43 s less a build), as the results are the same; the PGO test passes `--pgo`.
fn work(fixture: &str, tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-demos-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    copy_dir(&fixtures().join(fixture), &d);
    let pf = d.join("similera.proj");
    if let Ok(t) = std::fs::read_to_string(&pf) {
        let _ = std::fs::write(&pf, t.lines().filter(|l| !l.starts_with("board_pgo=")).map(|l| format!("{l}\r\n")).collect::<String>());
    }
    d
}
fn bundle() -> Option<PathBuf> {
    let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
    b.join("oss/bin/iverilog.exe").is_file().then_some(b)
}
fn have_verilator(b: &Path) -> bool { similera_core::vlt::find(b).map_err(|e| println!("skipped: {e}")).is_ok() }
/// `similera-cli board-sim <dir> --run <run> --engine <engine> --run-sim --bundle <b> <extra>`: the exit code and the output.
fn board_sim(dir: &Path, b: &Path, run: &str, engine: &str, extra: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli"))
        .args(["board-sim", dir.to_str().unwrap(), "--run", run, "--engine", engine, "--run-sim", "--bundle", b.to_str().unwrap(), "--vcd-cap-mb", "1000"])
        .args(extra).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
/// The whole serial lines of the run that start with `prefix` and have `len` characters, from the CLI's "serial from the board" line.
fn lines_of(out: &str, prefix: &str, len: usize) -> Vec<String> {
    let l = out.lines().find(|l| l.contains("serial from the board")).unwrap_or_else(|| panic!("no serial output\n{out}"));
    let q = &l[l.find('"').unwrap() + 1..];
    q.split("\\r\\n").filter(|s| s.starts_with(prefix) && s.len() == len).map(str::to_string).collect()
}
/// The logo breaker's lines ("LB F00030 ...").
fn lines(out: &str) -> Vec<String> { lines_of(out, "LB F", 64) }
/// The frames of the run in VGA mode `mode` (numbers).
fn frames_in(dir: &Path, mode: usize) -> Vec<u64> {
    let v = dir.join("build").join(boardsim::VGA_DIR);
    boardsim::vga_index(&std::fs::read_to_string(v.join(boardsim::VGA_INDEX)).unwrap()).iter()
        .filter_map(|e| match e { VgaEvent::Frame { n, mode: m, .. } if *m == mode => Some(*n), _ => None }).collect()
}
/// Frame `n` (`w` x `h`) as RGB pixels.
fn frame(dir: &Path, n: u64, w: u32, h: u32) -> Vec<[u8; 3]> {
    let v = dir.join("build").join(boardsim::VGA_DIR);
    let (px, bad) = boardsim::vga_frame(&std::fs::read_to_string(boardsim::vga_file(&v, n)).unwrap(), w, h);
    assert_eq!(bad, 0, "frame {n}");
    px.chunks(3).map(|c| [c[0], c[1], c[2]]).collect()
}
/// The value after `key` in a serial line ("H0001" -> "0001").
fn field<'a>(line: &'a str, key: &str) -> &'a str { line.split(' ').skip(1).find(|w| w.starts_with(key)).map(|w| &w[key.len()..]).unwrap_or_else(|| panic!("no {key} in {line}")) }
/// Frame `n` of the run's 320x240 frames: the pixels (RGB) of the wall's rows (14..148).
fn wall(dir: &Path, n: u64) -> Vec<[u8; 3]> {
    let v = dir.join("build").join(boardsim::VGA_DIR);
    let (px, bad) = boardsim::vga_frame(&std::fs::read_to_string(boardsim::vga_file(&v, n)).unwrap(), 320, 240);
    assert_eq!(bad, 0, "frame {n}");
    (14 * 320..148 * 320).map(|i| [px[i * 3], px[i * 3 + 1], px[i * 3 + 2]]).collect()
}

/// Logo breaker, three runs in one project (report 69 section 5):
///   1. 300 ms, autopilot (SW14), a level after two bricks: frames in the 320x240 simulation mode, a serial line each demo second, level 2
///      reached, and level 2's logo is the other picture (its colours differ from level 1's), with logo pixels on the wall in both;
///   2. 200 ms, one life, BTNL held: game over, the high score written to the flash (erase and program at FF0000h);
///   3. 40 ms: the high score is read back from the flash (kept in `board-state/` between runs).
#[test]
fn logo_breaker_reads_the_logos_alternates_them_and_keeps_the_high_score() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("logo-breaker", "lb");
    // 1
    let (code, out) = board_sim(&d, &b, "300ms", "verilator", &["--param", "CLEAR_N=2", "--set", "sw14=1@0"]);
    assert_eq!(code, 0, "{out}");
    let v = d.join("build").join(boardsim::VGA_DIR);
    let ev = boardsim::vga_index(&std::fs::read_to_string(v.join(boardsim::VGA_INDEX)).unwrap());
    let frames: Vec<u64> = ev.iter().filter_map(|e| match e { VgaEvent::Frame { n, mode, .. } if boardsim::VGA_MODES[*mode].w == 320 => Some(*n), _ => None }).collect();
    assert!(frames.len() >= 300, "{} frames of 320x240\n{out}", frames.len());
    let ls = lines(&out);
    assert!(ls.len() >= 10 && ls[0].starts_with("LB F00015 ") && ls[1].starts_with("LB F00030 "), "{ls:?}");   // 15 frames a demo second (report 74)
    let lv2 = ls.iter().position(|l| field(l, "V") == "02").unwrap_or_else(|| panic!("level 2 not reached: {ls:?}"));
    // the line before level 2's first one is at frame 15 * lv2 (still level 1); a frame a little before it
    let (f1, f2) = (15 * lv2 as u64 - 20, *frames.last().unwrap() - 2);
    let bg = [0x00, 0x22, 0x44];
    let (w1, w2) = (wall(&d, f1), wall(&d, f2));
    for (n, w) in [(f1, &w1), (f2, &w2)] { assert!(w.iter().filter(|p| **p != bg).count() > 8000, "frame {n}: too few logo pixels"); }
    let (c1, c2): (BTreeSet<_>, BTreeSet<_>) = (w1.iter().collect(), w2.iter().collect());
    assert!(c1 != c2 && c1.len() >= 6 && c2.len() >= 6, "frames {f1} / {f2}: colours {c1:?} / {c2:?}");
    // 2
    let (code, out) = board_sim(&d, &b, "200ms", "verilator", &["--param", "LIVES=1", "--set", "btnl=1@0"]);
    assert_eq!(code, 0, "{out}");
    let ls = lines(&out);
    let over = ls.iter().find(|l| field(l, "L") == "0").unwrap_or_else(|| panic!("no game over: {ls:?}"));
    let hi = field(over, "H").to_string();
    assert!(hi != "0000" && hi == field(over, "S"), "{over}");
    assert!(out.contains("cmd d8h ff0000h se") && out.contains("cmd 02h ff0000h pp 4"), "{out}");
    // 3
    let (code, out) = board_sim(&d, &b, "40ms", "verilator", &[]);
    assert_eq!(code, 0, "{out}");
    let ls = lines(&out);
    assert!(!ls.is_empty() && field(&ls[0], "H") == hi && field(&ls[0], "S") == "0000", "{ls:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Logo breaker with no card in the slot (the board build must run without one): the wall is the built-in logo (logo_rom.mem, copied into the
/// frame buffer when the card fails), the game runs on autopilot and the serial line goes out each demo second.
#[test]
fn logo_breaker_runs_without_a_card_from_its_built_in_logo() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("logo-breaker", "lbnocard");
    let (code, out) = board_sim(&d, &b, "100ms", "verilator", &["--sd", "none", "--set", "sw14=1@0"]);
    assert_eq!(code, 0, "{out}");
    let ls = lines(&out);
    assert!(ls.len() >= 3 && ls[0].starts_with("LB F00015 ") && field(&ls[0], "L") != "0", "{ls:?}");
    let v = d.join("build").join(boardsim::VGA_DIR);
    let ev = boardsim::vga_index(&std::fs::read_to_string(v.join(boardsim::VGA_INDEX)).unwrap());
    let last = ev.iter().filter_map(|e| match e { VgaEvent::Frame { n, mode, .. } if boardsim::VGA_MODES[*mode].w == 320 => Some(*n), _ => None }).last().unwrap();
    let w = wall(&d, last - 1);
    let bg = [0x00, 0x22, 0x44];
    assert!(w.iter().filter(|p| **p != bg).count() > 8000, "frame {}: too few logo pixels", last - 1);
    let _ = std::fs::remove_dir_all(&d);
}

/// Logo breaker with the Ethernet on (SW13): ping is answered, a UDP command is taken, and the status frame of the first demo second goes to the
/// PC's port 5005 (24 data bytes: "SIMILERA" and 16 bytes of state).
#[test]
fn logo_breaker_answers_ping_and_sends_its_status_over_udp() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("logo-breaker", "lbeth");
    let (code, out) = board_sim(&d, &b, "32ms", "verilator", &["--set", "sw13=1@0", "--eth-send", "3ms,ping", "--eth-send", "4ms,udp,5006,4c"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("board -> PC   78 bytes  IPv4 ICMP  192.168.1.10 -> 192.168.1.1  echo reply seq 1"), "{out}");
    assert!(out.contains("board -> PC   70 bytes  IPv4 UDP  192.168.1.10:5005 -> 192.168.1.1:5005  24 bytes of data"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Logo breaker in Icarus (a short run: the design elaborates with the board's models, and the flash's high score is read at the start).
#[test]
fn logo_breaker_runs_in_icarus() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = work("logo-breaker", "lbicarus");
    let (code, out) = board_sim(&d, &b, "300us", "icarus", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cmd 03h ff0000h read 4"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------------------- lab station
const YELLOW: [u8; 3] = [0xff, 0xff, 0x44];
/// The lab station's selected tile, from its yellow border (the left edges of the six tiles at x 0, 216, 432; y 200 and 380 of the 640x480
/// layout; halved in a frame `w` = 320 wide).
fn selected(px: &[[u8; 3]], w: usize) -> Vec<usize> {
    let s = 640 / w;
    [(0, 200), (216, 200), (432, 200), (0, 380), (216, 380), (432, 380)].iter().enumerate().filter(|(_, (x, y))| px[y / s * w + x / s] == YELLOW).map(|(i, _)| i).collect()
}

/// Lab station, four runs in one project:
///   1. 24 ms: frames in the 320x240 simulation mode (0.9 ms each; a demo second is 15 frames, 13.5 ms); the logo in the title bar; tile 1
///      selected; the CSV line of the first demo second, with the alarm from CONFIG.TXT (30);
///   2. 36 ms, BTNR pressed (4 ms: the buttons are read once a frame) and "45s" typed: tile 2 selected, the alarm 45 in the second CSV line, the calibration saved in the flash;
///   3. 24 ms: the alarm 45 read back from the flash (it wins over CONFIG.TXT);
///   4. 40 ms with SIM = 0: the board's 640x480 at 60 Hz.
#[test]
fn lab_station_draws_its_dashboard_and_keeps_the_calibration() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("lab-station", "ls");
    let csv = |out: &str| lines_of(out, "LS,F", 56);
    // 1
    let (code, out) = board_sim(&d, &b, "24ms", "verilator", &[]);
    assert_eq!(code, 0, "{out}");
    let fs = frames_in(&d, boardsim::VGA_SIM_MODE);
    assert!(fs.len() >= 20, "{fs:?}\n{out}");
    let px = frame(&d, *fs.last().unwrap(), 320, 240);
    let logo = (1..65).flat_map(|y| (0..160).map(move |x| (x, y))).filter(|(x, y)| px[y * 320 + x] != [0x00, 0x22, 0x44]).count();
    assert!(logo > 7_500, "logo pixels {logo}");
    assert_eq!(selected(&px, 320), vec![0]);
    let ls = csv(&out);
    assert!(ls.len() == 1 && ls[0].starts_with("LS,F00015,X+000,") && ls[0].ends_with(",A30"), "{ls:?}");
    // 2
    let (code, out) = board_sim(&d, &b, "36ms", "verilator", &["--press", "btnr@5ms+4ms", "--type", "45s@10ms"]);
    assert_eq!(code, 0, "{out}");
    let fs = frames_in(&d, boardsim::VGA_SIM_MODE);
    assert_eq!(selected(&frame(&d, *fs.last().unwrap(), 320, 240), 320), vec![1]);
    let ls = csv(&out);
    // (the first line, at 13.5 ms, may come while "45s" is still being typed)
    assert!(ls.len() == 2 && ls[1].ends_with(",A45"), "{ls:?}");
    assert!(out.contains("cmd d8h ff0000h se") && out.contains("cmd 02h ff0000h pp 4"), "{out}");
    // 3
    let (code, out) = board_sim(&d, &b, "24ms", "verilator", &[]);
    assert_eq!(code, 0, "{out}");
    let ls = csv(&out);
    assert!(ls.len() == 1 && ls[0].ends_with(",A45"), "{ls:?}");
    // 4
    let (code, out) = board_sim(&d, &b, "40ms", "verilator", &["--param", "SIM=0"]);
    assert_eq!(code, 0, "{out}");
    let fs = frames_in(&d, 0);
    assert!(!fs.is_empty(), "{out}");
    assert_eq!(selected(&frame(&d, fs[0], 640, 480), 640), vec![0]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Lab station with the Ethernet on (SW13): ping is answered, the UDP command '3' selects tile 3, and the status frame of the first demo second
/// goes to the PC's port 5005.
#[test]
fn lab_station_answers_ping_and_takes_a_udp_command() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("lab-station", "lseth");
    let (code, out) = board_sim(&d, &b, "36ms", "verilator", &["--set", "sw13=1@0", "--eth-send", "3ms,ping", "--eth-send", "4ms,udp,5006,33"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("board -> PC   78 bytes  IPv4 ICMP  192.168.1.10 -> 192.168.1.1  echo reply seq 1"), "{out}");
    assert!(out.contains("board -> PC   70 bytes  IPv4 UDP  192.168.1.10:5005 -> 192.168.1.1:5005  24 bytes of data"), "{out}");
    let fs = frames_in(&d, boardsim::VGA_SIM_MODE);
    assert_eq!(selected(&frame(&d, *fs.last().unwrap(), 320, 240), 320), vec![2]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Lab station in Icarus (a short run: the design elaborates with the board's models; the flash is read at the start).
#[test]
fn lab_station_runs_in_icarus() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let d = work("lab-station", "lsicarus");
    let (code, out) = board_sim(&d, &b, "300us", "icarus", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cmd 03h ff0000h read 4"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

/// "Waveform detail: coarse" (`--wave coarse`, report 74): the outputs are recorded every 4 clocks, the design still runs clock for clock, so
/// Lab station's first CSV line (decoded from the VCD at 115 200 baud) and its last frame are the same as with the exact waveform.
#[test]
fn lab_station_gives_the_same_serial_line_and_picture_with_the_coarse_waveform() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("lab-station", "lscoarse");
    let mut got = vec![];
    for w in ["full", "coarse"] {
        let (code, out) = board_sim(&d, &b, "20ms", "verilator", &["--wave", w]);
        assert_eq!(code, 0, "{out}");
        let ls = lines_of(&out, "LS,F", 56);
        let fs = frames_in(&d, boardsim::VGA_SIM_MODE);
        let n = *fs.last().unwrap();
        let vcd = std::fs::metadata(d.join("build").join("board.vcd")).map_or(0, |m| m.len());
        println!("{w}: {} frames, VCD {vcd} bytes, {ls:?}", fs.len());
        got.push((ls, n, frame(&d, n, 320, 240)));
    }
    assert!(got[0].0.len() == 1 && got[0].0 == got[1].0, "{:?} / {:?}", got[0].0, got[1].0);
    assert!(got[0].1 == got[1].1 && got[0].2 == got[1].2, "frame {} / {}", got[0].1, got[1].1);
    let _ = std::fs::remove_dir_all(&d);
}
/// A sample's Verilator program built with the bundle (report 74, `vlt-prebuild`): a copy of the project in another folder runs it without
/// a build, writes its model files into its own build folder, and gives the same serial line as a normal build; after an edit it builds again.
#[test]
fn a_prebuilt_lab_station_runs_in_another_folder_without_a_build() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d1 = work("lab-station", "pre1");
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(["vlt-prebuild", d1.to_str().unwrap(), "--bundle", b.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(d1.join("prebuilt/sim.exe").is_file() && std::fs::read_to_string(d1.join("prebuilt/manifest.txt")).unwrap().contains("key="));
    assert!(!d1.join("build").exists() && !d1.join("runs").exists(), "the prebuild leaves no build folder");
    // the project in another folder (as a student's copy of the sample)
    let d2 = d1.with_file_name(format!("{}-moved", d1.file_name().unwrap().to_string_lossy()));
    let _ = std::fs::remove_dir_all(&d2);
    copy_dir(&d1, &d2);
    let (code, out) = board_sim(&d2, &b, "20ms", "verilator", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("prebuilt program is used") && !out.contains("verilated in"), "{out}");
    assert!(d2.join("build").is_dir() && !d1.join("build").exists(), "the model files go to the copy's own build folder");
    let pre = lines_of(&out, "LS,F", 56);
    // a normal build gives the same line
    let d3 = work("lab-station", "pre3");
    let (code, out3) = board_sim(&d3, &b, "20ms", "verilator", &[]);
    assert_eq!(code, 0, "{out3}");
    assert!(!out3.contains("prebuilt program") && out3.contains("verilated in"), "{out3}");
    assert!(pre.len() == 1 && pre == lines_of(&out3, "LS,F", 56), "{pre:?} / {:?}", lines_of(&out3, "LS,F", 56));
    // an edit: the prebuilt program no longer matches
    let v = d2.join("lab_station.v");
    std::fs::write(&v, std::fs::read_to_string(&v).unwrap() + "\r\n// edited\r\n").unwrap();
    let (code, out) = board_sim(&d2, &b, "1ms", "verilator", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("prebuilt program is used") && out.contains("verilated in"), "{out}");
    for d in [d1, d2, d3] { let _ = std::fs::remove_dir_all(d); }
}
/// A profile-guided build (`--pgo`, project key board_pgo=1, report 74): the harness is built three times (plain, instrumented with a training
/// run, with the profile) and gives the same serial line and picture as the plain build.
#[test]
fn lab_station_gives_the_same_serial_line_and_picture_with_a_pgo_build() {
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let d = work("lab-station", "lspgo");
    let mut got = vec![];
    for extra in [&[][..], &["--pgo"][..]] {
        let (code, out) = board_sim(&d, &b, "20ms", "verilator", extra);
        assert_eq!(code, 0, "{out}");
        if !extra.is_empty() { assert!(out.contains("PGO done"), "{out}"); }
        let ls = lines_of(&out, "LS,F", 56);
        let n = *frames_in(&d, boardsim::VGA_SIM_MODE).last().unwrap();
        got.push((ls, n, frame(&d, n, 320, 240)));
    }
    assert!(got[0].0.len() == 1 && got[0].0 == got[1].0, "{:?} / {:?}", got[0].0, got[1].0);
    assert!(got[0].1 == got[1].1 && got[0].2 == got[1].2, "frame {} / {}", got[0].1, got[1].1);
    let _ = std::fs::remove_dir_all(&d);
}
// ------------------------------------------------------------------------------------------------------------------------- Live (report 74, T6)
/// T6, what a student sees in Live, measured on this PC (run alone; prints, asserts only that frames come):
/// `cargo test --release -p similera-core --test demos live_t6 -- --ignored --nocapture --test-threads 1`
///   - both samples: frames a wall second over 4 s, and the spread of the times between frames (the harness writes a frame's file, then
///     its index line; the GUI reads the index every 10 ms);
///   - Lab station: five presses of BTNR / BTNL (each held until it shows; BTNR stops at the right-hand column), the time from writing the
///     control file to the index line of the first frame that shows the next tile selected.
#[test]
#[ignore]
fn live_t6_frame_rate_evenness_and_click_to_frame() {
    use similera_core::board::BoardPack;
    use similera_core::boardsim::{Live, RunOpts, SimSpec, Timeline, Change, Engine};
    use similera_core::project::Project;
    use std::time::{Duration, Instant};
    let Some(b) = bundle() else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    if !have_verilator(&b) { return; }
    let tools = similera_core::bundle::Tools::from_bundle(&b);
    let board = BoardPack::builtin("nexys_a7_100").unwrap();
    for (fx, w) in [("logo-breaker", 320usize), ("lab-station", 320)] {
        let d = work(fx, &format!("t6-{fx}"));
        let p = Project::load(&d).unwrap();
        boardsim::vlt_build(&p, &board, &[], &tools, None, &mut |_| {}).unwrap();
        let m = boardsim::map(&p, &board);
        let fields = boardsim::live_fields(&m);
        let ctl = d.join("build").join("board_live.txt");
        let mut tl = Timeline::default();
        let mut seq = 1u64;
        std::fs::write(&ctl, boardsim::live_line(&m, &fields, seq, &tl, 0)).unwrap();
        let spec = SimSpec { live: Some(Live { ctl: similera_core::exec::fwd(&ctl), poll_ns: boardsim::LIVE_POLL_NS }), engine: Engine::Verilator, ..Default::default() };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (c2, p2, t2, b2) = (cancel.clone(), Project::load(&d).unwrap(), tools.clone(), board.clone());
        let h = std::thread::spawn(move || boardsim::run(&p2, &b2, &spec, &t2, &RunOpts { record: false, ..Default::default() }, Some(&c2), &mut |_| {}));
        let vdir = d.join("build").join(boardsim::VGA_DIR);
        let idx = vdir.join(boardsim::VGA_INDEX);
        // the frame lines seen so far, each with the wall time it was first seen (polled every 1 ms)
        let mut seen: Vec<(u64, Instant)> = vec![];
        let poll = |seen: &mut Vec<(u64, Instant)>| {
            let now = Instant::now();
            for e in boardsim::vga_index(&std::fs::read_to_string(&idx).unwrap_or_default()) {
                if let VgaEvent::Frame { n, .. } = e { if !seen.iter().any(|s| s.0 == n) { seen.push((n, now)); } }
            }
        };
        let t0 = Instant::now();
        while seen.len() < 5 { assert!(t0.elapsed().as_secs() < 120, "{fx}: no frames"); poll(&mut seen); std::thread::sleep(Duration::from_millis(1)); }
        let (n0, t1) = (seen.len(), Instant::now());
        while t1.elapsed() < Duration::from_secs(4) { poll(&mut seen); std::thread::sleep(Duration::from_millis(1)); }
        let n1 = seen.len();
        let fps = (n1 - n0) as f64 / t1.elapsed().as_secs_f64();
        let mut gaps: Vec<f64> = seen[n0..n1].windows(2).map(|w| (w[1].1 - w[0].1).as_secs_f64() * 1000.0).collect();
        gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |q: f64| gaps.get(((gaps.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0);
        println!("T6 {fx}: {fps:.1} frames a wall second; frame interval ms: min {:.0}, median {:.0}, 90 % {:.0}, max {:.0} ({} intervals)", pct(0.0), pct(0.5), pct(0.9), pct(1.0), gaps.len());
        assert!(fps > 0.0);
        if fx == "lab-station" {
            let btn = |n: &str| m.inputs().find(|x| x.bit.eq_ignore_ascii_case(n) || x.res.eq_ignore_ascii_case(n)).map(|x| x.bit.clone()).expect("button");
            let mut lat = vec![];
            for (k, want) in [("btnr", 1usize), ("btnr", 2), ("btnl", 1), ("btnl", 0), ("btnr", 1)] {
                tl.changes.push(Change { t_ns: 0, bit: btn(k), value: true });
                seq += 1;
                let tc = Instant::now();
                std::fs::write(&ctl, boardsim::live_line(&m, &fields, seq, &tl, 0)).unwrap();
                let mut got = None;
                while tc.elapsed() < Duration::from_secs(5) && got.is_none() {
                    poll(&mut seen);
                    for (n, at) in seen.iter().filter(|s| s.1 >= tc) {
                        let Ok(text) = std::fs::read_to_string(boardsim::vga_file(&vdir, *n)) else { continue };
                        let (px, bad) = boardsim::vga_frame(&text, w as u32, 240);
                        if bad > 0 { continue; }
                        let px: Vec<[u8; 3]> = px.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
                        if selected(&px, w) == vec![want] { got = Some((*at - tc).as_secs_f64() * 1000.0); break; }
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                lat.push(got.unwrap_or(f64::NAN));
                tl.changes.clear();
                seq += 1;
                std::fs::write(&ctl, boardsim::live_line(&m, &fields, seq, &tl, 0)).unwrap();
                std::thread::sleep(Duration::from_millis(400));
            }
            println!("T6 {fx}: BTNR / BTNL to the first frame showing it, ms: {}", lat.iter().map(|x| format!("{x:.0}")).collect::<Vec<_>>().join(", "));
        }
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = h.join().unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}