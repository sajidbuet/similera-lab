// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance of GS-13 (spec 43, 5.1.11): device packs and board packs, validation, discovery, selection, the flow through the packs and the
// New board wizard. Numbers refer to the list in 5.1.11.
//
// The fixtures (`tests/fixtures/packs-test`, `packs-broken`, `boards-test`, `boards-broken`) are written by `generate()` below from a small base
// pack and committed; the test `fixtures_match_the_generator` fails when a committed file differs from what the generator writes, and
// `SIMILERA_REGEN_FIXTURES=1 cargo test --test packs_gs13 regenerate` rewrites them. The base pack uses two 20-byte "chip databases".
//
//   (1) validate_artix7_with_and_without_chipdb     real chip databases copied from the bundle (SIMILERA_BUNDLE; skipped without it)
//   (2) nine_broken_device_packs                    exactly one Error each, the expected PCK id and the key named
//   (3) build_through_the_packs_and_snapshot        build of mini-cpu through the shipped folders: 3,825,892 bytes, snapshot, run.json (needs the bundle)
//   (4) dummy_pack_lists_and_refuses_a_build        listed by `packs list`; a build gives PCK-010, exit 5, no tool starts
//   (5) selection_errors_exit_5                     PCK-014, PCK-015, PCK-016
//   (7) nexys_boards_validate                       `validate-pack boards/nexys_a7_100` exit 0
//   (8) six_broken_board_packs                      one Error each
//   (9) default_xdc_equals_the_pin_table            and the pins of led4.xdc are found by name
//   (10) board_chooser_lists_dummy_boards           the part list follows the device pack of the board
//   (11) new_board_wizard_cli                       a board pack that validates, pins grouped by name pattern
//   (12) sentinel_and_idcode_rules                  the 50T board pack validates with PCK-009 (exit 0); `0xZZ` gives PCK-018 and exit 5
//   plus discovery: duplicate ids are both refused; refused packs are listed greyed with their reasons.
use serde_json::{json, Value};
use similera_core::bundle::Tools;
use similera_core::pack::{self, sha256_hex, CheckOpts, EntryState, Registry};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..") }
fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }
fn shipped_packs() -> PathBuf { root().join("packs") }
fn shipped_boards() -> PathBuf { root().join("boards") }
fn bundle() -> Option<PathBuf> { std::env::var("SIMILERA_BUNDLE").ok().map(PathBuf::from).filter(|b| b.join("xilinx").join("nextpnr-himbaechel.exe").exists()) }
fn fake_tools() -> Tools { Tools::from_bundle(Path::new("C:\\similera fake bundle")) }

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("similera-gs13-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cli(args: &[&str], env: &[(&str, &Path)]) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_similera-cli"));
    c.args(args).env_remove("SIMILERA_PACKS").env_remove("SIMILERA_BOARDS");
    for (k, v) in env { c.env(k, v); }
    let o = c.output().expect("run similera-cli");
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let t = dst.join(e.file_name());
        if e.path().is_dir() { copy_dir(&e.path(), &t); } else { std::fs::copy(e.path(), t).unwrap(); }
    }
}

// ------------------------------------------------------------------------------------------------------------------------ the generator

// a NUL byte makes git treat the files as binary: no line-end conversion can change their size or hash
const CHIPDB_A: &[u8] = b"SIMILERA TEST CHIPDB A\0\x01\x02";
const CHIPDB_B: &[u8] = b"SIMILERA TEST CHIPDB B!\0\x03\x04";
const SVG_OK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 40\" width=\"100\" height=\"40\"><rect x=\"1\" y=\"1\" width=\"98\" height=\"38\" fill=\"#d8e4f0\" stroke=\"#10305a\"/><text x=\"8\" y=\"24\" font-size=\"10\">mini board</text></svg>\n";

/// The base device pack `mini`: the flow of the Artix-7 pack, two fictitious parts, two tiny chip databases, no `Could not verify`.
fn base_device() -> Value {
    let mut v: Value = serde_json::from_str(pack::ARTIX7_PACK_JSON).unwrap();
    v["id"] = json!("mini");
    // the test packs keep revision 1 whatever the shipped Artix-7 pack's revision is (the board fixtures need 1..1)
    v["revision"] = json!(1);
    v["title"] = json!("Test pack (two fictitious parts, tiny chip databases)");
    v["family"] = json!("mini");
    v["parts"] = json!([
        { "name": "mini-a-1", "package": "pkg", "speed": "-1", "chipdb": "chipdb-mini-a", "build_only": false },
        { "name": "mini-b-1", "package": "pkg", "speed": "-1", "chipdb": "chipdb-mini-b", "build_only": true }]);
    v["chipdbs"] = json!([
        { "id": "chipdb-mini-a", "file": "chipdb/chipdb-mini-a.bin", "bytes": CHIPDB_A.len(), "sha256": sha256_hex(CHIPDB_A) },
        { "id": "chipdb-mini-b", "file": "chipdb/chipdb-mini-b.bin", "bytes": CHIPDB_B.len(), "sha256": sha256_hex(CHIPDB_B) }]);
    v["recipe"] = json!({ "doc": "none", "script": "none", "inputs": "test fixture" });
    v["flow"]["place_route"].as_object_mut().unwrap().remove("uarch_arg");
    v["programmer"]["idcodes"] = json!([{ "idcode": "0x03620093", "part": "mini-a" }, { "idcode": "0x03631093", "part": "mini-b" }]);
    v["requires"] = json!({ "tools": { "yosys": "0.69+212" } });
    v["fixture"] = json!({ "project": "none" });
    v
}

