// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// New board wizard, core (spec 5.1.8, GS-13): builds a board pack folder from an XDC file. Used by `similera-cli new-board` and by the window
// Settings > Device packs > New Board Pack... of the GUI.
//
// It cannot invent data (5.1.8): a pin the XDC does not give stays absent; values the XDC cannot give (direction, bank voltage, the programming
// names) become `not recorded` or `Could not verify`, and the pack is then `incomplete` (PCK-009, a Warning). The licence of the pin data is
// required (PCK-011). In version 1 the wizard writes into a folder the instructor chooses; the instructor copies it into `<exe>/boards/` when
// building the bundle (the shipped folders are read-only: DEC-21).
// The `-dict` form of `set_property` is converted: `board::read_xdc` reads it (GS-10 is built), so the wizard does not refuse it as the first
// text of 5.1.8 did; the conversion is told in the notes.
use crate::fsx::PathExt as _;
use crate::board::{read_xdc, XdcPin};
use crate::pack::{self, CheckOpts, DevicePack, PackError};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Name-pattern rules: (prefix of the base name, group, direction). The first rule whose prefix the lower-case base name starts with wins; the
/// instructor can pass their own list (an editable table in the GUI).
pub const DEFAULT_RULES: &[(&str, &str, &str)] = &[
    ("clk", "clock_signal", "in"), ("clock", "clock_signal", "in"), ("sysclk", "clock_signal", "in"),
    ("led", "leds", "out"), ("sw", "switches", "in"), ("btn", "buttons", "in"), ("button", "buttons", "in"), ("key", "buttons", "in"),
    ("seg", "seven_segment", "out"), ("an", "seven_segment", "out"), ("dp", "seven_segment", "out"), ("disp", "seven_segment", "out"),
    ("uart", "uart", "not recorded"), ("rx", "uart", "in"), ("tx", "uart", "out"),
    ("jx", "pmod", "not recorded"), ("ja", "pmod", "not recorded"), ("jb", "pmod", "not recorded"), ("jc", "pmod", "not recorded"), ("jd", "pmod", "not recorded"), ("pmod", "pmod", "not recorded"),
    ("vga", "vga", "out"), ("hdmi", "hdmi", "not recorded"), ("rst", "reset", "in"), ("reset", "reset", "in"), ("cpu_reset", "reset", "in"),
];

#[derive(Clone, Debug)]
pub struct BoardSpec {
    pub id: String, pub title: String, pub vendor: String,
    pub device_pack: String, pub part: String,
    /// licence of the pin data (required)
    pub licence: String,
    pub xdc_text: String, pub xdc_name: String,
    /// text of an own drawing (SVG), if any
    pub svg: Option<String>,
    /// the clock port when the XDC has no `create_clock` (and its frequency in MHz)
    pub clock_port: Option<String>, pub clock_mhz: Option<f64>,
    pub rules: Vec<(String, String, String)>,
    pub out: PathBuf,
}

impl BoardSpec {
    pub fn new(out: PathBuf, id: &str, device_pack: &str, part: &str, licence: &str, xdc_name: &str, xdc_text: &str) -> BoardSpec {
        BoardSpec {
            id: id.into(), title: id.replace(['_', '-'], " "), vendor: String::new(), device_pack: device_pack.into(), part: part.into(), licence: licence.into(),
            xdc_text: xdc_text.into(), xdc_name: xdc_name.into(), svg: None, clock_port: None, clock_mhz: None,
            rules: DEFAULT_RULES.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect(), out,
        }
    }
}

/// The result of reading the XDC: the resources (JSON objects of the board pack), the clock and notes for the user.
#[derive(Clone, Debug, Default)]
pub struct Grouped { pub resources: Vec<Value>, pub clock: Option<Value>, pub notes: Vec<String> }

fn base_and_index(port: &str) -> (String, Option<u32>) {
    match port.rfind('[') { Some(i) if port.ends_with(']') => (port[..i].to_string(), port[i + 1..port.len() - 1].parse().ok()), _ => (port.to_string(), None) }
}

/// `led[3]` -> `led3`, `btnC` -> `btnc`: the id of a resource.
pub fn resource_id(port: &str) -> String {
    port.chars().filter_map(|c| match c { '[' => None, ']' => None, c if c.is_ascii_alphanumeric() || c == '_' => Some(c.to_ascii_lowercase()), _ => Some('_') }).collect()
}

