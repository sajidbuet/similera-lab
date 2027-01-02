// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board pack reader and the pin table (spec 4.4 GB-W2, 9.13): the pins of a board, the ports of the project's top module, the assignment
// between them, the checks `PIN-001` (a port bit has no pin), `PIN-002` (a pin is used twice), `PIN-003` (direction), the XDC writer and the XDC
// reader (import, including the `-dict` form that the native flow rejects, gate row S3), `PIN-006` (a port range that does not start at 0).
//
// Pin data: Digilent `digilent-xdc` (MIT, "Copyright (c) 2017 Digilent"; notice in THIRD_PARTY.md), see `boards/tools/make-board-json.ps1`.
// Matching a design port to a board resource uses the vendor's port name (`base`: LED, SW, BTNC, ...), not the section heading (group).
#[cfg(test)] use crate::fsx::PathExt as _;
use crate::messages::{Msg, Sev};
use crate::project::{parse_ports, Kind, Port, Project};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The shipped Nexys A7-100T pin data (generated from the vendor's master XDC, 161 resources).
pub const NEXYS_A7_100: &str = include_str!("../../boards/nexys_a7_100/board.json");
/// The Sipeed Tang Nano 9K pin data (`boards/tang_nano_9k/provenance.md`): built and loaded by SIMILERA (run on a board on 2027-01-02).
pub const TANG_NANO_9K: &str = include_str!("../../boards/tang_nano_9k/board.json");
/// The boards in the program: (id, pack text).
pub const BUILTIN: &[(&str, &str)] = &[("nexys_a7_100", NEXYS_A7_100), ("nexys_a7_50", NEXYS_A7_50), ("tang_nano_9k", TANG_NANO_9K),
    // the smaller and the larger Tang Nano (`provenance.md` in each folder): as the 9K, bitstreams are built, nothing is loaded yet
    ("tang_nano_20k", include_str!("../../boards/tang_nano_20k/board.json")), ("tang_nano_4k", include_str!("../../boards/tang_nano_4k/board.json")),
    ("tang_nano_1k", include_str!("../../boards/tang_nano_1k/board.json"))];
/// The Nexys A7-50T pin data: data only, build only (no 50T board to test, IDCODE Could not verify; OQ-18).
pub const NEXYS_A7_50: &str = include_str!("../../boards/nexys_a7_50/board.json");

#[derive(Clone, Debug, Deserialize)]
pub struct Resource {
    pub id: String,
    #[serde(default)] pub port: String,
    #[serde(default)] pub base: String,
    pub pin: String,
    #[serde(default)] pub group: String,
    #[serde(default)] pub index: Option<u32>,
    /// `in`, `out`, `inout` or `not recorded` (the vendor's file does not give it; the generator derives it only for unambiguous sections)
    #[serde(default)] pub dir: String,
    #[serde(default)] pub std: String,
    #[serde(default)] pub label: String,
    /// the active level of the line: `low` (active low: `cpu_resetn` idles high; the 7-segment cathodes and anodes light when low) or `high`;
    /// empty: active high. Board data, so the simulation does not depend on the drawing (report 61 L3; the Nexys A7 levels confirmed by the
    /// author on 2026-12-06, report 55 D3).
    #[serde(default)] pub active: String,
    /// the group of pins with one supply voltage, where the pin file has rules for it (Gowin)
    #[serde(default)] pub bank: Option<u32>,
    /// pull resistor and drive strength the board's pin wants in the pin file (`UP`; 8 mA), where the family writes them
    #[serde(default)] pub pull: String,
    #[serde(default)] pub drive: Option<u32>,
}
impl Resource {
    pub fn active_low(&self) -> bool { self.active == "low" }
    /// The vendor port name without the index: `LED[3]` -> `LED`.
    pub fn base_name(&self) -> String {
        if !self.base.is_empty() { return self.base.clone(); }
        let p = if self.port.is_empty() { &self.id } else { &self.port };
        match p.rfind('[') { Some(i) => p[..i].to_string(), None => p.clone() }
    }
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct PartInfo { #[serde(default)] pub name: String, #[serde(default)] pub package: String, #[serde(default)] pub speed: String }
#[derive(Clone, Debug, Deserialize, Default)]
pub struct ClockInfo { #[serde(default)] pub resource: String, #[serde(default)] pub port: String, #[serde(default)] pub pin: String, #[serde(default)] pub mhz: f64, #[serde(default)] pub std: String }
#[derive(Clone, Debug, Deserialize, Default)]
pub struct Licence { #[serde(default)] pub pin_data: String, #[serde(default)] pub commit: String, #[serde(default)] pub file_sha256: String }

/// One part of the board that the board simulation can model (report 61): a model kind (`adt7420`, `vga`, ... see `boardsim::parts`) and
/// the pack's resources on each of the kind's roles.
#[derive(Clone, Debug, Deserialize, PartialEq, Default)]
pub struct PartDecl {
    pub id: String,
    pub model: String,
    #[serde(default)] pub label: String,
    #[serde(default)] pub roles: BTreeMap<String, RoleRes>,
    /// reserved (report 61 section 1: no kind takes parameters yet; the pack check refuses them)
    #[serde(default)] pub params: Option<serde_json::Value>,
}

/// The resources of one role: one, or a list with the most significant bit first.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RoleRes { One(String), Many(Vec<String>) }
impl RoleRes {
    pub fn list(&self) -> Vec<&str> { match self { RoleRes::One(s) => vec![s.as_str()], RoleRes::Many(v) => v.iter().map(|s| s.as_str()).collect() } }
}

/// What is known about the board itself (`status` of `board.json`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Status {
    #[serde(default)] pub tested_on_board: bool, #[serde(default)] pub build_only: bool,
    /// what a `build_only` board cannot do yet, in words for the user (else the text for a board nobody could test)
    #[serde(default)] pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BoardPack {
    #[serde(default)] pub pack_format: u32,
    #[serde(default)] pub kind: String,
    pub id: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub vendor: String,
    #[serde(default)] pub part: PartInfo,
    #[serde(default)] pub clock: ClockInfo,
    pub resources: Vec<Resource>,
    #[serde(default)] pub licence: Licence,
    #[serde(default)] pub status: Status,
    /// the parts the board simulation models (optional; a pack without them simulates the generic resources only: report 61 A3)
    #[serde(default)] pub parts: Vec<PartDecl>,
    /// chip pins a design must not use on this board: pin numbers separated by blanks -> what they are for
    #[serde(default)] pub reserved_pins: BTreeMap<String, String>,
    /// the virtual breadboard is offered beside this board (the small boards, DEC-132)
    #[serde(default)] pub breadboard: bool,
}

impl BoardPack {
    pub fn parse(text: &str) -> Result<BoardPack, String> {
        let b: BoardPack = serde_json::from_str(text).map_err(|e| format!("board pack does not parse: {e}"))?;
        if b.kind != "board" { return Err(format!("board pack `{}`: kind is `{}`, not `board`", b.id, b.kind)); }
        Ok(b)
    }
    pub fn builtin(id: &str) -> Option<BoardPack> {
        BUILTIN.iter().find(|b| b.0 == id).and_then(|b| BoardPack::parse(b.1).ok())
    }
    /// The shipped board whose part is `part` (`xc7a100tcsg324-1`).
    pub fn for_part(part: &str) -> Option<BoardPack> {
        BUILTIN.iter().filter_map(|b| BoardPack::parse(b.1).ok()).find(|b| b.part.name == part)
            // else a board pack the program discovered (GS-13): the first one built on that part
            .or_else(|| crate::pack::installed(|r| r.boards().iter().filter_map(|b| r.board_pack(&b.id)).find(|b| b.part.name == part)).flatten())
    }
    /// The name shown in the board selector and the Board pane's title: plain text, title then maker, e.g. "Nexys A7-100T (Digilent)". The name
    /// identifies the board only; it is never drawn on the board art, and the About box says the program is not affiliated with or endorsed by the
    /// maker (author decision 2026-12-06, report 55 section 8).
    pub fn display_name(&self) -> String { display_name(&self.title, &self.vendor) }
    pub fn by_id(&self, id: &str) -> Option<&Resource> { self.resources.iter().find(|r| r.id == id) }
    pub fn by_pin(&self, pin: &str) -> Option<&Resource> { self.resources.iter().find(|r| r.pin.eq_ignore_ascii_case(pin)) }
    /// What the chip pin `pin` is for, when the board keeps it for itself.
    pub fn reserved(&self, pin: &str) -> Option<&str> { self.reserved_pins.iter().find(|(k, _)| k.split_whitespace().any(|x| x == pin)).map(|(_, v)| v.as_str()) }
    /// No pin may be used by two resources.
    pub fn duplicate_pins(&self) -> Vec<String> {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for r in &self.resources { *seen.entry(r.pin.to_uppercase()).or_default() += 1; }
        seen.into_iter().filter(|(_, n)| *n > 1).map(|(p, _)| p).collect()
    }
}

// ----------------------------------------------------------------------------------------------------------------------- ports

/// "title (vendor)", or the title alone when the vendor is empty or already part of the title.
pub fn display_name(title: &str, vendor: &str) -> String {
    let (t, v) = (title.trim(), vendor.trim());
    if v.is_empty() || t.to_ascii_lowercase().contains(&v.to_ascii_lowercase()) { t.to_string() } else { format!("{t} ({v})") }
}

/// One bit of a top-level port as the XDC names it: `led[3]` for a vector, `clk` for a scalar. `index` is the declared index (`JA[4:1]`: 1..4);
/// `off` is the bit's place above the value's LSB (0..width-1), as the simulator names bits internally; `None` for a scalar, and for a one-bit
/// port declared with an index other than 0 (`XA_P[1:1]`: named `XA_P[1]`, simulated as a scalar).
#[derive(Clone, Debug, PartialEq)]
pub struct PortBit { pub name: String, pub base: String, pub index: Option<usize>, pub off: Option<usize>, pub input: bool, pub inout: bool }

/// Vectors are expanded bit by bit, from the LSB, with their declared indices (`led[3:0]` -> `led[0]` .. `led[3]`; `JA[4:1]` -> `JA[1]` ..
/// `JA[4]`). A port of width 1 is a scalar unless declared with an index other than 0 (`[0:0]` ports are not told apart: limit of
/// `parse_ports`). A negative declared index falls back to the offset.
pub fn port_bits(ports: &[Port]) -> Vec<PortBit> {
    let mut v = vec![];
    for p in ports {
        let decl = |i: usize| usize::try_from(p.index_of(i)).unwrap_or(i);
        if p.width <= 1 && !p.offset_range() { v.push(PortBit { name: p.name.clone(), base: p.name.clone(), index: None, off: None, input: p.input, inout: p.inout }); }
        else if p.width <= 1 { v.push(PortBit { name: format!("{}[{}]", p.name, decl(0)), base: p.name.clone(), index: Some(decl(0)), off: None, input: p.input, inout: p.inout }); }
        else { for i in 0..p.width as usize { v.push(PortBit { name: format!("{}[{}]", p.name, decl(i)), base: p.name.clone(), index: Some(decl(i)), off: Some(i), input: p.input, inout: p.inout }); } }
    }
    v
}

/// The port bits of module `top` in a netlist (Yosys `write_json`): exact widths and numbers, whatever the source calls them.
pub fn netlist_bits(json: &str, top: &str) -> Option<Vec<PortBit>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut out = vec![];
    for (name, p) in v["modules"][top]["ports"].as_object()? {
        let (dir, n) = (p["direction"].as_str().unwrap_or(""), p["bits"].as_array()?.len());
        let (off, up) = (p["offset"].as_i64().unwrap_or(0), p["upto"].as_u64().unwrap_or(0) == 1);
        let mk = |nm: String, index, o| PortBit { name: nm, base: name.clone(), index, off: o, input: dir == "input", inout: dir == "inout" };
        if n == 1 && off == 0 { out.push(mk(name.clone(), None, None)); continue; }
        for i in 0..n {
            let k = usize::try_from(if up { off + (n - 1 - i) as i64 } else { off + i as i64 }).unwrap_or(i);
            out.push(mk(format!("{name}[{k}]"), Some(k), Some(i)));
        }
    }
    Some(out)
}

/// `PIN-006` for each port whose range does not start at 0 or is ascending (`JA[4:1]`, `[0:3]`): its bits keep their declared indices.
pub fn range_warnings(ports: &[Port]) -> Vec<Msg> {
    ports.iter().filter(|p| p.offset_range()).map(|p| {
        let (hi, lo) = (p.index_of(p.width.max(1) as usize - 1), p.lsb);
        msg("PIN-006", "port-range-offset", Sev::Warning, format!("port `{}` is declared [{hi}:{lo}]: the constraints file must name its bits {}[{}] .. {}[{}] (most designs use [{}:0])",
            p.name, p.name, lo.min(hi), p.name, lo.max(hi), p.width.max(1) - 1))
    }).collect()
}

// -------------------------------------------------------------------------------------------------------------------------- XDC

#[derive(Clone, Debug, PartialEq)]
pub struct XdcPin { pub port: String, pub pin: Option<String>, pub std: Option<String>, pub line: usize }

/// The port name of `[get_ports {led[0]}]`, `[get_ports { led[0] }]` or `[get_ports clk]` (a bare name may contain `[n]`; the closing `]` of the
/// command is the first one that does not match an opening one).
fn port_of(line: &str) -> Option<String> {
    let i = line.find("get_ports")?;
    let rest = line[i + "get_ports".len()..].trim_start();
    let name: String = if let Some(inner) = rest.strip_prefix('{') {
        inner.split('}').next().unwrap_or("").split_whitespace().collect()
    } else {
        let mut depth = 0i32; let mut s = String::new();
        for c in rest.chars() {
            match c { '[' => { depth += 1; s.push(c); } ']' => { if depth == 0 { break; } depth -= 1; s.push(c); } c if c.is_whitespace() => break, _ => s.push(c) }
        }
        s
    };
    if name.is_empty() { None } else { Some(name) }
}

fn word_after(line: &str, key: &str) -> Option<String> {
    let i = line.find(key)?;
    let rest = line[i + key.len()..].trim_start();
    let w: String = rest.chars().take_while(|c| !c.is_whitespace() && *c != '}' && *c != ']').collect();
    if w.is_empty() { None } else { Some(w) }
}

/// Reads `PACKAGE_PIN` and `IOSTANDARD` assignments from XDC text: the plain form (`set_property PACKAGE_PIN H17 [get_ports {led[0]}]`),
/// the `-dict` form (`set_property -dict { PACKAGE_PIN H17 IOSTANDARD LVCMOS33 } [get_ports {led[0]}]`) and separate IOSTANDARD lines. Comment lines
/// are skipped. Lines of other commands (`create_clock`, ...) are ignored. Pins of one port from several lines are merged.
pub fn read_xdc(text: &str) -> Vec<XdcPin> {
    let mut out: Vec<XdcPin> = vec![];
    for (n, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.starts_with('#') || !l.starts_with("set_property") { continue; }
        let l = l.split(';').next().unwrap_or(l);
        let (pin, std) = (word_after(l, "PACKAGE_PIN"), word_after(l, "IOSTANDARD"));
        if pin.is_none() && std.is_none() { continue; }
        let Some(port) = port_of(l) else { continue };
        if let Some(e) = out.iter_mut().find(|e| e.port == port) { if pin.is_some() { e.pin = pin; } if std.is_some() { e.std = std; } }
        else { out.push(XdcPin { port, pin, std, line: n + 1 }); }
    }
    out
}

/// The ports an XDC text gives a pull-up, for the PS/2 lines (report 62): `PULLTYPE PULLUP` (the form nextpnr reads) or `PULLUP true`
/// (`TRUE`, `true`, `1`; the build writes it as `PULLTYPE PULLUP` for nextpnr, `xdc_for_nextpnr`), plain or in a `-dict`.
pub fn xdc_pullups(text: &str) -> std::collections::BTreeSet<String> {
    text.lines().map(str::trim).filter(|l| !l.starts_with('#') && l.starts_with("set_property"))
        .map(|l| l.split(';').next().unwrap_or(l))
        .filter(|l| {
            let u = l.to_ascii_uppercase();
            word_after(&u, "PULLTYPE").map_or(false, |w| w == "PULLUP")
                || word_after(&u, "PULLUP").map_or(false, |w| matches!(w.as_str(), "TRUE" | "1" | "YES"))
        })
        .filter_map(port_of).collect()
}

/// The XDC text with port `bit` on resource `r` (`None`: on no pin), with the pin's own pull-up when `pull`. Only the lines go that set this one port's
/// pin, standard or pull; comments, clocks and lines for a whole bus stay.
pub fn set_xdc_pin(text: &str, bit: &str, r: Option<&Resource>, pull: bool) -> String {
    let own = |raw: &str| {
        let l = raw.trim();
        if !l.starts_with("set_property") || l.matches("set_property").count() > 1 || port_of(l).as_deref() != Some(bit) { return false; }
        let u = l.to_ascii_uppercase();
        ["PACKAGE_PIN", "IOSTANDARD", "PULLTYPE", "PULLUP", "PULLDOWN", "KEEPER"].iter().any(|k| u.contains(k))
    };
    let mut o: String = text.split_inclusive('\n').filter(|l| !own(l)).collect();
    if let Some(r) = r {
        if !o.is_empty() && !o.ends_with('\n') { o.push('\n'); }
        o += &format!("set_property -dict {{ PACKAGE_PIN {} IOSTANDARD {} }} [get_ports {{ {bit} }}]\n", r.pin, if r.std.is_empty() { "LVCMOS33" } else { &r.std });
        if pull { o += &format!("set_property PULLTYPE PULLUP [get_ports {{ {bit} }}]\n"); }
    }
    o
}

/// The pins a constraints file names: a `.cst` (`cst::read`) or an `.xdc` (`read_xdc`), by the file's ending.
pub fn read_pins(file: &str, text: &str) -> Vec<XdcPin> { if is_cst(file) { crate::cst::read(text) } else { read_xdc(text) } }
/// The ports a constraints file gives a pull-up.
pub fn pullups(file: &str, text: &str) -> std::collections::BTreeSet<String> { if is_cst(file) { crate::cst::pullups(text) } else { xdc_pullups(text) } }
/// Is this the pin file of the Gowin family, by its ending?
pub fn is_cst(file: &str) -> bool { file.rsplit_once('.').is_some_and(|x| x.1.eq_ignore_ascii_case(crate::cst::CST)) }

/// The XDC text as the bundle's nextpnr reads it (report 67 section 7.1, measured 2026-12-09): nextpnr takes a pull only as `PULLTYPE
/// PULLUP|PULLDOWN|KEEPER` and ignores `PULLUP true`, so `PULLUP`, `PULLDOWN` and `KEEPER` with true, 1 or yes (any case, plain or in a
/// `-dict`) become `PULLTYPE <that>`, and with false, 0 or no `PULLTYPE NONE`. Comment lines stay. `None` when nothing changes, else the
/// text and the number of lines changed.
pub fn xdc_for_nextpnr(text: &str) -> Option<(String, usize)> {
    let mut n = 0;
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with('#') || !t.to_ascii_lowercase().starts_with("set_property") { out.push_str(line); continue; }
        let mut l = line.to_string();
        let mut changed = false;
        for kind in ["PULLUP", "PULLDOWN", "KEEPER"] {
            let mut from = 0;
            loop {
                let u = l.to_ascii_uppercase();
                let Some(i) = u[from..].find(kind).map(|i| i + from) else { break };
                let b = u.as_bytes();
                let before_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
                let after = i + kind.len();
                let rest = &u[after..];
                let ws = rest.len() - rest.trim_start().len();
                let v: String = rest.trim_start().chars().take_while(|c| !c.is_whitespace() && *c != '}' && *c != ']').collect();
                let new = match v.as_str() { "TRUE" | "1" | "YES" => Some(format!("PULLTYPE {kind}")), "FALSE" | "0" | "NO" => Some("PULLTYPE NONE".to_string()), _ => None };
                match new {
                    Some(new) if before_ok && ws > 0 => { l.replace_range(i..after + ws + v.len(), &new); from = i + new.len(); changed = true; }
                    _ => from = after,
                }
            }
        }
        if changed { n += 1; }
        out.push_str(&l);
    }
    if n == 0 { None } else { Some((out, n)) }
}

/// True when `name` matches `pat` with `*` (any text) and `?` (one character); every other character, the brackets too, stands for itself.
fn glob(pat: &[u8], name: &[u8]) -> bool {
    match pat.split_first() {
        None => name.is_empty(),
        Some((b'*', r)) => (0..=name.len()).any(|i| glob(r, &name[i..])),
        Some((b'?', r)) => !name.is_empty() && glob(r, &name[1..]),
        Some((c, r)) => name.first() == Some(c) && glob(r, &name[1..]),
    }
}

/// The XDC text with one line per port where a `set_property` names several ports by a pattern (`[get_ports {d[*]}]`, `[get_ports led*]`) or a bus by its
/// name alone (`[get_ports {d}]`): nextpnr takes such a name as it stands, finds no port and later stops with "port d[0] has no IOSTANDARD property"
/// (measured 2026-12-31). `ports` are the port bits of the top module. The first port stays in the line, the others follow at the end of the text, so the
/// line numbers of nextpnr's messages stay right; a port with the same property in a later line of its own keeps that one. Lines with a `PACKAGE_PIN` and
/// comments stay. `None` when nothing changes, else the text and the number of lines changed.
pub fn xdc_expand_ports(text: &str, ports: &[String]) -> Option<(String, usize)> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let key = |l: &str| { let w = l.trim_start().strip_prefix("set_property")?.trim_start(); Some(if w.starts_with("-dict") { "-dict".to_string() } else { w.split_whitespace().next()?.to_ascii_uppercase() }) };
    let (mut out, mut tail, mut n) = (String::with_capacity(text.len() + 256), String::new(), 0);
    for (k, line) in lines.iter().enumerate() {
        let keep = |out: &mut String| out.push_str(line);
        let (Some(prop), Some(at)) = (key(line), line.find("get_ports")) else { keep(&mut out); continue };
        if line.contains("PACKAGE_PIN") { keep(&mut out); continue; }
        // the argument: `{...}` or a bare word up to the bracket that closes the command
        let from = at + 9 + (line[at + 9..].len() - line[at + 9..].trim_start().len());
        let arg = &line[from..];
        let end = if arg.starts_with('{') { arg.find('}').map(|i| i + 1) } else {
            let mut d = 0;
            arg.char_indices().find(|(_, c)| { if *c == '[' { d += 1; } if *c == ']' { d -= 1; } d < 0 || c.is_whitespace() }).map(|x| x.0)
        };
        let Some(end) = end else { keep(&mut out); continue };
        let words: Vec<&str> = arg[..end].trim_start_matches('{').trim_end_matches('}').split_whitespace().collect();
        if words.iter().any(|w| w.starts_with('-')) { keep(&mut out); continue; }
        let mut wide = false;
        let mut names: Vec<String> = vec![];
        for w in words {
            let hit: Vec<&String> = if ports.iter().any(|p| p == w) { vec![] } else { ports.iter().filter(|p| glob(w.as_bytes(), p.as_bytes()) || p.strip_prefix(w).is_some_and(|r| r.starts_with('['))).collect() };
            if hit.is_empty() { names.push(w.to_string()); } else { wide = true; names.extend(hit.into_iter().cloned()); }
        }
        let own = |p: &String| lines[k + 1..].iter().any(|l| key(l).as_ref() == Some(&prop) && port_of(l).as_ref() == Some(p));
        names.dedup();
        names.retain(|p| !own(p));
        if !wide || names.is_empty() { keep(&mut out); continue; }
        n += 1;
        out.push_str(&format!("{}{{{}}}{}", &line[..from], names[0], &arg[end..]));
        for p in &names[1..] { tail.push_str(&format!("{}{{{p}}}]\n", line[..from].trim_start())); }
    }
    if n == 0 { return None; }
    if !out.ends_with('\n') { out.push('\n'); }
    Some((out + &tail, n))
}

// ------------------------------------------------------------------------------------------------------------------------ table

#[derive(Clone, Debug, Default)]
pub struct PinTable {
    pub bits: Vec<PortBit>,
    /// port bit name -> resource id
    pub assign: BTreeMap<String, String>,
    /// problems found while reading an XDC (a pin the board does not have, a port the top module lacks)
    pub import_msgs: Vec<Msg>,
}

fn msg(id: &str, key: &str, sev: Sev, text: String) -> Msg { Msg { id: id.into(), key: key.into(), sev, tool: "pins".into(), text, t: String::new(), loc: None, col: None, log_ref: None } }

pub const CLOCK_ALIASES: &[&str] = &["clk", "clock", "clk100", "clk100mhz", "sysclk", "sys_clk", "clk_100mhz"];
const RESET_ALIASES: &[&str] = &["cpu_resetn", "resetn", "rstn", "rst_n", "reset_n", "nreset", "nrst"];

/// Does the design port base name `p` stand for the vendor resource base name `r`? (case-insensitive, `_` ignored: `btn_c` is `BTNC`; a few
/// well-known aliases)
fn same_name(p: &str, r: &str) -> bool {
    let (p, r) = (p.to_lowercase(), r.to_lowercase());
    if p == r || p.replace('_', "") == r.replace('_', "") { return true; }
    let alias = |set: &[&str], a: &str, b: &str| set.contains(&a) && set.contains(&b);
    if r == "clk100mhz" && CLOCK_ALIASES.contains(&p.as_str()) { return true; }
    if r == "clk" && ["clock", "sysclk", "sys_clk", "clk27", "clk27m", "clk27mhz", "clk_27mhz"].contains(&p.as_str()) { return true; }
    if r == "cpu_resetn" && RESET_ALIASES.contains(&p.as_str()) { return true; }
    alias(&["led", "leds", "ld"], &p, &r) || alias(&["sw", "switch", "switches"], &p, &r) || alias(&["an", "anode", "anodes"], &p, &r)
}

/// S10: names of a 7-bit seven-segment cathode bus (`seg[6:0]`).
pub const SEG_ALIASES: &[&str] = &["seg", "segs", "sseg", "seg7", "segment", "segments", "cathode", "cathodes"];
/// The cathodes of the Nexys A7 in bus order: bit 0 is segment a (`CA`, pin T10) ... bit 6 is segment g (`CG`, pin L18). This is the order of
/// every constraints file with a `seg` bus in this repository (the XDC files of `core/tests/fixtures`: `seg[0]` T10 ... `seg[6]` L18) and of
/// MAVILERA's Nexys A7 XDC; a design that wires `seg[6]` to segment a gets the wrong order this way and must be assigned by hand.
pub const SEG_CATHODES: [&str; 7] = ["CA", "CB", "CC", "CD", "CE", "CF", "CG"];

impl PinTable {
    /// Ports of `top` from the project's design sources.
    pub fn ports_of(p: &Project) -> Vec<PortBit> { port_bits(&Self::top_ports(p)) }
    fn top_ports(p: &Project) -> Vec<Port> {
        let doc = p.docs.iter().find(|d| d.kind == Kind::Design && crate::project::module_names(&d.text).iter().any(|m| *m == p.top));
        doc.map(|d| parse_ports(&d.text, &p.top)).unwrap_or_default()
    }

    /// The table of a project: the ports of its top module and the assignments read from its constraints file (empty if there is none); a
    /// port whose range does not start at 0 adds `PIN-006`.
    pub fn from_project(p: &Project, b: &BoardPack) -> PinTable {
        let xdc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
        let ports = Self::top_ports(p);
        let mut t = PinTable::from_pins(port_bits(&ports), b, &xdc.map(|d| read_pins(&d.name, &d.text)).unwrap_or_default());
        t.import_msgs.extend(range_warnings(&ports));
        t
    }

    pub fn from_xdc(bits: Vec<PortBit>, b: &BoardPack, xdc: &str) -> PinTable { PinTable::from_pins(bits, b, &read_xdc(xdc)) }

    /// The table of the pins a constraints file names.
    pub fn from_pins(bits: Vec<PortBit>, b: &BoardPack, pins: &[XdcPin]) -> PinTable {
        let mut t = PinTable { bits, ..Default::default() };
        for x in pins {
            let Some(pin) = &x.pin else { continue };
            if !t.bits.iter().any(|bit| bit.name == x.port) {
                t.import_msgs.push(msg("PIN-005", "port-unknown", Sev::Warning, format!("the constraints file names port `{}` (line {}), which the top module does not have", x.port, x.line)));
                continue;
            }
            match b.by_pin(pin) {
                Some(r) => { t.assign.insert(x.port.clone(), r.id.clone()); }
                None => t.import_msgs.push(msg("PIN-004", "pin-not-on-board", Sev::Error, format!("pin {pin} of `{}` (line {}) is not a pin the board `{}` lists", x.port, x.line, b.id))),
            }
        }
        t
    }

    /// Assigns every still-unassigned port bit to the board resource with the same name (and index), or an alias of it (`seg[0]`..`seg[6]` to
    /// the cathodes `CA`..`CG`, `SEG_CATHODES`); nothing else is guessed. Returns the ports (or bits of a port) still without a pin, in port order.
    pub fn auto_assign(&mut self, b: &BoardPack) -> Vec<String> {
        let taken = |a: &BTreeMap<String, String>, id: &str| a.values().any(|v| v == id);
        for bit in self.bits.clone() {
            if self.assign.contains_key(&bit.name) { continue; }
            let cand = b.resources.iter().find(|r| {
                same_name(&bit.base, &r.base_name()) && r.index.map(|i| i as usize) == bit.index
            }).or_else(|| {
                // a seven-segment bus: bit i is cathode i (a..g)
                let i = bit.index?;
                if !SEG_ALIASES.contains(&bit.base.to_lowercase().as_str()) || i >= SEG_CATHODES.len() { return None; }
                b.resources.iter().find(|r| r.index.is_none() && r.base_name().eq_ignore_ascii_case(SEG_CATHODES[i]))
            });
            if let Some(r) = cand { if !taken(&self.assign, &r.id) { self.assign.insert(bit.name.clone(), r.id.clone()); } }
        }
        let mut left: Vec<String> = vec![];
        for bit in &self.bits {
            if self.assign.contains_key(&bit.name) { continue; }
            let whole = self.bits.iter().filter(|x| x.base == bit.base).all(|x| !self.assign.contains_key(&x.name));
            let n = if whole { bit.base.clone() } else { bit.name.clone() };
            if !left.contains(&n) { left.push(n); }
        }
        left
    }

    /// `PIN-001` per unassigned port bit, `PIN-002` per pin used by two port bits, `PIN-003` per direction conflict, plus the messages of the import.
    pub fn check(&self, b: &BoardPack) -> Vec<Msg> {
        let mut out = self.import_msgs.clone();
        for bit in &self.bits {
            if !self.assign.contains_key(&bit.name) { out.push(msg("PIN-001", "pin-unassigned", Sev::Error, format!("port bit `{}` has no pin", bit.name))); }
        }
        let mut by_res: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (bit, res) in &self.assign { by_res.entry(res.as_str()).or_default().push(bit.as_str()); }
        for (res, bits) in &by_res {
            if bits.len() > 1 {
                let pin = b.by_id(res).map(|r| r.pin.clone()).unwrap_or_else(|| res.to_string());
                out.push(msg("PIN-002", "pin-duplicate", Sev::Error, format!("pin {pin} is used by {}", bits.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(" and "))));
            }
        }
        for bit in &self.bits {
            let Some(r) = self.assign.get(&bit.name).and_then(|id| b.by_id(id)) else { continue };
            match (r.dir.as_str(), bit.input) {
                ("out", true) => out.push(msg("PIN-003", "pin-direction", Sev::Error, format!("`{}` is an input but {} ({}) is an output-only resource", bit.name, r.label, r.pin))),
                ("in", false) => out.push(msg("PIN-003", "pin-direction", Sev::Error, format!("`{}` is an output (or inout) but {} ({}) is an input-only resource", bit.name, r.label, r.pin))),
                _ => {}
            }
        }
        out
    }

    /// The constraints file of this assignment in the form the part's family reads (`ending` as `pack::pin_file` gives it).
    pub fn write(&self, b: &BoardPack, ending: &str) -> String { if ending == crate::cst::CST { crate::cst::write(self, b) } else { self.write_xdc(b) } }

    /// The constraints file the native flow builds (the dialect of `gate:S3`): one `PACKAGE_PIN` and one `IOSTANDARD` line per assigned bit and a
    /// `create_clock` for the port that sits on the board's clock resource. Valid for the Vivado fallback too.
    pub fn write_xdc(&self, b: &BoardPack) -> String {
        let mut o = String::new();
        o.push_str(&format!("# Constraints written by SIMILERA for board `{}` ({}). Copyright (c) 2026 Sajid Muhaimin Choudhury.\n", b.id, b.title));
        o.push_str("# Pin names and I/O standards are facts of the board taken from Digilent's master XDC files (repository Digilent/digilent-xdc, MIT licence,\n# \"Copyright (c) 2017 Digilent\"); the MIT copyright and permission notice is kept in THIRD_PARTY.md.\n");
        let q = |n: &str| if n.contains('[') { format!("{{{n}}}") } else { n.to_string() };
        for bit in &self.bits {
            let Some(r) = self.assign.get(&bit.name).and_then(|id| b.by_id(id)) else { continue };
            o.push_str(&format!("set_property PACKAGE_PIN {} [get_ports {}]\nset_property IOSTANDARD {} [get_ports {}]\n", r.pin, q(&bit.name), r.std, q(&bit.name)));
            if r.id == b.clock.resource && b.clock.mhz > 0.0 { o.push_str(&format!("create_clock -period {:.3} [get_ports {}]\n", 1000.0 / b.clock.mhz, q(&bit.name))); }
        }
        o
    }

    /// The set of `(port, pin)` pairs of the current assignment (for comparing two constraint files).
    pub fn pin_set(&self, b: &BoardPack) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = self.assign.iter().filter_map(|(k, id)| b.by_id(id).map(|r| (k.clone(), r.pin.clone()))).collect();
        v.sort();
        v
    }
}

