// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// New project (spec 4.3, GB-W1): one place that plans and writes a project folder, used by the wizard of the GUI and by `similera-cli new`.
// `plan` only reads (it is what the summary page shows); `create` writes everything or leaves nothing behind. The folder is flat (the loader reads
// the sources of one folder, `build/` and `runs/` are made by the flow) and `similera.proj` is written by `Project::proj_text`, so the summary,
// the file and a later `Project::load` agree.
use crate::fsx::PathExt as _;
use crate::board::BoardPack;
use crate::project::{self, ident, Doc, Kind, Project, PROJ_FORMAT};
use crate::lang::Lang;
use crate::templates;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// An example a project can start from (the wizard's Project type page, the Welcome cards, `similera-cli new --example`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Example {
    pub id: &'static str,
    /// the title shown in the wizard and on the Welcome card
    pub title: &'static str,
    /// one or two sentences: what the design does (no claim about the real board until it has run there)
    pub text: &'static str,
    pub lang: &'static str,
    /// the boards the example is written for (its pins, clock and parts), the first one is its usual board
    pub boards: &'static [&'static str],
    /// a sample folder (U-6, D2): its files, subfolders included, are copied from `<bundle>\samples\<id>`; else built into the program
    pub folder: bool,
}

impl Example {
    pub fn fits(&self, board: &str) -> bool { self.boards.contains(&board) }
    /// The board of a new project with this example: the chosen one when the example has files for it, else its usual one.
    pub fn board_for<'a>(&self, chosen: &'a str) -> &'a str where 'static: 'a { if self.fits(chosen) { chosen } else { self.boards[0] } }
    /// Is it written for one kind of chip only (its card names the board)?
    pub fn for_one_board(&self) -> bool { self.boards.len() == 1 }
}

const NEXYS: &[&str] = &["nexys_a7_100", "nexys_a7_50"];

/// Examples a project can start from.
pub const EXAMPLES: &[Example] = &[
    Example { id: "led4", title: "Four LEDs: free-running counter (Verilog)", lang: "Verilog", boards: NEXYS, folder: false,
        text: "A 28-bit counter drives the four LEDs. One Verilog file, a testbench and the Nexys constraints: ready to build and load." },
    Example { id: "mini-cpu", title: "MINI-CPU: 8-bit accumulator machine (SystemVerilog)", lang: "SystemVerilog", boards: &["nexys_a7_100", "nexys_a7_50", "tang_nano_9k", "tang_nano_20k"], folder: false,
        text: "An 8-bit accumulator machine in SystemVerilog: control FSM, ALU, ROM and RAM, slow and fast clock modes. Testbenches included." },
    Example { id: "fulladder", title: "Full adder on a breadboard: 74-series chips, and the same in Verilog (Verilog)", lang: "Verilog", boards: NEXYS, folder: false,
        text: "A full adder made of a 7486, a 7408 and a 7432 on a breadboard with a 5 V supply, and the same circuit in Verilog. The Breadboard tab compares the two truth tables; no FPGA board is needed. A testbench and the Nexys pins are included." },
    Example { id: "led6", title: "Six LEDs: free-running counter for the Tang Nano 9K and 20K (Verilog)", lang: "Verilog", boards: &["tang_nano_9k", "tang_nano_20k"], folder: false,
        text: "A 27-bit counter drives the six LEDs of the Tang Nano 9K or 20K. One Verilog file, a testbench and the board's pin file: ready to build." },
    Example { id: "blink", title: "Blinking LED, two buttons: for the Tang Nano 4K (Verilog)", lang: "Verilog", boards: &["tang_nano_4k"], folder: false,
        text: "The LED of the Tang Nano 4K blinks; S1 makes it faster, S2 keeps it on. One Verilog file, a testbench and the board's pin file: ready to build." },
    Example { id: "count3", title: "3 LEDs on a breadboard: 3-bit counter for the Tang Nano 4K (Verilog)", lang: "Verilog", boards: &["tang_nano_4k"], folder: false,
        text: "A 3-bit counter on three LEDs, with a reset button, all wired on a breadboard beside the Tang Nano 4K. Verilog, a testbench, the pin file and the drawing of the wiring: ready to simulate and to build." },
    Example { id: "rgb3", title: "Colour LED: 3-bit counter for the Tang Nano 1K (Verilog)", lang: "Verilog", boards: &["tang_nano_1k"], folder: false,
        text: "A 3-bit counter steps the RGB LED of the Tang Nano 1K through its eight colours. One Verilog file, a testbench and the board's pin file: ready to build." },
    Example { id: "logo-breaker", title: "Logo breaker: a VGA game using every part of the board (Verilog)", lang: "Verilog", boards: &["nexys_a7_100"], folder: true,
        text: "A brick game on VGA that uses the buttons, switches, LEDs, 7-segment display, UART, accelerometer, temperature sensor, microphone, PS/2, microSD, flash and Ethernet. Testbench and student README included; written for the Nexys A7-100T." },
    Example { id: "lab-station", title: "Lab station: VGA dashboard of the board's sensors (Verilog)", lang: "Verilog", boards: &["nexys_a7_100"], folder: true,
        text: "A VGA dashboard that shows the board's sensors and inputs, logs over UART and answers Ethernet ping. Testbench and student README included; written for the Nexys A7-100T." },
];

/// The example with this id.
pub fn example(id: &str) -> Option<&'static Example> { EXAMPLES.iter().find(|e| e.id == id) }

/// Folders and files of a sample folder that are not copied into a new project (made by the flow, or by a run).
const SAMPLE_SKIP_DIRS: &[&str] = &["build", "runs", "board-state", "target"];

/// The folder of a sample example: `<samples>\<id>` when it holds a `similera.proj` (`samples` is the bundle's `samples` folder, D2), else the
/// sample in the source tree (a development build run from the repository).
pub fn sample_dir(samples: Option<&Path>, id: &str) -> Option<PathBuf> {
    let ex = example(id).filter(|e| e.folder)?;
    // B2-10: the source tree is found upward from the running program (`similera\target\release\...`, tests in `target\release\build\<crate>\<hash>\out` -> `similera\core\tests\fixtures`), so no
    // build-PC path is compiled into the program
    let dev = std::env::current_exe().ok().and_then(|e| e.ancestors().skip(1).take(8).map(|a| a.join("core").join("tests").join("fixtures")).find(|d| d.fs_is_dir()));
    [samples.map(|s| s.join(ex.id)), dev.map(|d| d.join(ex.id))].into_iter().flatten().find(|d| d.join("similera.proj").fs_is_file())
}

