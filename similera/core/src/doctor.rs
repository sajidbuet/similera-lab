// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// First-run environment check (spec 43, GS-1): "the first failure is the environment". One list of checks that the GUI shows as a page
// (Tools > Check Environment, the Welcome page, the first start) and `similera-cli doctor` prints. It never blocks anything, never changes a
// driver, a setting or a file outside a test file it removes again, and every failed check says in plain words what to do.
//
// Checks: the tool bundle and each program in it (found, starts, version where the tool has a flag), TEMP/TMP, the chip database against the
// SHA-256 recorded in the Artix-7 pack, the X-Ray data folder of the part, write permission, paths with non-ASCII letters, the renderer (GUI
// only), and the board (through the same classifier as the Hardware window). WebView is not needed and is stated as such.
//
// Message ids DOC-001..DOC-008 are rows of `messages::CODE_ROWS`; their explanations are in explanations.md.
use crate::fsx::PathExt as _;
use crate::bundle::{self, Tools};
use crate::exec;
use crate::hw::{self, BoardState, Guard};
use crate::pack;
use crate::project::Project;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Status { Ok, Info, Warn, Fail }

impl Status {
    pub fn label(self) -> &'static str { match self { Status::Ok => "OK", Status::Info => "Info", Status::Warn => "Warning", Status::Fail => "Problem" } }
}

#[derive(Clone, Debug)]
pub struct Check {
    /// `DOC-nnn` when the check found something to report, else empty
    pub id: &'static str,
    /// machine name (`tool.yosys`, `chipdb.chipdb-xc7a100t`, `board`, ...)
    pub key: String,
    pub title: String,
    pub status: Status,
    pub detail: String,
    /// what to do about it (empty when nothing is needed)
    pub fix: String,
    /// a failure of this check makes `similera-cli doctor` exit 1
    pub required: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Report { pub checks: Vec<Check>, pub bundle: Option<PathBuf> }

impl Report {
    /// 0 everything needed is there, 1 a required check failed.
    pub fn exit_code(&self) -> i32 { if self.checks.iter().any(|c| c.required && c.status == Status::Fail) { 1 } else { 0 } }
    pub fn count(&self, s: Status) -> usize { self.checks.iter().filter(|c| c.status == s).count() }
    pub fn worst(&self) -> Status { self.checks.iter().map(|c| c.status).max().unwrap_or(Status::Ok) }

    /// Plain text for the terminal and for "Copy report" (a bug report: it names no user, only paths of the tool folders).
    pub fn to_text(&self) -> String {
        let mut s = format!("{} environment check\n", crate::PRODUCT);
        s.push_str(&format!("program {} {}\n", env!("CARGO_PKG_NAME"), crate::VERSION));
        s.push_str(&format!("bundle  {}\n", self.bundle.as_ref().map_or("not found".to_string(), |b| b.display().to_string())));
        for c in &self.checks {
            s.push_str(&format!("[{:<7}] {}{}\n", c.status.label(), c.title, if c.id.is_empty() { String::new() } else { format!(" ({})", c.id) }));
            if !c.detail.is_empty() { s.push_str(&format!("           {}\n", c.detail)); }
            if !c.fix.is_empty() && c.status != Status::Ok { s.push_str(&format!("           what to do: {}\n", c.fix)); }
        }
        s.push_str(&format!("{} ok, {} info, {} warnings, {} problems\n", self.count(Status::Ok), self.count(Status::Info), self.count(Status::Warn), self.count(Status::Fail)));
        s
    }

