// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Device packs and board packs (spec 43, 5.1, 9.12, 9.13): GB-D1, the "pack seed". Everything specific to one FPGA family lives in a device
// pack (`packs/<id>/pack.json` + `synth.ys.tpl` + `netlist.ys.tpl`); everything specific to one board in a board pack (`boards/<id>/board.json`).
//
// What is here (and what is not):
//   * pack data types, a loader for the shipped read-only packs (no per-user folder in version 1: DEC-21) and `load_and_check`, which returns
//     `PCK-nnn` errors and warnings for the basic faults (GS-13 wraps it as `similera-cli validate-pack`);
//   * the `PackResolver` interface of spec 5.1.5 and `BuiltinArtix7Resolver`, which answers from the shipped pack embedded in the program and
//     returns the command lines `flow.rs` builds today (proved by tests/pack_resolver.rs against recorded runs);
//   * `flow.rs` takes everything pack-specific from the resolver (`Cfg::from_project_at`; DEC-17); `{verbosity_args}` is filled per tool by
//     `verbosity::args` (GS-12).
// Trust model (5.1.2): packs are trusted and ship with the program; the checks below catch an author's mistakes, they are not a security
// boundary. Not done here, left to GS-13: the `PCK-022` template-line guard, junction and reparse-point containment, `validate-pack`
// output text, exit code 5, discovery in the GUI.
use crate::fsx::PathExt as _;
use crate::bundle::Tools;
use crate::flow::Cfg;
use crate::messages::{Msg, Sev};
use crate::packcheck;
use crate::project::Project;
use crate::verbosity::{self, Level};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The shipped Artix-7 device pack (files of `similera/packs/artix7/`), embedded so that the built-in resolver needs no file on disk.
pub const ARTIX7_PACK_JSON: &str = include_str!("../../packs/artix7/pack.json");
pub const ARTIX7_SYNTH_TPL: &str = include_str!("../../packs/artix7/synth.ys.tpl");
pub const ARTIX7_NETLIST_TPL: &str = include_str!("../../packs/artix7/netlist.ys.tpl");
pub const GOWIN_PACK_JSON: &str = include_str!("../../packs/gowin/pack.json");
/// The device packs in the program: (pack.json, synthesis template, netlist template).
const BUILTIN: &[(&str, &str, &str)] = &[
    (ARTIX7_PACK_JSON, ARTIX7_SYNTH_TPL, ARTIX7_NETLIST_TPL),
    (GOWIN_PACK_JSON, include_str!("../../packs/gowin/synth.ys.tpl"), include_str!("../../packs/gowin/netlist.ys.tpl")),
];

/// The sentinel for a value the repository does not record (spec 5.1.6).
pub const SENTINEL: &str = "Could not verify";
/// The newest `pack.json` format this program reads. Format 1 describes a Xilinx 7-series family. Format 2 (2.0.0) can also name the program of a step
/// (`program`), its own file names (`files`), the ending of the pin file (`constraints.file`) and settings per part (`settings`), and needs no
/// X-Ray data; SIMILERA 1.0.x refuses it with PCK-001.
pub const PACK_FORMAT: u64 = 2;
/// Tool ids of the bundle's registry (`tools.json`, spec 9.9). A step with another id names its `program` (format 2).
pub const TOOL_IDS: &[&str] = &["yosys", "nextpnr-himbaechel", "fpga-as", "openfpgaloader", "iverilog", "vvp"];
/// Placeholders of spec 9.12 (plus `{stat}`, which the script of today's flow needs: see the table of deviations in `packs/README.md`).
pub const PLACEHOLDERS: &[&str] = &[
    "part", "top", "chipdb", "json", "mapped", "fasm", "bit", "report", "placed", "stat", "xdc", "freq_mhz", "read_sources", "verbosity_args",
    "xray_db", "sim_models", "pack", "project", "build", "run", "bundle", "pins",
];
/// The ending of the pin file when no pack says otherwise.
pub const XDC: &str = "xdc";
/// Families whose bitstream needs Project X-Ray data: a pack that lists such a part must name `xray_db`.
const XRAY_PARTS: &str = "xc7";

// ------------------------------------------------------------------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming SHA-256 (FIPS 180-4), written here so that the core keeps serde and serde_json as its only dependencies.
pub struct Sha256 { h: [u32; 8], buf: [u8; 64], n: usize, total: u64 }

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 { h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: [0; 64], n: 0, total: 0 }
    }
    fn block(&mut self, b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut bb, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & bb) ^ (a & c) ^ (bb & c);
            let t2 = s0.wrapping_add(maj);
            h = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = bb; bb = a; a = t1.wrapping_add(t2);
        }
        for (x, y) in self.h.iter_mut().zip([a, bb, c, d, e, f, g, h]) { *x = x.wrapping_add(y); }
    }
    pub fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.n > 0 {
            let take = (64 - self.n).min(data.len());
            self.buf[self.n..self.n + take].copy_from_slice(&data[..take]);
            self.n += take; data = &data[take..];
            if self.n == 64 { let b = self.buf; self.block(&b); self.n = 0; }
        }
        while data.len() >= 64 { let mut b = [0u8; 64]; b.copy_from_slice(&data[..64]); self.block(&b); data = &data[64..]; }
        if !data.is_empty() { self.buf[..data.len()].copy_from_slice(data); self.n = data.len(); }
    }
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.total * 8;
        let mut pad = vec![0x80u8];
        while (self.n + pad.len()) % 64 != 56 { pad.push(0); }
        pad.extend_from_slice(&bits.to_be_bytes());
        let keep = self.total;
        self.update(&pad);
        self.total = keep;
        let mut out = [0u8; 32];
        for (i, x) in self.h.iter().enumerate() { out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes()); }
        out
    }
}

impl Default for Sha256 { fn default() -> Self { Sha256::new() } }

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn sha256_hex(data: &[u8]) -> String { let mut s = Sha256::new(); s.update(data); hex(&s.finish()) }

/// SHA-256 (lower-case hex) and size of a file, read in 1 MiB pieces.
pub fn sha256_file(p: &Path) -> std::io::Result<(String, u64)> {
    use std::io::Read;
    let mut f = crate::fsx::File::open(p)?;
    let mut s = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n_total = 0u64;
    loop { let n = f.read(&mut buf)?; if n == 0 { break; } s.update(&buf[..n]); n_total += n as u64; }
    Ok((hex(&s.finish()), n_total))
}

// ----------------------------------------------------------------------------------------------------------------------- messages

/// The `PCK` rows of spec 9.4 (id, key, severity, short title), and the board-parts rows of report 61. Only `PCK-009` and `PCK-025` are Warnings.
pub const PCK_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("PCK-001", "newer-format", Sev::Error, "made for a newer SIMILERA"),
    ("PCK-002", "hash-mismatch", Sev::Error, "SHA-256 or size differs from the manifest"),
    ("PCK-003", "duplicate-id", Sev::Error, "two packs with the same id"),
    ("PCK-004", "unknown-pack", Sev::Error, "no installed pack with that id"),
    ("PCK-005", "file-missing", Sev::Error, "a file is missing, or outside the pack folder or the tool bundle"),
    ("PCK-006", "unknown-tool", Sev::Error, "tool id not in the tool registry"),
    ("PCK-007", "unknown-placeholder", Sev::Error, "placeholder not in the table"),
    ("PCK-008", "key-missing", Sev::Error, "required key missing, of the wrong type or not allowed in this format"),
    ("PCK-009", "incomplete", Sev::Warning, "a `Could not verify` value in an allowed field"),
    ("PCK-010", "no-flow", Sev::Error, "a pack without a flow was selected for a build"),
    ("PCK-011", "no-pin-licence", Sev::Error, "board pack without a recorded pin-data licence"),
    ("PCK-012", "revision-range", Sev::Error, "the device-pack revision is outside the board's range"),
    ("PCK-013", "pin-twice", Sev::Error, "a pin is used by two resources of a board"),
    ("PCK-014", "part-mismatch", Sev::Error, "the board's part is not in the device pack"),
    ("PCK-015", "ambiguous-pack", Sev::Error, "two packs list the part and `pack=` is absent"),
    ("PCK-016", "pack-part", Sev::Error, "`pack=` does not list the part"),
    ("PCK-017", "kind-mismatch", Sev::Error, "`kind` and file name disagree"),
    ("PCK-018", "idcode-parse", Sev::Error, "an IDCODE that is neither 32-bit hex nor the sentinel"),
    ("PCK-019", "clock-missing", Sev::Error, "the board's clock resource does not exist"),
    ("PCK-020", "svg-refused", Sev::Error, "the drawing fails the allowlist"),
    ("PCK-021", "xdc-disagree", Sev::Error, "`default.xdc` disagrees with the pin table"),
    ("PCK-022", "template-line", Sev::Error, "a Yosys template line refused by the guard"),
    ("PCK-023", "dialect", Sev::Error, "the board's constraint dialect differs from the device pack's"),
    // report 61 (board parts, 2026-12-08)
    ("PCK-024", "part-binding", Sev::Error, "a board part's roles do not fit its model kind or the board's resources, or two parts drive one line"),
    ("PCK-025", "unknown-part-model", Sev::Warning, "a board part names a model kind this SIMILERA does not know"),
];

/// A pack problem: a `PCK-nnn` id, the key or file it concerns, and the words for the user. It carries no panic and no I/O error type.
#[derive(Clone, Debug, PartialEq)]
pub struct PackError { pub id: &'static str, pub key: String, pub text: String }

impl PackError {
    pub fn new(id: &'static str, key: impl Into<String>, text: impl Into<String>) -> PackError { PackError { id, key: key.into(), text: text.into() } }
    pub fn sev(&self) -> Sev { PCK_ROWS.iter().find(|r| r.0 == self.id).map_or(Sev::Error, |r| r.2) }
    pub fn slug(&self) -> &'static str { PCK_ROWS.iter().find(|r| r.0 == self.id).map_or("pack", |r| r.1) }
    pub fn is_error(&self) -> bool { self.sev() == Sev::Error }
    /// The same problem as a message for the Messages panel.
    pub fn to_msg(&self, t: &str) -> Msg {
        Msg { id: self.id.into(), key: self.slug().into(), sev: self.sev(), tool: "pack".into(), text: format!("{}: {}", self.key, self.text), t: t.into(), loc: None, col: None, log_ref: None }
    }
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{} {}: {}", self.id, self.key, self.text) }
}

// ----------------------------------------------------------------------------------------------------------------------- data types

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PartDef {
    pub name: String, pub package: String, pub speed: String, pub chipdb: String,
    #[serde(default)] pub build_only: bool,
    /// no design was loaded into a board with this part yet, so none is offered for loading
    #[serde(default, skip_serializing_if = "is_false")] pub no_load: bool,
    /// values for the placeholders `{settings.<name>}` (format 2), for example the family name a tool wants
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub settings: BTreeMap<String, String>,
}

/// One chip database of a device pack. `optional: true` (OQ-45, DEC-49) marks a database the default bundle does not carry (the Nexys A7-50T
/// one): its absence is not an error (`optional, not installed`), a present file is still verified, and a part that needs it stops at the
/// DAT-005 gate of the flow with the import hint.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ChipdbDef {
    pub id: String, pub file: String, pub bytes: u64, pub sha256: String,
    #[serde(default, skip_serializing_if = "is_false")] pub optional: bool,
}

fn is_false(b: &bool) -> bool { !*b }

/// One step of the flow: a tool id plus argument literals and placeholders (9.12). `stdin` and `stdout` name files the runner redirects.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StepDef {
    pub tool: String,
    /// the program, as a path inside the tool bundle (format 2); absent: the program settings decide by the tool id
    #[serde(default, skip_serializing_if = "Option::is_none")] pub program: Option<String>,
    #[serde(default)] pub script: Option<String>,
    pub args: Vec<String>,
    #[serde(default)] pub stdin: Option<String>,
    #[serde(default)] pub stdout: Option<String>,
    #[serde(default)] pub output: Option<String>,
    #[serde(default)] pub sim_models: Option<String>,
    #[serde(default)] pub note: Option<String>,
    #[serde(default)] pub uarch_arg: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FlowDef {
    pub synth: StepDef,
    #[serde(default)] pub netlist: Option<StepDef>,
    pub place_route: StepDef,
    pub bitstream: StepDef,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IdcodeDef { pub idcode: String, pub part: String }

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ProgrammerDef {
    pub tool: String,
    #[serde(default)] pub modes: Vec<String>,
    #[serde(default, rename = "match")] pub match_kind: Option<String>,
    #[serde(default)] pub idcodes: Vec<IdcodeDef>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConstraintsDef {
    pub dialect: String, #[serde(default)] pub dict_form: String,
    /// the ending of the pin file without the dot (format 2); absent: `xdc`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub file: Option<String>,
}

/// A device pack (spec 9.12). Keys the seed does not use (`recipe`, `requires`, `fixture`, `licences`) are kept as JSON values.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DevicePack {
    pub pack_format: u32,
    pub kind: String,
    pub revision: u32,
    pub id: String,
    pub title: String,
    pub family: String,
    pub parts: Vec<PartDef>,
    pub chipdbs: Vec<ChipdbDef>,
    #[serde(default)] pub recipe: Value,
    /// absent in a pack that only lists parts (a dummy, or a part that is known but cannot be built here): building with it gives `PCK-010`
    #[serde(default)] pub flow: Option<FlowDef>,
    /// the X-Ray data of the family; required in format 1 and for every `xc7` part
    #[serde(default, skip_serializing_if = "Option::is_none")] pub xray_db: Option<String>,
    /// file names in the build folder (format 2): `bit` (the file that is loaded) and names of the pack's own, each usable as `{name}`; `{top}` inside
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub files: BTreeMap<String, String>,
    pub programmer: ProgrammerDef,
    #[serde(default)] pub constraints: Option<ConstraintsDef>,
    #[serde(default)] pub requires: Value,
    #[serde(default)] pub needs_release: Vec<String>,
    #[serde(default)] pub fixture: Value,
    #[serde(default)] pub licences: Vec<Value>,
}