/// `create_clock -period 10.000 ... [get_ports clk]` -> (port, period in ns).
pub fn read_clocks(xdc: &str) -> Vec<(String, f64)> {
    let mut v = vec![];
    for raw in xdc.lines() {
        let l = raw.trim();
        if l.starts_with('#') || !l.starts_with("create_clock") { continue; }
        let period = l.split("-period").nth(1).and_then(|t| t.trim_start().split(|c: char| !(c.is_ascii_digit() || c == '.')).next().and_then(|n| n.parse::<f64>().ok()));
        let port = l.find("get_ports").and_then(|i| {
            let rest = l[i + 9..].trim_start();
            let name: String = if let Some(inner) = rest.strip_prefix('{') { inner.split('}').next().unwrap_or("").split_whitespace().collect() } else { rest.chars().take_while(|c| !c.is_whitespace() && *c != ']').collect() };
            if name.is_empty() { None } else { Some(name) }
        });
        if let (Some(p), Some(per)) = (port, period) { if per > 0.0 { v.push((p, per)); } }
    }
    v
}

/// Groups the pins of an XDC by the name rules and finds the clock. Pins used twice are kept as they are (the validation reports `PCK-013`).
pub fn group(spec: &BoardSpec) -> Result<Grouped, PackError> {
    let mut g = Grouped::default();
    if spec.xdc_text.contains("-dict") { g.notes.push("the file has `set_property -dict ...` lines: they were converted to one property per line (GS-10)".into()); }
    let pins: Vec<XdcPin> = read_xdc(&spec.xdc_text);
    let clocks = read_clocks(&spec.xdc_text);
    let mut missing_pin = 0;
    for x in &pins {
        let Some(pin) = &x.pin else { missing_pin += 1; continue };
        let (base, index) = base_and_index(&x.port);
        let lb = base.to_ascii_lowercase();
        let (group, dir) = spec.rules.iter().find(|r| lb.starts_with(&r.0)).map(|r| (r.1.clone(), r.2.clone())).unwrap_or(("other".into(), "not recorded".into()));
        let mut r = json!({ "id": resource_id(&x.port), "port": x.port, "base": base, "pin": pin.to_uppercase(), "group": group,
            "std": x.std.clone().unwrap_or_else(|| "not recorded".into()), "dir": dir, "label": x.port.to_ascii_lowercase() });
        if let Some(i) = index { r["index"] = json!(i); }
        g.resources.push(r);
    }
    if missing_pin > 0 { g.notes.push(format!("{missing_pin} port(s) have an I/O standard but no PACKAGE_PIN: they are left out (a missing pin stays absent)")); }
    if g.resources.is_empty() { return Err(PackError::new("PCK-008", "xdc", "the file has no `set_property PACKAGE_PIN` line")); }
    // the clock: `create_clock` in the file, else the port the caller named
    let (cport, cmhz) = match (clocks.first(), &spec.clock_port, spec.clock_mhz) {
        (Some((p, per)), _, _) => (Some(p.clone()), Some(1000.0 / per)),
        (None, Some(p), Some(m)) if m > 0.0 => (Some(p.clone()), Some(m)),
        _ => (None, None),
    };
    if let (Some(p), Some(mhz)) = (cport, cmhz) {
        match g.resources.iter().find(|r| r["port"] == p) {
            Some(r) => g.clock = Some(json!({ "resource": r["id"], "port": p, "pin": r["pin"], "mhz": (mhz * 1000.0).round() / 1000.0, "std": r["std"] })),
            None => return Err(PackError::new("PCK-019", "clock", format!("the clock port `{p}` has no PACKAGE_PIN in the file"))),
        }
    } else {
        return Err(PackError::new("PCK-019", "clock", "no clock found: the file has no `create_clock` line; pass the clock port and its frequency (--clock <port> --clock-mhz <n>)"));
    }
    Ok(g)
}