    pub fn to_json(&self) -> String {
        let checks: Vec<serde_json::Value> = self.checks.iter().map(|c| serde_json::json!({
            "id": c.id, "key": c.key, "title": c.title, "status": c.status.label(), "detail": c.detail, "fix": c.fix, "required": c.required })).collect();
        let j = serde_json::json!({ "format": 1, "bundle": self.bundle.as_ref().map(|b| b.display().to_string()), "exit_code": self.exit_code(), "checks": checks });
        serde_json::to_string_pretty(&j).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Opts {
    /// bundle folder (the CLI's `--bundle`); the GUI passes `tools` instead
    pub bundle: Option<PathBuf>,
    /// tool paths with the Settings overrides applied (GUI); when `None` they come from the bundle
    pub tools: Option<Tools>,
    /// a project folder: its part decides which chip database is required, and its folder is tested for write permission
    pub project: Option<PathBuf>,
    /// run `openFPGALoader --scan-usb` and `--detect` (read-only)
    pub probe_board: bool,
    /// name of the graphics adapter (only the GUI knows it)
    pub renderer: Option<String>,
    /// Settings > Loader backend: which loader the board check uses (default Auto)
    pub loader_backend: crate::backend::Choice,
}

/// The tools of the bundle: (name in the table, path, required, arguments that make the tool print something and exit, shows a version).
fn tool_list(t: &Tools) -> Vec<(&'static str, PathBuf, bool, Vec<&'static str>, bool)> {
    vec![
        ("yosys", t.yosys.clone(), true, vec!["-V"], true),
        ("nextpnr-himbaechel", t.nextpnr.clone(), true, vec!["-V"], true),
        ("fpga-as", t.fpga_as.clone(), true, vec!["--help"], false),
        ("iverilog", t.iverilog.clone(), true, vec!["-V"], true),
        ("vvp", t.vvp.clone(), true, vec!["-V"], true),
        ("openFPGALoader", t.loader.clone(), false, vec!["-V"], true),
    ]
}

/// The build tools of the Tang Nano boards, in the bundle's `gowin` folder: (key, title, program, arguments).
fn gowin_tools(root: &Path) -> Vec<(&'static str, &'static str, PathBuf, Vec<String>)> {
    let g = root.join("gowin");
    let pack = g.join("gowin_pack.py").display().to_string();
    vec![
        ("tool.gowin-nextpnr", "nextpnr-himbaechel for the Tang Nano boards", g.join("nextpnr-himbaechel.exe"), vec!["-V".into()]),
        ("tool.gowin-pack", "gowin_pack (bitstream of the Tang Nano boards)", g.join("python3.exe"), vec!["-I".into(), "-B".into(), "-W".into(), "ignore".into(), pack, "--help".into()]),
    ]
}

/// Runs a tool with `args`, stops it after 5 s. `(started, first output line)`.
pub fn probe(exe: &Path, args: &[&str]) -> (bool, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let text = Arc::new(Mutex::new(String::new()));
    let t2 = text.clone();
    let make = move |_e: bool| -> exec::LineSink { let t = t2.clone(); Box::new(move |l: &str, _| { let mut g = t.lock().unwrap(); g.push_str(l); g.push('\n'); }) };
    let cwd = exe.parent().unwrap_or(Path::new("."));
    let name = exe.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "the tool".into());
    let x = exec::Exec { tool: &name, exe, args: &a, cwd, stdin: None, stdout_file: None, timeout: Some(Duration::from_secs(5)), cancel: None, low_priority: false, env: &[] };
    let mut none = None;
    let r = exec::run(&mut none, &x, &make);
    if r.timed_out { return (false, "no answer in 5 s".into()); }
    if !r.started { return (false, r.error.unwrap_or_else(|| "could not be started".into())); }
    // B2-09: started, but Windows could not load it or ended it (a missing DLL: 0xC0000135): not a working tool
    if let Some(e) = r.error { return (false, e); }
    let t = text.lock().unwrap().clone();
    (true, t.lines().map(|l| l.trim()).find(|l| !l.is_empty()).map(|l| l.chars().take(90).collect()).unwrap_or_default())
}

/// The version text of a tool for the Tools view: `probe` for tools with a flag.
pub fn probe_version(exe: &Path, args: &[&str]) -> String {
    let (started, line) = probe(exe, args);
    if !started { return format!("version probe failed ({line})"); }
    if line.is_empty() { "not reported".into() } else { line }
}

fn ck(id: &'static str, key: &str, title: impl Into<String>, status: Status, detail: impl Into<String>, fix: impl Into<String>, required: bool) -> Check {
    Check { id, key: key.into(), title: title.into(), status, detail: detail.into(), fix: fix.into(), required }
}

/// A file made and removed in `dir`: whether the folder accepts writes. `Err` carries the reason.
pub fn write_test(dir: &Path) -> Result<(), String> {
    let f = dir.join(format!(".similera-write-test-{}", crate::plat::pid()));
    crate::fsx::write(&f, b"x").map_err(|e| e.to_string())?;
    crate::fsx::remove_file(&f).map_err(|e| e.to_string())
}

fn base_of_file(f: &str) -> String { Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.to_string()) }

/// Runs every check and hands each result to `sink` as soon as it is known (the GUI shows them one by one).
pub fn run_with(o: &Opts, sink: &mut dyn FnMut(Check)) -> Report {
    let mut rep = Report::default();
    let mut put = |c: Check, rep: &mut Report, sink: &mut dyn FnMut(Check)| { sink(c.clone()); rep.checks.push(c); };

    let bundle_dir = o.tools.as_ref().map(|t| t.root.clone()).or_else(|| bundle::find(o.bundle.as_deref()));
    rep.bundle = bundle_dir.clone();
    let proj = o.project.as_ref().and_then(|d| Project::load(d).ok());
    let part = proj.as_ref().map(|p| p.part.clone()).unwrap_or_else(|| "xc7a100tcsg324-1".to_string());
    let base = hw::base_part(&part);

    // 1. the bundle
    let Some(root) = bundle_dir else {
        put(ck("DOC-001", "bundle", "Tool bundle", Status::Fail, "no folder with the tools was found next to the program, in SIMILERA_BUNDLE or in Settings",
            "Unzip the SIMILERA tool bundle next to similera.exe, or set the tool folder in Settings > Tools and paths (the command line takes --bundle <folder> or the SIMILERA_BUNDLE variable).", true), &mut rep, sink);
        put(ck("", "webview", "WebView", Status::Info, "not needed: the program draws its own window", "", false), &mut rep, sink);
        if let Some(r) = &o.renderer { put(ck("", "renderer", "Graphics", Status::Info, format!("adapter: {r}"), "", false), &mut rep, sink); }
        return rep;
    };
    let tools = o.tools.clone().unwrap_or_else(|| Tools::from_bundle(&root));
    put(ck("", "bundle", "Tool bundle", Status::Ok, root.display().to_string(), "", true), &mut rep, sink);

    // 2. each program: found, starts, version
    for (name, path, required, args, shows_version) in tool_list(&tools) {
        let key = format!("tool.{name}");
        if !path.fs_is_file() {
            let (st, fix) = if required {
                (Status::Fail, format!("Copy {} back into the bundle ({}), or set the path in Settings > Tools and paths.", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), path.parent().map(|p| p.display().to_string()).unwrap_or_default()))
            } else {
                (Status::Warn, "Programming the board is not available without it; building and simulating still work. Copy openFPGALoader.exe back into the bundle, or set the path in Settings > Tools and paths.".to_string())
            };
            put(ck("DOC-001", &key, format!("{name}"), st, format!("not found at {}", path.display()), fix, required), &mut rep, sink);
            continue;
        }
        let (started, line) = probe(&path, &args);
        if !started {
            put(ck("DOC-002", &key, name.to_string(), if required { Status::Fail } else { Status::Warn }, format!("found, but it does not start: {line}"),
                "A program or a DLL next to it is missing or blocked. Unzip the bundle again into a folder you own; if an antivirus or SmartScreen message appeared, allow the file; then check again.", required), &mut rep, sink);
        } else {
            let detail = if shows_version { if line.is_empty() { "starts; no version text".to_string() } else { line } } else { "starts (this tool has no version flag)".to_string() };
            put(ck("", &key, name.to_string(), Status::Ok, detail, "", required), &mut rep, sink);
        }
    }