impl DevicePack {
    pub fn parse(text: &str) -> Result<DevicePack, PackError> {
        serde_json::from_str::<DevicePack>(text).map_err(|e| PackError::new("PCK-008", "pack.json", format!("does not parse as a device pack: {e}")))
    }
    /// The ending of the family's pin file, without the dot.
    pub fn pin_file(&self) -> &str { self.constraints.as_ref().and_then(|c| c.file.as_deref()).unwrap_or(XDC) }
    /// The name of the file Generate Bitstream writes for a top module.
    pub fn bit_name(&self, top: &str) -> String { self.files.get("bit").map_or_else(|| format!("{top}.bit"), |f| f.replace("{top}", top)) }
    /// Is `name` a placeholder in this pack's texts?
    fn knows(&self, name: &str) -> bool {
        PLACEHOLDERS.contains(&name) || self.files.contains_key(name) || name.strip_prefix("settings.").is_some_and(|k| self.parts.iter().any(|p| p.settings.contains_key(k)))
    }
    pub fn part(&self, name: &str) -> Option<&PartDef> { self.parts.iter().find(|p| p.name == name) }
    pub fn chipdb_of(&self, p: &PartDef) -> Option<&ChipdbDef> { self.chipdbs.iter().find(|c| c.id == p.chipdb) }
    /// `idcode -> part prefix` pairs whose IDCODE is a real value (the sentinel entries are left out).
    pub fn idcode_table(&self) -> Vec<(u32, String)> {
        self.programmer.idcodes.iter().filter_map(|i| Some((parse_idcode(&i.idcode)?, i.part.clone()))).collect()
    }
}

/// `0x3631093` or `0x03631093` -> the number; `None` for the sentinel or anything that is not up to 8 hex digits.
pub fn parse_idcode(s: &str) -> Option<u32> {
    let t = s.trim().strip_prefix("0x").or_else(|| s.trim().strip_prefix("0X"))?;
    if t.is_empty() || t.len() > 8 || !t.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
    u32::from_str_radix(t, 16).ok()
}

// ------------------------------------------------------------------------------------------------------------------ load and check

#[derive(Clone, Debug, PartialEq)]
pub enum ChipdbState {
    /// found, size and SHA-256 equal the manifest
    Verified,
    /// not present and the caller allowed that (`chipdb: not present (skipped)`)
    Skipped,
    /// present but different (also reported as `PCK-002`)
    Mismatch,
    /// not present and the caller did not allow that (also `PCK-005`)
    Missing,
    /// not present, and the pack marks it `optional` (OQ-45): not an error, whatever the caller allows; listed as `optional, not installed`
    OptionalAbsent,
}

#[derive(Clone, Debug)]
pub struct ChipdbStatus { pub id: String, pub file: String, pub state: ChipdbState, pub found_at: Option<PathBuf> }

#[derive(Clone, Debug, Default)]
pub struct CheckReport {
    pub kind: String,
    pub id: String,
    pub errors: Vec<PackError>,
    pub warnings: Vec<PackError>,
    pub chipdb: Vec<ChipdbStatus>,
    pub parts: Vec<String>,
    /// `needs_release` is empty: a change of the pack needs no code (5.1.9)
    pub data_only: bool,
}

impl CheckReport {
    pub fn ok(&self) -> bool { self.errors.is_empty() }
    pub fn all(&self) -> impl Iterator<Item = &PackError> { self.errors.iter().chain(self.warnings.iter()) }
    fn push(&mut self, e: PackError) { if e.is_error() { self.errors.push(e) } else { self.warnings.push(e) } }
}

#[derive(Clone, Debug, Default)]
pub struct CheckOpts {
    /// a chip database that is not present is `Skipped`, not `PCK-005` (the files are not committed; spec 5.1.6)
    pub allow_missing_chipdb: bool,
    /// folders searched for a chip database that is not in the pack folder (the bundle's `data/chipdb`)
    pub chipdb_dirs: Vec<PathBuf>,
    /// compare only the size of a chip database that is present (the flow hashes it at each run start instead: `verify_chipdb`)
    pub skip_hash: bool,
}

/// Names of the `{placeholders}` in a text (`Err(name)` for the first one `known` refuses). A `{` without a closing `}` is plain text.
fn placeholders_of(s: &str, known: &dyn Fn(&str) -> bool) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else { break };
        let name = &after[..j];
        if !known(name) { return Err(name.to_string()); }
        out.push(name.to_string());
        rest = &after[j + 1..];
    }
    Ok(out)
}

/// Fields in which the sentinel `Could not verify` is allowed (spec 5.1.6): an IDCODE, an upstream revision, `uarch_arg` and the values of
/// `requires.tools`. `path` is the dotted JSON path with array indices as `[]`.
fn sentinel_allowed(path: &str) -> bool {
    path == "programmer.idcodes[].idcode" || path == "recipe.inputs" || path == "flow.place_route.uarch_arg" || path.starts_with("requires.tools.")
}

fn scan_sentinels(v: &Value, path: &str, found: &mut Vec<(String, bool)>) {
    match v {
        Value::String(s) if s.contains(SENTINEL) => found.push((path.to_string(), sentinel_allowed(path))),
        Value::Array(a) => for x in a { scan_sentinels(x, &format!("{path}[]"), found) },
        Value::Object(m) => for (k, x) in m { scan_sentinels(x, &if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, found) },
        _ => {}
    }
}

/// A path inside a folder that is not known here (the tool bundle): relative, no `..`, no drive.
fn inside(rel: &str) -> bool {
    let p = Path::new(rel);
    !rel.is_empty() && !p.is_absolute() && !rel.contains(':') && !rel.starts_with(['/', '\\']) && !p.components().any(|c| matches!(c, std::path::Component::ParentDir))
}

/// The keys of format 2 and what replaces the fixed rules of format 1.
fn check_format(rep: &mut CheckReport, pack: &DevicePack) {
    let steps: Vec<(&str, &StepDef)> = pack.flow.as_ref().map(|f| { let mut v = vec![("synth", &f.synth), ("place_route", &f.place_route), ("bitstream", &f.bitstream)]; v.extend(f.netlist.as_ref().map(|n| ("netlist", n))); v }).unwrap_or_default();
    let mut bad = |key: String, text: String| rep.push(PackError::new("PCK-008", key, text));
    if pack.pack_format < 2 {
        let two = "needs `pack_format` 2";
        if pack.xray_db.is_none() { bad("xray_db".into(), "is missing (a pack without X-Ray data needs `pack_format` 2)".into()); }
        if !pack.files.is_empty() { bad("files".into(), two.into()); }
        if pack.constraints.as_ref().is_some_and(|c| c.file.is_some()) { bad("constraints.file".into(), two.into()); }
        for (n, s) in &steps { if s.program.is_some() { bad(format!("flow.{n}.program"), two.into()); } }
        for p in &pack.parts { if !p.settings.is_empty() { bad(format!("parts[{}].settings", p.name), two.into()); } }
        return;
    }
    if pack.xray_db.is_none() { if let Some(p) = pack.parts.iter().find(|p| p.name.to_ascii_lowercase().starts_with(XRAY_PARTS)) { bad("xray_db".into(), format!("is missing: the part {} needs X-Ray data", p.name)); } }
    if !pack.pin_file().chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) || pack.pin_file().is_empty() || ["v", "sv", "vh", "svh", "simsch"].contains(&pack.pin_file()) { bad("constraints.file".into(), format!("`{}` is not a file ending for pins (small letters and digits, without the dot)", pack.pin_file())); }
    for (k, f) in &pack.files {
        let plain = f.replace("{top}", "");
        if !k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') || k.is_empty() || (k != "bit" && PLACEHOLDERS.contains(&k.as_str())) { bad(format!("files.{k}"), "the name must be `bit` or a new one of small letters, digits and _".into()); }
        else if !f.contains("{top}") || !plain.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) || !plain.contains('.') { bad(format!("files.{k}"), format!("`{f}` must be a file name with an ending and with {{top}} in it")); }
    }
    // a setting one part has, every part needs: a missing one would be found only when that part is built
    let keys: std::collections::BTreeSet<&String> = pack.parts.iter().flat_map(|p| p.settings.keys()).collect();
    for p in &pack.parts { for k in &keys { if !p.settings.contains_key(*k) { bad(format!("parts[{}].settings.{k}", p.name), "is missing (another part of the pack has it)".into()); } } }
}

fn check_step(rep: &mut CheckReport, name: &str, s: &StepDef, dir: &Path, pack: &DevicePack) {
    let known = |n: &str| pack.knows(n);
    if let Some(p) = &s.program { if !inside(p) { rep.push(PackError::new("PCK-005", format!("flow.{name}.program"), format!("`{p}` is not a path inside the tool bundle"))); } }
    else if !TOOL_IDS.contains(&s.tool.as_str()) {
        rep.push(PackError::new("PCK-006", format!("flow.{name}.tool"), format!("tool id `{}` is not in the registry ({})", s.tool, TOOL_IDS.join(", "))));
    }
    let mut texts: Vec<(&str, &String)> = s.args.iter().map(|a| ("args", a)).collect();
    for (k, v) in [("stdin", &s.stdin), ("stdout", &s.stdout), ("output", &s.output), ("sim_models", &s.sim_models)] { if let Some(v) = v { texts.push((k, v)); } }
    for (k, t) in texts {
        if let Err(bad) = placeholders_of(t, &known) { rep.push(PackError::new("PCK-007", format!("flow.{name}.{k}"), format!("unknown placeholder `{{{bad}}}`"))); }
    }
    if let Some(script) = &s.script {
        let path = match packcheck::contained(dir, script) {
            Ok(p) => p,
            Err(e) => { rep.push(PackError::new("PCK-005", format!("flow.{name}.script"), e)); return; }
        };
        match crate::fsx::read_to_string(&path) {
            Err(_) => rep.push(PackError::new("PCK-005", script.clone(), "the template file is missing")),
            Ok(t) => {
                if let Err(bad) = placeholders_of(&t, &known) { rep.push(PackError::new("PCK-007", script.clone(), format!("unknown placeholder `{{{bad}}}`"))); }
                for (n, why) in packcheck::check_template(&t) { rep.push(PackError::new("PCK-022", format!("{script}:{n}"), why)); }
            }
        }
    }
}