fn write_device(dir: &Path, v: &Value, a: bool, b: bool) {
    std::fs::create_dir_all(dir.join("chipdb")).unwrap();
    std::fs::write(dir.join("pack.json"), serde_json::to_string_pretty(v).unwrap() + "\n").unwrap();
    std::fs::write(dir.join("synth.ys.tpl"), pack::ARTIX7_SYNTH_TPL).unwrap();
    std::fs::write(dir.join("netlist.ys.tpl"), pack::ARTIX7_NETLIST_TPL).unwrap();
    if a { std::fs::write(dir.join("chipdb").join("chipdb-mini-a.bin"), CHIPDB_A).unwrap(); }
    if b { std::fs::write(dir.join("chipdb").join("chipdb-mini-b.bin"), CHIPDB_B).unwrap(); }
}

fn base_board_resources() -> Value {
    json!([
        { "id": "clk", "port": "clk", "base": "clk", "pin": "A1", "group": "clock_signal", "std": "LVCMOS33", "dir": "in", "label": "clk" },
        { "id": "led0", "port": "led[0]", "base": "led", "pin": "B1", "group": "leds", "std": "LVCMOS33", "dir": "out", "label": "led[0]", "index": 0 },
        { "id": "led1", "port": "led[1]", "base": "led", "pin": "C1", "group": "leds", "std": "LVCMOS33", "dir": "out", "label": "led[1]", "index": 1 },
        { "id": "sw0", "port": "sw[0]", "base": "sw", "pin": "D1", "group": "switches", "std": "LVCMOS33", "dir": "in", "label": "sw[0]", "index": 0 }])
}

fn base_board(id: &str, device: &str, part: &str) -> Value {
    json!({
        "pack_format": 1, "kind": "board", "revision": 1, "id": id, "title": format!("Test board {id}"), "vendor": "SIMILERA tests",
        "device_pack": { "id": device, "min_revision": 1, "max_revision": 1 },
        "part": { "name": part, "package": "pkg", "speed": "-1" },
        "clock": { "resource": "clk", "port": "clk", "pin": "A1", "mhz": 100.0, "std": "LVCMOS33" },
        "resources": base_board_resources(), "bank_voltage": "not recorded",
        "constraints": { "dialect": "xdc-one-property-per-line" },
        "licence": { "pin_data": "MIT (test fixture)", "notices": "NOTICES.md" },
        "programming": { "cable": "digilent", "board": "none", "usb": [], "modes": ["sram"] },
        "default_xdc": "default.xdc", "drawing": "board.svg", "examples": [], "status": { "tested_on_board": false, "incomplete": [] }
    })
}

fn write_board(dir: &Path, v: &Value, svg: &str, xdc_override: Option<&str>) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("board.json"), serde_json::to_string_pretty(v).unwrap() + "\n").unwrap();
    std::fs::write(dir.join("board.svg"), svg).unwrap();
    std::fs::write(dir.join("NOTICES.md"), "Test fixture of SIMILERA; no vendor data.\n").unwrap();
    let xdc = match xdc_override { Some(x) => x.to_string(), None => similera_core::boardwiz::xdc_text(v["id"].as_str().unwrap(), "test", v["resources"].as_array().unwrap(), Some(&v["clock"])) };
    std::fs::write(dir.join("default.xdc"), xdc).unwrap();
}

/// (folder name, device pack mutation) for the nine broken device packs; the folder name starts with the expected id.
fn broken_device_cases() -> Vec<(&'static str, Box<dyn Fn(&mut Value)>, bool, bool, Option<&'static str>)> {
    vec![
        ("pck-001-format-2", Box::new(|v: &mut Value| { v["pack_format"] = json!(2); }), true, true, None),
        ("pck-002-wrong-sha256", Box::new(|v: &mut Value| { v["chipdbs"][0]["sha256"] = json!("00".repeat(32)); }), true, true, None),
        ("pck-005-chipdb-missing", Box::new(|_v: &mut Value| {}), true, false, None),
        ("pck-005-path-traversal", Box::new(|v: &mut Value| { v["chipdbs"][1]["file"] = json!("../chipdb-mini-b.bin"); }), true, true, None),
        ("pck-006-unknown-tool", Box::new(|v: &mut Value| { v["flow"]["synth"]["tool"] = json!("evilbox"); }), true, true, None),
        ("pck-007-unknown-placeholder", Box::new(|v: &mut Value| { v["flow"]["place_route"]["args"].as_array_mut().unwrap().push(json!("{nonsense}")); }), true, true, None),
        ("pck-008-key-missing", Box::new(|v: &mut Value| { v.as_object_mut().unwrap().remove("family"); }), true, true, None),
        ("pck-017-kind-mismatch", Box::new(|v: &mut Value| { v["kind"] = json!("board"); }), true, true, None),
        ("pck-022-template-line", Box::new(|_v: &mut Value| {}), true, true, Some("!echo hello\n")),
    ]
}