    // 2b. the tools of the Gowin family: needed for a project of that family; without the folder and such a project there is nothing to say
    let gowin = pack::chip_of(&part).is_some();
    if gowin || root.join("gowin").fs_is_dir() {
        for (key, title, exe, args) in gowin_tools(&root) {
            let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let bad = if gowin { Status::Fail } else { Status::Warn };
            let fix = "Designs for the Tang Nano boards cannot be built without it; other boards are not affected. Copy the folder gowin back into the tool bundle.";
            let c = if !exe.fs_is_file() { ck("DOC-001", key, title, bad, format!("not found at {}", exe.display()), fix, gowin) }
                else { match probe(&exe, &a) {
                    (true, l) if key == "tool.gowin-pack" && !l.starts_with("usage") => ck("DOC-002", key, title, bad, format!("found, but it does not start: {l}"), fix, gowin),
                    (true, l) => ck("", key, title, Status::Ok, if key == "tool.gowin-pack" { "starts".to_string() } else { l }, "", gowin),
                    (false, l) => ck("DOC-002", key, title, bad, format!("found, but it does not start: {l}"), fix, gowin),
                } };
            put(c, &mut rep, sink);
        }
    }

    // 3. TEMP / TMP
    let tmp = ["TEMP", "TMP"].iter().map(|k| (*k, std::env::var(k).ok())).collect::<Vec<_>>();
    let missing: Vec<&str> = tmp.iter().filter(|(_, v)| v.as_deref().map_or(true, |p| !Path::new(p).fs_is_dir())).map(|(k, _)| *k).collect();
    if missing.is_empty() {
        put(ck("", "temp", "TEMP and TMP", Status::Ok, format!("{} (Yosys needs both)", tmp[0].1.clone().unwrap_or_default()), "", false), &mut rep, sink);
    } else {
        put(ck("DOC-003", "temp", "TEMP and TMP", Status::Warn, format!("{} not set or not a folder", missing.join(" and ")),
            "The program passes TEMP and TMP to the tools it starts, so a build from the program still works; only when you start Yosys by hand does it crash without them. Set both to a folder you can write to (for example C:\\Users\\<you>\\AppData\\Local\\Temp).", false), &mut rep, sink);
    }