/// Checks the device pack in `dir` (the folder holds `pack.json`) and returns the pack (if it parsed) and the report.
pub fn check_device_pack(dir: &Path, opts: &CheckOpts) -> (Option<DevicePack>, CheckReport) {
    let mut rep = CheckReport { kind: "device".into(), ..Default::default() };
    let has_board = dir.join("board.json").fs_is_file();
    let manifest = dir.join("pack.json");
    if has_board && manifest.fs_is_file() { rep.push(PackError::new("PCK-017", "pack.json", "the folder holds both pack.json and board.json")); return (None, rep); }
    let text = match crate::fsx::read_to_string(&manifest) {
        Ok(t) => t,
        Err(_) => { rep.push(PackError::new("PCK-005", "pack.json", format!("not found in {}", dir.display()))); return (None, rep); }
    };
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => { rep.push(PackError::new("PCK-008", "pack.json", format!("is not valid JSON: {e}"))); return (None, rep); }
    };
    match v.get("pack_format").and_then(|x| x.as_u64()) {
        Some(f) if f > PACK_FORMAT => { rep.push(PackError::new("PCK-001", "pack_format", format!("is {f}; this SIMILERA reads pack_format 1 to {PACK_FORMAT} (the pack was made for a newer SIMILERA)"))); return (None, rep); }
        Some(_) => {}
        None => { rep.push(PackError::new("PCK-008", "pack_format", "is missing or not a number")); return (None, rep); }
    }
    match v.get("kind").and_then(|x| x.as_str()) {
        Some("device") => {}
        Some(other) => { rep.push(PackError::new("PCK-017", "kind", format!("is `{other}` but the file is pack.json (a device pack)"))); return (None, rep); }
        None => { rep.push(PackError::new("PCK-008", "kind", "is missing or not a string")); return (None, rep); }
    }
    let pack = match DevicePack::parse(&text) { Ok(p) => p, Err(e) => { rep.push(e); return (None, rep); } };
    rep.id = pack.id.clone();
    rep.parts = pack.parts.iter().map(|p| p.name.clone()).collect();
    rep.data_only = pack.needs_release.is_empty();

    // sentinel rule
    let mut found = vec![];
    scan_sentinels(&v, "", &mut found);
    let mut incomplete: Vec<String> = vec![];
    for (path, allowed) in found {
        if allowed { incomplete.push(path); } else { rep.push(PackError::new("PCK-008", path, format!("holds `{SENTINEL}` in a field that does not allow it"))); }
    }
    if !incomplete.is_empty() { rep.push(PackError::new("PCK-009", "pack.json", format!("incomplete: `{SENTINEL}` in {}", incomplete.join(", ")))); }

    // flow
    check_format(&mut rep, &pack);
    if let Some(f) = &pack.flow {
        check_step(&mut rep, "synth", &f.synth, dir, &pack);
        if let Some(n) = &f.netlist { check_step(&mut rep, "netlist", n, dir, &pack); }
        check_step(&mut rep, "place_route", &f.place_route, dir, &pack);
        check_step(&mut rep, "bitstream", &f.bitstream, dir, &pack);
    }
    if !TOOL_IDS.contains(&pack.programmer.tool.as_str()) {
        rep.push(PackError::new("PCK-006", "programmer.tool", format!("tool id `{}` is not in the registry", pack.programmer.tool)));
    }
    if let Some(Err(bad)) = pack.xray_db.as_deref().map(|x| placeholders_of(x, &|n| pack.knows(n))) { rep.push(PackError::new("PCK-007", "xray_db", format!("unknown placeholder `{{{bad}}}`"))); }
    for (i, c) in pack.programmer.idcodes.iter().enumerate() {
        if c.idcode != SENTINEL && parse_idcode(&c.idcode).is_none() {
            rep.push(PackError::new("PCK-018", format!("programmer.idcodes[{i}].idcode"), format!("`{}` is neither 32-bit hex (0x...) nor `{SENTINEL}`", c.idcode)));
        }
    }

    // parts and chip databases
    if pack.parts.is_empty() { rep.push(PackError::new("PCK-008", "parts", "no part is listed")); }
    for p in &pack.parts {
        if pack.chipdb_of(p).is_none() { rep.push(PackError::new("PCK-008", format!("parts[{}].chipdb", p.name), format!("`{}` is not one of the chipdbs", p.chipdb))); }
    }
    for c in &pack.chipdbs {
        if let Err(e) = packcheck::contained(dir, &c.file) { rep.push(PackError::new("PCK-005", format!("chipdbs[{}].file", c.id), e)); continue; }
        let base = Path::new(&c.file).file_name().map(|n| n.to_os_string()).unwrap_or_default();
        let mut candidates = vec![dir.join(&c.file)];
        candidates.extend(opts.chipdb_dirs.iter().map(|d| d.join(&base)));
        let found = candidates.into_iter().find(|p| p.fs_is_file());
        let (state, at) = match found {
            None => {
                if c.optional { (ChipdbState::OptionalAbsent, None) }
                else if opts.allow_missing_chipdb { (ChipdbState::Skipped, None) } else {
                    rep.push(PackError::new("PCK-005", c.file.clone(), "the chip database is not present (it is not committed; see tools/regenerate-chipdb.sh)"));
                    (ChipdbState::Missing, None)
                }
            }
            Some(p) if opts.skip_hash => match crate::fsx::metadata(&p) {
                Err(e) => { rep.push(PackError::new("PCK-005", c.file.clone(), format!("cannot be read: {e}"))); (ChipdbState::Missing, Some(p)) }
                Ok(m) if m.len() != c.bytes => { rep.push(PackError::new("PCK-002", c.file.clone(), format!("size {} (manifest {})", m.len(), c.bytes))); (ChipdbState::Mismatch, Some(p)) }
                Ok(_) => (ChipdbState::Skipped, Some(p)),
            },
            Some(p) => match sha256_file(&p) {
                Err(e) => { rep.push(PackError::new("PCK-005", c.file.clone(), format!("cannot be read: {e}"))); (ChipdbState::Missing, Some(p)) }
                Ok((h, n)) => {
                    if n != c.bytes || !h.eq_ignore_ascii_case(&c.sha256) {
                        rep.push(PackError::new("PCK-002", c.file.clone(), format!("size {n} (manifest {}), sha256 {h} (manifest {})", c.bytes, c.sha256)));
                        (ChipdbState::Mismatch, Some(p))
                    } else { (ChipdbState::Verified, Some(p)) }
                }
            },
        };
        rep.chipdb.push(ChipdbStatus { id: c.id.clone(), file: c.file.clone(), state, found_at: at });
    }
    (Some(pack), rep)
}

/// Checks the board pack in `dir` (the folder holds `board.json`) against the device packs that are installed. Only the checks the seed can
/// make cheaply: format, kind, the link to the device pack and its revision range, the part, the clock resource, duplicate pins, the pin-data
/// licence. The drawing, `default.xdc` and the dialect checks (PCK-020, 021, 023) are GS-13.
pub fn check_board_pack(dir: &Path, devices: &[DevicePack]) -> CheckReport {
    let mut rep = CheckReport { kind: "board".into(), ..Default::default() };
    let text = match crate::fsx::read_to_string(dir.join("board.json")) {
        Ok(t) => t,
        Err(_) => { rep.push(PackError::new("PCK-005", "board.json", format!("not found in {}", dir.display()))); return rep; }
    };
    let mut rep = check_board_text(&text, devices, rep);
    check_board_files(dir, &text, &mut rep);
    rep
}

/// The checks of a board pack that need its files: the drawing passes the SVG allowlist (`PCK-020`), `default.xdc` agrees with the pin table
/// (`PCK-021`); a named file must lie inside the folder, with no link on the way (`PCK-005`). A board without these files is `incomplete`
/// (`PCK-009`) by its `status.incomplete` list, not an error.
fn check_board_files(dir: &Path, text: &str, rep: &mut CheckReport) {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return };
    if let Some(name) = v.get("drawing").and_then(|x| x.as_str()) {
        match packcheck::contained(dir, name).and_then(|p| crate::fsx::read_to_string(&p).map_err(|_| format!("`{name}` is missing"))) {
            Err(e) => rep.push(PackError::new("PCK-005", "drawing", e)),
            Ok(svg) => { let bad = packcheck::check_svg(&svg); if !bad.is_empty() { rep.push(PackError::new("PCK-020", name.to_string(), format!("the drawing is refused: {}", bad.join("; ")))); } }
        }
    }
    if let Some(name) = v.get("default_xdc").and_then(|x| x.as_str()) {
        match packcheck::contained(dir, name).and_then(|p| crate::fsx::read_to_string(&p).map_err(|_| format!("`{name}` is missing"))) {
            Err(e) => rep.push(PackError::new("PCK-005", "default_xdc", e)),
            Ok(xdc) => {
                let diffs = xdc_disagreements(&v, &xdc);
                if !diffs.is_empty() { rep.push(PackError::new("PCK-021", name.to_string(), format!("`{name}` disagrees with the pin table: {}", diffs.join("; ")))); }
            }
        }
    }
}

/// Where `default.xdc` and the pin table of a board (`resources`: `port` and `pin`) differ: a port or pin only on one side, or another pin.
pub fn xdc_disagreements(board: &Value, xdc: &str) -> Vec<String> {
    let mut table: std::collections::BTreeMap<String, String> = Default::default();
    for r in board.get("resources").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
        let port = r.get("port").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).or_else(|| r.get("id").and_then(|x| x.as_str())).unwrap_or("");
        if let Some(pin) = r.get("pin").and_then(|x| x.as_str()) { table.insert(port.to_string(), pin.to_uppercase()); }
    }
    let file: std::collections::BTreeMap<String, String> = crate::board::package_pins(xdc).into_iter().collect();
    let mut out = vec![];
    for (p, pin) in &file {
        match table.get(p) { None => out.push(format!("port `{p}` is not in the pin table")), Some(t) if t != pin => out.push(format!("`{p}` is on {pin} in the file, {t} in the table")), _ => {} }
    }
    for p in table.keys() { if !file.contains_key(p) { out.push(format!("port `{p}` of the pin table is not in the file")); } }
    out.truncate(8);
    out
}

/// Same checks on the text of a board pack (the shipped ones are embedded in the program).
pub fn check_board_text(text: &str, devices: &[DevicePack], mut rep: CheckReport) -> CheckReport {
    rep.kind = "board".into();
    let v: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => { rep.push(PackError::new("PCK-008", "board.json", format!("is not valid JSON: {e}"))); return rep; }
    };
    match v.get("pack_format").and_then(|x| x.as_u64()) {
        Some(f) if f > 1 => { rep.push(PackError::new("PCK-001", "pack_format", format!("is {f}; this SIMILERA reads pack_format 1"))); return rep; }
        Some(_) => {}
        None => { rep.push(PackError::new("PCK-008", "pack_format", "is missing or not a number")); return rep; }
    }
    match v.get("kind").and_then(|x| x.as_str()) {
        Some("board") => {}
        Some(other) => { rep.push(PackError::new("PCK-017", "kind", format!("is `{other}` but the file is board.json (a board pack)"))); return rep; }
        None => { rep.push(PackError::new("PCK-008", "kind", "is missing or not a string")); return rep; }
    }
    let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
    if id.is_empty() { rep.push(PackError::new("PCK-008", "id", "is missing")); }
    rep.id = id.to_string();
    let dp_id = v.pointer("/device_pack/id").and_then(|x| x.as_str());
    let part = v.pointer("/part/name").and_then(|x| x.as_str());
    match (dp_id, part) {
        (Some(d), Some(p)) => {
            match devices.iter().find(|x| x.id == d) {
                None => rep.push(PackError::new("PCK-004", "device_pack.id", format!("no installed device pack `{d}`"))),
                Some(dev) => {
                    if let (Some(lo), Some(hi)) = (v.pointer("/device_pack/min_revision").and_then(|x| x.as_u64()), v.pointer("/device_pack/max_revision").and_then(|x| x.as_u64())) {
                        if (dev.revision as u64) < lo || (dev.revision as u64) > hi { rep.push(PackError::new("PCK-012", "device_pack", format!("the installed revision is {}, the board needs {lo}..{hi}", dev.revision))); }
                    } else { rep.push(PackError::new("PCK-008", "device_pack", "min_revision and max_revision are required")); }
                    if dev.part(p).is_none() { rep.push(PackError::new("PCK-014", "part.name", format!("`{p}` is not a part of device pack `{d}`"))); }
                    if let (Some(bd), Some(dd)) = (v.pointer("/constraints/dialect").and_then(|x| x.as_str()), dev.constraints.as_ref()) {
                        if bd != dd.dialect { rep.push(PackError::new("PCK-023", "constraints.dialect", format!("the board writes `{bd}`, the device pack `{d}` reads `{}`", dd.dialect))); }
                    }
                }
            }
        }
        _ => rep.push(PackError::new("PCK-008", "device_pack/part", "device_pack.id and part.name are required")),
    }
    // resources, clock, duplicate pins
    let resources = v.get("resources").and_then(|x| x.as_array());
    match resources {
        None => rep.push(PackError::new("PCK-008", "resources", "is missing or not a list")),
        Some(rs) => {
            let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
            for r in rs { if let Some(p) = r.get("pin").and_then(|x| x.as_str()) { *seen.entry(p.to_uppercase()).or_default() += 1; } }
            for (p, n) in seen { if n > 1 { rep.push(PackError::new("PCK-013", "resources", format!("pin {p} is used by {n} resources"))); } }
            for r in rs { if let Some(a) = r.get("active").and_then(|x| x.as_str()).filter(|a| *a != "low" && *a != "high") { rep.push(PackError::new("PCK-008", format!("resources.{}.active", r.get("id").and_then(|x| x.as_str()).unwrap_or("?")), format!("is `{a}`; `low` or `high` expected"))); } }
            if let Some(c) = v.pointer("/clock/resource").and_then(|x| x.as_str()) {
                if !rs.iter().any(|r| r.get("id").and_then(|x| x.as_str()) == Some(c)) { rep.push(PackError::new("PCK-019", "clock.resource", format!("`{c}` is not a resource"))); }
            } else { rep.push(PackError::new("PCK-019", "clock.resource", "is missing")); }
            // the parts the board simulation models (report 61): optional
            if let Some(pv) = v.get("parts") {
                match serde_json::from_value::<Vec<crate::board::PartDecl>>(pv.clone()) {
                    Err(e) => rep.push(PackError::new("PCK-008", "parts", format!("is not a list of parts: {e}"))),
                    Ok(parts) => {
                        let ids: std::collections::BTreeSet<&str> = rs.iter().filter_map(|r| r.get("id").and_then(|x| x.as_str())).collect();
                        for (id, key, text) in crate::boardsim::parts::check(&parts, &|r| ids.contains(r)) { rep.push(PackError::new(id, key, text)); }
                    }
                }
            }
        }
    }
    if v.pointer("/licence/pin_data").and_then(|x| x.as_str()).map_or(true, |s| s.trim().is_empty()) {
        rep.push(PackError::new("PCK-011", "licence.pin_data", "no licence of the pin data is recorded"));
    }
    // a board with unfinished parts is `incomplete`
    let inc: Vec<String> = v.pointer("/status/incomplete").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if !inc.is_empty() { rep.push(PackError::new("PCK-009", "status.incomplete", format!("incomplete: {}", inc.join(", ")))); }
    rep
}

/// `pack.json` or `board.json` decides the kind by the file name (5.1.6): runs the matching check on the folder.
pub fn load_and_check(dir: &Path, opts: &CheckOpts, devices: &[DevicePack]) -> CheckReport {
    let (d, b) = (dir.join("pack.json").fs_is_file(), dir.join("board.json").fs_is_file());
    match (d, b) {
        (true, true) => { let mut r = CheckReport::default(); r.push(PackError::new("PCK-017", dir.display().to_string(), "the folder holds both pack.json and board.json")); r }
        (true, false) => check_device_pack(dir, opts).1,
        (false, true) => check_board_pack(dir, devices),
        (false, false) => { let mut r = CheckReport::default(); r.push(PackError::new("PCK-005", dir.display().to_string(), "holds neither pack.json nor board.json")); r }
    }
}

// ------------------------------------------------------------------------------------------------------------------------ expansion