/// Every file of a sample folder with its path relative to it (`/` between the parts), sorted; the flow's folders and waveform dumps are left out.
fn sample_files(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, PrjError> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), PrjError> {
        let rd = crate::fsx::read_dir(d).map_err(|e| PrjError { id: "PRJ-003", text: format!("cannot read {}: {e}", d.display()) })?;
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if p.fs_is_dir() { if !SAMPLE_SKIP_DIRS.contains(&n.as_str()) { walk(base, &p, out)?; } continue; }
            if n.to_ascii_lowercase().ends_with(".vcd") { continue; }
            let rel = p.strip_prefix(base).unwrap_or(&p).components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
            let b = crate::fsx::read(&p).map_err(|e| PrjError { id: "PRJ-003", text: format!("cannot read {}: {e}", p.display()) })?;
            out.push((rel, b));
        }
        Ok(())
    }
    let mut v = vec![];
    walk(dir, dir, &mut v)?;
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// Boards of the wizard (board packs shipped in the program).
pub const BOARDS: &[&str] = &["nexys_a7_100", "nexys_a7_50", "tang_nano_9k", "tang_nano_20k", "tang_nano_4k", "tang_nano_1k"];

/// An error with its message id (`PRJ-nnn`, `TPL-nnn`: spec 9.4).
#[derive(Clone, Debug, PartialEq)]
pub struct PrjError { pub id: &'static str, pub text: String }
impl fmt::Display for PrjError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}: {}", self.id, self.text) } }
fn err<T>(id: &'static str, text: impl Into<String>) -> Result<T, PrjError> { Err(PrjError { id, text: text.into() }) }

#[derive(Clone, Debug, PartialEq)]
pub struct BoardInfo {
    pub id: String, pub title: String, pub part: String, pub package: String, pub speed: String,
    /// shown in the board selector: "title (vendor)", e.g. "Nexys A7-100T (Digilent)" (`BoardPack::display_name`)
    pub name: String,
    pub clock_pin: String, pub clock_mhz: f64, pub clock_std: String,
    /// the 50T entry: data only, nothing can be tested without a board (decision OQ-18)
    pub build_only: bool, pub tested: bool, pub note: String,
}

/// `xc7a100tcsg324-1` -> (`csg324`, `-1`): the package is the first tail of the name that is two or three letters and then digits.
pub fn part_package_speed(part: &str) -> (String, String) {
    let (head, speed) = match part.rsplit_once('-') { Some((h, s)) => (h, format!("-{s}")), None => (part, String::new()) };
    let b = head.as_bytes();
    let is_pkg = |s: &[u8]| { let l = s.iter().take_while(|c| c.is_ascii_lowercase()).count(); (2..=3).contains(&l) && l < s.len() && s[l..].iter().all(|c| c.is_ascii_digit()) };
    let pkg = (4..b.len()).find(|&i| is_pkg(&b[i..])).map(|i| head[i..].to_string()).unwrap_or_default();
    (pkg, speed)
}
pub fn board_info(id: &str) -> Option<BoardInfo> {
    // a board pack the program discovered (`pack::install_registry`), else one of the built-in boards
    let b = BoardPack::builtin(id).or_else(|| crate::pack::installed(|r| r.board_pack(id)).flatten())?;
    let (package, speed) = if b.part.package.is_empty() { part_package_speed(&b.part.name) } else { (b.part.package.clone(), b.part.speed.clone()) };
    // `build_only` comes from the device pack's part (one concept: 5.1.4), else from the board's own `status`
    let part_build_only = crate::pack::installed(|r| r.devices().iter().flat_map(|d| d.parts.clone()).find(|p| p.name == b.part.name).map(|p| p.build_only)).flatten();
    let build_only = part_build_only.unwrap_or(b.status.build_only);
    Some(BoardInfo {
        id: b.id.clone(), title: b.title.clone(), name: b.display_name(), part: b.part.name.clone(), package, speed, clock_pin: b.clock.pin.clone(), clock_mhz: b.clock.mhz, clock_std: b.clock.std.clone(), build_only, tested: b.status.tested_on_board,
        note: if build_only && !b.status.note.is_empty() { b.status.note.clone() } else if build_only { format!("build only: there is no {} to test on, and the part's IDCODE is not verified", b.title) }
            else if b.status.tested_on_board { format!("tested on the {} (SRAM load)", b.title) } else { "not tested on a board yet".into() },
    })
}
/// The boards the wizard offers: the valid board packs the program discovered (so a 50T that is not installed is not offered, a dummy board in a
/// test folder is), else the built-in boards.
pub fn boards() -> Vec<BoardInfo> {
    match crate::pack::installed(|r| r.boards().iter().map(|b| b.id.clone()).collect::<Vec<_>>()) {
        Some(ids) if !ids.is_empty() => ids.iter().filter_map(|i| board_info(i)).collect(),
        _ => BOARDS.iter().filter_map(|i| board_info(i)).collect(),
    }
}

#[derive(Clone, Debug)]
pub enum Starter {
    /// one of `EXAMPLES`
    Example(String),
    /// a template written as the first source file (a `file` or `cursor` template with `test: elab`)
    Template { id: String, values: BTreeMap<String, String> },
    /// existing `.v`, `.sv`, `.vh`, `.svh` and `.xdc` files copied into the project
    Sources(Vec<PathBuf>),
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Constraints {
    /// the example's own constraint file
    Example,
    /// the board's clock pin for the top module's clock port (the other ports: Pin Assignment)
    BoardClock,
    None,
    Import(PathBuf),
}

#[derive(Clone, Debug)]
pub struct NewSpec {
    /// the folder to create (it may exist but must be empty)
    pub dir: PathBuf,
    pub name: String,
    pub board: String,
    pub starter: Starter,
    pub constraints: Constraints,
    /// explicit top module; else the template's module, the example's top or a guess
    pub top: Option<String>,
    /// U-4b (D8): further keys written into similera.proj at creation, after the planned ones (the GUI's New project defaults: the VCD
    /// limits, the simulation time limit, run retention). Empty: the built-in fallbacks apply.
    pub keys: Vec<(String, String)>,
    /// the bundle's `samples` folder (D2); `None`: only the samples of the source tree (`sample_dir`)
    pub samples: Option<PathBuf>,
}

impl NewSpec {
    pub fn new(dir: PathBuf, name: &str) -> NewSpec { NewSpec { dir, name: name.into(), board: BOARDS[0].into(), starter: Starter::Example("led4".into()), constraints: Constraints::Example, top: None, keys: vec![], samples: None } }
}

pub struct Planned {
    pub dir: PathBuf,
    /// (file name, bytes), the project file included
    pub files: Vec<(String, Vec<u8>)>,
    pub proj_text: String,
    pub top: String,
    pub part: String,
    pub board: BoardInfo,
    /// things the author should know (for example `PRJ-006`)
    pub notes: Vec<PrjError>,
}

const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];

/// A project name is also the name of its folder. Refused: nothing, more than 64 characters, the characters Windows does not allow in a name
/// (`\ / : * ? " < >` and `|`), the ones `cmd.exe` treats specially (`& % ^ !`), control characters, a leading `-` or `.`, a trailing space or dot,
/// and the reserved device names (`CON`, `NUL`, `COM1`... with or without an extension). Spaces and non-ASCII letters are fine.
pub fn validate_name(name: &str) -> Result<(), PrjError> {
    let n = name.trim();
    if n.is_empty() { return err("PRJ-001", "the project name is empty"); }
    if n.chars().count() > 64 { return err("PRJ-001", "the project name is longer than 64 characters"); }
    if let Some(c) = n.chars().find(|c| c.is_control() || "\\/:*?\"<>|&%^!".contains(*c)) { return err("PRJ-001", format!("the character `{}` is not allowed in a project name (Windows file names and cmd.exe)", if c.is_control() { '?' } else { c })); }
    if n.starts_with('-') || n.starts_with('.') { return err("PRJ-001", "a project name cannot start with `-` or `.`"); }
    if n.ends_with('.') || name.ends_with(' ') || name.starts_with(' ') { return err("PRJ-001", "a project name cannot start or end with a space or end with a dot"); }
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) { return err("PRJ-001", format!("`{stem}` is a reserved Windows device name")); }
    Ok(())
}