fn broken_board_cases() -> Vec<(&'static str, Box<dyn Fn(&mut Value)>, Option<&'static str>, Option<&'static str>)> {
    vec![
        ("pck-011-no-licence", Box::new(|v: &mut Value| { v["licence"]["pin_data"] = json!(""); }), None, None),
        ("pck-012-revision-range", Box::new(|v: &mut Value| { v["device_pack"]["min_revision"] = json!(2); v["device_pack"]["max_revision"] = json!(2); }), None, None),
        ("pck-013-pin-twice", Box::new(|v: &mut Value| { v["resources"][2]["pin"] = json!("B1"); }), None, None),
        ("pck-019-no-clock", Box::new(|v: &mut Value| { v["clock"]["resource"] = json!("nope"); }), None, None),
        ("pck-020-svg-script", Box::new(|_v: &mut Value| {}), Some("<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script><foreignObject/><image href=\"data:image/png;base64,AAAA\"/></svg>\n"), None),
        ("pck-021-xdc-disagrees", Box::new(|_v: &mut Value| {}), None, Some("set_property PACKAGE_PIN A1 [get_ports clk]\nset_property PACKAGE_PIN Z9 [get_ports {led[0]}]\nset_property PACKAGE_PIN C1 [get_ports {led[1]}]\nset_property PACKAGE_PIN D1 [get_ports {sw[0]}]\n")),
    ]
}

/// Writes every fixture folder under `out` (`packs-test`, `packs-broken`, `boards-test`, `boards-broken`).
fn generate(out: &Path) {
    let mini = base_device();
    write_device(&out.join("packs-test").join("mini"), &mini, true, true);
    // the dummy pack: one fictitious part and no flow (a building project gets PCK-010)
    let mut dummy = base_device();
    dummy["id"] = json!("dummy");
    dummy["title"] = json!("Dummy pack (one fictitious part, no flow)");
    dummy["family"] = json!("dummy");
    dummy["parts"] = json!([{ "name": "dummy-1", "package": "pkg", "speed": "-1", "chipdb": "chipdb-mini-a", "build_only": true }]);
    dummy["chipdbs"] = json!([mini["chipdbs"][0].clone()]);
    dummy.as_object_mut().unwrap().remove("flow");
    dummy["programmer"]["idcodes"] = json!([]);
    let dd = out.join("packs-test").join("dummy");
    std::fs::create_dir_all(dd.join("chipdb")).unwrap();
    std::fs::write(dd.join("pack.json"), serde_json::to_string_pretty(&dummy).unwrap() + "\n").unwrap();
    std::fs::write(dd.join("chipdb").join("chipdb-mini-a.bin"), CHIPDB_A).unwrap();
    for (name, f, a, b, tpl_extra) in broken_device_cases() {
        let mut v = base_device();
        f(&mut v);
        let d = out.join("packs-broken").join(name);
        write_device(&d, &v, a, b);
        if let Some(extra) = tpl_extra { let t = std::fs::read_to_string(d.join("synth.ys.tpl")).unwrap(); std::fs::write(d.join("synth.ys.tpl"), format!("{t}\n{extra}")).unwrap(); }
    }
    // boards
    write_board(&out.join("boards-test").join("mini_board"), &base_board("mini_board", "mini", "mini-a-1"), SVG_OK, None);
    write_board(&out.join("boards-test").join("dummy_board"), &base_board("dummy_board", "dummy", "dummy-1"), SVG_OK, None);
    for (name, f, svg, xdc) in broken_board_cases() {
        let mut v = base_board("broken", "mini", "mini-a-1");
        f(&mut v);
        write_board(&out.join("boards-broken").join(name), &v, svg.unwrap_or(SVG_OK), xdc);
    }
}

fn files_of(d: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        if let Ok(rd) = std::fs::read_dir(d) { for e in rd.filter_map(|e| e.ok()) { let p = e.path(); if p.is_dir() { walk(base, &p, out); } else { out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap())); } } }
    }
    let mut v = vec![];
    walk(d, d, &mut v);
    v.sort();
    v
}

/// Line endings do not matter for the comparison (git may check files out with CRLF).
fn norm(b: &[u8]) -> Vec<u8> { b.iter().copied().filter(|c| *c != b'\r').collect() }

#[test]
fn regenerate() {
    if std::env::var("SIMILERA_REGEN_FIXTURES").is_err() { return; }
    for d in ["packs-test", "packs-broken", "boards-test", "boards-broken"] { let _ = std::fs::remove_dir_all(fixtures().join(d)); }
    generate(&fixtures());
}

#[test]
fn fixtures_match_the_generator() {
    let t = tmp("gen");
    generate(&t);
    for d in ["packs-test", "packs-broken", "boards-test", "boards-broken"] {
        let (a, b) = (files_of(&t.join(d)), files_of(&fixtures().join(d)));
        assert_eq!(a.iter().map(|x| &x.0).collect::<Vec<_>>(), b.iter().map(|x| &x.0).collect::<Vec<_>>(), "{d}: file lists differ (SIMILERA_REGEN_FIXTURES=1 cargo test --test packs_gs13 regenerate)");
        for (x, y) in a.iter().zip(b.iter()) { assert_eq!(norm(&x.1), norm(&y.1), "{d}/{} differs from the generator", x.0); }
    }
}