/// The `PACKAGE_PIN` pairs of an XDC text, sorted (for the acceptance checks: two files with the same set constrain the design the same way).
pub fn package_pins(xdc: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = read_xdc(xdc).into_iter().filter_map(|x| x.pin.map(|p| (x.port, p.to_uppercase()))).collect();
    v.sort();
    v
}

/// Writes `text` as the project's constraints file: the document named by `constraints=` (or the first constraints document), or a new
/// `<top>.xdc` (or the family's ending) that is added to the project and to `similera.proj`. Returns the file name. The project folder is the only place written.
pub fn apply_xdc(p: &mut Project, text: &str) -> Result<String, String> {
    let idx = p.get("constraints").and_then(|c| p.docs.iter().position(|d| d.name == c)).or_else(|| p.docs.iter().position(|d| d.kind == Kind::Constraint));
    let name = match idx {
        Some(i) => { p.docs[i].text = text.to_string(); p.docs[i].name.clone() }
        None => {
            let pins = crate::pack::pin_file(&p.part, p.get("pack"));
            let name = format!("{}.{pins}", p.top);
            let (lang, kind) = crate::project::classify_for(&name, &pins).ok_or("not a constraints file name")?;
            p.docs.push(crate::project::Doc { name: name.clone(), path: p.dir.join(&name), lang, kind, text: text.to_string(), saved: String::new() });
            p.set("constraints", &name);
            name
        }
    };
    p.save_all()?;
    Ok(name)
}