/// Values the placeholders take for one project and one bundle.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub part: String,
    pub top: String,
    pub build: PathBuf,
    pub project: PathBuf,
    pub bundle: PathBuf,
    pub pack_dir: Option<PathBuf>,
    pub run: Option<PathBuf>,
    pub xdc: Option<PathBuf>,
    pub freq: f32,
    pub chipdb: PathBuf,
    pub xray_db: Option<PathBuf>,
    /// the pack's own file names and the part's settings (format 2)
    pub files: BTreeMap<String, String>,
    pub settings: BTreeMap<String, String>,
    pub sim_models: Option<PathBuf>,
    pub read_sources: String,
    /// the level `{verbosity_args}` is filled for (nothing at `normal`; per tool otherwise: `verbosity::args`)
    pub verbosity: Level,
}

fn is_sv(p: &Path) -> bool { p.extension().map_or(false, |e| e.eq_ignore_ascii_case("sv")) }
fn fwd(p: &Path) -> String { p.display().to_string().replace('\\', "/") }
/// Path in a Yosys script line: forward slashes, quoted only if it contains a space (what was measured to work; same rule as flow.rs).
fn qp(p: &Path) -> String { let f = fwd(p); if f.contains(' ') { format!("\"{f}\"") } else { f } }

/// A source file for `read_slang`. Yosys gives that command its words with their quotation marks, so a quoted name is not found (folder "My Lab",
/// 2026-12-29). A path with a space is therefore written relative to the project folder `dir`, where Yosys is started; a space that is left stands as
/// `?`, which the reader takes as "any one character".
fn slang_path(dir: &Path, p: &Path) -> String {
    let f = fwd(p);
    if !f.contains(' ') { return f; }
    p.strip_prefix(dir).map(fwd).unwrap_or(f).replace(' ', "?")
}

/// The Yosys lines that read the project sources, without a final line break (`{read_sources}`). `dir`: the project folder, in which Yosys runs.
pub fn read_sources(dir: &Path, designs: &[PathBuf], top: &str) -> String {
    if designs.iter().any(|p| is_sv(p)) {
        // N-07: a Verilog file that instantiates Xilinx primitives (a clocking wrapper with an MMCM) is read first by the Verilog reader, which
        // keeps the primitives' real-valued parameters; the SystemVerilog reader then finds its module as a known one [M: n07-probe.md part C]
        let prim = |p: &PathBuf| !is_sv(p) && crate::fsx::read_to_string(p).map_or(false, |t| !crate::timingcons::primitives_in(&t).is_empty());
        let mut s = String::new();
        for p in designs.iter().filter(|p| prim(p)) { s.push_str(&format!("read_verilog {}\n", qp(p))); }
        s.push_str(&format!("read_slang --top {top}"));
        for p in designs.iter().filter(|p| !prim(p)) { s.push_str(&format!(" {}", slang_path(dir, p))); }
        s
    } else {
        designs.iter().map(|p| format!("read_verilog {}", qp(p))).collect::<Vec<_>>().join("\n")
    }
}

enum Val { Path(PathBuf), Text(String) }

impl Ctx {
    /// The context of a run: the project, the bundle's tools and (optionally) the pack folder and the run folder. Build folder, constraints file and
    /// frequency come from `Cfg::from_project`, the one place that knows them today.
    pub fn new(proj: &Project, tools: &Tools, pack_dir: Option<&Path>, run: Option<&Path>) -> Ctx {
        let cfg = Cfg::base(proj, tools);
        let (rs, top) = (read_sources(&cfg.dir, &cfg.designs, &cfg.top), cfg.top.clone());
        Ctx {
            part: cfg.part.clone(), top, build: cfg.build.clone(), project: cfg.dir.clone(), bundle: tools.root.clone(),
            pack_dir: pack_dir.map(|p| p.to_path_buf()), run: run.map(|p| p.to_path_buf()), xdc: cfg.xdc.clone(), freq: cfg.freq,
            chipdb: cfg.chipdb.clone(), xray_db: Some(tools.prjxray.clone()), files: Default::default(), settings: Default::default(), sim_models: None, read_sources: rs, verbosity: Level::Normal,
        }
    }

    fn value(&self, name: &str) -> Result<Val, PackError> {
        let top = &self.top;
        let none = |what: &str| PackError::new("PCK-007", format!("{{{name}}}"), format!("has no value here: {what}"));
        if let Some(k) = name.strip_prefix("settings.") { return self.settings.get(k).map(|v| Val::Text(v.clone())).ok_or_else(|| none("the part has no such setting")); }
        if let Some(f) = self.files.get(name) { return Ok(Val::Path(self.build.join(f.replace("{top}", top)))); }
        Ok(match name {
            "part" => Val::Text(self.part.clone()),
            "top" => Val::Text(top.clone()),
            "freq_mhz" => Val::Text(format!("{}", self.freq)),
            "read_sources" => Val::Text(self.read_sources.clone()),
            "chipdb" => Val::Path(self.chipdb.clone()),
            "json" => Val::Path(self.build.join(format!("{top}.json"))),
            "mapped" => Val::Path(self.build.join(format!("{top}_mapped.v"))),
            "fasm" => Val::Path(self.build.join(format!("{top}.fasm"))),
            "bit" => Val::Path(self.build.join(format!("{top}.bit"))),
            "report" => Val::Path(self.build.join(format!("{top}_report.json"))),
            // N-05: the routed netlist with every cell's bel (nextpnr --write), read by the device view
            "placed" => Val::Path(crate::floorplan::placed_path(&self.build, top)),
            "stat" => Val::Path(self.build.join("stat.txt")),
            // no constraints file: the placeholder is an empty path, and flow.rs refuses the implementation step before any tool starts
            "xdc" | "pins" => Val::Path(self.xdc.clone().unwrap_or_default()),
            "xray_db" => Val::Path(self.xray_db.clone().ok_or_else(|| none("the pack names no X-Ray data"))?),
            "sim_models" => Val::Path(self.sim_models.clone().ok_or_else(|| none("the pack has no netlist step"))?),
            "build" => Val::Path(self.build.clone()),
            "project" => Val::Path(self.project.clone()),
            "bundle" => Val::Path(self.bundle.clone()),
            "pack" => Val::Path(self.pack_dir.clone().ok_or_else(|| none("the pack is built in"))?),
            "run" => Val::Path(self.run.clone().ok_or_else(|| none("no run folder"))?),
            "verbosity_args" => return Err(PackError::new("PCK-007", "{verbosity_args}", "is allowed only as a whole argument")),
            other => return Err(PackError::new("PCK-007", format!("{{{other}}}"), "is not a placeholder of the table")),
        })
    }

    /// One argument or file name. In `script` mode paths are written for a Yosys script (forward slashes, quoted if they hold a space); in
    /// argument mode they are written as the program receives them (`Path::display`), and a `/rel/path` after a path placeholder is joined with
    /// the platform separator, so `{build}/pnr.log` equals `build.join("pnr.log")`.
    pub fn expand(&self, s: &str, script: bool) -> Result<String, PackError> {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let after = &rest[i + 1..];
            let Some(j) = after.find('}') else { break };
            out.push_str(&rest[..i]);
            let name = &after[..j];
            let tail = &after[j + 1..];
            match self.value(name)? {
                Val::Text(t) => { out.push_str(&t); rest = tail; }
                Val::Path(p) => {
                    // a relative part after the placeholder, up to the end of the text or the next placeholder
                    let end = tail.find('{').unwrap_or(tail.len());
                    let (lit, after_lit) = tail.split_at(end);
                    if script {
                        out.push_str(&qp(&p));
                        rest = tail;
                    } else if lit.starts_with(['/', '\\']) && !after_lit.starts_with('{') {
                        let mut pb = p;
                        for c in lit.split(['/', '\\']).filter(|c| !c.is_empty()) { pb = pb.join(c); }
                        out.push_str(&pb.display().to_string());
                        rest = after_lit;
                    } else { out.push_str(&p.display().to_string()); rest = tail; }
                }
            }
        }
        out.push_str(rest);
        Ok(out)
    }

    /// The arguments of one tool call; `{verbosity_args}` as a whole argument stands for the extra arguments of `tool_id` at this level.
    pub fn expand_args(&self, tool_id: &str, args: &[String]) -> Result<Vec<String>, PackError> {
        let mut v = vec![];
        for a in args {
            if a == "{verbosity_args}" { v.extend(verbosity::args(tool_id, self.verbosity)); }
            // a part's setting that is a whole argument stands for its words: none, one or more options
            else if a.starts_with("{settings.") && a.find('}') == Some(a.len() - 1) { v.extend(self.expand(a, false)?.split_whitespace().map(str::to_string)); }
            else { v.push(self.expand(a, false)?); }
        }
        Ok(v)
    }

    /// A Yosys template filled in (`{read_sources}` and the paths in script form).
    pub fn fill_script(&self, tpl: &str) -> Result<String, PackError> { self.expand(tpl, true) }
}

// ------------------------------------------------------------------------------------------------------------------------ resolver

#[derive(Clone, Debug, PartialEq)]
pub struct PackRef { pub id: String, pub revision: u32, pub pack_json_sha256: String }

/// A tool id (from the registry) with its expanded arguments and the files the runner redirects (no shell redirection is needed).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall { pub tool_id: String, /** the program when the pack names it */ pub program: Option<PathBuf>, pub args: Vec<String>, pub stdin: Option<PathBuf>, pub stdout: Option<PathBuf> }

#[derive(Clone, Debug, PartialEq)]
pub struct XdcDialect { pub name: String, pub dict_form_rejected: bool }

/// Everything pack-specific for one run. The two scripts are the templates already filled in, so `flow.rs` only writes them.
#[derive(Clone, Debug)]
pub struct ResolvedFlow {
    pub pack: PackRef,
    pub part: String, pub package: String, pub speed: String,
    pub chipdb: PathBuf,
    /// size and SHA-256 the manifest records for the chip database (the flow verifies the file at each run start: `verify_chipdb`)
    pub chipdb_bytes: u64, pub chipdb_sha256: String,
    /// `(file name, text)` of the manifest and the templates, copied to `runs/<id>/inputs/pack/` when a run starts
    pub snapshot: Vec<(String, String)>,
    /// `builtin:<id>/synth.ys.tpl` for the embedded pack, else the file in the pack folder
    pub synth_template: PathBuf, pub netlist_template: Option<PathBuf>,
    pub synth_script: String, pub netlist_script: Option<String>,
    pub synth: ToolCall, pub netlist: Option<ToolCall>, pub place_route: ToolCall, pub bitstream: ToolCall,
    /// what the implementation step hands to the bitstream step, and the file that is loaded into the board
    pub routed: PathBuf, pub bit: PathBuf,
    /// the target frequency when the pin file names none: the board's clock (`board=`), else 100 MHz
    pub freq_mhz: f32,
    /// the family needs X-Ray data (checked before any tool starts)
    pub needs_xray: bool,
    /// ending of the pin file, without the dot
    pub pin_file: String,
    pub files: BTreeMap<String, String>, pub settings: BTreeMap<String, String>,
    pub sim_models: Option<PathBuf>,
    pub xdc_dialect: XdcDialect,
    /// `(IDCODE as 0x... text, part prefix)`; a sentinel IDCODE stays as the sentinel (the part guard treats it as unknown)
    pub idcodes: Vec<(String, String)>,
    pub build_only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartInfo { pub name: String, pub package: String, pub speed: String, pub build_only: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo { pub id: String, pub title: String, pub family: String, pub revision: u32, pub parts: Vec<PartInfo>, pub incomplete: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct BoardInfo { pub id: String, pub title: String, pub vendor: String, pub part: String, pub device_pack: String, pub incomplete: bool }

pub trait PackResolver {
    /// The flow at the `normal` level (today's command lines).
    fn resolve(&self, proj: &Project) -> Result<ResolvedFlow, PackError> { self.resolve_at(proj, Level::Normal) }
    fn resolve_at(&self, proj: &Project, level: Level) -> Result<ResolvedFlow, PackError>;
    fn devices(&self) -> Vec<DeviceInfo>;
    fn boards(&self) -> Vec<BoardInfo>;
}

#[derive(Clone, Debug)]
struct Loaded { pack: DevicePack, dir: Option<PathBuf>, synth_tpl: String, netlist_tpl: Option<String>, sha: String, pack_json: String, incomplete: bool }

/// State of one listed pack or board (`packs list`, the Device packs page of Settings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntryState { Ok, Incomplete, Refused }

/// One line of the listing: a device pack or a board pack that was found, valid or not (a refused one is listed greyed with its reasons).
#[derive(Clone, Debug)]
pub struct ListEntry { pub kind: String, pub id: String, pub folder: String, pub title: String, pub detail: String, pub state: EntryState, pub reasons: Vec<PackError> }

/// The installed packs, for both resolvers.
#[derive(Clone, Debug)]
pub struct Registry {
    tools: Tools, packs: Vec<Loaded>, boards: Vec<BoardInfo>, board_texts: std::collections::BTreeMap<String, String>,
    /// the folder of each board pack read from disk (its `layout.json` is the drawing, report 61 L3); built-in boards have none
    board_dirs: std::collections::BTreeMap<String, PathBuf>,
    pub problems: Vec<(String, PackError)>, pub entries: Vec<ListEntry>,
}

fn board_info(text: &str, incomplete: bool) -> Option<BoardInfo> {
    let v: Value = serde_json::from_str(text).ok()?;
    let s = |p: &str| v.pointer(p).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some(BoardInfo { id: s("/id"), title: s("/title"), vendor: s("/vendor"), part: s("/part/name"), device_pack: s("/device_pack/id"), incomplete })
}

/// The parts of a pack for a listing: a part whose chip database is `optional` and not installed (`present` says whether the file exists) gets
/// the note `(optional, not installed)` (OQ-45); a part with a missing required database is a PCK-005 error, which is reported elsewhere.
fn parts_detail(pack: &DevicePack, present: &dyn Fn(&ChipdbDef) -> bool) -> String {
    pack.parts.iter().map(|p| match pack.chipdb_of(p) {
        Some(c) if c.optional && !present(c) => format!("{} (optional, not installed)", p.name),
        _ => p.name.clone(),
    }).collect::<Vec<_>>().join(", ")
}

/// The folders in `d`: the shipped boards in the order of the program's own list, then the others by name.
fn sorted_subdirs(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = crate::fsx::read_dir(d).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_dir()).collect()).unwrap_or_default();
    v.sort_by_key(|p| (crate::board::BUILTIN.iter().position(|b| b.0 == folder_name(p)).unwrap_or(usize::MAX), p.clone()));
    v
}
fn folder_name(d: &Path) -> String { d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }

impl Registry {
    fn empty(tools: Tools) -> Registry { Registry { tools, packs: vec![], boards: vec![], board_texts: Default::default(), board_dirs: Default::default(), problems: vec![], entries: vec![] } }

