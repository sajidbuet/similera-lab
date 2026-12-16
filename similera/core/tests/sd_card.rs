// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The microSD card (report 65 section 3.9, acceptance 2 to 7): the part and the packs, the protocol in the three simulator paths (Icarus,
// Verilator's timing testbench and the fast path give the same log byte for byte), the folder image, SDSC, the warnings, and insert and
// remove. The runs need the tool bundle (SIMILERA_BUNDLE); without it they say "skipped".
use similera_core::board::BoardPack;
use similera_core::boardsim::{self, fat, parts, BoardRun, Engine, RunOpts, SdSrc, SimSpec};
use similera_core::bundle::Tools;
use similera_core::project::Project;
use std::path::{Path, PathBuf};

/// The SHA-256 of the image `fat::folder_image` makes from `sd-demo/sdcard/` (checked with 7-Zip 24.08 on 2026-12-08).
const SDCARD_IMAGE_SHA256: &str = "6968a3bf6d44f7681068ce5f0f0d8c11f1b0ef476dec7ee0d731ebeb8abd0981";

fn fixtures() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
fn nexys() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() { if e.file_name() != "build" && e.file_name() != "runs" { copy_dir(&s, &d); } } else { std::fs::copy(&s, &d).unwrap(); }
    }
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-sd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// A fresh copy of `sd-demo` (with `edit` applied to its Verilog) and the bundle's tools.
fn scratch(tag: &str, edit: &dyn Fn(String) -> String) -> Option<(PathBuf, Tools)> {
    let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
    if !b.join("oss/bin/iverilog.exe").is_file() { return None; }
    let work = tmp(tag);
    copy_dir(&fixtures().join("sd-demo"), &work);
    let f = work.join("sd_demo.v");
    std::fs::write(&f, edit(std::fs::read_to_string(&f).unwrap())).unwrap();
    Some((work, Tools::from_bundle(&b)))
}
fn have(e: Engine, tools: &Tools) -> bool { e == Engine::Icarus || similera_core::vlt::find(&tools.root).map_err(|err| println!("skipped: {err}")).is_ok() }
/// A delay the fast path cannot take: the run uses Verilator's timing testbench.
fn with_delay(t: String) -> String { let i = t.rfind("endmodule").unwrap(); format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..]) }

/// The 1 MiB test image: a known pattern with `55 AA` at offset 510.
fn image(dir: &Path) -> PathBuf {
    let mut b: Vec<u8> = (0..1024 * 1024).map(|i: usize| (i * 7 + 3) as u8).collect();
    b[510] = 0x55;
    b[511] = 0xAA;
    let p = dir.join("card.img");
    std::fs::write(&p, b).unwrap();
    p
}
fn sum(b: &[u8]) -> String { format!("{:08x}", b.iter().map(|x| *x as u32).sum::<u32>()) }
fn pattern() -> Vec<u8> { (0..512).map(|i: usize| (i as u8) ^ 0x5A).collect() }