// ----------------------------------------------------------------------------------------------------------------------------- tests

fn lax() -> CheckOpts { CheckOpts::default() }
fn broken_devices() -> Vec<PathBuf> { let mut v: Vec<PathBuf> = std::fs::read_dir(fixtures().join("packs-broken")).unwrap().map(|e| e.unwrap().path()).collect(); v.sort(); v }
fn broken_boards() -> Vec<PathBuf> { let mut v: Vec<PathBuf> = std::fs::read_dir(fixtures().join("boards-broken")).unwrap().map(|e| e.unwrap().path()).collect(); v.sort(); v }
fn expected_id(d: &Path) -> String { d.file_name().unwrap().to_string_lossy().to_string()[..7].to_uppercase() }

#[test]
fn nine_broken_device_packs() {
    let dirs = broken_devices();
    assert_eq!(dirs.len(), 9, "the nine broken device packs of acceptance (2)");
    for d in dirs {
        let want = expected_id(&d);
        let (_, rep) = pack::check_device_pack(&d, &lax());
        let got: Vec<String> = rep.errors.iter().map(|e| format!("{} {}", e.id, e.key)).collect();
        assert_eq!(rep.errors.len(), 1, "{}: exactly one Error expected, got {got:?}", d.display());
        assert_eq!(rep.errors[0].id, want, "{}: {got:?}", d.display());
        assert!(!rep.errors[0].key.is_empty(), "the key must be named");
        // the same through the command line: exit 5 and the id in the text
        let (code, out) = cli(&["validate-pack", &d.to_string_lossy()], &[]);
        assert_eq!(code, 5, "{}: {out}", d.display());
        assert!(out.contains(&want), "{}: {out}", d.display());
    }
}

#[test]
fn good_test_packs_validate() {
    for (d, kind) in [("packs-test/mini", "device"), ("packs-test/dummy", "device")] {
        let p = fixtures().join(d);
        let (code, out) = cli(&["validate-pack", &p.to_string_lossy()], &[]);
        assert_eq!(code, 0, "{d}: {out}");
        assert!(out.contains(&format!("kind: {kind}")) && out.contains("data-only") && out.contains("sha256 ok"), "{d}: {out}");
    }
    for b in ["boards-test/mini_board", "boards-test/dummy_board"] {
        let p = fixtures().join(b);
        let (code, out) = cli(&["validate-pack", &p.to_string_lossy(), "--packs", &fixtures().join("packs-test").to_string_lossy()], &[]);
        assert_eq!(code, 0, "{b}: {out}");
        assert!(out.contains("result: valid (0 warning(s))"), "{b}: {out}");
    }
}

#[test]
fn six_broken_board_packs() {
    let dirs = broken_boards();
    assert_eq!(dirs.len(), 6, "the six broken board packs of acceptance (8)");
    let packs = fixtures().join("packs-test");
    for d in dirs {
        let want = expected_id(&d);
        let (code, out) = cli(&["validate-pack", &d.to_string_lossy(), "--packs", &packs.to_string_lossy()], &[]);
        assert_eq!(code, 5, "{}: {out}", d.display());
        let errs = out.lines().filter(|l| l.contains(" Error ")).count();
        assert_eq!(errs, 1, "{}: exactly one Error expected: {out}", d.display());
        assert!(out.contains(&want), "{}: {out}", d.display());
    }
}