    /// The device packs and boards embedded in the program; nothing is read from disk.
    pub fn builtin(tools: Tools) -> Registry {
        let mut reg = Registry::empty(tools);
        let cdir = reg.tools.chipdb_dir.clone();
        for (json, synth, netlist) in BUILTIN {
        let pack = DevicePack::parse(json).expect("the shipped pack.json parses (unit tests)");
        let incomplete = json.contains(SENTINEL);
        let detail = parts_detail(&pack, &|c| cdir.join(Path::new(&c.file).file_name().unwrap_or_default()).fs_is_file());
        reg.entries.push(ListEntry { kind: "device".into(), id: pack.id.clone(), folder: "(built in)".into(), title: pack.title.clone(), detail, state: if incomplete { EntryState::Incomplete } else { EntryState::Ok }, reasons: vec![] });
        reg.packs.push(Loaded { pack, dir: None, synth_tpl: synth.to_string(), netlist_tpl: Some(netlist.to_string()), sha: sha256_hex(json.as_bytes()), pack_json: json.to_string(), incomplete });
        }
        for (_, t) in crate::board::BUILTIN {
            let inc = t.contains("\"incomplete\"");
            if let Some(b) = board_info(t, inc) {
                reg.entries.push(ListEntry { kind: "board".into(), id: b.id.clone(), folder: "(built in)".into(), title: b.title.clone(), detail: b.part.clone(), state: if inc { EntryState::Incomplete } else { EntryState::Ok }, reasons: vec![] });
                reg.board_texts.insert(b.id.clone(), t.to_string());
                reg.boards.push(b);
            }
        }
        reg
    }

    /// The shipped read-only folders: `<packs>/*/pack.json` and `<boards>/*/board.json` (spec 5.1.7; no per-user folder in version 1: DEC-21).
    /// A pack that fails its check is left out and listed greyed with its reasons (`entries`, `problems`); **two packs (or two boards) with the
    /// same id are both refused** (`PCK-003`). A chip database that is not present is skipped, not an error; its hash is not computed here
    /// (the flow computes it at each run start, `verify_chipdb`), only its size is compared.
    pub fn from_dirs(packs: &Path, boards: &Path, tools: Tools) -> Registry {
        let mut reg = Registry::empty(tools.clone());
        let opts = CheckOpts { allow_missing_chipdb: true, chipdb_dirs: vec![tools.chipdb_dir.clone()], skip_hash: true };
        let mut found: Vec<(String, PathBuf, DevicePack, CheckReport)> = vec![];
        for d in sorted_subdirs(packs) {
            if !d.join("pack.json").fs_is_file() && !d.join("board.json").fs_is_file() { continue; }
            let name = folder_name(&d);
            let (pack, rep) = check_device_pack(&d, &opts);
            match pack {
                Some(p) if rep.ok() => found.push((name, d, p, rep)),
                p => {
                    let id = p.map(|p| p.id).filter(|s| !s.is_empty()).unwrap_or_else(|| name.clone());
                    for e in &rep.errors { reg.problems.push((name.clone(), e.clone())); }
                    reg.entries.push(ListEntry { kind: "device".into(), id, folder: name, title: String::new(), detail: String::new(), state: EntryState::Refused, reasons: rep.errors });
                }
            }
        }
        let dup = |ids: Vec<&str>, id: &str| ids.iter().filter(|x| **x == id).count() > 1;
        let ids: Vec<String> = found.iter().map(|f| f.2.id.clone()).collect();
        let mut devices: Vec<DevicePack> = vec![];
        for (name, d, pack, rep) in found {
            if dup(ids.iter().map(|s| s.as_str()).collect(), &pack.id) {
                let e = PackError::new("PCK-003", "id", format!("another pack has the id `{}`", pack.id));
                reg.problems.push((name.clone(), e.clone()));
                reg.entries.push(ListEntry { kind: "device".into(), id: pack.id.clone(), folder: name, title: pack.title.clone(), detail: String::new(), state: EntryState::Refused, reasons: vec![e] });
                continue;
            }
            let read = |f: &Option<String>| f.as_ref().and_then(|f| crate::fsx::read_to_string(d.join(f)).ok());
            let synth_tpl = pack.flow.as_ref().and_then(|f| read(&f.synth.script)).unwrap_or_default();
            let netlist_tpl = pack.flow.as_ref().and_then(|f| f.netlist.as_ref()).and_then(|n| read(&n.script));
            let bytes = crate::fsx::read(d.join("pack.json")).unwrap_or_default();
            let (sha, pack_json) = (sha256_hex(&bytes), String::from_utf8_lossy(&bytes).to_string());
            let incomplete = !rep.warnings.is_empty();
            let cdir = tools.chipdb_dir.clone();
            let detail = parts_detail(&pack, &|c| { let base = Path::new(&c.file).file_name().unwrap_or_default().to_os_string(); d.join(&c.file).fs_is_file() || cdir.join(&base).fs_is_file() });
            reg.entries.push(ListEntry { kind: "device".into(), id: pack.id.clone(), folder: name, title: pack.title.clone(), detail,
                state: if incomplete { EntryState::Incomplete } else { EntryState::Ok }, reasons: rep.warnings.clone() });
            devices.push(pack.clone());
            reg.packs.push(Loaded { pack, dir: Some(d), synth_tpl, netlist_tpl, sha, pack_json, incomplete });
        }
        // boards: checked against the device packs that are valid and unique
        let mut bfound: Vec<(String, PathBuf, String, CheckReport)> = vec![];
        for d in sorted_subdirs(boards) {
            if !d.join("board.json").fs_is_file() && !d.join("pack.json").fs_is_file() { continue; }
            let name = folder_name(&d);
            let rep = check_board_pack(&d, &devices);
            if !rep.ok() {
                for e in &rep.errors { reg.problems.push((name.clone(), e.clone())); }
                let id = if rep.id.is_empty() { name.clone() } else { rep.id.clone() };
                reg.entries.push(ListEntry { kind: "board".into(), id, folder: name, title: String::new(), detail: String::new(), state: EntryState::Refused, reasons: rep.errors });
                continue;
            }
            let Ok(text) = crate::fsx::read_to_string(d.join("board.json")) else { continue };
            bfound.push((name, d, text, rep));
        }
        let bids: Vec<String> = bfound.iter().filter_map(|b| board_info(&b.2, false).map(|i| i.id)).collect();
        for (name, dir, text, rep) in bfound {
            let Some(b) = board_info(&text, !rep.warnings.is_empty()) else { continue };
            if dup(bids.iter().map(|s| s.as_str()).collect(), &b.id) {
                let e = PackError::new("PCK-003", "id", format!("another board has the id `{}`", b.id));
                reg.problems.push((name.clone(), e.clone()));
                reg.entries.push(ListEntry { kind: "board".into(), id: b.id.clone(), folder: name, title: b.title.clone(), detail: b.part.clone(), state: EntryState::Refused, reasons: vec![e] });
                continue;
            }
            reg.entries.push(ListEntry { kind: "board".into(), id: b.id.clone(), folder: name, title: b.title.clone(), detail: b.part.clone(), state: if b.incomplete { EntryState::Incomplete } else { EntryState::Ok }, reasons: rep.warnings.clone() });
            reg.board_texts.insert(b.id.clone(), text);
            reg.board_dirs.insert(b.id.clone(), dir);
            reg.boards.push(b);
        }
        reg
    }

    /// Everything found, valid or not (for `packs list` and the Device packs page).
    pub fn listing(&self) -> &[ListEntry] { &self.entries }
    /// The board's JSON text as installed.
    pub fn board_text(&self, id: &str) -> Option<&str> { self.board_texts.get(id).map(|s| s.as_str()) }
    /// The folder of a board pack read from disk (`None` for a built-in board).
    pub fn board_dir(&self, id: &str) -> Option<&Path> { self.board_dirs.get(id).map(|p| p.as_path()) }
    /// The pin data of an installed board.
    pub fn board_pack(&self, id: &str) -> Option<crate::board::BoardPack> { self.board_text(id).and_then(|t| crate::board::BoardPack::parse(t).ok()) }
    /// Does the registry hold a device pack at all?
    pub fn has_packs(&self) -> bool { !self.packs.is_empty() }
    /// The valid device packs themselves (the New board wizard checks a new board against them).
    pub fn device_packs(&self) -> Vec<DevicePack> { self.packs.iter().map(|l| l.pack.clone()).collect() }
    /// Where the shipped packs were read from (`None` for the built-in pack).
    pub fn folders(&self) -> Vec<PathBuf> { self.packs.iter().filter_map(|l| l.dir.clone()).collect() }
    /// The parts of a device pack, for the choosers.
    pub fn parts_of(&self, pack_id: &str) -> Vec<PartInfo> {
        self.packs.iter().find(|l| l.pack.id == pack_id).map(|l| l.pack.parts.iter().map(|p| PartInfo { name: p.name.clone(), package: p.package.clone(), speed: p.speed.clone(), build_only: p.build_only }).collect()).unwrap_or_default()
    }

    /// Selection rules (5.1.6): `pack=` names a pack (else PCK-004) that lists the part (else PCK-016); without `pack=` the one pack that lists
    /// the part is used (none: PCK-016, two: PCK-015); `board=` must name a board whose part equals the project's (else PCK-014).
    fn select(&self, proj: &Project) -> Result<&Loaded, PackError> {
        // an empty value is the same as no key (the Settings page clears a key by writing an empty value)
        if let Some(b) = proj.get("board").filter(|s| !s.is_empty()) {
            match self.boards.iter().find(|x| x.id == b) {
                Some(bi) if bi.part != proj.part => return Err(PackError::new("PCK-014", "board", format!("board `{b}` is built on {}, the project part is {}", bi.part, proj.part))),
                Some(_) => {}
                None => return Err(self.why_refused(&proj.part, b).unwrap_or_else(|| PackError::new("PCK-004", "board", format!("no installed board `{b}`")))),
            }
        }
        if let Some(id) = proj.get("pack").filter(|s| !s.is_empty()) {
            let l = self.packs.iter().find(|l| l.pack.id == id).ok_or_else(|| PackError::new("PCK-004", "pack", format!("no installed pack `{id}`")))?;
            if l.pack.part(&proj.part).is_none() { return Err(PackError::new("PCK-016", "pack", format!("pack `{id}` does not list the part {}", proj.part))); }
            return Ok(l);
        }
        let listing: Vec<&Loaded> = self.packs.iter().filter(|l| l.pack.part(&proj.part).is_some()).collect();
        match listing.len() {
            0 => Err(PackError::new("PCK-016", "part", format!("no installed pack lists the part {}", proj.part))),
            1 => Ok(listing[0]),
            _ => Err(PackError::new("PCK-015", "part", format!("{} packs list the part {}: set `pack=` in similera.proj", listing.len(), proj.part))),
        }
    }

    /// A board can be missing because the check refused it, or the device pack it needs (a chip database of another version): that reason is told.
    fn why_refused(&self, part: &str, board: &str) -> Option<PackError> {
        let pack = builtin_of(part).map(|p| p.id.as_str());
        [pack, Some(board)].into_iter().flatten().find_map(|id| self.problems.iter().find(|(n, _)| n.rsplit(['/', '\\']).next() == Some(id))).map(|(_, e)| e.clone())
    }

    /// The pack that builds a part: the one the project names, else the first that lists the part.
    fn pack_of(&self, part: &str, pack: Option<&str>) -> Option<&Loaded> {
        self.packs.iter().filter(|l| l.pack.part(part).is_some()).find(|l| pack.map_or(true, |id| id.is_empty() || l.pack.id == id))
    }
    /// For a part of a family without X-Ray data: the chip database its build uses.
    pub fn chipdb_without_xray(&self, part: &str) -> Option<PathBuf> {
        let l = self.pack_of(part, None).filter(|l| l.pack.xray_db.is_none())?;
        let c = l.pack.chipdb_of(l.pack.part(part)?)?;
        Some(l.dir.as_ref().map(|d| d.join(&c.file)).filter(|f| f.fs_is_file()).unwrap_or_else(|| self.tools.chipdb_dir.join(Path::new(&c.file).file_name().unwrap_or_default())))
    }