/// The text of `default.xdc` for resources and clock: one PACKAGE_PIN and one IOSTANDARD line per resource, `create_clock` for the clock.
pub fn xdc_text(board_id: &str, title: &str, resources: &[Value], clock: Option<&Value>) -> String {
    let q = |n: &str| if n.contains('[') { format!("{{{n}}}") } else { n.to_string() };
    let mut o = format!("# Pin table of the board pack `{board_id}` ({title}), written by SIMILERA. Copyright (c) 2026 Sajid Muhaimin Choudhury.\n# The pin data keeps the licence recorded in board.json (licence.pin_data) and NOTICES.md.\n");
    for r in resources {
        let port = r["port"].as_str().filter(|s| !s.is_empty()).or_else(|| r["id"].as_str()).unwrap_or("");
        let pin = r["pin"].as_str().unwrap_or("");
        o.push_str(&format!("set_property PACKAGE_PIN {pin} [get_ports {}]\n", q(port)));
        if let Some(s) = r["std"].as_str().filter(|s| *s != "not recorded" && !s.is_empty()) { o.push_str(&format!("set_property IOSTANDARD {s} [get_ports {}]\n", q(port))); }
        if let Some(c) = clock { if c["resource"] == r["id"] { if let Some(m) = c["mhz"].as_f64().filter(|m| *m > 0.0) { o.push_str(&format!("create_clock -period {:.3} [get_ports {}]\n", 1000.0 / m, q(port))); } } }
    }
    o
}

/// What `create` wrote.
#[derive(Clone, Debug)]
pub struct Created { pub dir: PathBuf, pub files: Vec<String>, pub notes: Vec<String>, pub report: pack::CheckReport }

/// Builds the board pack folder `spec.out` (it may exist but must be empty), writes `board.json`, `default.xdc`, `NOTICES.md` and the drawing if
/// there is one, then runs the same validation as `validate-pack`. A pack that fails the validation is left in place (the instructor can fix the
/// file) and `Created.report` carries the errors.
pub fn create(spec: &BoardSpec, devices: &[DevicePack]) -> Result<Created, PackError> {
    if spec.licence.trim().is_empty() { return Err(PackError::new("PCK-011", "licence", "the licence of the pin data is required: a pin list copied from a vendor file is not automatically free to redistribute")); }
    let id_ok = !spec.id.is_empty() && spec.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && spec.id.len() <= 48;
    if !id_ok { return Err(PackError::new("PCK-008", "id", "the board id is empty or has characters other than letters, digits, `_` and `-`")); }
    let dev = devices.iter().find(|d| d.id == spec.device_pack).ok_or_else(|| PackError::new("PCK-004", "device_pack", format!("no installed device pack `{}`", spec.device_pack)))?;
    let part = dev.part(&spec.part).ok_or_else(|| PackError::new("PCK-014", "part", format!("`{}` is not a part of device pack `{}`", spec.part, dev.id)))?;
    if let Some(svg) = &spec.svg { let bad = crate::packcheck::check_svg(svg); if !bad.is_empty() { return Err(PackError::new("PCK-020", "svg", format!("the drawing is refused: {}", bad.join("; ")))); } }
    if spec.out.fs_exists() && crate::fsx::read_dir(&spec.out).map_or(false, |mut d| d.next().is_some()) { return Err(PackError::new("PCK-005", spec.out.display().to_string(), "the output folder is not empty")); }
    let g = group(spec)?;
    let mut notes = g.notes.clone();
    let xdc_sha = pack::sha256_hex(spec.xdc_text.as_bytes());
    let mut incomplete = vec!["programming", "direction and bank voltage (not in an XDC file)"];
    if spec.svg.is_none() { incomplete.push("drawing"); }
    // only a board whose pin files are XDC gets a `default.xdc`; for the others New Project writes the pin file from the pin table
    let dialect = dev.constraints.as_ref().map(|c| c.dialect.clone()).unwrap_or_default();
    let xdc_file = !dialect.contains(crate::cst::CST);
    let board = json!({
        "pack_format": 1, "kind": "board", "revision": 1, "id": spec.id, "title": spec.title,
        "vendor": if spec.vendor.is_empty() { pack::SENTINEL.to_string() } else { spec.vendor.clone() },
        "device_pack": { "id": dev.id, "min_revision": dev.revision, "max_revision": dev.revision },
        "part": { "name": part.name, "package": part.package, "speed": part.speed },
        "clock": g.clock, "resources": g.resources,
        "bank_voltage": "not recorded",
        "constraints": { "dialect": dialect },
        "licence": { "pin_data": spec.licence, "notices": "NOTICES.md", "source_file": spec.xdc_name, "file_sha256": xdc_sha },
        "programming": { "cable": pack::SENTINEL, "board": pack::SENTINEL, "usb": [], "modes": ["sram"] },
        "default_xdc": if xdc_file { json!("default.xdc") } else { Value::Null }, "drawing": if spec.svg.is_some() { json!("board.svg") } else { Value::Null }, "examples": [],
        "status": { "tested_on_board": false, "incomplete": incomplete }
    });
    crate::fsx::create_dir_all(&spec.out).map_err(|e| PackError::new("PCK-005", spec.out.display().to_string(), format!("cannot create the folder: {e}")))?;
    let w = |name: &str, text: &str| crate::fsx::write(spec.out.join(name), text).map_err(|e| PackError::new("PCK-005", name.to_string(), format!("cannot write: {e}")));
    w("board.json", &serde_json::to_string_pretty(&board).unwrap_or_default())?;
    if xdc_file { w("default.xdc", &xdc_text(&spec.id, &spec.title, board["resources"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), board.get("clock").filter(|c| !c.is_null())))?; }
    w("NOTICES.md", &format!("# Notices of the board pack `{}`\n\nPin data: {}\nSource file: `{}` (SHA-256 {})\n\nWritten by the SIMILERA New board wizard. Fill in the copyright line and the licence text of the source file before this pack leaves your lab.\n", spec.id, spec.licence, spec.xdc_name, xdc_sha))?;
    let mut files = vec!["board.json".to_string(), "NOTICES.md".into()];
    if xdc_file { files.insert(1, "default.xdc".into()); }
    if let Some(svg) = &spec.svg { w("board.svg", svg)?; files.push("board.svg".into()); }
    notes.push(format!("{} resources, clock {}", board["resources"].as_array().map_or(0, |a| a.len()), board["clock"]["port"].as_str().unwrap_or("?")));
    let report = pack::check_board_pack(&spec.out, devices);
    Ok(Created { dir: spec.out.clone(), files, notes, report })
}