fn text_of(bytes: &[u8]) -> String { String::from_utf8_lossy(bytes).to_string() }

fn example_files(id: &str, base: &str, board: &str) -> Option<(Vec<(String, Vec<u8>)>, String, String, Option<String>)> {
    // (files, top, constraint file, sim top)
    macro_rules! fx { ($n:literal) => { ($n.to_string(), include_bytes!(concat!("../tests/fixtures/mini-cpu/", $n)).to_vec()) }; }
    match id {
        "led4" => {
            let m = ident(base);
            let f = |t: &str| t.replace("NAME", &m).into_bytes();
            Some((vec![(format!("{m}.v"), f(project::LED_V)), (format!("{m}.xdc"), f(project::LED_XDC)), (format!("tb_{m}.sv"), f(project::LED_TB))], m.clone(), format!("{m}.xdc"), Some(format!("tb_{m}"))))
        }
        // chips on a breadboard without an FPGA board, and the same circuit for the Nexys
        "fulladder" => {
            let m = ident(base);
            let f = |t: &str| t.replace("NAME", &m).into_bytes();
            Some((vec![(format!("{m}.v"), f(include_str!("../examples/nexys_a7/fulladder/NAME.v"))), (format!("{m}.xdc"), f(include_str!("../examples/nexys_a7/fulladder/NAME.xdc"))), (format!("tb_{m}.sv"), f(include_str!("../examples/nexys_a7/fulladder/tb_NAME.sv"))),
                (crate::breadboard::FILE.into(), include_bytes!("../examples/nexys_a7/fulladder/breadboard.json").to_vec())], m.clone(), format!("{m}.xdc"), Some(format!("tb_{m}"))))
        }
        "led6" | "blink" | "count3" | "rgb3" => {
            let m = ident(base);
            let f = |t: &str| t.replace("NAME", &m).into_bytes();
            macro_rules! ex { ($d:literal) => { include_str!(concat!("../examples/", $d)) }; }
            let (v, cst, tb) = match (id, board) {
                ("blink", _) => (ex!("tang_nano_4k/blink/NAME.v"), ex!("tang_nano_4k/blink/NAME.cst"), ex!("tang_nano_4k/blink/tb_NAME.sv")),
                ("count3", _) => (ex!("tang_nano_4k/count3/NAME.v"), ex!("tang_nano_4k/count3/NAME.cst"), ex!("tang_nano_4k/count3/tb_NAME.sv")),
                ("rgb3", _) => (ex!("tang_nano_1k/rgb3/NAME.v"), ex!("tang_nano_1k/rgb3/NAME.cst"), ex!("tang_nano_1k/rgb3/tb_NAME.sv")),
                // the same counter for both boards, on each board's own pins
                (_, "tang_nano_20k") => (ex!("tang_nano_9k/led6/NAME.v"), ex!("tang_nano_20k/led6/NAME.cst"), ex!("tang_nano_9k/led6/tb_NAME.sv")),
                _ => (ex!("tang_nano_9k/led6/NAME.v"), ex!("tang_nano_9k/led6/NAME.cst"), ex!("tang_nano_9k/led6/tb_NAME.sv")),
            };
            let mut files = vec![(format!("{m}.v"), f(v)), (format!("{m}.cst"), f(cst)), (format!("tb_{m}.sv"), f(tb))];
            if id == "count3" { files.push((crate::breadboard::FILE.into(), include_bytes!("../examples/tang_nano_4k/count3/breadboard.json").to_vec())); }
            Some((files, m.clone(), format!("{m}.cst"), Some(format!("tb_{m}"))))
        }
        // the same processor below a top module with the board's own ports
        "mini-cpu" if board.starts_with("tang_nano_") => {
            let (mut files, _, _, sim) = example_files(id, base, NEXYS[0])?;
            files.retain(|f| f.0 != "mini_cpu.xdc");
            // two top modules: the buttons of the 20K read 1 while they are pressed, those of the 9K read 0
            let (top, cst): (&str, &str) = if board == "tang_nano_20k" { (include_str!("../examples/tang_nano_20k/mini-cpu/mini_tang_top.sv"), include_str!("../examples/tang_nano_20k/mini-cpu/mini_tang.cst")) }
                else { (include_str!("../examples/tang_nano_9k/mini-cpu/mini_tang_top.sv"), include_str!("../examples/tang_nano_9k/mini-cpu/mini_tang.cst")) };
            files.push(("mini_tang_top.sv".into(), top.as_bytes().to_vec()));
            files.push(("mini_tang.cst".into(), cst.as_bytes().to_vec()));
            Some((files, "mini_tang_top".into(), "mini_tang.cst".into(), sim))
        }
        "mini-cpu" => Some((
            vec![fx!("mini_alu.sv"), fx!("mini_board_top.sv"), fx!("mini_ce_gen.sv"), fx!("mini_cpu.sv"), fx!("mini_ctrl.sv"), fx!("mini_debounce.sv"), fx!("mini_defs.svh"), fx!("mini_ram.sv"), fx!("mini_rom.sv"), fx!("mini_sync.sv"), fx!("tb_mini_board.sv"), fx!("tb_mini_cpu_ports.sv"), fx!("tb_mini_cpu.sv"), fx!("mini_cpu.xdc")],
            "mini_board_top".into(), "mini_cpu.xdc".into(), Some("tb_mini_cpu".into()),
        )),
        _ => None,
    }
}