    pub fn resolve(&self, proj: &Project) -> Result<ResolvedFlow, PackError> { self.resolve_at(proj, Level::Normal) }

    pub fn resolve_at(&self, proj: &Project, level: Level) -> Result<ResolvedFlow, PackError> {
        let l = self.select(proj)?;
        let p = &l.pack;
        let flow = p.flow.as_ref().ok_or_else(|| PackError::new("PCK-010", "flow", format!("pack `{}` lists parts but has no flow: it cannot build `{}`", p.id, proj.part)))?;
        let part = p.part(&proj.part).expect("select checked the part");
        let cdb = p.chipdb_of(part).ok_or_else(|| PackError::new("PCK-008", format!("parts[{}].chipdb", part.name), "names no chip database"))?;
        let mut ctx = Ctx::new(proj, &self.tools, l.dir.as_deref(), None);
        ctx.verbosity = level;
        // chip database: the pack folder first, else the bundle's data/chipdb (where today's bundle keeps the files)
        let base = Path::new(&cdb.file).file_name().map(|n| n.to_os_string()).unwrap_or_default();
        let in_pack = l.dir.as_ref().map(|d| d.join(&cdb.file)).filter(|f| f.fs_is_file());
        ctx.chipdb = in_pack.unwrap_or_else(|| self.tools.chipdb_dir.join(&base));
        ctx.xray_db = p.xray_db.as_ref().map(|x| ctx.expand(x, false)).transpose()?.map(PathBuf::from);
        (ctx.files, ctx.settings) = (p.files.clone(), part.settings.clone());
        if crate::flow::pin_file_mhz(proj).is_none() { if let Some(b) = proj.get("board").and_then(|b| self.board_pack(b)).filter(|b| b.clock.mhz > 0.0) { ctx.freq = b.clock.mhz as f32; } }
        if let Some(n) = &flow.netlist { if let Some(sm) = &n.sim_models { ctx.sim_models = Some(PathBuf::from(ctx.expand(sm, false)?)); } }
        let call = |s: &StepDef| -> Result<ToolCall, PackError> {
            Ok(ToolCall {
                tool_id: s.tool.clone(), program: s.program.as_ref().map(|p| self.tools.root.join(p)), args: ctx.expand_args(&s.tool, &s.args)?,
                stdin: s.stdin.as_ref().map(|x| ctx.expand(x, false)).transpose()?.map(PathBuf::from),
                stdout: s.stdout.as_ref().map(|x| ctx.expand(x, false)).transpose()?.map(PathBuf::from),
            })
        };
        let tpl_path = |f: &Option<String>| f.as_ref().map(|f| match &l.dir { Some(d) => d.join(f), None => PathBuf::from(format!("builtin:{}/{}", p.id, f)) });
        let netlist = flow.netlist.as_ref().map(|n| call(n)).transpose()?;
        // the files the steps write: a program that writes to its standard output or reads the routed design from its standard input names them there
        let file = |names: [&Option<String>; 2], default: &str| -> Result<PathBuf, PackError> { Ok(PathBuf::from(ctx.expand(names.into_iter().flatten().next().map_or(default, |s| s.as_str()), false)?)) };
        let routed = file([&flow.place_route.output, &flow.bitstream.stdin], "{fasm}")?;
        let bit = file([&flow.bitstream.output, &flow.bitstream.stdout], "{bit}")?;
        // the files of the run's snapshot (`runs/<id>/inputs/pack/`): the manifest and the templates as they were when the run started
        let mut snapshot: Vec<(String, String)> = vec![("pack.json".into(), l.pack_json.clone())];
        if let Some(f) = &flow.synth.script { snapshot.push((f.clone(), l.synth_tpl.clone())); }
        if let (Some(f), Some(t)) = (flow.netlist.as_ref().and_then(|n| n.script.clone()), &l.netlist_tpl) { snapshot.push((f, t.clone())); }
        Ok(ResolvedFlow {
            pack: PackRef { id: p.id.clone(), revision: p.revision, pack_json_sha256: l.sha.clone() },
            part: part.name.clone(), package: part.package.clone(), speed: part.speed.clone(),
            chipdb: ctx.chipdb.clone(), chipdb_bytes: cdb.bytes, chipdb_sha256: cdb.sha256.clone(), snapshot,
            synth_template: tpl_path(&flow.synth.script).unwrap_or_default(),
            netlist_template: tpl_path(&flow.netlist.as_ref().and_then(|n| n.script.clone())),
            synth_script: ctx.fill_script(&l.synth_tpl)?,
            netlist_script: l.netlist_tpl.as_ref().map(|t| ctx.fill_script(t)).transpose()?,
            synth: call(&flow.synth)?, netlist, place_route: call(&flow.place_route)?, bitstream: call(&flow.bitstream)?, routed, bit,
            freq_mhz: ctx.freq, needs_xray: p.xray_db.is_some(), pin_file: p.pin_file().to_string(), files: ctx.files.clone(), settings: ctx.settings.clone(),
            sim_models: ctx.sim_models.clone(),
            xdc_dialect: XdcDialect { name: p.constraints.as_ref().map(|c| c.dialect.clone()).unwrap_or_default(), dict_form_rejected: p.constraints.as_ref().map_or(false, |c| c.dict_form == "rejected") },
            idcodes: p.programmer.idcodes.iter().map(|i| (i.idcode.clone(), i.part.clone())).collect(),
            build_only: part.build_only,
        })
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.packs.iter().map(|l| DeviceInfo {
            id: l.pack.id.clone(), title: l.pack.title.clone(), family: l.pack.family.clone(), revision: l.pack.revision, incomplete: l.incomplete,
            parts: l.pack.parts.iter().map(|p| PartInfo { name: p.name.clone(), package: p.package.clone(), speed: p.speed.clone(), build_only: p.build_only }).collect(),
        }).collect()
    }
    pub fn boards(&self) -> Vec<BoardInfo> { self.boards.clone() }
}

/// Answers from the Artix-7 pack embedded in the program: the same command lines `flow.rs` builds today (tests/pack_resolver.rs).
pub struct BuiltinArtix7Resolver(Registry);

impl BuiltinArtix7Resolver { pub fn new(tools: Tools) -> BuiltinArtix7Resolver { BuiltinArtix7Resolver(Registry::builtin(tools)) } }

impl PackResolver for BuiltinArtix7Resolver {
    fn resolve_at(&self, proj: &Project, level: Level) -> Result<ResolvedFlow, PackError> { self.0.resolve_at(proj, level) }
    fn devices(&self) -> Vec<DeviceInfo> { self.0.devices() }
    fn boards(&self) -> Vec<BoardInfo> { self.0.boards() }
}

/// Reads the shipped read-only folders (`<exe>/packs`, `<exe>/boards`); GS-13 adds the GUI and `validate-pack` around it.
pub struct DiskResolver(pub Registry);

impl DiskResolver { pub fn new(packs: &Path, boards: &Path, tools: Tools) -> DiskResolver { DiskResolver(Registry::from_dirs(packs, boards, tools)) } }

impl PackResolver for DiskResolver {
    fn resolve_at(&self, proj: &Project, level: Level) -> Result<ResolvedFlow, PackError> { self.0.resolve_at(proj, level) }
    fn devices(&self) -> Vec<DeviceInfo> { self.0.devices() }
    fn boards(&self) -> Vec<BoardInfo> { self.0.boards() }
}

// ------------------------------------------------------------------------------------------------------------ shipped folders and the flow

/// Folders of the shipped packs: `SIMILERA_PACKS` (and `SIMILERA_BOARDS`, default `<packs>/../boards`) for tests, else `<bundle>/packs` and
/// `<bundle>/boards`, else the folders next to the executable. `None` when none of them holds a `pack.json`.
pub fn shipped_dirs(tools: &Tools) -> Option<(PathBuf, PathBuf)> {
    if let Ok(p) = std::env::var("SIMILERA_PACKS") {
        if !p.is_empty() {
            let b = std::env::var("SIMILERA_BOARDS").ok().filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&p).join("..").join("boards"));
            return Some((PathBuf::from(p), b));
        }
    }
    let has = |d: &Path| sorted_subdirs(d).iter().any(|s| s.join("pack.json").fs_is_file());
    let mut roots = vec![tools.root.clone()];
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) { roots.push(d); }
    roots.into_iter().map(|r| (r.join("packs"), r.join("boards"))).find(|(p, _)| has(p))
}

/// The registry the flow uses: the shipped folders when they hold at least one valid pack, else the pack built into the program (so that a
/// bundle without a `packs` folder, a development tree and every test keep working with the same command lines). Packs that were refused stay
/// in `problems` and `entries` either way.
pub fn default_registry(tools: &Tools) -> Registry {
    match shipped_dirs(tools) {
        None => Registry::builtin(tools.clone()),
        Some((p, b)) => {
            let disk = Registry::from_dirs(&p, &b, tools.clone());
            if disk.has_packs() { return disk; }
            let mut r = Registry::builtin(tools.clone());
            r.problems = disk.problems;
            r.entries.extend(disk.entries);
            r
        }
    }
}

static INSTALLED: std::sync::Mutex<Option<Registry>> = std::sync::Mutex::new(None);

/// Makes `r` the registry the program's choosers read (the New Project wizard, `similera-cli new`): set at start and by "Rescan".
pub fn install_registry(r: Registry) { if let Ok(mut g) = INSTALLED.lock() { *g = Some(r); } }

/// Runs `f` on the installed registry; `None` when none was installed (then the built-in boards are the choice).
pub fn installed<R>(f: impl FnOnce(&Registry) -> R) -> Option<R> { INSTALLED.lock().ok().and_then(|g| g.as_ref().map(f)) }

/// The ending of the pin file of a part's family, from the installed packs, else from the packs in the program; `xdc` when none lists the part.
pub fn pin_file(part: &str, pack: Option<&str>) -> String { installed(|r| r.pack_of(part, pack).map(|l| l.pack.pin_file().to_string())).flatten().or_else(|| builtin_of(part).map(|p| p.pin_file().to_string())).unwrap_or_else(|| XDC.into()) }

/// `f` on the installed pack that lists a part, else on the pack in the program.
fn with_pack<R>(part: &str, f: impl Fn(&DevicePack) -> Option<R>) -> Option<R> { installed(|r| r.pack_of(part, None).and_then(|l| f(&l.pack))).flatten().or_else(|| builtin_of(part).and_then(&f)) }

/// For a part of a family without X-Ray data: the id of its chip database and its package.
pub fn chip_of(part: &str) -> Option<(String, String)> { with_pack(part, |p| if p.xray_db.is_some() { None } else { p.part(part).map(|d| (d.chipdb.clone(), d.package.clone())) }) }

/// The name of one of the pack's own files in the build folder (`files`).
pub fn file_name(part: &str, key: &str, top: &str) -> Option<String> { with_pack(part, |p| p.files.get(key).map(|f| f.replace("{top}", top))) }

/// The pack in the program that lists a part.
pub fn builtin_of(part: &str) -> Option<&'static DevicePack> {
    static PACKS: std::sync::OnceLock<Vec<DevicePack>> = std::sync::OnceLock::new();
    PACKS.get_or_init(|| BUILTIN.iter().filter_map(|b| DevicePack::parse(b.0).ok()).collect()).iter().find(|p| p.part(part).is_some())
}

/// Can a design for this part be loaded into a board? The pack of its family names the ways (`programmer.modes`); a part no pack lists is left to the
/// loader's own checks.
pub fn can_load(part: &str) -> bool {
    let modes = |p: &DevicePack| p.programmer.modes.iter().any(|m| m == "sram") && !p.parts.iter().any(|x| x.name == part && x.no_load);
    installed(|r| r.pack_of(part, None).map(|l| modes(&l.pack))).flatten().or_else(|| builtin_of(part).map(modes)).unwrap_or(true)
}

/// The chip a Gowin part is in the table of chip numbers (`hw::IDCODES`), for example `GW1N-9C`; None: a part of another maker.
pub fn gowin_chip(part: &str) -> Option<String> {
    let chip = |p: &DevicePack| if p.family == "gowin" { p.parts.iter().find(|x| x.name == part).and_then(|x| x.settings.get("family").cloned()) } else { None };
    installed(|r| r.pack_of(part, None).map(|l| chip(&l.pack))).flatten().or_else(|| builtin_of(part).map(chip)).flatten()
}

/// The name of the bitstream file of a part's pack for the top module `top`.
pub fn bit_name_of(part: &str, top: &str) -> String {
    installed(|r| r.pack_of(part, None).map(|l| l.pack.bit_name(top))).flatten().or_else(|| builtin_of(part).map(|p| p.bit_name(top))).unwrap_or_else(|| format!("{top}.bit"))
}

/// The file Generate Bitstream writes for a project: `build/<top>.bit`, or the name the part's pack gives it.
pub fn bit_file(proj: &Project) -> PathBuf {
    proj.dir.join("build").join(of_pack(proj, |p| p.bit_name(&proj.top)).unwrap_or_else(|| format!("{}.bit", proj.top)))
}

/// `f` of the pack a project's part belongs to: the installed one, else the one in the program.
fn of_pack<T>(proj: &Project, f: impl Fn(&DevicePack) -> T) -> Option<T> {
    installed(|r| r.pack_of(&proj.part, proj.get("pack")).map(|l| f(&l.pack))).flatten().or_else(|| builtin_of(&proj.part).map(&f))
}