#[test]
fn nexys_boards_validate() {
    // (7) the shipped 100T board validates; (12) the 50T board validates with PCK-009 only (exit 0)
    let (code, out) = cli(&["validate-pack", &shipped_boards().join("nexys_a7_100").to_string_lossy()], &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = cli(&["validate-pack", &shipped_boards().join("nexys_a7_50").to_string_lossy()], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("PCK-009"), "the 50T board pack is incomplete: {out}");
}

#[test]
fn validate_artix7_with_and_without_chipdb() {
    // (1) without the files: exit 5 and PCK-005 for the REQUIRED 100T database only (OQ-45: the 50T one is `optional`, DEC-49);
    //     with --allow-missing-chipdb: exit 0 and 'not present (skipped)'
    let t = tmp("artix");
    copy_dir(&shipped_packs().join("artix7"), &t.join("artix7"));
    let a = t.join("artix7");
    let (code, out) = cli(&["validate-pack", &a.to_string_lossy()], &[]);
    assert_eq!(code, 5, "{out}");
    assert_eq!(out.matches("PCK-005").count(), 1, "one PCK-005, for the required chip database: {out}");
    assert!(out.contains("chipdb chipdb-xc7a50t: optional, not installed"), "{out}");
    let (code, out) = cli(&["validate-pack", &a.to_string_lossy(), "--allow-missing-chipdb"], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("chipdb: not present (skipped)") && out.contains("data-only") && out.contains("optional, not installed"), "{out}");
    // with the real files copied from the bundle (tests/copy-chipdb.ps1 does the same by hand): the 100T one is required, the 50T one
    // is copied only when the bundle has it (the default bundle does not: DEC-49)
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set (real chip databases)"); return };
    let src100 = b.join("data").join("chipdb").join("chipdb-xc7a100t.bin");
    if !src100.is_file() { eprintln!("skipped: chipdb-xc7a100t.bin is not in the bundle"); return; }
    std::fs::create_dir_all(a.join("chipdb")).unwrap();
    std::fs::copy(&src100, a.join("chipdb").join("chipdb-xc7a100t.bin")).unwrap();
    let src50 = b.join("data").join("chipdb").join("chipdb-xc7a50t.bin");
    let has50 = src50.is_file();
    if has50 { std::fs::copy(&src50, a.join("chipdb").join("chipdb-xc7a50t.bin")).unwrap(); }
    let (code, out) = cli(&["validate-pack", &a.to_string_lossy()], &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.matches("sha256 ok").count(), if has50 { 2 } else { 1 }, "{out}");
    assert_eq!(out.contains("optional, not installed"), !has50, "{out}");
    assert!(out.contains("data-only") && out.contains("xc7a100tcsg324-1"), "{out}");
}

/// OQ-45: `validate-pack packs\artix7 --bundle <bundle>` exits 0 on the default bundle (100T chip database only) AND on a bundle that also has
/// the optional 50T one. Both layouts are built here from the real chip databases of SIMILERA_BUNDLE (hard links when possible).
#[test]
fn validate_artix7_exit_0_on_the_default_and_on_the_full_bundle() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set (real chip databases)"); return };
    let real = b.join("data").join("chipdb");
    let src100 = real.join("chipdb-xc7a100t.bin");
    if !src100.is_file() { eprintln!("skipped: chipdb-xc7a100t.bin is not in the bundle"); return; }
    let link = |from: &Path, to: &Path| { std::fs::create_dir_all(to.parent().unwrap()).unwrap(); if std::fs::hard_link(from, to).is_err() { std::fs::copy(from, to).unwrap(); } };
    let pack = shipped_packs().join("artix7");
    // default layout: 100T only
    let t = tmp("def-bundle");
    link(&src100, &t.join("data").join("chipdb").join("chipdb-xc7a100t.bin"));
    let (code, out) = cli(&["validate-pack", &pack.to_string_lossy(), "--bundle", &t.to_string_lossy()], &[]);
    assert_eq!(code, 0, "default bundle layout: {out}");
    assert!(out.contains("chipdb chipdb-xc7a100t: sha256 ok") && out.contains("chipdb chipdb-xc7a50t: optional, not installed"), "{out}");
    // full layout: both, only if the real bundle has the 50T one
    let src50 = real.join("chipdb-xc7a50t.bin");
    if src50.is_file() {
        let t2 = tmp("full-bundle");
        link(&src100, &t2.join("data").join("chipdb").join("chipdb-xc7a100t.bin"));
        link(&src50, &t2.join("data").join("chipdb").join("chipdb-xc7a50t.bin"));
        let (code, out) = cli(&["validate-pack", &pack.to_string_lossy(), "--bundle", &t2.to_string_lossy()], &[]);
        assert_eq!(code, 0, "full bundle layout: {out}");
        assert_eq!(out.matches("sha256 ok").count(), 2, "{out}");
    } else { eprintln!("note: the real bundle has no 50T chip database: the full layout was not exercised"); }
}