pub fn is_clock_name(n: &str) -> bool { let l = n.to_ascii_lowercase(); l == "clk" || l == "clock" || l.starts_with("clk") || l.starts_with("clock") }

/// The board's clock for the top module's clock port, in the form the board's pin file has.
pub fn clock_text(b: &BoardInfo, port: &str, file: &str) -> String {
    if !crate::board::is_cst(file) { return clock_xdc(b, port, file); }
    let pack = BoardPack::builtin(&b.id).or_else(|| crate::pack::installed(|r| r.board_pack(&b.id)).flatten());
    let line = pack.as_ref().and_then(|p| p.by_id(&p.clock.resource)).map(|r| crate::cst::port_lines(port, r)).unwrap_or_default();
    format!("// {file} -- clock of the {} (pin {} from the board data, {} MHz); assign the other ports in the Pin Assignment pane\n{line}", b.title, b.clock_pin, b.clock_mhz)
}

/// The board's clock for the top module's clock port, in the dialect the native flow accepts (one `set_property` per line, `create_clock` with the period).
/// Also used by the Edit Project wizard (U-5) to add the board clock to a project.
pub fn clock_xdc(b: &BoardInfo, port: &str, file: &str) -> String {
    format!("# {file} -- clock of the {} (pin {} from the board data); assign the other ports in the Pin Assignment pane\nset_property PACKAGE_PIN {} [get_ports {port}]\nset_property IOSTANDARD {} [get_ports {port}]\ncreate_clock -period {:.3} [get_ports {port}]\n", b.title, b.clock_pin, b.clock_pin, if b.clock_std.is_empty() { "LVCMOS33" } else { &b.clock_std }, 1000.0 / b.clock_mhz)
}

/// Decides everything and reads what must be read, writes nothing.
pub fn plan(spec: &NewSpec) -> Result<Planned, PrjError> {
    validate_name(&spec.name)?;
    let name = spec.name.trim().to_string();
    let unknown = |b: &str| err("PRJ-004", format!("unknown board `{b}` (known: {})", boards().iter().map(|b| b.id.clone()).collect::<Vec<_>>().join(", ")));
    if board_info(&spec.board).is_none() { return unknown(&spec.board); }
    // an example written for one board (the samples) is always created for it
    let board_id = match &spec.starter { Starter::Example(id) => example(id).map_or(spec.board.as_str(), |e| e.board_for(&spec.board)), _ => &spec.board };
    let Some(board) = board_info(board_id) else { return unknown(board_id) };
    // the ending of the board's pin file: only such a file is a constraints file of the project
    let pins = crate::pack::pin_file(&board.part, None);
    let classify = |f: &str| project::classify_for(f, &pins);
    let mut notes = vec![];
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    let (mut top, mut xdc_file, mut sim_top) = (String::new(), None::<String>, None::<String>);
    // keys of a sample's own project file that the new project keeps (for example its simulation time limit)
    let mut sample_keys: Vec<(String, String)> = vec![];
    match &spec.starter {
        Starter::Example(id) if example(id).is_some_and(|e| e.folder) => {
            let Some(sd) = sample_dir(spec.samples.as_deref(), id) else {
                return err("PRJ-004", format!("the sample folder `{id}` was not found{}: the samples ship in the bundle's samples folder", spec.samples.as_ref().map(|s| format!(" in {}", s.display())).unwrap_or_default()))
            };
            files = sample_files(&sd)?;
            let proj = files.iter().position(|f| f.0 == "similera.proj").map(|i| text_of(&files.remove(i).1)).unwrap_or_default();
            for l in proj.lines() {
                let Some((k, v)) = l.split_once('=') else { continue };
                let (k, v) = (k.trim(), v.trim());
                match k {
                    "top" => top = v.to_string(),
                    "constraints" => xdc_file = Some(v.to_string()),
                    "sim_top" => sim_top = Some(v.to_string()),
                    "format" | "name" | "part" | "board" | "sources" => {}
                    _ => sample_keys.push((k.to_string(), v.to_string())),
                }
            }
        }
        Starter::Example(id) => {
            let Some((f, t, x, s)) = example_files(id, &name, &board.id) else { return err("PRJ-004", format!("unknown example `{id}` (known: {})", EXAMPLES.iter().map(|e| e.id).collect::<Vec<_>>().join(", "))) };
            files = f; top = t; xdc_file = Some(x); sim_top = s;
        }
        Starter::Template { id, values } => {
            let all = templates::all(None, templates::user_dir().as_deref());
            let Some(t) = all.iter().find(|t| &t.id == id) else { return err("PRJ-004", format!("unknown template `{id}`")) };
            if t.test != "elab" { return err("PRJ-004", format!("`{}` is a snippet or a testbench, not a design to start a project from", t.name)); }
            let text = templates::render(t, values).map_err(|e| PrjError { id: "TPL-001", text: e })?;
            top = templates::first_module(&text).unwrap_or_default();
            files.push((templates::file_name(t, &text), text.into_bytes()));
        }
        Starter::Sources(list) => {
            for p in list {
                let Some(fname) = p.file_name().map(|n| n.to_string_lossy().to_string()) else { return err("PRJ-005", format!("`{}` is not a file", p.display())) };
                if classify(&fname).is_none() { return err("PRJ-005", format!("`{fname}`: only .v, .sv, .vh, .svh and .{pins} files can be added to a project for the {}", board.title)); }
                if files.iter().any(|f| f.0.eq_ignore_ascii_case(&fname)) { return err("PRJ-005", format!("`{fname}` is listed twice")); }
                let bytes = crate::fsx::read(p).map_err(|e| PrjError { id: "PRJ-005", text: format!("cannot read {}: {e}", p.display()) })?;
                files.push((fname, bytes));
            }
        }
        Starter::Empty => {}
    }
    // top module
    // only the files of the project folder itself are sources (a sample's subfolders hold SD-card files and helper scripts)
    let docs: Vec<Doc> = files.iter().filter(|(n, _)| !n.contains('/')).filter_map(|(n, b)| project::classify_text_for(n, &text_of(b), &pins).map(|(lang, kind)| { let t = text_of(b); Doc { name: n.clone(), path: PathBuf::from(n), lang, kind, saved: t.clone(), text: t } })).collect();
    if let Some(t) = &spec.top { top = t.clone(); }
    if top.is_empty() { top = project::guess_top(&docs); }
    // constraints
    let mut constraints_file = String::new();
    match &spec.constraints {
        Constraints::None => {}
        Constraints::Example => { if let Some(x) = &xdc_file { constraints_file = x.clone(); } else if docs.iter().any(|d| d.lang == Lang::Xdc) { constraints_file = docs.iter().find(|d| d.lang == Lang::Xdc).unwrap().name.clone(); } }
        Constraints::Import(p) => {
            let Some(fname) = p.file_name().map(|n| n.to_string_lossy().to_string()) else { return err("PRJ-005", "the constraint file has no name") };
            if classify(&fname).map(|c| c.1) != Some(Kind::Constraint) { return err("PRJ-005", format!("`{fname}` is not a .{pins} file: that is the pin file of the {}", board.title)); }
            if files.iter().any(|f| f.0.eq_ignore_ascii_case(&fname)) { return err("PRJ-005", format!("`{fname}` is already in the project")); }
            let bytes = crate::fsx::read(p).map_err(|e| PrjError { id: "PRJ-005", text: format!("cannot read {}: {e}", p.display()) })?;
            files.push((fname.clone(), bytes)); constraints_file = fname;
        }
        Constraints::BoardClock => {
            let ports = docs.iter().find(|d| d.kind == Kind::Design && project::module_names(&d.text).iter().any(|m| *m == top)).map(|d| project::parse_ports(&d.text, &top)).unwrap_or_default();
            match ports.iter().find(|p| p.input && p.width == 1 && is_clock_name(&p.name)) {
                Some(p) => {
                    let f = format!("{}.{pins}", ident(&name));
                    if files.iter().any(|x| x.0.eq_ignore_ascii_case(&f)) { return err("PRJ-005", format!("`{f}` already exists in the sources")); }
                    files.push((f.clone(), clock_text(&board, &p.name, &f).into_bytes())); constraints_file = f;
                }
                None => notes.push(PrjError { id: "PRJ-006", text: format!("no clock port (clk, clock...) found in `{top}`: no constraints were written") }),
            }
        }
    }
    if !files.iter().any(|f| f.0 == ".gitignore") { files.push((".gitignore".into(), b"build/\nruns/\n*.vcd\n".to_vec())); }
    let sources: Vec<String> = docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.name.clone()).collect();
    let mut p = Project { name: name.clone(), dir: spec.dir.clone(), part: board.part.clone(), top: top.clone(), docs: vec![], format: PROJ_FORMAT, extra: vec![] };
    p.set("board", &board.id); p.set("sources", &sources.join(",")); p.set("constraints", &constraints_file); p.set("sim_top", sim_top.as_deref().unwrap_or(""));
    for (k, v) in &spec.keys { p.set(k, v); }
    // the sample's own keys win over the New project defaults: its testbench needs its time limit
    for (k, v) in &sample_keys { p.set(k, v); }
    let proj_text = p.proj_text();
    files.push(("similera.proj".into(), proj_text.clone().into_bytes()));
    Ok(Planned { dir: spec.dir.clone(), files, proj_text, top, part: board.part.clone(), board, notes })
}