/// Reads a CSV `name,pin,standard` (header optional) and returns XDC text in the one-property form, for the wizard's second input kind.
pub fn csv_to_xdc(csv: &str) -> String {
    let mut o = String::new();
    for l in csv.lines() {
        let f: Vec<&str> = l.split(',').map(|s| s.trim()).collect();
        if f.len() < 2 || f[0].eq_ignore_ascii_case("name") || f[0].starts_with('#') || f[0].is_empty() { continue; }
        let q = if f[0].contains('[') { format!("{{{}}}", f[0]) } else { f[0].to_string() };
        o.push_str(&format!("set_property PACKAGE_PIN {} [get_ports {q}]\n", f[1]));
        if let Some(s) = f.get(2).filter(|s| !s.is_empty()) { o.push_str(&format!("set_property IOSTANDARD {s} [get_ports {q}]\n")); }
    }
    o
}

/// Reads the device packs for the wizard: the folders under `packs_dir` that check out (the chip databases may be absent).
pub fn load_devices(packs_dir: &Path) -> Vec<DevicePack> {
    let mut v = vec![];
    let opts = CheckOpts { allow_missing_chipdb: true, skip_hash: true, ..Default::default() };
    if let Ok(rd) = crate::fsx::read_dir(packs_dir) {
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("pack.json").fs_is_file()).collect();
        dirs.sort();
        for d in dirs { if let (Some(p), rep) = pack::check_device_pack(&d, &opts) { if rep.ok() { v.push(p); } } }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const XDC: &str = "set_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports { CLK }]\ncreate_clock -period 10.000 -name sys [get_ports { CLK }]\nset_property PACKAGE_PIN H17 [get_ports {LED[0]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {LED[0]}]\nset_property PACKAGE_PIN K15 [get_ports {LED[1]}]\nset_property PACKAGE_PIN J15 [get_ports {SW[0]}]\nset_property PACKAGE_PIN N17 [get_ports btnC]\n";

    fn artix() -> DevicePack { DevicePack::parse(pack::ARTIX7_PACK_JSON).unwrap() }

    #[test]
    fn groups_by_name_pattern_and_finds_the_clock() {
        let spec = BoardSpec::new(crate::fsx::temp_dir().join("x"), "t", "artix7", "xc7a100tcsg324-1", "MIT", "t.xdc", XDC);
        let g = group(&spec).unwrap();
        let by = |id: &str| g.resources.iter().find(|r| r["id"] == id).cloned().unwrap();
        assert_eq!(by("led0")["group"], "leds"); assert_eq!(by("led0")["dir"], "out"); assert_eq!(by("led0")["index"], 0);
        assert_eq!(by("sw0")["group"], "switches"); assert_eq!(by("btnc")["group"], "buttons"); assert_eq!(by("clk")["group"], "clock_signal");
        assert_eq!(by("led1")["std"], "not recorded", "a pin without an IOSTANDARD stays 'not recorded'");
        let c = g.clock.unwrap();
        assert_eq!((c["port"].as_str(), c["pin"].as_str(), c["mhz"].as_f64()), (Some("CLK"), Some("E3"), Some(100.0)));
        assert!(g.notes.iter().any(|n| n.contains("-dict")), "{:?}", g.notes);
    }

    #[test]
    fn needs_licence_clock_and_a_known_part() {
        let mk = |lic: &str, xdc: &str, part: &str| BoardSpec::new(crate::fsx::temp_dir().join(format!("similera-bw-{}-{}", std::process::id(), part.len())), "t", "artix7", part, lic, "t.xdc", xdc);
        assert_eq!(create(&mk("", XDC, "xc7a100tcsg324-1"), &[artix()]).unwrap_err().id, "PCK-011");
        assert_eq!(create(&mk("MIT", XDC, "nope"), &[artix()]).unwrap_err().id, "PCK-014");
        let no_clock = XDC.replace("create_clock -period 10.000 -name sys [get_ports { CLK }]\n", "");
        assert_eq!(create(&mk("MIT", &no_clock, "xc7a100tcsg324-1"), &[artix()]).unwrap_err().id, "PCK-019");
        assert_eq!(create(&mk("MIT", "# nothing", "xc7a100tcsg324-1"), &[artix()]).unwrap_err().id, "PCK-008");
    }

    #[test]
    fn writes_a_pack_that_validates_with_one_warning() {
        let out = crate::fsx::temp_dir().join(format!("similera-bw-ok-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&out);
        let spec = BoardSpec::new(out.clone(), "mini_board", "artix7", "xc7a100tcsg324-1", "MIT (test)", "t.xdc", XDC);
        let c = create(&spec, &[artix()]).unwrap();
        assert!(c.report.ok(), "{:?}", c.report.errors);
        assert!(c.report.warnings.iter().any(|w| w.id == "PCK-009"), "incomplete expected");
        let xdc = crate::fsx::read_to_string(out.join("default.xdc")).unwrap();
        assert!(xdc.contains("create_clock -period 10.000") && xdc.contains("PACKAGE_PIN H17 [get_ports {LED[0]}]"));
        // the XDC and the pin table agree (PCK-021 passes) and a changed pin is caught
        crate::fsx::write(out.join("default.xdc"), xdc.replace("H17", "A1")).unwrap();
        assert_eq!(pack::check_board_pack(&out, &[artix()]).errors.iter().map(|e| e.id).collect::<Vec<_>>(), vec!["PCK-021"]);
        // a second create into the non-empty folder is refused
        assert_eq!(create(&spec, &[artix()]).unwrap_err().id, "PCK-005");
        let _ = crate::fsx::remove_dir_all(&out);
    }

    /// A board of the Gowin family: its pin files are `.cst`, so no `default.xdc` is written and the pack checks out without one.
    #[test]
    fn a_gowin_board_gets_no_xdc_file() {
        let out = crate::fsx::temp_dir().join(format!("similera-bw-gw-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&out);
        let dev = load_devices(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs"));
        let mut spec = BoardSpec::new(out.clone(), "tang_x", "gowin", "GW1NR-LV9QN88PC6/I5", "own", "p.csv", &csv_to_xdc("clk,52,LVCMOS33\nled[0],10,LVCMOS18\n"));
        (spec.clock_port, spec.clock_mhz) = (Some("clk".into()), Some(27.0));
        let c = create(&spec, &dev).unwrap();
        assert!(c.report.ok() && c.files == ["board.json", "NOTICES.md"] && !out.join("default.xdc").exists(), "{:?} {:?}", c.files, c.report.errors);
        let _ = crate::fsx::remove_dir_all(&out);
    }

    #[test]
    fn csv_input_becomes_xdc() {
        let x = csv_to_xdc("name,pin,standard\nclk,E3,LVCMOS33\nled[0],H17,LVCMOS33\n");
        assert!(x.contains("PACKAGE_PIN E3 [get_ports clk]") && x.contains("{led[0]}"));
        assert_eq!(read_xdc(&x).len(), 2);
    }
}
