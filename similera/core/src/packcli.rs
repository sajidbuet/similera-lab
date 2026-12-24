// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Command line of the packs (spec 5.1.6, 5.1.8, GS-13):
//   similera-cli validate-pack <folder> [--allow-missing-chipdb] [--bundle <dir>] [--packs <dir>]     exit 0 valid (warnings allowed), 5 any PCK Error
//   similera-cli packs list [--packs <dir>] [--boards <dir>] [--bundle <dir>]                         exit 0
//   similera-cli new-board --xdc <file> | --csv <file> --device-pack <id> --part <part> --licence <text> --out <dir> [--id <id>] [--title <t>]
//        [--vendor <v>] [--svg <file>] [--clock <port> --clock-mhz <n>] [--packs <dir>]                exit 0 valid, 5 refused or invalid, 2 usage
use crate::fsx::PathExt as _;
use crate::boardwiz::{self, BoardSpec};
use crate::bundle::{self, Tools};
use crate::pack::{self, ChipdbState, CheckOpts, CheckReport, DevicePack, EntryState, PackError};
use std::path::{Path, PathBuf};

fn opt(a: &[String], name: &str) -> Option<String> { a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned() }
fn flag(a: &[String], name: &str) -> bool { a.iter().any(|x| x == name) }

fn tools_of(a: &[String]) -> Tools {
    let explicit = opt(a, "--bundle").map(PathBuf::from);
    let root = bundle::find(explicit.as_deref()).unwrap_or_else(|| PathBuf::from("."));
    Tools::from_bundle(&root)
}

/// The text of a report: kind, id, parts, chip databases, `data-only` or `needs a release`, then every message, then the verdict.
pub fn render_report(rep: &CheckReport, dir: &Path, needs_release: &[String]) -> String {
    let mut o = format!("validate-pack: {}\nkind: {}   id: {}\n", dir.display(), if rep.kind.is_empty() { "?" } else { &rep.kind }, if rep.id.is_empty() { "?" } else { &rep.id });
    if !rep.parts.is_empty() { o.push_str(&format!("parts: {}\n", rep.parts.join(", "))); }
    for c in &rep.chipdb {
        let s = match c.state { ChipdbState::Verified => "sha256 ok".to_string(), ChipdbState::Skipped => "chipdb: not present (skipped)".to_string(), ChipdbState::Mismatch => "MISMATCH".to_string(), ChipdbState::Missing => "MISSING".to_string(), ChipdbState::OptionalAbsent => "optional, not installed".to_string() };
        o.push_str(&format!("chipdb {}: {s}\n", c.id));
    }
    if rep.kind == "device" && rep.errors.is_empty() { o.push_str(&if needs_release.is_empty() { "data-only\n".to_string() } else { format!("needs a release: {}\n", needs_release.join(", ")) }); }
    for e in rep.all() { o.push_str(&format!("{} {} {}: {}\n", e.id, if e.is_error() { "Error" } else { "Warning" }, e.key, e.text)); }
    o.push_str(&if rep.errors.is_empty() { format!("result: valid ({} warning(s))\n", rep.warnings.len()) } else { format!("result: refused ({} error(s))\n", rep.errors.len()) });
    o
}

/// Device packs a board pack is checked against: `--packs <dir>` (every pack folder in it), else the `packs` folder next to the `boards` folder
/// that holds the board, else the pack built into the program.
fn devices_for(a: &[String], board_dir: &Path) -> Vec<DevicePack> {
    let dir = opt(a, "--packs").map(PathBuf::from).or_else(|| board_dir.parent().and_then(|b| b.parent()).map(|r| r.join("packs")).filter(|p| p.fs_is_dir()));
    let mut v = dir.map(|d| boardwiz::load_devices(&d)).unwrap_or_default();
    if v.is_empty() { if let Ok(p) = DevicePack::parse(pack::ARTIX7_PACK_JSON) { v.push(p); } }
    v
}

pub fn validate_cli(a: &[String]) -> i32 {
    let usage = "usage: similera-cli validate-pack <folder> [--allow-missing-chipdb] [--bundle <dir>] [--packs <dir>]   (exit 0 valid, 5 invalid, 2 usage)";
    let Some(dir) = a.first().filter(|d| !d.starts_with("--")).map(PathBuf::from) else { eprintln!("{usage}"); return 2 };
    if !dir.fs_is_dir() { eprintln!("{}: not a folder\n{usage}", dir.display()); return 2; }
    let mut opts = CheckOpts { allow_missing_chipdb: flag(a, "--allow-missing-chipdb"), ..Default::default() };
    if let Some(b) = opt(a, "--bundle") { opts.chipdb_dirs.push(PathBuf::from(b).join("data").join("chipdb")); }
    let (has_p, has_b) = (dir.join("pack.json").fs_is_file(), dir.join("board.json").fs_is_file());
    let (rep, needs) = match (has_p, has_b) {
        (true, false) => { let (p, r) = pack::check_device_pack(&dir, &opts); (r, p.map(|p| p.needs_release).unwrap_or_default()) }
        (false, true) => (pack::check_board_pack(&dir, &devices_for(a, &dir)), vec![]),
        _ => (pack::load_and_check(&dir, &opts, &[]), vec![]),
    };
    print!("{}", render_report(&rep, &dir, &needs));
    if rep.ok() { 0 } else { 5 }
}