/// Fails if the destination holds anything.
fn check_destination(dir: &Path) -> Result<bool, PrjError> {
    if dir.join("similera.proj").fs_exists() { return err("PRJ-002", format!("{} already holds a project", dir.display())); }
    if !dir.fs_exists() { return Ok(true); }
    if !dir.fs_is_dir() { return err("PRJ-002", format!("{} is a file", dir.display())); }
    let n = crate::fsx::read_dir(dir).map_err(|e| PrjError { id: "PRJ-003", text: format!("cannot read {}: {e}", dir.display()) })?.count();
    if n > 0 { return err("PRJ-002", format!("{} is not empty ({n} entries)", dir.display())); }
    Ok(false)
}

pub struct Created { pub project: Project, pub notes: Vec<PrjError>, pub files: Vec<String> }

/// Writes the planned project. On a failure the files written so far are removed again (and the folder, if this call made it).
pub fn create(spec: &NewSpec) -> Result<Created, PrjError> {
    let pl = plan(spec)?;
    let w = write_files(&pl.dir, &pl.files)?;
    match Project::load(&pl.dir) {
        Ok(project) => Ok(Created { project, notes: pl.notes, files: w.files }),
        Err(e) => { w.undo(&pl.dir); err("PRJ-003", e) }
    }
}

/// What `write_files` wrote: the files, the subfolders it made (in order) and whether it made the project folder.
struct Written { files: Vec<String>, dirs: Vec<PathBuf>, made: bool }
impl Written {
    fn undo(&self, dir: &Path) {
        for w in &self.files { let _ = crate::fsx::remove_file(w.split('/').fold(dir.to_path_buf(), |a, p| a.join(p))); }
        for d in self.dirs.iter().rev() { let _ = crate::fsx::remove_dir(d); }
        if self.made { let _ = crate::fsx::remove_dir(dir); }
    }
}