/// The file Run Implementation writes for the bitstream step: `build/<top>.fasm`, or the pack's `routed` file.
pub fn impl_file(proj: &Project) -> PathBuf {
    let name = of_pack(proj, |p| p.files.get("routed").map(|f| f.replace("{top}", &proj.top))).flatten();
    proj.dir.join("build").join(name.unwrap_or_else(|| format!("{}.fasm", proj.top)))
}

/// The tool of the bitstream step, as the run folders name it.
pub fn bit_tool(proj: &Project) -> String { of_pack(proj, |p| p.flow.as_ref().map(|f| f.bitstream.tool.clone())).flatten().unwrap_or_else(|| "fpga-as".into()) }

/// The resolver of the flow and the GUI: `default_registry`.
pub struct DefaultResolver(pub Registry);

impl DefaultResolver { pub fn new(tools: &Tools) -> DefaultResolver { DefaultResolver(default_registry(tools)) } }

impl PackResolver for DefaultResolver {
    fn resolve_at(&self, proj: &Project, level: Level) -> Result<ResolvedFlow, PackError> { self.0.resolve_at(proj, level) }
    fn devices(&self) -> Vec<DeviceInfo> { self.0.devices() }
    fn boards(&self) -> Vec<BoardInfo> { self.0.boards() }
}