fn run(work: &Path, tools: &Tools, spec: &SimSpec) -> (BoardRun, String) {
    let p = Project::load(work).unwrap();
    let r = boardsim::run(&p, &nexys(), spec, tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
    assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
    let log = std::fs::read_to_string(work.join("build").join(boardsim::SD_LOG)).unwrap_or_default();
    (r, log)
}
fn spec(e: Engine, run_ns: u64, src: Option<SdSrc>) -> SimSpec {
    let mut s = SimSpec { run_ns, engine: e, ..Default::default() };
    if src.is_some() { s.timeline.sd_card().src = src; }
    s
}
/// The log's lines without their times (time, kind, rest).
fn events(log: &str) -> Vec<String> { log.lines().map(|l| l.split_once('\t').map_or(l, |x| x.1).to_string()).collect() }
fn leds(r: &BoardRun) -> String { boardsim::final_outputs(r).into_iter().find(|(n, _)| n == "LED").map(|x| x.1).unwrap_or_default() }

// ------------------------------------------------------------------------------------------------------------------------- acceptance 2
#[test]
fn the_part_binds_on_both_packs() {
    assert_eq!(parts::KINDS.len(), 13);
    let p = Project::load(&fixtures().join("sd-demo")).unwrap();
    for id in ["nexys_a7_100", "nexys_a7_50"] {
        let b = BoardPack::builtin(id).unwrap();
        assert_eq!(b.parts.len(), 17, "{id}");
        let m = boardsim::map(&p, &b);
        let sd = parts::first(&m, "sd-spi").unwrap_or_else(|| panic!("{id}: the card is not bound"));
        assert_eq!((sd.bit("sck"), sd.bit("cmd"), sd.bit("dat0"), sd.bit("cs"), sd.bit("cd"), sd.bit("reset")),
                   (Some("SD_SCK"), Some("SD_CMD"), Some("SD_DAT[0]"), Some("SD_DAT[3]"), Some("SD_CD"), Some("SD_RESET")), "{id}");
        assert_eq!(parts::vars(&m).iter().map(|v| v.target.as_str()).collect::<Vec<_>>(), vec!["similera_sd.ins"]);
        assert!(m.notes.iter().any(|n| n.contains("SD_CD is simulated as 1 = card inserted")), "{:?}", m.notes);
    }
    // the harness model is the card's text with the run-time `ins` port: the head was replaced
    let m = boardsim::map(&p, &nexys());
    let w = boardsim::harness::wrapper(&m, &[], "C:/b", false);
    assert!(w.contains("module similera_sd_spi_h #(parameter JNL") && w.contains(".JNL(\"C:/b/board_sd.jnl\")") && w.contains(".ins(similera_sd_ins)"), "{w}");
    assert!(!w.contains("integer ins = INS0"));
    // led4 has no port on the card's lines
    let led4 = boardsim::map(&Project::load(&fixtures().join("led4")).unwrap(), &nexys());
    assert!(!parts::has(&led4, "sd-spi"));
    assert_eq!(boardsim::sd_unbound_text(&nexys()), "the design has no port on the microSD card's lines (SD_SCK, SD_CMD, SD_DAT[0], SD_DAT[3])");
}

#[test]
fn card_sources_parse_and_are_checked() {
    let d = tmp("src");
    assert_eq!(boardsim::parse_sd("blank:64MiB", &d), Ok(SdSrc::Blank(64 << 20)));
    assert_eq!(boardsim::parse_sd("blank:1GiB", &d), Ok(SdSrc::Blank(1 << 30)));
    assert_eq!(boardsim::parse_sd("NONE", &d), Ok(SdSrc::None));
    assert!(boardsim::parse_sd("blank:2048MiB", &d).is_err() && boardsim::parse_sd("blank:0MiB", &d).is_err() && boardsim::parse_sd("nope", &d).is_err());
    std::fs::write(d.join("odd.img"), vec![0u8; 1000]).unwrap();
    std::fs::write(d.join("small.img"), vec![0u8; 4096]).unwrap();
    let card = |s: &str, hc: bool| boardsim::SdCard { src: Some(boardsim::parse_sd(s, &d).unwrap()), hc, inserted: vec![] };
    let e = boardsim::sd_resolve(&d, &d.join("build"), Some(&card("odd.img", true))).unwrap_err();
    assert!(e.contains("whole number of 512-byte blocks"), "{e}");
    let e = boardsim::sd_resolve(&d, &d.join("build"), Some(&card("small.img", true))).unwrap_err();
    assert!(e.contains("choose SDSC"), "{e}");
    let r = boardsim::sd_resolve(&d, &d.join("build"), Some(&card("small.img", false))).unwrap();
    assert_eq!((r.blocks, r.hc, r.present), (8, false, true));
    assert_eq!(r.plusargs()[1..], ["+similera_sd_blocks=8".to_string(), "+similera_sd_hc=0".into()]);
    // the default: a blank 64 MiB card when the project has no sdcard/ folder
    let r = boardsim::sd_resolve(&d, &d.join("build"), None).unwrap();
    assert_eq!((r.image.clone(), r.blocks, r.text.as_str()), (None, 131072, "SDHC, blank card of 64 MiB (the project has no sdcard/ folder)"));
    let r = boardsim::sd_resolve(&d, &d.join("build"), Some(&card("none", true))).unwrap();
    assert!(!r.present);
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 3
/// The protocol with an image on SDHC: the three paths give the same log, byte for byte; the journal holds block 100; Save card image merges
/// it; the source is not changed.
#[test]
fn the_three_paths_give_the_same_log() {
    let Some((work, tools)) = scratch("paths", &|t| t) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let img_dir = tmp("img");
    let img = image(&img_dir);
    let before = std::fs::read(&img).unwrap();
    let want: Vec<String> = [
        "cmd\t0\t00000000\t01", "cmd\t8\t000001aa\t01 000001aa", "cmd\t55\t00000000\t01", "cmd\t41\t40000000\t01", "cmd\t55\t00000000\t01",
        "cmd\t41\t40000000\t01", "cmd\t55\t00000000\t01", "cmd\t41\t40000000\t00", "cmd\t58\t00000000\t00 c0ff8000", "cmd\t17\t00000000\t00",
        &format!("read\t0\t{}", sum(&before[..512])), "cmd\t24\t00000064\t00", &format!("write\t100\t{}\t05", sum(&pattern())),
        "cmd\t17\t00000064\t00", &format!("read\t100\t{}", sum(&pattern())),
    ].iter().map(|s| s.to_string()).collect();
    let mut logs = vec![];
    for (name, e, edit) in [("icarus", Engine::Icarus, false), ("fast path", Engine::Verilator, false), ("timing testbench", Engine::Verilator, true)] {
        if !have(e, &tools) { continue; }
        if edit { std::fs::write(work.join("sd_demo.v"), with_delay(std::fs::read_to_string(fixtures().join("sd-demo/sd_demo.v")).unwrap())).unwrap(); }
        let (r, log) = run(&work, &tools, &spec(e, 3_000_000, Some(SdSrc::Image(img.clone()))));
        assert_eq!(events(&log), want, "{name}");
        assert_eq!(leds(&r), "1100000001010101", "{name}: LED[15], LED[14] and 55");
        let jnl = std::fs::read(work.join("build").join(boardsim::SD_JNL)).unwrap();
        assert_eq!((jnl.len(), &jnl[..4], &jnl[4..]), (516, &[0u8, 0, 0, 100][..], &pattern()[..]), "{name}: the journal");
        let out = work.join("saved.img");
        assert_eq!(boardsim::sd_save(&work.join("build"), &out), Ok(1));
        let saved = std::fs::read(&out).unwrap();
        assert_eq!((saved.len(), &saved[100 * 512..101 * 512], &saved[..512]), (before.len(), &pattern()[..], &before[..512]), "{name}: Save card image");
        logs.push((name, log));
    }
    assert_eq!(std::fs::read(&img).unwrap(), before, "the source is never written");
    for (name, log) in &logs[1..] { assert_eq!(log, &logs[0].1, "{name} against Icarus"); }
    println!("{} path(s) compared", logs.len());
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir_all(&img_dir);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 4
/// The folder image: 7-Zip lists the three files (long name, subfolder) and extracts the folder's bytes; the same folder gives the same image
/// (whose hash is stored, so the test checks something without 7-Zip).
#[test]
fn the_folder_image_is_a_fat16_card_7zip_reads() {
    let d = tmp("fat");
    let src = fixtures().join("sd-demo/sdcard");
    let a = fat::folder_image(&src, &d.join("a.img")).unwrap();
    let b = fat::folder_image(&src, &d.join("b.img")).unwrap();
    let (ha, hb) = (similera_core::pack::sha256_hex(&std::fs::read(&a.path).unwrap()), similera_core::pack::sha256_hex(&std::fs::read(&b.path).unwrap()));
    assert_eq!((a.bytes, ha.as_str()), (32 << 20, hb.as_str()));
    println!("image sha256 {ha}");
    assert_eq!(ha, SDCARD_IMAGE_SHA256);
    let img = std::fs::read(&a.path).unwrap();
    assert_eq!((img[510], img[511], img[0x1C2]), (0x55, 0xAA, 0x0E), "the MBR, one FAT16 (LBA) partition");
    // unchanged folder: not rebuilt
    assert!(!fat::folder_image(&src, &d.join("a.img")).unwrap().rebuilt);
    let z = PathBuf::from(r"C:\Program Files\7-Zip\7z.exe");
    if !z.is_file() { println!("7-Zip not found: the image's hash only"); return; }
    let l = std::process::Command::new(&z).arg("l").arg(&a.path).output().unwrap();
    let l = String::from_utf8_lossy(&l.stdout);
    for f in ["A long file name.txt", "HELLO.TXT", r"DATA\NUMBERS.BIN", "File System = FAT16"] { assert!(l.contains(f), "7z l: {f} missing:\n{l}"); }
    let x = d.join("x");
    let o = std::process::Command::new(&z).arg("x").arg("-y").arg(format!("-o{}", x.display())).arg(&a.path).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    for f in ["A long file name.txt", "HELLO.TXT", "DATA/NUMBERS.BIN"] { assert_eq!(std::fs::read(x.join(f)).unwrap(), std::fs::read(src.join(f)).unwrap(), "{f}"); }
    let _ = std::fs::remove_dir_all(&d);
}

/// The design reads block 0 of the folder's card: the MBR, `55 AA` at 510.
#[test]
fn the_design_reads_the_folder_cards_mbr() {
    let Some((work, tools)) = scratch("folder", &|t| t) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let (r, log) = run(&work, &tools, &spec(Engine::Icarus, 3_000_000, None));
    assert!(r.sd.as_ref().unwrap().text.starts_with("SDHC, folder sdcard/ (found in the project): FAT16 image of 32 MiB"), "{:?}", r.sd);
    let img = std::fs::read(work.join("build").join(boardsim::SD_BASE)).unwrap();
    assert!(events(&log).contains(&format!("read\t0\t{}", sum(&img[..512]))), "{log}");
    assert_eq!(leds(&r), "1100000001010101");
    let _ = std::fs::remove_dir_all(&work);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 5
#[test]
fn an_sdsc_card_takes_byte_addresses() {
    let Some((work, tools)) = scratch("sdsc", &|t| t) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let img = image(&work);
    let mut s = spec(Engine::Icarus, 3_000_000, Some(SdSrc::Image(img.clone())));
    s.timeline.sd_card().hc = false;
    // BYTE_ADDR = 1: block 100 at byte address 51,200
    s.overrides = vec![("BYTE_ADDR".into(), "1".into())];
    let (r, log) = run(&work, &tools, &s);
    let ev = events(&log);
    assert!(ev.contains(&"cmd\t58\t00000000\t00 80ff8000".to_string()), "CCS 0: {log}");
    assert!(ev.contains(&"cmd\t24\t0000c800\t00".to_string()) && ev.contains(&format!("write\t100\t{}\t05", sum(&pattern()))), "{log}");
    assert_eq!(leds(&r), "1100000001010101");
    // BYTE_ADDR = 0 on SDSC: CMD24 at byte 100, address error, nothing written
    s.overrides.clear();
    let (r, log) = run(&work, &tools, &s);
    let ev = events(&log);
    assert!(ev.contains(&"cmd\t24\t00000064\t20".to_string()) && !ev.iter().any(|e| e.starts_with("write")), "{log}");
    assert_eq!(std::fs::read(work.join("build").join(boardsim::SD_JNL)).unwrap().len(), 0);
    assert_eq!(u16::from_str_radix(&leds(&r), 2), Ok(0x6055), "LED[15] off (no match), LED[14] ready, LED[13] error");
    let _ = std::fs::remove_dir_all(&work);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 6
#[test]
fn the_card_warns_and_still_answers() {
    let Some((work, tools)) = scratch("warn", &|t| t) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let img = image(&work);
    for (param, value, text) in [("RESET_LOW", "0", "SD_RESET is not driven low"), ("INIT_CLOCKS", "8", "fewer than 74 clocks"), ("SLOW_DIV", "4", "SCK above 400 kHz")] {
        let mut s = spec(Engine::Icarus, 3_000_000, Some(SdSrc::Image(img.clone())));
        s.overrides = vec![(param.into(), value.into())];
        let (r, log) = run(&work, &tools, &s);
        let warns: Vec<&String> = r.msgs.iter().filter(|m| m.id == "BSIM-005").map(|m| &m.text).collect();
        assert_eq!(warns.len(), 1, "{param}: {warns:?}");
        assert!(warns[0].contains(text) && log.lines().any(|l| l.contains("\twarn\t") && l.contains(text)), "{param}: {warns:?}\n{log}");
        assert_eq!(leds(&r), "1100000001010101", "{param}: the card still answers");
    }
    let _ = std::fs::remove_dir_all(&work);
}

// ------------------------------------------------------------------------------------------------------------------------- acceptance 7
#[test]
fn a_removed_card_does_not_answer() {
    let Some((work, tools)) = scratch("insert", &|t| t) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
    let img = image(&work);
    let mut s = spec(Engine::Icarus, 3_000_000, Some(SdSrc::Image(img)));
    s.timeline.sd_insert(1_000_000, false);
    s.timeline.sd_insert(2_000_000, true);
    let (r, log) = run(&work, &tools, &s);
    let t = |l: &str| l.split('\t').next().unwrap().parse::<u64>().unwrap() / 1000;
    assert!(log.contains("1000000000\tcard\tremoved") && log.contains("2000000000\tcard\tinserted"), "{log}");
    assert!(!log.lines().any(|l| (1_000_000..2_000_000).contains(&t(l)) && l.contains("\tcmd\t")), "no command is answered while the card is out:\n{log}");
    let rp = boardsim::Replay::of_run(&r, s.run_ns).unwrap();
    use similera_core::value4::Bit4::{H, L};
    assert_eq!([500_000, 1_500_000, 2_500_000].map(|x| rp.res_at("sd_cd", x)), [Some(H), Some(L), Some(H)], "SD_CD follows");
    for x in (1_000_100..2_000_000).step_by(997) { assert_eq!(rp.res_at("sd_dat0", x), Some(H), "DAT0 released at {x} ns"); }
    let _ = std::fs::remove_dir_all(&work);
}