#[test]
fn sentinel_and_idcode_rules() {
    // (12) an IDCODE `0xZZ` is PCK-018 (exit 5); the sentinel is accepted and only makes the pack incomplete (PCK-009, exit 0)
    let t = tmp("idcode");
    copy_dir(&fixtures().join("packs-test").join("mini"), &t.join("p"));
    let p = t.join("p");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(p.join("pack.json")).unwrap()).unwrap();
    v["programmer"]["idcodes"][0]["idcode"] = json!("0xZZ");
    std::fs::write(p.join("pack.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let (code, out) = cli(&["validate-pack", &p.to_string_lossy()], &[]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-018"), "{out}");
    v["programmer"]["idcodes"][0]["idcode"] = json!("Could not verify");
    std::fs::write(p.join("pack.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let (code, out) = cli(&["validate-pack", &p.to_string_lossy()], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("PCK-009"), "{out}");
    // the sentinel in a field that does not allow it is PCK-008
    v["title"] = json!("Could not verify");
    std::fs::write(p.join("pack.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let (code, out) = cli(&["validate-pack", &p.to_string_lossy()], &[]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-008"), "{out}");
}

#[test]
fn discovery_lists_refuses_and_dummy_is_listed() {
    // folders: the shipped artix7, the two test packs, one broken pack and a copy of the mini pack under another folder name (same id)
    let t = tmp("disc");
    let packs = t.join("packs");
    copy_dir(&shipped_packs().join("artix7"), &packs.join("artix7"));
    copy_dir(&fixtures().join("packs-test").join("dummy"), &packs.join("dummy"));
    copy_dir(&fixtures().join("packs-test").join("mini"), &packs.join("mini"));
    copy_dir(&fixtures().join("packs-test").join("mini"), &packs.join("mini-copy"));
    copy_dir(&fixtures().join("packs-broken").join("pck-006-unknown-tool"), &packs.join("broken"));
    let boards = t.join("boards");
    copy_dir(&shipped_boards().join("nexys_a7_100"), &boards.join("nexys_a7_100"));
    copy_dir(&fixtures().join("boards-test").join("dummy_board"), &boards.join("dummy_board"));
    let reg = Registry::from_dirs(&packs, &boards, fake_tools());
    let state = |kind: &str, folder: &str| reg.listing().iter().find(|e| e.kind == kind && e.folder == folder).map(|e| e.state);
    assert_eq!(state("device", "artix7"), Some(EntryState::Incomplete), "artix7 has PCK-009 (an unverified IDCODE)");
    assert_eq!(state("device", "dummy"), Some(EntryState::Ok));
    assert_eq!(state("device", "broken"), Some(EntryState::Refused));
    // two folders with the id `mini`: both refused with PCK-003
    assert_eq!(state("device", "mini"), Some(EntryState::Refused));
    assert_eq!(state("device", "mini-copy"), Some(EntryState::Refused));
    assert!(reg.listing().iter().filter(|e| e.folder == "mini" || e.folder == "mini-copy").all(|e| e.reasons.iter().any(|r| r.id == "PCK-003")));
    let broken = reg.listing().iter().find(|e| e.folder == "broken").unwrap();
    assert!(broken.reasons.iter().any(|r| r.id == "PCK-006"), "the reason is listed: {:?}", broken.reasons);
    // boards: the 100T board is valid; the dummy board needs the dummy pack, which is valid
    assert_eq!(state("board", "nexys_a7_100"), Some(EntryState::Incomplete), "the drawing is missing: incomplete");
    assert_eq!(state("board", "dummy_board"), Some(EntryState::Ok));
    let ids: Vec<String> = reg.devices().iter().map(|d| d.id.clone()).collect();
    assert!(ids.contains(&"artix7".to_string()) && ids.contains(&"dummy".to_string()) && !ids.contains(&"mini".to_string()), "{ids:?}");
    // the same through the command line
    let (code, out) = cli(&["packs", "list", "--packs", &packs.to_string_lossy(), "--boards", &boards.to_string_lossy()], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("dummy") && out.contains("REFUSED") && out.contains("PCK-003") && out.contains("PCK-006"), "{out}");
}

#[test]
fn board_chooser_lists_dummy_boards() {
    // (10) the board chooser lists the dummy board next to the shipped one; with a board chosen only the parts of its device pack are offered
    let t = tmp("choose");
    let (packs, boards) = (t.join("packs"), t.join("boards"));
    copy_dir(&shipped_packs().join("artix7"), &packs.join("artix7"));
    copy_dir(&fixtures().join("packs-test").join("dummy"), &packs.join("dummy"));
    copy_dir(&shipped_boards().join("nexys_a7_100"), &boards.join("nexys_a7_100"));
    copy_dir(&fixtures().join("boards-test").join("dummy_board"), &boards.join("dummy_board"));
    let reg = Registry::from_dirs(&packs, &boards, fake_tools());
    let bs = pack::PackResolver::boards(&pack::DiskResolver(reg.clone()));
    assert!(bs.iter().any(|b| b.id == "nexys_a7_100") && bs.iter().any(|b| b.id == "dummy_board"), "{bs:?}");
    for b in &bs {
        let parts: Vec<String> = reg.parts_of(&b.device_pack).iter().map(|p| p.name.clone()).collect();
        assert!(parts.contains(&b.part), "the part of {} is among the parts of its device pack {}: {parts:?}", b.id, b.device_pack);
        if b.id == "nexys_a7_100" { assert!(!parts.contains(&"dummy-1".to_string()), "{parts:?}"); }
        if b.id == "dummy_board" { assert_eq!(parts, vec!["dummy-1".to_string()]); }
    }
    assert!(reg.board_pack("dummy_board").is_some(), "the pin data of a discovered board is readable");
    // report 61 L3: the registry keeps each board's folder, where its drawing (`layout.json`) is read; a built-in board has none
    assert_eq!(reg.board_dir("nexys_a7_100"), Some(boards.join("nexys_a7_100").as_path()));
    assert!(Registry::builtin(fake_tools()).board_dir("nexys_a7_100").is_none());
}

#[test]
fn wizard_lists_the_installed_boards() {
    // the New Project wizard's board chooser (np::boards) follows the installed registry: the dummy board is offered, with the build-only flag of its part
    use similera_core::newproject as np;
    let reg = Registry::from_dirs(&fixtures().join("packs-test"), &fixtures().join("boards-test"), fake_tools());
    pack::install_registry(reg);
    let ids: Vec<String> = np::boards().iter().map(|b| b.id.clone()).collect();
    assert!(ids.contains(&"dummy_board".to_string()) && ids.contains(&"mini_board".to_string()), "{ids:?}");
    assert!(!ids.contains(&"nexys_a7_100".to_string()), "a board that is not installed is not offered: {ids:?}");
    let d = np::board_info("dummy_board").unwrap();
    assert_eq!((d.part.as_str(), d.build_only), ("dummy-1", true), "{d:?}");
    let m = np::board_info("mini_board").unwrap();
    assert!(!m.build_only && m.clock_pin == "A1", "{m:?}");
}

#[test]
fn default_xdc_equals_the_pin_table() {
    // (9) default.xdc of the shipped boards is what the pin table writes, and the pins of led4.xdc are found by name
    for b in ["nexys_a7_100", "nexys_a7_50"] {
        let dir = shipped_boards().join(b);
        let text = std::fs::read_to_string(dir.join("board.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let xdc = std::fs::read_to_string(dir.join("default.xdc")).unwrap_or_else(|_| panic!("{b}: no default.xdc"));
        assert!(pack::xdc_disagreements(&v, &xdc).is_empty(), "{b}: {:?}", pack::xdc_disagreements(&v, &xdc));
        let written = similera_core::boardwiz::xdc_text(v["id"].as_str().unwrap(), v["title"].as_str().unwrap(), v["resources"].as_array().unwrap(), Some(&v["clock"]));
        assert_eq!(similera_core::board::package_pins(&written), similera_core::board::package_pins(&xdc), "{b}: the file differs from what the table writes");
        assert!(xdc.contains("create_clock -period 10.000"), "{b}: the clock line");
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(shipped_boards().join("nexys_a7_100").join("board.json")).unwrap()).unwrap();
    let led4 = std::fs::read_to_string(fixtures().join("led4").join("led4.xdc")).unwrap();
    // by pin: every pin of led4.xdc is in the pack, and the port has the vendor's name (case aside); the design's clock port `clk` sits on the
    // pack's clock resource (the vendor calls it CLK100MHZ)
    let res = v["resources"].as_array().unwrap();
    for (port, pin) in similera_core::board::package_pins(&led4) {
        let r = res.iter().find(|r| r["pin"].as_str() == Some(pin.as_str())).unwrap_or_else(|| panic!("led4.xdc pin {pin} ({port}) is not in the pack"));
        let is_clock = r["id"] == v["clock"]["resource"];
        assert!(is_clock || r["port"].as_str().unwrap().eq_ignore_ascii_case(&port), "led4.xdc port {port} is on {pin}; the pack names that pin {}", r["port"]);
    }
}

#[test]
fn new_board_wizard_cli() {
    // (11) mini_cpu.xdc -> a board pack that validates, pins grouped by name pattern; a -dict XDC is accepted with a note (GS-10 exists)
    let t = tmp("wiz");
    let out = t.join("wizboard");
    let xdc = fixtures().join("mini-cpu").join("mini_cpu.xdc");
    let a = ["new-board", "--xdc", &xdc.to_string_lossy(), "--device-pack", "artix7", "--part", "xc7a100tcsg324-1", "--licence", "MIT (Digilent digilent-xdc)", "--out", &out.to_string_lossy()];
    let (code, text) = cli(&a, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(out.join("board.json").is_file() && out.join("default.xdc").is_file(), "{text}");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(out.join("board.json")).unwrap()).unwrap();
    let res = v["resources"].as_array().unwrap();
    let group = |id: &str| res.iter().find(|r| r["id"] == id).map(|r| r["group"].as_str().unwrap().to_string());
    assert_eq!(group("clk").as_deref(), Some("clock_signal"));
    assert_eq!(group("led0").as_deref(), Some("leds"));
    assert_eq!(group("sw0").as_deref(), Some("switches"));
    let (code, text) = cli(&["validate-pack", &out.to_string_lossy()], &[]);
    assert_eq!(code, 0, "{text}");
    // no licence: refused (PCK-011); the folder is not created
    let out2 = t.join("nolicence");
    let (code, text) = cli(&["new-board", "--xdc", &xdc.to_string_lossy(), "--device-pack", "artix7", "--part", "xc7a100tcsg324-1", "--licence", "", "--out", &out2.to_string_lossy()], &[]);
    assert_eq!(code, 5, "{text}");
    assert!(text.contains("PCK-011") && !out2.exists(), "{text}");
    // a -dict file is converted, with the note
    let dict = t.join("dict.xdc");
    std::fs::write(&dict, "set_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports clk]\ncreate_clock -period 10.000 [get_ports clk]\nset_property -dict { PACKAGE_PIN H17 IOSTANDARD LVCMOS33 } [get_ports {led[0]}]\n").unwrap();
    let out3 = t.join("dictboard");
    let (code, text) = cli(&["new-board", "--xdc", &dict.to_string_lossy(), "--device-pack", "artix7", "--part", "xc7a100tcsg324-1", "--licence", "MIT", "--out", &out3.to_string_lossy()], &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("-dict") && text.contains("converted"), "{text}");
}

// ---------------------------------------------------------------------------------------------------- selection and builds (need a bundle)

fn project(dir: &Path, part: &str, extra: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("t.v"), "module t(input clk, output q);\n  reg r = 0;\n  always @(posedge clk) r <= ~r;\n  assign q = r;\nendmodule\n").unwrap();
    std::fs::write(dir.join("t.xdc"), "set_property PACKAGE_PIN E3 [get_ports clk]\nset_property PACKAGE_PIN H17 [get_ports q]\ncreate_clock -period 10.000 [get_ports clk]\n").unwrap();
    std::fs::write(dir.join("similera.proj"), format!("format=1\nname=t\ntop=t\npart={part}\nconstraints=t.xdc\n{extra}")).unwrap();
}

#[test]
fn selection_errors_exit_5() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let t = tmp("sel");
    let (packs, boards) = (t.join("packs"), t.join("boards"));
    copy_dir(&shipped_packs().join("artix7"), &packs.join("artix7"));
    copy_dir(&fixtures().join("packs-test").join("dummy"), &packs.join("dummy"));
    // a second pack that lists the same part under another id
    copy_dir(&shipped_packs().join("artix7"), &packs.join("artix7b"));
    let p2 = packs.join("artix7b").join("pack.json");
    std::fs::write(&p2, std::fs::read_to_string(&p2).unwrap().replace("\"id\": \"artix7\"", "\"id\": \"artix7b\"")).unwrap();
    copy_dir(&shipped_boards().join("nexys_a7_100"), &boards.join("nexys_a7_100"));
    copy_dir(&shipped_boards().join("nexys_a7_50"), &boards.join("nexys_a7_50"));
    let env: Vec<(&str, &Path)> = vec![("SIMILERA_BUNDLE", &b), ("SIMILERA_PACKS", &packs), ("SIMILERA_BOARDS", &boards)];
    let run = |tag: &str, extra: &str, part: &str| { let d = t.join(tag); project(&d, part, extra); cli(&["build", &d.to_string_lossy(), "--to", "synth"], &env) };
    let (code, out) = run("a", "pack=artix7\n", "xc7a100tcsg324-1");
    // two packs list the part and `pack=` is set: fine, so this is not a selection error; the flow starts (and may fail later in the tools)
    assert_ne!(code, 5, "{out}");
    let (code, out) = run("b", "", "xc7a100tcsg324-1");
    assert_eq!(code, 5, "PCK-015 expected: {out}");
    assert!(out.contains("PCK-015"), "{out}");
    let (code, out) = run("c", "pack=dummy\n", "xc7a100tcsg324-1");
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-016"), "{out}");
    let (code, out) = run("d", "pack=artix7\nboard=nexys_a7_50\n", "xc7a100tcsg324-1");
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-014"), "{out}");
    let (code, out) = run("e", "pack=nosuch\n", "xc7a100tcsg324-1");
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-004"), "{out}");
}

#[test]
fn dummy_pack_lists_and_refuses_a_build() {
    // (4) the dummy pack is listed; choosing it and building gives PCK-010, exit 5, and no tool starts
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let t = tmp("dummy");
    let (packs, boards) = (t.join("packs"), t.join("boards"));
    copy_dir(&fixtures().join("packs-test").join("dummy"), &packs.join("dummy"));
    std::fs::create_dir_all(&boards).unwrap();
    let env: Vec<(&str, &Path)> = vec![("SIMILERA_BUNDLE", &b), ("SIMILERA_PACKS", &packs), ("SIMILERA_BOARDS", &boards)];
    let (code, out) = cli(&["packs", "list"], &env);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("dummy"), "{out}");
    let d = t.join("p");
    project(&d, "dummy-1", "pack=dummy\n");
    let (code, out) = cli(&["build", &d.to_string_lossy(), "--to", "synth"], &env);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("PCK-010"), "{out}");
    // no tool started: the run folder has no step log
    let run = std::fs::read_dir(d.join("runs")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read_dir(run.join("steps")).unwrap().count(), 0, "a tool started");
}