/// Checks the chip database a run is about to use (spec 5.1.5: hashed at each run start, no cache). Missing file: `Ok(false)` (the tool will say
/// so itself, as it always did); present and equal: `Ok(true)`; present but another size or hash: `PCK-002`.
pub fn verify_chipdb(rf: &ResolvedFlow) -> Result<bool, PackError> {
    if !rf.chipdb.fs_is_file() || rf.chipdb_sha256.is_empty() { return Ok(false); }
    let (h, n) = sha256_file(&rf.chipdb).map_err(|e| PackError::new("PCK-005", rf.chipdb.display().to_string(), format!("cannot be read: {e}")))?;
    if n != rf.chipdb_bytes || !h.eq_ignore_ascii_case(&rf.chipdb_sha256) {
        return Err(PackError::new("PCK-002", rf.chipdb.display().to_string(), format!("size {n} (manifest {}), sha256 {h} (manifest {})", rf.chipdb_bytes, rf.chipdb_sha256)));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn verilog_files_with_primitives_are_read_before_read_slang() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("twoclk-sv");
        let s = read_sources(&d, &[d.join("clkgen.v"), d.join("twoclk_sv_top.sv")], "twoclk_sv_top");
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines.len(), 2, "{s}");
        assert!(lines[0].starts_with("read_verilog ") && lines[0].ends_with("clkgen.v"), "{s}");
        assert!(lines[1].starts_with("read_slang --top twoclk_sv_top ") && lines[1].ends_with("twoclk_sv_top.sv") && !lines[1].contains("clkgen"), "{s}");
        // MINI-CPU (no primitive): one read_slang line as before
        let m = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu");
        assert!(read_sources(&m, &[m.join("mini_alu.sv"), m.join("mini_cpu.sv")], "x").starts_with("read_slang --top x"));
    }

    /// 1.0.5: a project folder with a space in its name. No quotation mark may reach `read_slang`; `read_verilog` takes them.
    #[test]
    fn names_with_a_space() {
        let d = Path::new("C:/My Lab/p 1");
        assert_eq!(read_sources(d, &[d.join("a.sv"), d.join("sub").join("b c.v"), PathBuf::from("D:/x y/z.sv"), PathBuf::from("D:/w/v.sv")], "t"), "read_slang --top t a.sv sub/b?c.v D:/x?y/z.sv D:/w/v.sv");
        assert_eq!(read_sources(d, &[d.join("a.v")], "t"), "read_verilog \"C:/My Lab/p 1/a.v\"");
    }

    use super::*;

    fn pack_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("packs").join("artix7") }
    fn boards_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("boards") }
    fn tmp(tag: &str) -> PathBuf {
        let d = crate::fsx::temp_dir().join(format!("similera-pack-{tag}-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        d
    }
    fn copy_pack(tag: &str) -> PathBuf {
        let d = tmp(tag);
        for f in ["pack.json", "synth.ys.tpl", "netlist.ys.tpl"] { crate::fsx::copy(pack_dir().join(f), d.join(f)).unwrap(); }
        d
    }
    fn lax() -> CheckOpts { CheckOpts { allow_missing_chipdb: true, chipdb_dirs: vec![], skip_hash: false } }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        // pieces of any size give the same result as one call
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 3) as u8).collect();
        let mut s = Sha256::new();
        for ch in data.chunks(37) { s.update(ch); }
        assert_eq!(hex(&s.finish()), sha256_hex(&data));
    }

    #[test]
    fn pack_artix7_json() {
        let p = DevicePack::parse(ARTIX7_PACK_JSON).unwrap();
        assert_eq!((p.pack_format, p.kind.as_str(), p.id.as_str(), p.revision), (1, "device", "artix7", 2));
        assert_eq!(p.parts.iter().map(|x| (x.name.as_str(), x.build_only)).collect::<Vec<_>>(), vec![("xc7a100tcsg324-1", false), ("xc7a50tcsg324-1", true)]);
        // sizes and SHA-256 values of the XADC-capable chip databases (rc.4 default, author 2026-12-09; v2-toolchain README section 1)
        let c: Vec<(&str, u64, &str)> = p.chipdbs.iter().map(|c| (c.id.as_str(), c.bytes, c.sha256.as_str())).collect();
        assert_eq!(c, vec![
            ("chipdb-xc7a100t", 40_128_339, "4e353fb3d94f6b6a540776457c9cb0985cfdfc4a2661ef274eaf138458e8ec6d"),
            ("chipdb-xc7a50t", 30_515_271, "89c212e36ccb75da4be09d0f2e5765e6ccd542b39058545a193ee613a72bf0ca"),
        ]);
        assert!(p.needs_release.is_empty());
        // OQ-45: the 100T chip database is required, the 50T one optional (the default bundle does not carry it: DEC-49)
        assert_eq!(p.chipdbs.iter().map(|c| (c.id.as_str(), c.optional)).collect::<Vec<_>>(), vec![("chipdb-xc7a100t", false), ("chipdb-xc7a50t", true)]);
        // the IDCODE table is the one of hw.rs: only the 100T value, the 50T one is the sentinel
        assert_eq!(p.idcode_table(), vec![(0x0363_1093, "xc7a100t".to_string())]);
        assert_eq!(crate::hw::IDCODES[0], (0x0363_1093u32, "xc7a100t"));
        let g = DevicePack::parse(GOWIN_PACK_JSON).unwrap();
        assert_eq!(g.idcode_table(), [(1, "GW1N-9C"), (2, "GW2A-18"), (3, "GW1NSR-4C"), (4, "GW1NZ-1")].map(|(i, n)| (crate::hw::IDCODES[i].0, n.to_string())));
        assert_eq!(g.chipdbs.iter().map(|c| c.optional).collect::<Vec<_>>(), [false, true, true, true], "a tool folder with the data of the 9K alone builds for the 9K");
        for p in &g.parts { assert!(can_load(&p.name) == (p.name == "GW1NR-LV9QN88PC6/I5") && p.settings.contains_key("synth") && p.settings.contains_key("pins"), "{}", p.name); }
        assert!(can_load("xc7a100tcsg324-1") && can_load("xc7a50tcsg324-1"), "of the Tang Nanos only the 9K was loaded on a board");
        assert_eq!((gowin_chip("GW1NR-LV9QN88PC6/I5").as_deref(), gowin_chip("xc7a100tcsg324-1")), (Some("GW1N-9C"), None));
        assert_eq!((bit_name_of("GW1NR-LV9QN88PC6/I5", "t").as_str(), bit_name_of("xc7a100tcsg324-1", "t").as_str()), ("t.fs", "t.bit"));
        assert_eq!((pin_file("GW1NR-LV9QN88PC6/I5", None).as_str(), pin_file("xc7a100tcsg324-1", None).as_str()), ("cst", "xdc"));
        assert_eq!(p.programmer.idcodes[1].idcode, SENTINEL);
    }

    #[test]
    fn shipped_pack_checks_ok_with_warning() {
        let (p, rep) = check_device_pack(&pack_dir(), &lax());
        assert!(p.is_some());
        assert!(rep.ok(), "{:?}", rep.errors);
        assert!(rep.data_only);
        // the sentinel fields make the pack `incomplete`: one PCK-009 warning that names them
        assert_eq!(rep.warnings.len(), 1, "{:?}", rep.warnings);
        assert_eq!(rep.warnings[0].id, "PCK-009");
        for k in ["programmer.idcodes[].idcode", "recipe.inputs", "flow.place_route.uarch_arg", "requires.tools.openfpgaloader"] { assert!(rep.warnings[0].text.contains(k), "{k} not named in {}", rep.warnings[0].text); }
        // the chip databases are not in the pack folder: the required one is skipped (never "verified"), the optional one is `optional, not installed`
        let st: Vec<(&str, &ChipdbState)> = rep.chipdb.iter().map(|c| (c.id.as_str(), &c.state)).collect();
        assert_eq!(st, vec![("chipdb-xc7a100t", &ChipdbState::Skipped), ("chipdb-xc7a50t", &ChipdbState::OptionalAbsent)]);
        // without the allowance a missing REQUIRED database is PCK-005; a missing optional one is not an error (OQ-45)
        let (_, strict) = check_device_pack(&pack_dir(), &CheckOpts::default());
        assert_eq!(strict.errors.iter().filter(|e| e.id == "PCK-005").count(), 1, "{:?}", strict.errors);
        assert!(strict.errors[0].text.contains("chip database") && strict.errors[0].key.contains("100t"), "{:?}", strict.errors);
    }

    /// Passes on both bundle variants: the default trimmed bundle (only the 100T chip database) and one that also has the optional 50T one.
    #[test]
    fn chipdb_verified_against_bundle_when_present() {
        let Some(b) = crate::bundle::find(None).filter(|b| b.join("data").join("chipdb").fs_is_dir()) else { eprintln!("skipped (chipdb absent): SIMILERA_BUNDLE not set"); return };
        let cdir = b.join("data").join("chipdb");
        let opts = CheckOpts { allow_missing_chipdb: false, chipdb_dirs: vec![cdir.clone()], skip_hash: false };
        let (_, rep) = check_device_pack(&pack_dir(), &opts);
        assert!(rep.ok(), "{:?}", rep.errors);
        for c in &rep.chipdb {
            let present = cdir.join(Path::new(&c.file).file_name().unwrap()).fs_is_file();
            match (c.id.as_str(), present) {
                ("chipdb-xc7a100t", p) => assert!(p && c.state == ChipdbState::Verified, "the required 100T database must be in the bundle and verify: {c:?}"),
                (_, true) => assert_eq!(c.state, ChipdbState::Verified, "an optional database that is present is still verified: {c:?}"),
                (_, false) => assert_eq!(c.state, ChipdbState::OptionalAbsent, "{c:?}"),
            }
        }
        eprintln!("chipdb states: {:?}", rep.chipdb.iter().map(|c| (&c.id, &c.state, c.found_at.clone())).collect::<Vec<_>>());
    }

    #[test]
    fn optional_chipdb_absent_is_not_an_error_even_in_strict_mode() {
        // both databases optional and absent: strict check (no allowance) is valid, both are `OptionalAbsent`
        let d = copy_pack("optabs");
        let mut v: Value = serde_json::from_str(ARTIX7_PACK_JSON).unwrap();
        for c in v["chipdbs"].as_array_mut().unwrap() { c["optional"] = Value::from(true); }
        crate::fsx::write(d.join("pack.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
        let (_, rep) = check_device_pack(&d, &CheckOpts::default());
        assert!(rep.ok(), "{:?}", rep.errors);
        assert!(rep.chipdb.iter().all(|c| c.state == ChipdbState::OptionalAbsent), "{:?}", rep.chipdb);
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn required_chipdb_absent_is_pck005_and_optional_present_with_wrong_hash_is_pck002() {
        // required absent (the default flag): PCK-005 in strict mode
        let d = copy_pack("reqabs");
        let (_, rep) = check_device_pack(&d, &CheckOpts::default());
        assert_eq!(rep.errors.iter().filter(|e| e.id == "PCK-005").count(), 1, "{:?}", rep.errors);
        assert!(rep.chipdb.iter().any(|c| c.id == "chipdb-xc7a100t" && c.state == ChipdbState::Missing), "{:?}", rep.chipdb);
        // an OPTIONAL database that is present with other content is an error, not skipped
        crate::fsx::create_dir_all(d.join("chipdb")).unwrap();
        crate::fsx::write(d.join("chipdb").join("chipdb-xc7a50t.bin"), b"not the real 50T database").unwrap();
        let (_, rep) = check_device_pack(&d, &lax());
        assert!(rep.errors.iter().any(|e| e.id == "PCK-002" && e.key.contains("50t")), "{:?}", rep.errors);
        assert!(rep.chipdb.iter().any(|c| c.id == "chipdb-xc7a50t" && c.state == ChipdbState::Mismatch), "{:?}", rep.chipdb);
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn listing_notes_an_optional_part_that_is_not_installed() {
        let t = tmp("optlist");
        let bundle = t.join("b");
        crate::fsx::create_dir_all(bundle.join("data").join("chipdb")).unwrap();
        let reg = Registry::builtin(Tools::from_bundle(&bundle));
        let e = reg.listing().iter().find(|e| e.id == "artix7").expect("the built-in pack is listed");
        assert!(e.detail.contains("xc7a50tcsg324-1 (optional, not installed)"), "{}", e.detail);
        assert!(!e.detail.contains("xc7a100tcsg324-1 (optional"), "the required 100T part carries no optional note: {}", e.detail);
        // with the optional file present the note goes away
        crate::fsx::write(bundle.join("data").join("chipdb").join("chipdb-xc7a50t.bin"), b"x").unwrap();
        let reg = Registry::builtin(Tools::from_bundle(&bundle));
        let e = reg.listing().iter().find(|e| e.id == "artix7").unwrap();
        assert!(!e.detail.contains("optional, not installed"), "{}", e.detail);
        let _ = crate::fsx::remove_dir_all(t);
    }

    #[test]
    fn tampered_chipdb_is_pck002() {
        let d = copy_pack("tamper");
        crate::fsx::create_dir_all(d.join("chipdb")).unwrap();
        crate::fsx::write(d.join("chipdb").join("chipdb-xc7a100t.bin"), b"not the real database").unwrap();
        let (_, rep) = check_device_pack(&d, &lax());
        assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
        assert_eq!(rep.errors[0].id, "PCK-002");
        assert!(rep.chipdb.iter().any(|c| c.state == ChipdbState::Mismatch));
        let _ = crate::fsx::remove_dir_all(d);
    }

    fn edit(tag: &str, f: impl FnOnce(&mut Value)) -> CheckReport {
        let d = copy_pack(tag);
        let mut v: Value = serde_json::from_str(ARTIX7_PACK_JSON).unwrap();
        f(&mut v);
        crate::fsx::write(d.join("pack.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
        let (_, rep) = check_device_pack(&d, &lax());
        let _ = crate::fsx::remove_dir_all(d);
        rep
    }
    fn only_error(rep: &CheckReport, id: &str) {
        assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
        assert_eq!(rep.errors[0].id, id, "{:?}", rep.errors);
    }

    #[test]
    fn basic_faults_get_their_pck_ids() {
        only_error(&edit("fmt", |v| v["pack_format"] = Value::from(3)), "PCK-001");
        only_error(&edit("kind", |v| v["kind"] = Value::from("board")), "PCK-017");
        only_error(&edit("tool", |v| v["flow"]["synth"]["tool"] = Value::from("bash")), "PCK-006");
        only_error(&edit("ph", |v| v["flow"]["place_route"]["args"][1] = Value::from("{nonsense}")), "PCK-007");
        only_error(&edit("key", |v| { v.as_object_mut().unwrap().remove("parts"); }), "PCK-008");
        only_error(&edit("idc", |v| v["programmer"]["idcodes"][0]["idcode"] = Value::from("0xZZ")), "PCK-018");
        only_error(&edit("esc", |v| v["chipdbs"][0]["file"] = Value::from("../chipdb.bin")), "PCK-005");
        // the sentinel in a field that does not allow it is PCK-008, and does not hide the warning for the allowed ones
        let rep = edit("sent", |v| v["title"] = Value::from("Could not verify"));
        only_error(&rep, "PCK-008");
        assert_eq!(rep.warnings.len(), 1);
    }

    /// The format 2 keys: refused in a format 1 pack, each checked in a format 2 pack; a Xilinx 7-series part always needs its X-Ray data.
    #[test]
    fn format_two_keys() {
        fn two(tag: &str, f: impl FnOnce(&mut Value)) -> CheckReport { edit(tag, |v| { v["pack_format"] = Value::from(2); f(v) }) }
        assert!(two("f2", |_| ()).ok(), "the same pack is valid as format 2");
        only_error(&edit("f1x", |v| { v.as_object_mut().unwrap().remove("xray_db"); }), "PCK-008");
        only_error(&two("f2x", |v| { v.as_object_mut().unwrap().remove("xray_db"); v["flow"]["bitstream"]["args"] = serde_json::json!([]); }), "PCK-008");
        only_error(&edit("f1p", |v| v["flow"]["synth"]["program"] = Value::from("a/b.exe")), "PCK-008");
        only_error(&edit("f1f", |v| v["files"] = serde_json::json!({ "bit": "{top}.fs" })), "PCK-008");
        only_error(&edit("f1c", |v| v["constraints"]["file"] = Value::from("cst")), "PCK-008");
        // a tool of the pack's own needs a program, and the program lies in the bundle
        only_error(&two("f2t", |v| v["flow"]["bitstream"]["tool"] = Value::from("packer")), "PCK-006");
        assert!(two("f2p", |v| { v["flow"]["bitstream"]["tool"] = Value::from("packer"); v["flow"]["bitstream"]["program"] = Value::from("x/packer.exe"); }).ok());
        for bad in ["../x.exe", "C:/x.exe", "/x.exe", ""] { only_error(&two("f2o", |v| v["flow"]["bitstream"]["program"] = Value::from(bad)), "PCK-005"); }
        for bad in [("bit", "x.fs"), ("bit", "../{top}.fs"), ("bit", "{top}"), ("json", "{top}.j"), ("A b", "{top}.x")] { only_error(&two("f2f", |v| v["files"] = serde_json::json!({ bad.0: bad.1 })), "PCK-008"); }
        for bad in ["", ".cst", "v", "CST"] { only_error(&two("f2c", |v| v["constraints"]["file"] = Value::from(bad)), "PCK-008"); }
        // `{settings.x}`: unknown everywhere, known everywhere, missing in one part
        only_error(&two("f2s", |v| v["flow"]["place_route"]["args"][1] = Value::from("{settings.family}")), "PCK-007");
        assert!(two("f2a", |v| for p in v["parts"].as_array_mut().unwrap() { p["settings"] = serde_json::json!({ "family": "x" }); }).ok());
        only_error(&two("f2m", |v| v["parts"][0]["settings"] = serde_json::json!({ "family": "x" })), "PCK-008");
    }

    #[test]
    fn missing_and_broken_files() {
        let d = tmp("nofiles");
        let (p, rep) = check_device_pack(&d, &lax());
        assert!(p.is_none());
        only_error(&rep, "PCK-005");
        crate::fsx::write(d.join("pack.json"), "{ not json").unwrap();
        only_error(&check_device_pack(&d, &lax()).1, "PCK-008");
        crate::fsx::write(d.join("pack.json"), ARTIX7_PACK_JSON).unwrap();
        // the template files named by the manifest are missing
        let rep = check_device_pack(&d, &lax()).1;
        assert!(rep.errors.iter().all(|e| e.id == "PCK-005") && rep.errors.len() == 2, "{:?}", rep.errors);
        // both manifests in one folder
        crate::fsx::write(d.join("board.json"), "{}").unwrap();
        only_error(&check_device_pack(&d, &lax()).1, "PCK-017");
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn shipped_board_packs_check_against_the_device_pack() {
        let dev = DevicePack::parse(ARTIX7_PACK_JSON).unwrap();
        for b in ["nexys_a7_100", "nexys_a7_50"] {
            let rep = check_board_pack(&boards_dir().join(b), &[dev.clone()]);
            assert!(rep.ok(), "{b}: {:?}", rep.errors);
            assert_eq!(rep.id, b);
            assert!(rep.warnings.iter().all(|w| w.id == "PCK-009"), "{b}: {:?}", rep.warnings);
        }
        // the link is one-way: the device pack names no board
        assert!(!ARTIX7_PACK_JSON.contains("nexys"));
        // faults
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        let run = |v: &Value| check_board_text(&v.to_string(), &[dev.clone()], CheckReport::default());
        v["device_pack"]["id"] = Value::from("nope");
        assert_eq!(run(&v).errors[0].id, "PCK-004");
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        v["device_pack"]["min_revision"] = Value::from(3); v["device_pack"]["max_revision"] = Value::from(4);
        assert_eq!(run(&v).errors[0].id, "PCK-012");
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        v["part"]["name"] = Value::from("xc7a35tcpg236-1");
        assert_eq!(run(&v).errors[0].id, "PCK-014");
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        v["clock"]["resource"] = Value::from("nope");
        assert_eq!(run(&v).errors[0].id, "PCK-019");
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        v["licence"]["pin_data"] = Value::from("");
        assert_eq!(run(&v).errors[0].id, "PCK-011");
        let mut v: Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        let first_pin = v["resources"][0]["pin"].clone();
        v["resources"][1]["pin"] = first_pin;
        assert_eq!(run(&v).errors[0].id, "PCK-013");
    }

    #[test]
    fn expansion_rules() {
        let ctx = Ctx {
            part: "xc7a100tcsg324-1".into(), top: "t".into(), build: PathBuf::from("C:\\p\\build"), project: PathBuf::from("C:\\p"), bundle: PathBuf::from("C:\\b"),
            pack_dir: None, run: None, xdc: Some(PathBuf::from("C:\\p\\t.xdc")), freq: 100.0, chipdb: PathBuf::from("C:\\b\\data\\chipdb\\c.bin"),
            xray_db: Some(PathBuf::from("C:\\b\\x")), files: Default::default(), settings: Default::default(), sim_models: None, read_sources: "read_verilog a.v".into(), verbosity: Level::Normal,
        };
        let e = |s: &str| ctx.expand(s, false).unwrap();
        assert_eq!(e("{build}/pnr.log"), PathBuf::from("C:\\p\\build").join("pnr.log").display().to_string());
        assert_eq!(e("xdc={xdc}"), "xdc=C:\\p\\t.xdc");
        assert_eq!(e("--freq={freq_mhz}"), "--freq=100");
        assert_eq!(e("{json}"), PathBuf::from("C:\\p\\build").join("t.json").display().to_string());
        assert_eq!(ctx.expand("{build}/a/b", false).unwrap(), PathBuf::from("C:\\p\\build").join("a").join("b").display().to_string());
        assert_eq!(ctx.expand("a{ no close", false).unwrap(), "a{ no close");
        assert_eq!(ctx.expand("{bogus}", false).unwrap_err().id, "PCK-007");
        assert_eq!(ctx.expand("{run}/x", false).unwrap_err().id, "PCK-007", "no run folder in this context");
        assert_eq!(ctx.expand("x{verbosity_args}", false).unwrap_err().id, "PCK-007");
        // script mode: forward slashes, quoted if a space is in the path
        assert_eq!(ctx.expand("write_json {json}", true).unwrap(), "write_json C:/p/build/t.json");
        let mut c2 = ctx.clone(); c2.build = PathBuf::from("C:\\my proj\\build");
        assert_eq!(c2.expand("tee -q -o {stat} stat", true).unwrap(), "tee -q -o \"C:/my proj/build/stat.txt\" stat");
        // {verbosity_args} as a whole argument stands for zero or more arguments of the tool at the level
        let mut c3 = ctx.clone(); c3.verbosity = Level::Debug;
        assert_eq!(c3.expand_args("yosys", &["a".into(), "{verbosity_args}".into(), "b".into()]).unwrap(), vec!["a", "-t", "-d", "b"]);
        assert_eq!(c3.expand_args("fpga-as", &["a".into(), "{verbosity_args}".into()]).unwrap(), vec!["a"], "fpga-as has no level");
        assert_eq!(ctx.expand_args("yosys", &["a".into(), "{verbosity_args}".into()]).unwrap(), vec!["a"]);
    }

    #[test]
    fn placeholders_in_the_table_are_all_known() {
        for p in PLACEHOLDERS { assert!(placeholders_of(&format!("x{{{p}}}y"), &|n| PLACEHOLDERS.contains(&n)).is_ok(), "{p}"); }
        assert_eq!(placeholders_of("{a}", &|n| PLACEHOLDERS.contains(&n)).unwrap_err(), "a");
    }

    #[test]
    fn registries_list_the_shipped_data() {
        let tools = Tools::from_bundle(Path::new("C:/bundle"));
        let r = BuiltinArtix7Resolver::new(tools.clone());
        let d = r.devices();
        assert_eq!(d.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["artix7", "gowin"]);
        assert_eq!(d[0].parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["xc7a100tcsg324-1", "xc7a50tcsg324-1"]);
        assert!(d[0].incomplete);
        let b = r.boards();
        assert_eq!(b.iter().map(|x| (x.id.as_str(), x.part.as_str(), x.device_pack.as_str())).collect::<Vec<_>>(),
            vec![("nexys_a7_100", "xc7a100tcsg324-1", "artix7"), ("nexys_a7_50", "xc7a50tcsg324-1", "artix7"), ("tang_nano_9k", "GW1NR-LV9QN88PC6/I5", "gowin"),
                ("tang_nano_20k", "GW2AR-LV18QN88C8/I7", "gowin"), ("tang_nano_4k", "GW1NSR-LV4CQN48PC6/I5", "gowin"), ("tang_nano_1k", "GW1NZ-LV1QN48C6/I5", "gowin")]);
        // the disk resolver reads the same shipped folders and ends with the same lists
        let disk = DiskResolver::new(&pack_dir().parent().unwrap().to_path_buf(), &boards_dir(), tools);
        assert!(disk.0.problems.is_empty(), "{:?}", disk.0.problems);
        assert_eq!(disk.devices(), r.devices());
        assert_eq!(disk.boards(), r.boards());
    }

    #[test]
    fn pack_error_makes_a_message() {
        let e = PackError::new("PCK-009", "pack.json", "incomplete");
        let m = e.to_msg("12:00:00");
        assert_eq!((m.id.as_str(), m.key.as_str(), m.sev), ("PCK-009", "incomplete", Sev::Warning));
        assert_eq!(PackError::new("PCK-002", "x", "y").sev(), Sev::Error);
        assert_eq!(PCK_ROWS.len(), 25);
        for (i, r) in PCK_ROWS.iter().enumerate() { assert_eq!(r.0, format!("PCK-{:03}", i + 1)); }
    }
}