/// `packs write-default-xdc <board-folder>`: writes `default.xdc` from the pin table of `board.json` (for an instructor who edited the table).
fn write_default_xdc(a: &[String]) -> i32 {
    let Some(dir) = a.get(1).filter(|d| !d.starts_with("--")).map(PathBuf::from) else { eprintln!("usage: similera-cli packs write-default-xdc <board-folder>"); return 2 };
    let text = match crate::fsx::read_to_string(dir.join("board.json")) { Ok(t) => t, Err(e) => { eprintln!("cannot read {}: {e}", dir.join("board.json").display()); return 2 } };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { eprintln!("board.json is not valid JSON"); return 2 };
    let Some(res) = v["resources"].as_array() else { eprintln!("board.json has no resources"); return 2 };
    let xdc = boardwiz::xdc_text(v["id"].as_str().unwrap_or(""), v["title"].as_str().unwrap_or(""), res, v.get("clock").filter(|c| !c.is_null()));
    match crate::fsx::write(dir.join("default.xdc"), &xdc) { Ok(_) => { println!("wrote {} ({} lines)", dir.join("default.xdc").display(), xdc.lines().count()); if v["default_xdc"].is_null() { println!("note: board.json has `\"default_xdc\": null`; set it to \"default.xdc\""); } 0 } Err(e) => { eprintln!("cannot write: {e}"); 2 } }
}

pub fn packs_cli(a: &[String]) -> i32 {
    if a.first().map(|s| s.as_str()) == Some("write-default-xdc") { return write_default_xdc(a); }
    if a.first().map(|s| s.as_str()) != Some("list") { eprintln!("usage: similera-cli packs list [--packs <dir>] [--boards <dir>] [--bundle <dir>]\n       similera-cli packs write-default-xdc <board-folder>"); return 2; }
    let t = tools_of(a);
    let reg = match (opt(a, "--packs"), opt(a, "--boards")) {
        (Some(p), b) => { let p = PathBuf::from(p); let b = b.map(PathBuf::from).unwrap_or_else(|| p.join("..").join("boards")); pack::Registry::from_dirs(&p, &b, t) }
        (None, _) => pack::default_registry(&t),
    };
    println!("{:<7} {:<18} {:<11} {:<22} {}", "kind", "id", "state", "folder", "parts / part");
    for e in reg.listing() {
        let st = match e.state { EntryState::Ok => "ok", EntryState::Incomplete => "incomplete", EntryState::Refused => "REFUSED" };
        println!("{:<7} {:<18} {:<11} {:<22} {}", e.kind, e.id, st, e.folder, e.detail);
        if e.state == EntryState::Refused { for r in &e.reasons { println!("        {} {}: {}", r.id, r.key, r.text); } }
    }
    0
}

pub fn new_board_cli(a: &[String]) -> i32 {
    let usage = "usage: similera-cli new-board (--xdc <file> | --csv <file>) --device-pack <id> --part <part> --licence <text> --out <dir> [--id <id>] [--title <t>] [--vendor <v>] [--svg <file>] [--clock <port> --clock-mhz <n>] [--packs <dir>]";
    let (Some(dp), Some(part), Some(out)) = (opt(a, "--device-pack"), opt(a, "--part"), opt(a, "--out")) else { eprintln!("{usage}"); return 2 };
    let (src, is_csv) = match (opt(a, "--xdc"), opt(a, "--csv")) { (Some(x), None) => (x, false), (None, Some(c)) => (c, true), _ => { eprintln!("{usage}"); return 2 } };
    let text = match crate::fsx::read(&src) { Ok(b) => String::from_utf8_lossy(&b).to_string(), Err(e) => { eprintln!("cannot read {src}: {e}"); return 2 } };
    let xdc = if is_csv { boardwiz::csv_to_xdc(&text) } else { text };
    let out = PathBuf::from(out);
    let id = opt(a, "--id").unwrap_or_else(|| out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "board".into()));
    let name = Path::new(&src).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut spec = BoardSpec::new(out.clone(), &id, &dp, &part, &opt(a, "--licence").unwrap_or_default(), &name, &xdc);
    if let Some(t) = opt(a, "--title") { spec.title = t; }
    if let Some(v) = opt(a, "--vendor") { spec.vendor = v; }
    spec.clock_port = opt(a, "--clock");
    spec.clock_mhz = opt(a, "--clock-mhz").and_then(|s| s.parse().ok());
    if let Some(s) = opt(a, "--svg") { match crate::fsx::read_to_string(&s) { Ok(t) => spec.svg = Some(t), Err(e) => { eprintln!("cannot read {s}: {e}"); return 2 } } }
    let devices = match opt(a, "--packs") { Some(p) => boardwiz::load_devices(Path::new(&p)), None => { let r = pack::default_registry(&tools_of(a)); let mut v = vec![]; if let Ok(p) = DevicePack::parse(pack::ARTIX7_PACK_JSON) { v.push(p); } drop(r); v } };
    match boardwiz::create(&spec, &devices) {
        Ok(c) => {
            println!("wrote {} ({})", c.dir.display(), c.files.join(", "));
            for n in &c.notes { println!("note: {n}"); }
            print!("{}", render_report(&c.report, &c.dir, &[]));
            if c.report.ok() { 0 } else { 5 }
        }
        Err(e) => { print_err(&e); 5 }
    }
}

fn print_err(e: &PackError) { eprintln!("{} {}: {}", e.id, e.key, e.text); }