#[test]
fn build_through_the_packs_and_snapshot() {
    // (3) mini-cpu through the shipped folders: the bitstream size, the snapshot, run.json
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let t = tmp("build");
    let (packs, boards) = (t.join("packs"), t.join("boards"));
    copy_dir(&shipped_packs().join("artix7"), &packs.join("artix7"));
    copy_dir(&shipped_boards().join("nexys_a7_100"), &boards.join("nexys_a7_100"));
    let proj = t.join("mini-cpu");
    copy_dir(&fixtures().join("mini-cpu"), &proj);
    let env: Vec<(&str, &Path)> = vec![("SIMILERA_BUNDLE", &b), ("SIMILERA_PACKS", &packs), ("SIMILERA_BOARDS", &boards)];
    let (code, out) = cli(&["build", &proj.to_string_lossy()], &env);
    assert_eq!(code, 0, "{out}");
    let bit = proj.join("build").join("mini_board_top.bit");
    assert_eq!(std::fs::metadata(&bit).map(|m| m.len()).unwrap_or(0), 3_825_892, "{out}");
    let run = { let mut v: Vec<PathBuf> = std::fs::read_dir(proj.join("runs")).unwrap().map(|e| e.unwrap().path()).collect(); v.sort(); v.pop().unwrap() };
    let snap = run.join("inputs").join("pack").join("pack.json");
    assert!(snap.is_file(), "no snapshot at {}", snap.display());
    let sha = sha256_hex(&std::fs::read(&snap).unwrap());
    assert_eq!(sha, sha256_hex(&std::fs::read(packs.join("artix7").join("pack.json")).unwrap()));
    assert!(run.join("inputs").join("pack").join("synth.ys.tpl").is_file());
    let rj: Value = serde_json::from_str(&std::fs::read_to_string(run.join("run.json")).unwrap()).unwrap();
    assert_eq!((rj["pack"]["id"].as_str(), rj["pack"]["revision"].as_u64(), rj["pack"]["pack_json_sha256"].as_str()), (Some("artix7"), Some(2), Some(sha.as_str())));
    // changing the shipped file after the run does not change the run's copy
    let pj = packs.join("artix7").join("pack.json");
    std::fs::write(&pj, std::fs::read_to_string(&pj).unwrap().replace("\"revision\": 2", "\"revision\": 7")).unwrap();
    assert_eq!(sha256_hex(&std::fs::read(&snap).unwrap()), sha);
}