/// Writes the files into the (empty or new) folder `dir`; on a failure removes what it wrote. A name is a plain file name or a relative path
/// with `/` (a sample's `sdcard/` files): no `\`, drive, empty, `.` or `..` part, so nothing lands outside the project.
fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<Written, PrjError> {
    let made = check_destination(dir)?;
    crate::fsx::create_dir_all(dir).map_err(|e| PrjError { id: "PRJ-003", text: format!("cannot create {}: {e}", dir.display()) })?;
    let mut w = Written { files: vec![], dirs: vec![], made };
    for (n, b) in files {
        let parts: Vec<&str> = n.split('/').collect();
        if n.contains('\\') || n.contains(':') || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") { w.undo(dir); return err("PRJ-005", format!("`{n}` is not a file name inside the project")); }
        let target = parts.iter().fold(dir.to_path_buf(), |a, p| a.join(p));
        let mut missing = vec![];
        let mut d = target.parent().unwrap_or(dir).to_path_buf();
        while d.as_path() != dir && !d.fs_exists() { missing.push(d.clone()); if !d.pop() { break; } }
        for m in missing.into_iter().rev() {
            if let Err(e) = crate::fsx::create_dir(&m) { w.undo(dir); return err("PRJ-003", format!("cannot create {}: {e}", m.display())); }
            w.dirs.push(m);
        }
        if let Err(e) = crate::fsx::write(&target, b) { w.undo(dir); return err("PRJ-003", format!("cannot write {n}: {e}")); }
        w.files.push(n.clone());
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-np-{tag}-{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); d }

    #[test]
    fn names() {
        for ok in ["demo", "My Lab 1", "Prüfung_ä", "lab-1.v2", "a", "日本語"] { assert!(validate_name(ok).is_ok(), "{ok}"); }
        for bad in ["", "  ", "a&b", "a%b", "a^b", "a!b", "a|b", "a:b", "a/b", "a\\b", "a*b", "a?b", "a\"b", "a<b", "-x", ".x", "x.", "CON", "nul.txt", "Com1", "lpt9.sv", &"x".repeat(65), "tab\there"] { let e = validate_name(bad); assert!(e.is_err() && e.unwrap_err().id == "PRJ-001", "{bad:?}"); }
        assert!(validate_name(" lead").is_err());
    }

    #[test]
    fn part_facts() {
        assert_eq!(part_package_speed("xc7a100tcsg324-1"), ("csg324".to_string(), "-1".to_string()));
        assert_eq!(part_package_speed("xc7a50tcsg324-1"), ("csg324".to_string(), "-1".to_string()));
        let b = boards();
        assert_eq!(b.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), BOARDS);
        assert_eq!(b.len(), 6);
        assert!(!b[0].build_only && b[1].build_only && b[1].note.contains("build only") && b[1].note.contains("Nexys A7-50T"));
        assert_eq!((b[0].tested, b[1].tested, b[0].note.as_str()), (true, false, "tested on the Nexys A7-100T (SRAM load)"));
        assert_eq!((b[0].clock_pin.as_str(), b[0].clock_mhz), ("E3", 100.0));
    }

    #[test]
    fn plan_equals_the_written_project_for_each_example() {
        for ex in EXAMPLES.iter().map(|e| e.id) {
            let d = tmp(ex).join("proj with spaces");
            let mut s = NewSpec::new(d.clone(), "demo ä");
            s.starter = Starter::Example(ex.into());
            let pl = plan(&s).unwrap();
            assert!(!d.fs_exists(), "plan writes nothing");
            let c = create(&s).unwrap();
            let on_disk = crate::fsx::read_to_string(d.join("similera.proj")).unwrap();
            assert_eq!(on_disk, pl.proj_text);
            let tang = c.project.part.starts_with("GW");
            assert_eq!((c.project.name.as_str(), c.project.top.as_str(), c.project.part.as_str()), ("demo ä", pl.top.as_str(), if ex == "led6" { "GW1NR-LV9QN88PC6/I5" } else if ex == "blink" || ex == "count3" { "GW1NSR-LV4CQN48PC6/I5" } else if ex == "rgb3" { "GW1NZ-LV1QN48C6/I5" } else { "xc7a100tcsg324-1" }));
            assert_eq!(c.project.get("board"), Some(if ex == "led6" { "tang_nano_9k" } else if ex == "blink" || ex == "count3" { "tang_nano_4k" } else if ex == "rgb3" { "tang_nano_1k" } else { "nexys_a7_100" }));
            assert_eq!(c.project.format, PROJ_FORMAT);
            assert!(c.project.get("constraints").is_some_and(|x| x.ends_with(if tang { ".cst" } else { ".xdc" })) && c.project.get("sim_top").is_some());
            assert!(c.project.docs.iter().any(|d| d.kind == Kind::Sim) && c.project.docs.iter().any(|d| d.kind == Kind::Constraint));
            assert!(d.join(".gitignore").fs_exists());
            let _ = crate::fsx::remove_dir_all(d.parent().unwrap());
        }
    }

    #[test]
    fn template_starter_with_values_and_board_clock() {
        let d = tmp("tpl").join("cnt");
        let mut s = NewSpec::new(d.clone(), "cnt");
        let mut v = BTreeMap::new(); v.insert("module".to_string(), "cnt16".to_string()); v.insert("width".to_string(), "16".to_string());
        s.starter = Starter::Template { id: "counter".into(), values: v }; s.constraints = Constraints::BoardClock;
        let c = create(&s).unwrap();
        assert_eq!(c.project.top, "cnt16");
        assert!(c.files.contains(&"cnt16.sv".to_string()) && c.files.contains(&"cnt.xdc".to_string()));
        let x = crate::fsx::read_to_string(d.join("cnt.xdc")).unwrap();
        assert!(x.contains("set_property PACKAGE_PIN E3 [get_ports clk]") && x.contains("create_clock -period 10.000 [get_ports clk]"), "{x}");
        assert!(crate::fsx::read_to_string(d.join("cnt16.sv")).unwrap().contains("[16-1:0] q"));
        assert!(c.notes.is_empty());
        let _ = crate::fsx::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn no_clock_port_is_a_note_not_an_error() {
        let d = tmp("noclk").join("p");
        let mut s = NewSpec::new(d.clone(), "p");
        s.starter = Starter::Template { id: "synchronizer".into(), values: [("clk".to_string(), "sample_en".to_string())].into() };
        s.constraints = Constraints::BoardClock;
        let c = create(&s).unwrap();
        assert!(c.notes.iter().any(|n| n.id == "PRJ-006") && c.project.get("constraints").is_none());
        let _ = crate::fsx::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn refusals_leave_nothing_behind() {
        let base = tmp("ref"); crate::fsx::create_dir_all(&base).unwrap();
        // not empty
        let busy = base.join("busy"); crate::fsx::create_dir_all(&busy).unwrap(); crate::fsx::write(busy.join("x.txt"), "x").unwrap();
        assert_eq!(create(&NewSpec::new(busy.clone(), "busy")).err().unwrap().id, "PRJ-002");
        assert!(busy.join("x.txt").fs_exists() && !busy.join("similera.proj").fs_exists());
        // existing empty folder is fine and stays after a refusal
        let empty = base.join("empty"); crate::fsx::create_dir_all(&empty).unwrap();
        let mut bad = NewSpec::new(empty.clone(), "empty"); bad.starter = Starter::Example("nope".into());
        assert_eq!(create(&bad).err().unwrap().id, "PRJ-004");
        assert!(empty.fs_exists() && crate::fsx::read_dir(&empty).unwrap().count() == 0);
        // bad name: the folder is not created
        let n = base.join("ab"); assert_eq!(create(&NewSpec::new(n.clone(), "a&b")).err().unwrap().id, "PRJ-001"); assert!(!n.fs_exists());
        // bad board, bad template value, snippet template, bad source file
        let mut s = NewSpec::new(base.join("b1"), "b1"); s.board = "zedboard".into(); assert_eq!(plan(&s).err().unwrap().id, "PRJ-004");
        let mut s = NewSpec::new(base.join("t1"), "t1"); s.starter = Starter::Template { id: "counter".into(), values: [("width".to_string(), "99".to_string())].into() }; assert_eq!(plan(&s).err().unwrap().id, "TPL-001");
        let mut s = NewSpec::new(base.join("t2"), "t2"); s.starter = Starter::Template { id: "always_ff_block".into(), values: BTreeMap::new() }; assert_eq!(plan(&s).err().unwrap().id, "PRJ-004");
        let junk = base.join("notes.txt"); crate::fsx::write(&junk, "x").unwrap();
        let mut s = NewSpec::new(base.join("s1"), "s1"); s.starter = Starter::Sources(vec![junk.clone()]); assert_eq!(plan(&s).err().unwrap().id, "PRJ-005");
        assert!(!base.join("b1").fs_exists() && !base.join("t1").fs_exists() && !base.join("s1").fs_exists());
        // a second create on a created project
        let ok = base.join("ok"); create(&NewSpec::new(ok.clone(), "ok")).unwrap();
        assert_eq!(create(&NewSpec::new(ok.clone(), "ok")).err().unwrap().id, "PRJ-002");
        let _ = crate::fsx::remove_dir_all(&base);
    }

    #[test]
    fn existing_sources_and_imported_constraints() {
        let base = tmp("src"); crate::fsx::create_dir_all(&base).unwrap();
        crate::fsx::write(base.join("top.sv"), "module top_x (input logic clk, output logic q);\n  always_ff @(posedge clk) q <= ~q;\nendmodule\n").unwrap();
        crate::fsx::write(base.join("pins.xdc"), "# mine\n").unwrap();
        let mut s = NewSpec::new(base.join("out"), "out"); s.starter = Starter::Sources(vec![base.join("top.sv")]); s.constraints = Constraints::Import(base.join("pins.xdc"));
        let c = create(&s).unwrap();
        assert_eq!(c.project.top, "top_x");
        assert_eq!(c.project.get("constraints"), Some("pins.xdc"));
        assert_eq!(c.project.get("sources"), Some("top.sv"));
        let _ = crate::fsx::remove_dir_all(&base);
    }

    /// U-6 (T6f): a sample is copied whole, its `sdcard/` and `tools/` subfolders included, byte for byte; the project file takes the new name,
    /// keeps the sample's keys (its simulation time limit wins over the New project defaults), and the board is the sample's own.
    /// A sample's prebuilt Verilator program (the bundle's `samples\<id>\prebuilt`, report 74) is copied into the new project.
    #[test]
    fn a_sample_s_prebuilt_program_is_copied() {
        let samples = tmp("pre-samples");
        let src = sample_dir(None, "lab-station").unwrap();
        for (rel, bytes) in sample_files(&src).unwrap() { let t = samples.join("lab-station").join(&rel); crate::fsx::create_dir_all(t.parent().unwrap()).unwrap(); crate::fsx::write(t, bytes).unwrap(); }
        crate::fsx::create_dir_all(samples.join("lab-station/prebuilt")).unwrap();
        crate::fsx::write(samples.join("lab-station/prebuilt/sim.exe"), b"MZ").unwrap();
        crate::fsx::write(samples.join("lab-station/prebuilt/manifest.txt"), "key=1\r\n").unwrap();
        let d = tmp("pre-new").join("p");
        let mut s = NewSpec::new(d.clone(), "p"); s.starter = Starter::Example("lab-station".into()); s.samples = Some(samples);
        let c = create(&s).unwrap();
        assert_eq!(crate::fsx::read(d.join("prebuilt/sim.exe")).unwrap(), b"MZ");
        assert!(d.join("prebuilt/manifest.txt").fs_is_file() && !c.project.docs.iter().any(|x| x.name.contains("prebuilt")));
    }

    #[test]
    fn example_create_writes_sdcard_subfolder() {
        for id in ["logo-breaker", "lab-station"] {
            let src = sample_dir(None, id).expect("sample in the source tree");
            let d = tmp(&format!("sd-{id}")).join("my sample");
            let mut s = NewSpec::new(d.clone(), "my sample");
            s.starter = Starter::Example(id.into()); s.board = "nexys_a7_50".into(); s.keys = vec![("sim_timeout_s".into(), "60".into()), ("runs_keep".into(), "5".into())];
            let c = create(&s).unwrap();
            for f in ["sdcard/SIMILERA.BMP", "sdcard/SAJIDLAB.BMP", "LICENSE-ARTWORK.txt", "README.md", ".gitignore"] {
                assert_eq!(crate::fsx::read(d.join(f)).unwrap(), crate::fsx::read(src.join(f)).unwrap(), "{id}: {f}");
                assert!(c.files.iter().any(|w| w == f), "{id}: {f} listed");
            }
            if id == "logo-breaker" { assert!(d.join("tools").join("make_bmp.py").fs_is_file() && d.join("logo_rom.mem").fs_is_file()); }
            assert_eq!((c.project.name.as_str(), c.project.part.as_str()), ("my sample", "xc7a100tcsg324-1"));
            assert_eq!(c.project.get("board"), Some("nexys_a7_100"), "the sample's board, not the chosen one");
            assert!(crate::boardsim::pgo_of(&c.project), "{id}: the samples build their Verilator program profile-guided (report 74)");
            assert_eq!(c.project.get("sim_timeout_s"), Some("600"));
            assert_eq!(c.project.get("runs_keep"), Some("5"));
            assert_eq!(c.project.top, id.replace('-', "_"));
            assert!(c.project.get("sources").is_some_and(|x| x.split(',').all(|f| !f.contains('/') && !f.starts_with("tb_"))));
            let _ = crate::fsx::remove_dir_all(d.parent().unwrap());
        }
        // a sample that is not there: a clear refusal, nothing written
        let none = tmp("sd-none");
        let mut s = NewSpec::new(none.join("p"), "p"); s.starter = Starter::Example("logo-breaker".into()); s.samples = Some(none.join("no-bundle"));
        assert!(plan(&s).is_ok(), "the source tree's sample is the fallback");
        assert!(sample_dir(Some(&none), "led4").is_none(), "the built-in examples have no folder");
    }

    /// U-6 (D2): the bitmaps ship as files, with `LICENSE-ARTWORK.txt` beside `sdcard/` (not inside: the folder is imaged onto the card), and
    /// the bundle script copies every sample folder.
    #[test]
    fn sample_bitmaps_ship_with_licence_file() {
        let bundle_script = crate::fsx::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tools").join("make-bundle.ps1")).unwrap();
        for ex in EXAMPLES.iter().filter(|e| e.folder) {
            let d = sample_dir(None, ex.id).unwrap();
            let lic = crate::fsx::read_to_string(d.join("LICENSE-ARTWORK.txt")).unwrap();
            assert!(lic.contains("CC BY-NC-ND 4.0") && lic.contains("https://creativecommons.org/licenses/by-nc-nd/4.0/"), "{}", ex.id);
            let bmps: Vec<String> = crate::fsx::read_dir(d.join("sdcard")).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_ascii_lowercase().ends_with(".bmp")).collect();
            assert!(!bmps.is_empty());
            for b in &bmps { assert!(lic.contains(&format!("sdcard/{b}")), "{}: {b} named in the licence file", ex.id); }
            assert!(!d.join("sdcard").join("LICENSE-ARTWORK.txt").fs_exists());
            assert!(ex.boards == ["nexys_a7_100"] && !ex.text.to_ascii_lowercase().contains("tested"), "{}: no board claim before the board run", ex.id);
            assert!(bundle_script.contains(&format!("'{}'", ex.id)), "make-bundle.ps1 copies the sample {}", ex.id);
        }
        assert!(bundle_script.contains("\\samples\\"));
    }

    #[test]
    fn subfolder_names_cannot_leave_the_project() {
        for bad in ["../x.v", "a//b.v", "./x.v", "c:/x.v", "a\\b.v"] {
            let d = tmp("esc").join("p");
            let mut s = NewSpec::new(d.clone(), "p"); s.starter = Starter::Empty; s.constraints = Constraints::None;
            let mut files = plan(&s).unwrap().files; files.push((bad.to_string(), b"x".to_vec()));
            // the planned files first, then the bad name: the files written before it are removed again
            assert_eq!(write_files(&d, &files).err().map(|e| e.id), Some("PRJ-005"), "{bad}");
            assert!(!d.fs_exists(), "{bad}: nothing left behind");
        }
    }

    /// S21: New Project > Empty project > Create writes the project file and loads as a project with no sources (was PRJ-003).
    #[test]
    fn an_empty_project_can_be_created() {
        let d = tmp("empty").join("p");
        let mut s = NewSpec::new(d.clone(), "p"); s.starter = Starter::Empty; s.constraints = Constraints::None;
        let c = create(&s).unwrap_or_else(|e| panic!("{e}"));
        assert!(c.project.docs.is_empty() && c.project.top.is_empty());
        assert!(d.join("similera.proj").fs_is_file());
        assert!(Project::load(&d).is_ok(), "it opens again");
        // a file added later is a source of the project
        crate::fsx::write(d.join("a.v"), "module a(input x, output y); assign y = x; endmodule\n").unwrap();
        assert_eq!(Project::load(&d).unwrap().docs.len(), 1);
    }

    /// Phase 4: every way to start a project for the Tang Nano 9K has the board's own pin file, and no .xdc.
    #[test]
    fn a_project_for_the_tang_nano() {
        let base = tmp("tang");
        let new = |name: &str, starter: Starter, cons: Constraints| { let mut s = NewSpec::new(base.join(name), name); s.board = "tang_nano_9k".into(); s.starter = starter; s.constraints = cons; s };
        let c = create(&new("cpu", Starter::Example("mini-cpu".into()), Constraints::Example)).unwrap();
        assert_eq!((c.project.top.as_str(), c.project.get("constraints"), c.project.get("sim_top")), ("mini_tang_top", Some("mini_tang.cst"), Some("tb_mini_cpu")));
        assert!(!c.files.iter().any(|f| f.ends_with(".xdc")) && c.project.docs.iter().filter(|d| d.kind == Kind::Constraint).count() == 1);
        // the board's clock for a template
        let c = create(&new("cnt", Starter::Template { id: "counter".into(), values: BTreeMap::new() }, Constraints::BoardClock)).unwrap();
        let t = crate::fsx::read_to_string(base.join("cnt").join("cnt.cst")).unwrap();
        assert!(t.contains("IO_LOC \"clk\" 52;") && t.contains("27 MHz") && c.notes.is_empty() && crate::cst::lines(&t, "x").is_empty(), "{t}");
        // files: this board's pin file is taken, another board's is refused with the reason
        let src = base.join("src"); crate::fsx::create_dir_all(&src).unwrap();
        for (n, t) in [("a.v", "module a(input clk); endmodule\n"), ("a.cst", "IO_LOC \"clk\" 52;\n"), ("a.xdc", "# x\n")] { crate::fsx::write(src.join(n), t).unwrap(); }
        assert_eq!(create(&new("files", Starter::Sources(vec![src.join("a.v")]), Constraints::Import(src.join("a.cst")))).unwrap().project.get("constraints"), Some("a.cst"));
        for s in [new("w1", Starter::Sources(vec![src.join("a.v"), src.join("a.xdc")]), Constraints::None), new("w2", Starter::Sources(vec![src.join("a.v")]), Constraints::Import(src.join("a.xdc")))] {
            let e = plan(&s).err().unwrap();
            assert!(e.id == "PRJ-005" && e.text.contains(".cst") && e.text.contains("Tang Nano 9K"), "{e}");
        }
        // an example without files for the chosen board gets its own board
        assert_eq!(plan(&new("l4", Starter::Example("led4".into()), Constraints::Example)).unwrap().board.id, "nexys_a7_100");
        let b = board_info("tang_nano_9k").unwrap();
        assert!(!b.build_only && (b.package.as_str(), b.speed.as_str()) == ("QN88P", "C6/I5"));
        let _ = crate::fsx::remove_dir_all(&base);
    }

    #[test]
    fn the_fifty_t_board_is_build_only_with_the_same_clock() {
        let mut s = NewSpec::new(tmp("50t").join("p"), "p"); s.board = "nexys_a7_50".into();
        let pl = plan(&s).unwrap();
        assert_eq!(pl.part, "xc7a50tcsg324-1");
        assert!(pl.board.build_only);
        assert!(pl.proj_text.contains("board=nexys_a7_50"));
    }
}