    // 4. chip databases against the hashes recorded in the pack
    for json in [pack::ARTIX7_PACK_JSON, pack::GOWIN_PACK_JSON] { match pack::DevicePack::parse(json) {
        Ok(p) => {
            for c in &p.chipdbs {
                let f = tools.chipdb_dir.join(base_of_file(&c.file));
                let needed = p.part(&part).map_or(p.xray_db.is_some() && c.id.contains(&base), |d| d.chipdb == c.id);
                let key = format!("chipdb.{}", c.id);
                let title = format!("Chip database {}", base_of_file(&c.file));
                match pack::sha256_file(&f) {
                    Ok((h, n)) if h == c.sha256 => put(ck("", &key, title, Status::Ok, format!("{n} bytes, SHA-256 equals the recorded value"), "", needed), &mut rep, sink),
                    Ok((h, n)) => put(ck("DOC-004", &key, title, if needed { Status::Fail } else { Status::Warn }, format!("{n} bytes; SHA-256 {}... differs from the recorded {}...", &h[..12], &c.sha256[..12]),
                        "The file is damaged or from another build. Copy it again from the bundle; if it still differs, ask the person who made the bundle.", needed), &mut rep, sink),
                    Err(_) if needed => put(ck("DOC-004", &key, title, Status::Fail, format!("not found at {}", f.display()), "Copy the chip database back into data/chipdb of the bundle; the implementation step cannot run without it.", true), &mut rep, sink),
                    Err(_) => put(ck("", &key, title, Status::Info, "not installed (optional: only needed for that board)", "", false), &mut rep, sink),
                }
            }
        }
        Err(e) => put(ck("DOC-004", "chipdb", "Chip databases", Status::Warn, format!("the built-in pack could not be read: {e}"), "This is a program error: please report it.", false), &mut rep, sink),
    } }