// ----------------------------------------------------------------------------------------------------------------------- CLI

fn load_board(p: &Project, a: &[String]) -> Result<BoardPack, String> {
    let id = a.iter().position(|x| x == "--board").and_then(|i| a.get(i + 1)).cloned();
    match id {
        Some(i) => BoardPack::builtin(&i).ok_or_else(|| format!("no board `{i}` (shipped: {})", BUILTIN.iter().map(|b| b.0).collect::<Vec<_>>().join(", "))),
        None => BoardPack::for_part(&p.part).ok_or_else(|| format!("no shipped board for part {}", p.part)),
    }
}

/// `similera-cli pins show|check|write <project-dir> [--board <id>] [--auto] [--out <xdc>]`
/// `show`: the table; `check`: the PIN messages (exit 1 if any Error); `write`: the XDC (stdout or `--out`; `--auto` first assigns by name).
pub fn cli(a: &[String]) -> i32 {
    let usage = "usage: similera-cli pins <show|check|write> <project-dir> [--board <id>] [--auto] [--out <xdc>]";
    let (Some(sub), Some(dir)) = (a.first(), a.get(1).filter(|d| !d.starts_with("--"))) else { eprintln!("{usage}"); return 2 };
    let proj = match Project::load(Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 1 } };
    let board = match load_board(&proj, a) { Ok(b) => b, Err(e) => { eprintln!("{e}"); return 5 } };
    let mut t = PinTable::from_project(&proj, &board);
    if a.iter().any(|x| x == "--auto") {
        t.assign.clear(); t.import_msgs.clear();
        let left = t.auto_assign(&board);
        if !left.is_empty() { eprintln!("assign by name: no board pin matches {}", left.join(", ")); }
    }
    match sub.as_str() {
        "show" => {
            println!("board {} ({}), part {}, top {}", board.id, board.title, board.part.name, proj.top);
            for bit in &t.bits {
                match t.assign.get(&bit.name).and_then(|id| board.by_id(id)) {
                    Some(r) => println!("{:<14} {:<5} {:<6} {:<10} {}", bit.name, if bit.input { "in" } else { "out" }, r.pin, r.std, r.label),
                    None => println!("{:<14} {:<5} -", bit.name, if bit.input { "in" } else { "out" }),
                }
            }
            0
        }
        "check" => {
            let m = t.check(&board);
            for x in &m { println!("{} {} {}: {}", x.id, x.key, x.sev.label().replace(' ', "-"), x.text); }
            if m.iter().any(|x| x.sev == Sev::Error) { 1 } else { println!("pin table ok: {} port bits, {} assigned", t.bits.len(), t.assign.len()); 0 }
        }
        "write" => {
            let x = t.write(&board, &crate::pack::pin_file(&proj.part, proj.get("pack")));
            match a.iter().position(|v| v == "--out").and_then(|i| a.get(i + 1)) {
                Some(f) => match crate::fsx::write(f, &x) { Ok(_) => { println!("wrote {f}"); 0 } Err(e) => { eprintln!("cannot write {f}: {e}"); 1 } },
                None => { print!("{x}"); 0 }
            }
        }
        _ => { eprintln!("{usage}"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netlist_ports_keep_their_widths_and_numbers() {
        let j = r#"{"modules":{"t":{"ports":{"clk":{"direction":"input","bits":[2]},"q":{"direction":"output","bits":[3,4]},"ja":{"direction":"inout","offset":1,"bits":[5,6]},"r":{"direction":"output","offset":0,"upto":1,"bits":[7,8]},"one":{"direction":"input","offset":3,"bits":[9]}}}}}"#;
        let v: Vec<String> = netlist_bits(j, "t").unwrap().iter().map(|b| b.name.clone()).collect();
        for n in ["clk", "q[0]", "q[1]", "ja[1]", "ja[2]", "r[1]", "r[0]", "one[3]"] { assert!(v.iter().any(|x| x == n), "{n} in {v:?}"); }
        assert!(v.len() == 8 && netlist_bits(j, "other").is_none() && netlist_bits("x", "t").is_none());
    }

    /// Report 67 section 7.1: the pull lines nextpnr ignores are rewritten as PULLTYPE; the pull-up reader takes both forms.
    #[test]
    fn pull_lines_go_to_nextpnr_as_pulltype() {
        let x = "# set_property PULLUP true [get_ports a]\nset_property PULLUP true [get_ports ps2_clk]\nset_property -dict { PACKAGE_PIN B2 IOSTANDARD LVCMOS33 pullup TRUE } [get_ports ps2_data]\nset_property PULLDOWN 1 [get_ports {q[1]}]\nset_property KEEPER false [get_ports k]\nset_property PULLTYPE PULLUP [get_ports p]\nset_property PACKAGE_PIN E3 [get_ports clk]\n";
        let (t, n) = xdc_for_nextpnr(x).unwrap();
        assert_eq!(n, 4);
        assert_eq!(t, "# set_property PULLUP true [get_ports a]\nset_property PULLTYPE PULLUP [get_ports ps2_clk]\nset_property -dict { PACKAGE_PIN B2 IOSTANDARD LVCMOS33 PULLTYPE PULLUP } [get_ports ps2_data]\nset_property PULLTYPE PULLDOWN [get_ports {q[1]}]\nset_property PULLTYPE NONE [get_ports k]\nset_property PULLTYPE PULLUP [get_ports p]\nset_property PACKAGE_PIN E3 [get_ports clk]\n");
        assert!(xdc_for_nextpnr("set_property PULLTYPE PULLUP [get_ports p]\n").is_none());
        // 1.0.5: patterns and bus names (the lab solutions of Experiments 3 and 5 did not build)
        let ports: Vec<String> = ["clk", "d[0]", "d[1]", "led[0]", "led[1]", "led_x"].iter().map(|s| s.to_string()).collect();
        let e = |s: &str| xdc_expand_ports(s, &ports);
        assert_eq!(e("set_property IOSTANDARD LVCMOS33 [get_ports {d[*]}]; # x\nset_property SLEW FAST [get_ports clk]"),
            Some(("set_property IOSTANDARD LVCMOS33 [get_ports {d[0]}]; # x\nset_property SLEW FAST [get_ports clk]\nset_property IOSTANDARD LVCMOS33 [get_ports {d[1]}]\n".into(), 1)));
        for s in ["set_property IOSTANDARD LVCMOS33 [get_ports d[*]]\n", "set_property IOSTANDARD LVCMOS33 [get_ports {d}]\n", "set_property IOSTANDARD LVCMOS33 [get_ports { d[?] }]\n", "set_property IOSTANDARD LVCMOS33 [get_ports d*]\n"] {
            assert_eq!(e(s).unwrap().0.trim_end(), "set_property IOSTANDARD LVCMOS33 [get_ports {d[0]}]\nset_property IOSTANDARD LVCMOS33 [get_ports {d[1]}]", "{s}");
        }
        assert_eq!(e("set_property -dict {IOSTANDARD LVCMOS33 SLEW FAST} [get_ports *]\n").unwrap().0.lines().count(), 6);
        // a later line for one port wins, as in the file
        assert_eq!(e("set_property IOSTANDARD LVCMOS33 [get_ports {led[*]}]\nset_property IOSTANDARD LVCMOS18 [get_ports {led[1]}]\n").unwrap().0,
            "set_property IOSTANDARD LVCMOS33 [get_ports {led[0]}]\nset_property IOSTANDARD LVCMOS18 [get_ports {led[1]}]\n");
        for s in ["# set_property IOSTANDARD LVCMOS33 [get_ports {d[*]}]\n", "set_property IOSTANDARD LVCMOS33 [get_ports {d[0] d[1]}]\n", "set_property IOSTANDARD LVCMOS33 [get_ports {nope[*]}]\n",
            "set_property PACKAGE_PIN J15 [get_ports {d[*]}]\n", "create_clock -period 10 [get_ports clk]\n", "set_property IOSTANDARD LVCMOS33 [get_ports\n", ""] { assert_eq!(e(s), None, "{s}"); }
        let ups: Vec<String> = xdc_pullups(x).into_iter().collect();
        assert_eq!(ups, ["p", "ps2_clk", "ps2_data"]);
        assert_eq!(xdc_pullups(&t).into_iter().collect::<Vec<_>>(), ["p", "ps2_clk", "ps2_data"]);
    }
    const MINI_XDC: &str = include_str!("../tests/fixtures/mini-cpu/mini_cpu.xdc");
    const LED4_XDC: &str = include_str!("../tests/fixtures/led4/led4.xdc");

    fn board() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }
    fn mini_ports() -> Vec<PortBit> {
        port_bits(&[
            Port { name: "clk".into(), width: 1, input: true, inout: false, ..Default::default() }, Port { name: "cpu_resetn".into(), width: 1, input: true, inout: false, ..Default::default() },
            Port { name: "sw".into(), width: 2, input: true, inout: false, ..Default::default() }, Port { name: "btnc".into(), width: 1, input: true, inout: false, ..Default::default() }, Port { name: "led".into(), width: 16, input: false, inout: false, ..Default::default() },
        ])
    }
    fn led4_ports() -> Vec<PortBit> { port_bits(&[Port { name: "clk".into(), width: 1, input: true, inout: false, ..Default::default() }, Port { name: "led".into(), width: 4, input: false, inout: false, ..Default::default() }]) }

    /// spec 4.4 acceptance (5): the shipped board pack parses, has the keys, uses no pin twice, names the device pack, and the XDC produced from
    /// its pins equals the PACKAGE_PIN lines of led4.xdc.
    #[test]
    fn board_pack_shape() {
        let b = board();
        assert_eq!((b.kind.as_str(), b.id.as_str(), b.pack_format), ("board", "nexys_a7_100", 1));
        assert_eq!(b.resources.len(), 161, "161 pins of the vendor file");
        assert!(b.duplicate_pins().is_empty(), "no pin used by two resources");
        let v: serde_json::Value = serde_json::from_str(NEXYS_A7_100).unwrap();
        for k in ["pack_format", "kind", "revision", "id", "title", "vendor", "device_pack", "part", "clock", "resources", "bank_voltage", "programming", "default_xdc", "drawing", "examples", "licence", "status"] { assert!(v.get(k).is_some(), "9.13 key `{k}` missing"); }
        assert_eq!(v["device_pack"]["id"], "artix7");
        assert_eq!(b.clock.pin, "E3");
        let mut t = PinTable { bits: led4_ports(), ..Default::default() };
        t.auto_assign(&b);
        assert_eq!(package_pins(&t.write_xdc(&b)), package_pins(LED4_XDC));
    }

    #[test]
    fn fifty_t_differs_only_in_part_status_and_programming() {
        let (a, b) = (BoardPack::builtin("nexys_a7_100").unwrap(), BoardPack::builtin("nexys_a7_50").unwrap());
        assert_eq!(a.resources.len(), b.resources.len());
        for (x, y) in a.resources.iter().zip(b.resources.iter()) { assert_eq!((&x.id, &x.pin, &x.std), (&y.id, &y.pin, &y.std)); }
        assert_ne!(a.part.name, b.part.name);
        assert_eq!(b.part.name, "xc7a50tcsg324-1");
        assert!(BoardPack::for_part("xc7a50tcsg324-1").is_some() && BoardPack::for_part("xc7a35tcpg236-1").is_none());
    }

    /// S7 + S10: the Exp05 Moore machine with non-ANSI ports reads as 20 port bits with their directions; Assign by name sets clk, Resetn, an
    /// and seg (seg[0] = CA = T10 ... seg[6] = CG = L18) and names w, z and CLK0 as not matched; dp and btn_c match their resources.
    #[test]
    fn non_ansi_seven_segment_ports_assign_by_name() {
        let b = board();
        let src = "module sequence_moore(clk, Resetn, w, z,CLK0, an, seg, dp, btn_c);\ninput clk, Resetn, w, btn_c;\noutput z;\noutput wire CLK0;\noutput reg[6:0] seg;\noutput reg [7:0] an;\noutput dp;\nendmodule\n";
        let ports = crate::project::parse_ports(src, "sequence_moore");
        let mut t = PinTable { bits: port_bits(&ports), ..Default::default() };
        assert_eq!(t.bits.len(), 22);
        assert_eq!(t.bits.iter().filter(|x| x.input).count(), 4, "clk, Resetn, w, btn_c are the inputs");
        let left = t.auto_assign(&b);
        assert_eq!(left, vec!["w", "z", "CLK0"]);
        let pin = |n: &str| t.assign.get(n).and_then(|id| b.by_id(id)).map(|r| r.pin.clone()).unwrap_or_default();
        assert_eq!((pin("seg[0]"), pin("seg[6]"), pin("an[7]"), pin("dp"), pin("btn_c"), pin("Resetn"), pin("clk")), ("T10".into(), "L18".into(), "U13".into(), "H15".into(), "N17".into(), "C12".into(), "E3".into()));
        let m = t.check(&b);
        assert_eq!(m.iter().filter(|x| x.id == "PIN-001").count(), 3);
        assert!(!m.iter().any(|x| x.id == "PIN-003"), "{m:?}");
        // a bus with an eighth bit: seg[7] has no cathode of its own and is named
        let mut t8 = PinTable { bits: port_bits(&[Port { name: "seg".into(), width: 8, input: false, inout: false, ..Default::default() }]), ..Default::default() };
        assert_eq!(t8.auto_assign(&b), vec!["seg[7]"]);
    }

    /// acceptance (4): MINI-CPU ports assigned from the board by name equal the 21 PACKAGE_PIN lines of mini_cpu.xdc.
    #[test]
    fn mini_cpu_auto_assignment_equals_the_committed_xdc() {
        let b = board();
        let mut t = PinTable { bits: mini_ports(), ..Default::default() };
        t.auto_assign(&b);
        assert_eq!(t.assign.len(), 21);
        let want = package_pins(MINI_XDC);
        assert_eq!(want.len(), 21);
        assert_eq!(package_pins(&t.write_xdc(&b)), want);
        assert!(t.check(&b).is_empty(), "{:?}", t.check(&b));
    }

    #[test]
    fn import_then_write_round_trips() {
        let b = board();
        let t = PinTable::from_xdc(mini_ports(), &b, MINI_XDC);
        assert_eq!(t.assign.len(), 21);
        assert!(t.import_msgs.is_empty());
        assert_eq!(package_pins(&t.write_xdc(&b)), package_pins(MINI_XDC));
        assert!(t.write_xdc(&b).contains("create_clock -period 10.000 [get_ports clk]"));
    }

    /// acceptance (2): remove one assignment -> exactly one PIN-001; two ports on one pin -> exactly one PIN-002.
    #[test]
    fn unassigned_and_duplicate_pins() {
        let b = board();
        let mut t = PinTable { bits: led4_ports(), ..Default::default() };
        t.auto_assign(&b);
        assert!(t.check(&b).is_empty());
        t.assign.remove("led[2]");
        let m = t.check(&b);
        assert_eq!(m.iter().filter(|x| x.id == "PIN-001").count(), 1);
        assert_eq!(m.len(), 1);
        t.assign.insert("led[2]".into(), "led0".into());
        let m = t.check(&b);
        assert_eq!(m.iter().filter(|x| x.id == "PIN-002").count(), 1, "{m:?}");
        assert_eq!(m.iter().filter(|x| x.id == "PIN-001").count(), 0);
        assert!(m.iter().find(|x| x.id == "PIN-002").unwrap().text.contains("H17"));
    }

    #[test]
    fn direction_conflicts() {
        let b = board();
        let mut t = PinTable { bits: port_bits(&[Port { name: "led".into(), width: 1, input: true, inout: false, ..Default::default() }, Port { name: "sw".into(), width: 1, input: false, inout: false, ..Default::default() }]), ..Default::default() };
        t.assign.insert("led".into(), "led0".into());
        t.assign.insert("sw".into(), "sw0".into());
        let m = t.check(&b);
        assert_eq!(m.iter().filter(|x| x.id == "PIN-003").count(), 2, "{m:?}");
        // a PMOD pin has no recorded direction: no PIN-003 for it
        let mut t2 = PinTable { bits: port_bits(&[Port { name: "x".into(), width: 1, input: true, inout: false, ..Default::default() }]), ..Default::default() };
        t2.assign.insert("x".into(), b.resources.iter().find(|r| r.group.starts_with("pmod_header_ja")).unwrap().id.clone());
        assert!(t2.check(&b).is_empty());
    }

    /// Ports declared `[4:1]`, `[0:3]` and `[1:1]` keep their declared indices in the pin table (the XDC names `ja[4]`, not `ja[3]`), with
    /// their offsets for the simulator; `[3:0]` ports are unchanged; each offset port gets one PIN-006.
    #[test]
    fn declared_ranges_keep_their_indices() {
        let ports = crate::project::parse_ports("module t (input wire [4:1] jd, output reg [0:3] ja, input wire [1:1] xp, output wire [3:0] led, input clk);\nendmodule\n", "t");
        let bits = port_bits(&ports);
        let got: Vec<(String, Option<usize>, Option<usize>)> = bits.iter().map(|b| (b.name.clone(), b.index, b.off)).collect();
        let want: Vec<(String, Option<usize>, Option<usize>)> = [
            ("jd[1]", Some(1), Some(0)), ("jd[2]", Some(2), Some(1)), ("jd[3]", Some(3), Some(2)), ("jd[4]", Some(4), Some(3)),
            ("ja[3]", Some(3), Some(0)), ("ja[2]", Some(2), Some(1)), ("ja[1]", Some(1), Some(2)), ("ja[0]", Some(0), Some(3)),
            ("xp[1]", Some(1), None),
            ("led[0]", Some(0), Some(0)), ("led[1]", Some(1), Some(1)), ("led[2]", Some(2), Some(2)), ("led[3]", Some(3), Some(3)),
            ("clk", None, None),
        ].iter().map(|(n, i, o)| (n.to_string(), *i, *o)).collect();
        assert_eq!(got, want);
        let w = range_warnings(&ports);
        assert_eq!(w.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["PIN-006"; 3]);
        assert!(w[0].text.contains("`jd` is declared [4:1]") && w[0].text.contains("jd[1] .. jd[4]") && w[0].text.contains("[3:0]"), "{}", w[0].text);
        assert!(w[1].text.contains("`ja` is declared [0:3]"), "{}", w[1].text);
        // the XDC's names reach the declared bits: no PIN-005 for jd[4]
        let b = board();
        let t = PinTable::from_xdc(bits, &b, "set_property PACKAGE_PIN G3 [get_ports {jd[4]}]\nset_property PACKAGE_PIN H4 [get_ports {jd[1]}]\n");
        assert!(t.import_msgs.is_empty(), "{:?}", t.import_msgs);
        assert_eq!((t.assign.get("jd[4]").map(|s| s.as_str()), t.assign.get("jd[1]").map(|s| s.as_str())), (b.by_pin("G3").map(|r| r.id.as_str()), b.by_pin("H4").map(|r| r.id.as_str())));
        assert!(crate::explain::explain("PIN-006").is_some());
    }

    #[test]
    fn xdc_dict_form_is_read() {
        let x = "# comment\nset_property -dict { PACKAGE_PIN H17 IOSTANDARD LVCMOS33 } [get_ports { led[0] }]\nset_property -dict {PACKAGE_PIN E3 IOSTANDARD LVCMOS33} [get_ports clk]; # x\n#set_property PACKAGE_PIN K15 [get_ports {led[1]}]\ncreate_clock -period 10 [get_ports clk]\n";
        let v = read_xdc(x);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].port.as_str(), v[0].pin.as_deref(), v[0].std.as_deref()), ("led[0]", Some("H17"), Some("LVCMOS33")));
        assert_eq!((v[1].port.as_str(), v[1].pin.as_deref()), ("clk", Some("E3")));
    }

    #[test]
    fn import_reports_unknown_pin_and_unknown_port() {
        let b = board();
        let t = PinTable::from_xdc(led4_ports(), &b, "set_property PACKAGE_PIN ZZ99 [get_ports clk]\nset_property PACKAGE_PIN H17 [get_ports {nope[0]}]\n");
        assert_eq!(t.import_msgs.iter().filter(|m| m.id == "PIN-004").count(), 1);
        assert_eq!(t.import_msgs.iter().filter(|m| m.id == "PIN-005").count(), 1);
    }

    #[test]
    fn u5_every_xdc_write_keeps_the_previous_text_as_bak() {
        let d = crate::fsx::temp_dir().join(format!("similera-xdc-bak-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let mut p = Project::create(&d, "demo").unwrap();
        let i = p.docs.iter().position(|x| x.kind == Kind::Constraint).unwrap();
        let path = p.docs[i].path.clone();
        let bak = crate::project::xdc_backup_path(&path);
        assert_eq!(bak.file_name().unwrap().to_string_lossy(), "demo.xdc.bak");
        let first = crate::fsx::read_to_string(&path).unwrap();
        // save_doc (Timing Constraints, Edit Project): the previous text goes to .bak
        p.docs[i].text = format!("{first}# two\n");
        p.save_doc(i).unwrap();
        assert_eq!(crate::fsx::read_to_string(&bak).unwrap(), first);
        // an unchanged write leaves the .bak alone
        p.save_doc(i).unwrap();
        assert_eq!(crate::fsx::read_to_string(&bak).unwrap(), first);
        // apply_xdc (Pin Assignment) goes through save_all: .bak now holds the second text
        apply_xdc(&mut p, "set_property PACKAGE_PIN E3 [get_ports clk]\n").unwrap();
        assert_eq!(crate::fsx::read_to_string(&bak).unwrap(), format!("{first}# two\n"));
        // a Verilog save makes no .bak, and the .bak is not a project file
        let v = p.docs.iter().position(|x| x.kind == Kind::Design).unwrap();
        p.docs[v].text.push_str("\n// edit\n");
        p.save_all().unwrap();
        assert!(!crate::project::xdc_backup_path(&p.docs[v].path).fs_exists());
        let q = Project::load(&p.dir).unwrap();
        assert!(q.docs.iter().all(|x| !x.name.ends_with(".bak")), "{:?}", q.docs.iter().map(|x| &x.name).collect::<Vec<_>>());
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn apply_xdc_replaces_or_creates_the_constraints_file() {
        let d = crate::fsx::temp_dir().join(format!("similera-apply-xdc-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let mut p = Project::create(&d, "demo").unwrap();
        let b = board();
        let mut t = PinTable::from_project(&p, &b);
        assert!(t.check(&b).is_empty(), "the starter project's pins come from the board: {:?}", t.check(&b));
        t.assign.insert("led[0]".into(), "led7".into());
        let name = apply_xdc(&mut p, &t.write_xdc(&b)).unwrap();
        let q = Project::load(&p.dir).unwrap();
        let t2 = PinTable::from_project(&q, &b);
        assert_eq!(t2.assign.get("led[0]").map(|s| s.as_str()), Some("led7"));
        assert!(crate::fsx::read_to_string(q.dir.join(&name)).unwrap().contains("set_property PACKAGE_PIN"));
        // a project without any constraints file gets <top>.xdc and a `constraints=` key
        let mut q2 = Project::load(&p.dir).unwrap();
        q2.docs.retain(|d| d.kind != Kind::Constraint);
        q2.extra.retain(|(k, _)| k != "constraints");
        let n2 = apply_xdc(&mut q2, "set_property PACKAGE_PIN E3 [get_ports clk]\n").unwrap();
        assert_eq!(n2, format!("{}.xdc", q2.top));
        assert_eq!(q2.get("constraints"), Some(n2.as_str()));
        assert!(q2.dir.join(&n2).fs_exists());
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn two_xdc_lines_one_pin_is_a_duplicate() {
        let b = board();
        let t = PinTable::from_xdc(led4_ports(), &b, "set_property PACKAGE_PIN H17 [get_ports {led[0]}]\nset_property PACKAGE_PIN H17 [get_ports {led[1]}]\n");
        assert_eq!(t.check(&b).iter().filter(|m| m.id == "PIN-002").count(), 1);
    }
}