    // 5. X-Ray data of the part (a family whose pack names none has none)
    if !gowin {
        let dirs = [tools.prjxray.join(&base), tools.prjxray.join(&part)];
        let miss: Vec<String> = dirs.iter().filter(|d| !d.fs_is_dir()).map(|d| d.display().to_string()).collect();
        if miss.is_empty() { put(ck("", "xray", "X-Ray data", Status::Ok, format!("{} (part {part})", tools.prjxray.display()), "", true), &mut rep, sink); }
        else { put(ck("DOC-005", "xray", "X-Ray data", Status::Fail, format!("missing: {}", miss.join(", ")), "Copy data/prjxray-db back into the bundle; the bitstream step cannot run without the data of the part.", true), &mut rep, sink); }
    }

    // 6. write permission
    {
        let mut spots: Vec<(String, PathBuf)> = vec![("temporary folder".into(), crate::fsx::temp_dir())];
        if let Some(d) = &o.project { spots.push(("project folder".into(), d.clone())); }
        let mut bad = vec![];
        for (n, d) in &spots { if let Err(e) = write_test(d) { bad.push(format!("{n} {}: {e}", d.display())); } }
        if bad.is_empty() { put(ck("", "write", "Write permission", Status::Ok, spots.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "), "", true), &mut rep, sink); }
        else { put(ck("DOC-006", "write", "Write permission", Status::Fail, bad.join("; "), "Builds write build/ and runs/ next to the sources. Move the project into a folder you own (Documents, a USB stick), not into Program Files or a read-only share.", true), &mut rep, sink); }
    }

    // 7. paths with non-ASCII letters
    {
        let mut notes = vec![];
        if let Some(d) = &o.project {
            if !d.display().to_string().is_ascii() {
                match crate::ascii_path::alias_for(d) { Some(a) => notes.push(("Project".to_string(), Status::Info, format!("{} holds non-ASCII letters: the tools reach it through the ASCII junction {}", d.display(), a.display()))),
                    None => notes.push(("Project".to_string(), Status::Warn, format!("{} holds non-ASCII letters and no ASCII junction could be made: Yosys may not open its log file", d.display()))) }
            }
        }
        if !root.display().to_string().is_ascii() { notes.push(("Bundle".to_string(), Status::Warn, format!("{} holds non-ASCII letters; this was not tested for the tool bundle itself", root.display()))); }
        if notes.is_empty() { put(ck("", "paths", "Folder names", Status::Ok, "plain ASCII letters (spaces, & and % are fine)", "", false), &mut rep, sink); }
        else {
            for (what, st, text) in notes {
                put(ck("DOC-008", "paths", format!("{what} folder name"), st, text, if st == Status::Warn { "Use a folder name with plain English letters and digits (spaces are fine)." } else { "" }, false), &mut rep, sink);
            }
        }
    }

    // 8. WebView, renderer
    put(ck("", "webview", "WebView", Status::Info, "not needed: the program draws its own window", "", false), &mut rep, sink);
    match &o.renderer {
        Some(r) => put(ck("", "renderer", "Graphics", Status::Info, format!("adapter: {r}"), "", false), &mut rep, sink),
        None => put(ck("", "renderer", "Graphics", Status::Info, "shown by the window (the command line has none)", "", false), &mut rep, sink),
    }

    // 9. the board (read-only: --scan-usb and --detect)
    if o.probe_board {
        if o.loader_backend == crate::backend::Choice::Ofl && !tools.loader.fs_is_file() {
            put(ck("", "board", "Board", Status::Info, "not checked: openFPGALoader is not in the bundle", "", false), &mut rep, sink);
        } else {
            let cwd = o.project.clone().unwrap_or_else(crate::fsx::temp_dir);
            let ofl: Option<Box<dyn hw::Loader>> = if tools.loader.fs_is_file() { Some(Box::new(hw::real_loader(&tools, &cwd))) } else { None };
            let mut loader = crate::backend::BackendLoader::new(o.loader_backend, Box::new(crate::d2xx_backend::D2xxLoader::hardware()), ofl, crate::backend::dll_present());
            let mut none = None;
            let d = hw::detect(&mut loader, &mut none);
            let c = board_check(&d.state, proj.as_ref().map(|p| p.part.as_str()));
            put(c, &mut rep, sink);
        }
    } else {
        put(ck("", "board", "Board", Status::Info, "not checked", "", false), &mut rep, sink);
    }
    rep
}

pub fn run(o: &Opts) -> Report { run_with(o, &mut |_| {}) }

/// The driver step in plain words (what Zadig does; this program never changes a driver). Source: docs/research/measurements/k1/findings.md.
pub const DRIVER_STEPS: &str = "Open Zadig (a free tool from zadig.akeo.ie), choose Options > List All Devices, pick the board's first USB interface (\"Digilent USB Device (Interface 0)\"), choose WinUSB as the driver and click Replace Driver. Leave the second interface alone: it is the serial port. Close every program that uses the board, unplug and plug it in, then check again. This changes a Windows driver, so do it only on a computer you may change.";

/// The Board row from a classified state; the fix text is the explanation of the state's message id, plus the driver steps where they apply.
pub fn board_check(state: &BoardState, project_part: Option<&str>) -> Check {
    let id = state.id();
    let fix_of = |id: &str| crate::explain::explain(id).map(|e| e.fix.clone()).unwrap_or_default();
    match state {
        BoardState::Ready { .. } => {
            let mut detail = state.hint();
            let mut st = Status::Ok;
            if let Some(p) = project_part {
                match hw::guard(state, p) {
                    Guard::Match { .. } => detail.push_str("; matches the project's part"),
                    Guard::Mismatch { detected, project } => { st = Status::Warn; detail.push_str(&format!("; the board is an {detected} but the project is for {project}: loading will be refused")); }
                    Guard::CannotCheck { .. } => { detail.push_str("; this board's IDCODE is not in the verified table: loading asks for confirmation"); }
                }
            }
            ck("", "board", "Board", st, detail, "", false)
        }
        BoardState::NoBoard => ck("DOC-007", "board", "Board", Status::Info, state.hint(), "Check the USB cable (a data cable, not a charge-only one), the power switch and the port. A board is only needed to program; building and simulating work without it.", false),
        BoardState::WrongDriver => ck("DOC-007", "board", "Board", Status::Warn, state.hint(), format!("{} {}", fix_of(id), DRIVER_STEPS).trim().to_string(), false),
        BoardState::CannotOpen => ck("DOC-007", "board", "Board", Status::Warn, state.hint(), format!("Close any other program that uses the board first. {}", DRIVER_STEPS), false),
        // measured 2026-12-03/04: the USB chip is listed by --scan-usb but --detect prints only "Jtag frequency : requested ..." and no IDCODE
        BoardState::NoFpgaOnChain => ck("DOC-007", "board", "Board", Status::Warn,
            "The board's USB chip answers, but no FPGA answers on the JTAG chain (the loader printed only its frequency line).",
            fix_of(id).trim().to_string(), false),
        BoardState::Unknown(_) => ck("DOC-007", "board", "Board", Status::Warn, state.hint(), "Run the check again; if the same text comes back, copy the report into a bug report.", false),
    }
}

/// `similera-cli doctor [--bundle <dir>] [--project <dir>] [--json] [--no-board]`. Exit codes: 0 every required check passed (warnings are
/// advice), 1 a required check failed (a tool, the chip database, the X-Ray data or write permission), 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let mut o = Opts { probe_board: true, ..Default::default() };
    let mut json = false;
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "--json" => json = true,
            "--no-board" => o.probe_board = false,
            "--bundle" | "--project" => {
                let Some(v) = a.get(i + 1) else { eprintln!("{} needs a folder", a[i]); return 2 };
                if a[i] == "--bundle" { o.bundle = Some(PathBuf::from(v)); } else { o.project = Some(PathBuf::from(v)); }
                i += 1;
            }
            other => { eprintln!("unknown option `{other}`\nusage: similera-cli doctor [--bundle <dir>] [--project <dir>] [--json] [--no-board]"); return 2 }
        }
        i += 1;
    }
    let rep = run(&o);
    if json { println!("{}", rep.to_json()); } else { print!("{}", rep.to_text()); }
    rep.exit_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bundle_is_a_required_failure_with_the_fix_text() {
        let o = Opts { bundle: Some(PathBuf::from("C:\\similera-no-such-bundle")), tools: None, ..Default::default() };
        // an explicit folder is taken as the bundle even when it is empty: every tool is then reported missing
        let r = run(&o);
        assert_eq!(r.exit_code(), 1);
        let y = r.checks.iter().find(|c| c.key == "tool.yosys").expect("yosys row");
        assert_eq!((y.id, y.status), ("DOC-001", Status::Fail));
        assert!(y.fix.contains("yosys.exe"), "{}", y.fix);
        assert!(r.to_text().contains("what to do:"));
    }

    #[test]
    fn report_text_and_json_have_the_same_rows() {
        let o = Opts { bundle: Some(PathBuf::from("C:\\similera-no-such-bundle")), ..Default::default() };
        let r = run(&o);
        let j: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        assert_eq!(j["checks"].as_array().unwrap().len(), r.checks.len());
        assert_eq!(j["exit_code"], 1);
    }

    #[test]
    fn board_states_have_fix_text() {
        let nb = board_check(&BoardState::NoBoard, None);
        assert_eq!((nb.id, nb.status), ("DOC-007", Status::Info));
        assert!(nb.fix.contains("USB cable"));
        let wd = board_check(&BoardState::WrongDriver, None);
        assert_eq!(wd.status, Status::Warn);
        assert!(wd.fix.contains("Zadig") && wd.fix.contains("WinUSB"), "{}", wd.fix);
        let ready = board_check(&BoardState::Ready { idcode: 0x0363_1093, family: "artix a7 100t".into(), cable: "digilent".into() }, Some("xc7a100tcsg324-1"));
        assert_eq!(ready.status, Status::Ok);
        assert!(ready.detail.contains("matches"));
        let jt = board_check(&BoardState::NoFpgaOnChain, None);
        assert_eq!((jt.id, jt.status), ("DOC-007", Status::Warn));
        assert!(jt.detail.contains("no FPGA answers") && jt.fix.contains("power switch") && jt.fix.contains("JTAG"), "{:?}", jt);
        let mm = board_check(&BoardState::Ready { idcode: 0x0363_1093, family: String::new(), cable: "digilent".into() }, Some("xc7a50tcsg324-1"));
        assert_eq!(mm.status, Status::Warn);
    }

    #[test]
    fn write_test_leaves_nothing_behind() {
        let d = crate::fsx::temp_dir().join(format!("similera-doctor-wt-{}", crate::plat::pid()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        write_test(&d).unwrap();
        assert_eq!(crate::fsx::read_dir(&d).unwrap().count(), 0);
        assert!(write_test(&d.join("no-such-subfolder")).is_err());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
