// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The pin file of the Gowin family (`.cst`): reading, checking and writing it.
//
// One statement per line, as the open place and route reads it: `IO_LOC "led[0]" 10;` gives a port its pin, `IO_PORT "led[0]" IO_TYPE=LVCMOS18
// PULL_MODE=UP DRIVE=8;` its electrical settings, `CLOCK_LOC "clk" BUFG;` puts a clock on a global line, `//` starts a comment.
//
// Why the checks are here (measured 2026-12-29 with nextpnr 0.11.1 and Apicula 0.34): nextpnr only warns about a line it cannot read, accepts any
// value of IO_TYPE, PULL_MODE and DRIVE, two voltages in one bank and the pins of the flash memory; the packer then stops with a Python error, or
// nothing says a word. A port without a pin is reported by the name of an internal cell.
use crate::board::{BoardPack, PinTable, PortBit, XdcPin};
use crate::messages::{Msg, Sev};
use std::collections::BTreeMap;

/// The ending of the pin file.
pub const CST: &str = "cst";

const VOLTS: &[(&str, &str)] = &[("LVCMOS33", "3.3 V"), ("LVTTL33", "3.3 V"), ("LVCMOS25", "2.5 V"), ("LVCMOS18", "1.8 V"), ("LVCMOS15", "1.5 V"), ("LVCMOS12", "1.2 V")];
const PULLS: &[&str] = &["UP", "DOWN", "KEEPER", "NONE"];
const DRIVES: &[&str] = &["4", "8", "12", "16", "24"];

fn volts(io_type: &str) -> Option<&'static str> { VOLTS.iter().find(|v| v.0 == io_type).map(|v| v.1) }

/// One statement of the file.
#[derive(Clone, Debug, PartialEq)]
enum Stmt {
    Loc { port: String, pin: String },
    Port { port: String, attrs: Vec<(String, String)> },
    /// a statement that is passed on without a check (`CLOCK_LOC`, `INS_LOC`)
    Other,
}

/// The statement of a line without its comment; `None`: an empty line; `Err`: why the line cannot be read.
fn stmt(raw: &str) -> Option<Result<Stmt, String>> {
    let l = raw.split("//").next().unwrap_or("").trim();
    if l.is_empty() { return None; }
    Some((|| {
        if l.starts_with("set_property") || l.starts_with("create_clock") || l.starts_with('#') { return Err("this is a line of an .xdc file (Xilinx); this board's pin file has lines like IO_LOC \"led[0]\" 10;".into()); }
        let (cmd, rest) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
        if matches!(cmd, "CLOCK_LOC" | "INS_LOC") { return if l.ends_with(';') { Ok(Stmt::Other) } else { Err("the `;` at the end is missing".into()) }; }
        if !matches!(cmd, "IO_LOC" | "IO_PORT") { return Err(format!("`{}` is not a statement of this pin file (IO_LOC, IO_PORT, CLOCK_LOC)", cmd.chars().take(40).collect::<String>())); }
        let Some(rest) = rest.trim().strip_suffix(';') else { return Err(if l.contains(';') { "one statement per line: something follows the `;`".into() } else { "the `;` at the end is missing".into() }) };
        if rest.contains(';') { return Err("one statement per line: a second one follows the `;`".into()); }
        let Some((port, args)) = rest.trim().strip_prefix('"').and_then(|r| r.split_once('"')) else { return Err(format!("the port name must be in quotes: {cmd} \"led[0]\" ...")) };
        let (port, args) = (port.trim().to_string(), args.trim());
        if port.is_empty() { return Err("the port name is empty".into()); }
        if cmd == "IO_LOC" {
            let pin = args.split(',').next().unwrap_or("").trim().to_string();
            return if pin.is_empty() || pin.contains(char::is_whitespace) { Err("a pin number must follow the port name".into()) } else { Ok(Stmt::Loc { port, pin }) };
        }
        let mut attrs = vec![];
        for a in args.split_whitespace() {
            match a.split_once('=') { Some((k, v)) if !k.is_empty() && !v.is_empty() => attrs.push((k.to_string(), v.to_string())), _ => return Err(format!("`{a}` must be written as NAME=VALUE without spaces, for example PULL_MODE=UP")) }
        }
        Ok(Stmt::Port { port, attrs })
    })())
}

/// The port a line of the file is about (`IO_LOC` and `IO_PORT` lines).
pub(crate) fn port_of_line(l: &str) -> Option<String> { match stmt(l) { Some(Ok(Stmt::Loc { port, .. } | Stmt::Port { port, .. })) => Some(port), _ => None } }

/// The pins and I/O standards of a `.cst` text, one entry per port, in the shape `board::read_xdc` gives. Lines that cannot be read are left out
/// (`lines` reports them).
pub fn read(text: &str) -> Vec<XdcPin> {
    let mut out: Vec<XdcPin> = vec![];
    let mut put = |port: String, line: usize, pin: Option<String>, std: Option<String>| match out.iter_mut().find(|e| e.port == port) {
        Some(e) => { if pin.is_some() { (e.pin, e.line) = (pin, line); } if std.is_some() { e.std = std; } }
        None => out.push(XdcPin { port, pin, std, line }),
    };
    for (i, raw) in text.lines().enumerate() {
        match stmt(raw) {
            Some(Ok(Stmt::Loc { port, pin })) => put(port, i + 1, Some(pin), None),
            Some(Ok(Stmt::Port { port, attrs })) => put(port, i + 1, None, attrs.into_iter().find(|a| a.0 == "IO_TYPE").map(|a| a.1)),
            _ => {}
        }
    }
    out
}

/// The ports a `.cst` text gives a pull-up (`PULL_MODE=UP`).
pub fn pullups(text: &str) -> std::collections::BTreeSet<String> {
    text.lines().filter_map(|l| match stmt(l) { Some(Ok(Stmt::Port { port, attrs })) if attrs.iter().any(|a| a.0 == "PULL_MODE" && a.1 == "UP") => Some(port), _ => None }).collect()
}

fn msg(id: &str, key: &str, sev: Sev, text: String) -> Msg { Msg { id: id.into(), key: key.into(), sev, tool: "pins".into(), text, t: String::new(), loc: None, col: None, log_ref: None } }

/// `PIN-007` for each line the tools would skip, `PIN-008` for each setting they would stumble over, with the line number.
pub fn lines(text: &str, file: &str) -> Vec<Msg> {
    let mut out = vec![];
    let mut at = |line: usize, id: &str, key: &str, t: String| { let mut m = msg(id, key, Sev::Error, format!("{file} line {line}: {t}")); m.loc = Some((file.to_string(), line)); out.push(m); };
    let mut placed: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        match stmt(raw) {
            Some(Err(why)) => at(n, "PIN-007", "pin-file-line", why),
            Some(Ok(Stmt::Loc { port, pin })) => {
                if let Some((old, l)) = placed.insert(port.clone(), (pin.clone(), n)) { if old != pin { at(n, "PIN-007", "pin-file-line", format!("`{port}` already has pin {old} (line {l})")); } }
            }
            Some(Ok(Stmt::Port { port, attrs })) => for (k, v) in attrs {
                let ok: Vec<&str> = match k.as_str() { "IO_TYPE" => VOLTS.iter().map(|v| v.0).collect(), "PULL_MODE" => PULLS.to_vec(), "DRIVE" => DRIVES.to_vec(), _ => continue };
                // a differential pair or a memory interface has other types: left to the tools
                if k == "IO_TYPE" && ["LVDS", "SSTL", "HSTL", "TLVDS", "ELVDS", "MIPI", "PCI", "RSDS", "MINILVDS", "PPLVDS", "BLVDS", "MLVDS"].iter().any(|p| v.starts_with(p)) { continue; }
                if !ok.contains(&v.as_str()) { at(n, "PIN-008", "pin-setting", format!("`{port}`: {k}={v} is not known; use {}", ok.join(", "))); }
            },
            _ => {}
        }
    }
    out
}

/// Every check of a `.cst` text before place and route: its lines, then the ports of the design against the board's pins (`PIN-001` to `PIN-005`), then
/// the voltages. `bits` are the ports of the design (of the netlist, when there is one).
pub fn check(text: &str, file: &str, bits: Vec<PortBit>, board: &BoardPack) -> Vec<Msg> {
    let mut out = lines(text, file);
    let pins = read(text);
    let line_of = |port: &str| pins.iter().find(|p| p.port == port).map(|p| (file.to_string(), p.line));
    let table = PinTable::from_pins(bits, board, &pins);
    // a port whose own line is wrong is not reported a second time as a port without a pin
    let broken = !out.is_empty() || table.import_msgs.iter().any(|m| m.id == "PIN-004");
    let code: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    for mut m in table.check(board) {
        if broken && m.id == "PIN-001" && m.text.split('`').nth(1).is_some_and(|p| code.contains(p)) { continue; }
        // the port name between the first pair of backticks leads to its line
        if m.loc.is_none() { m.loc = m.text.split('`').nth(1).and_then(line_of); }
        // a pin with a job of its own on the board says which
        if m.id == "PIN-004" { if let Some(p) = pins.iter().find(|p| m.text.contains(&format!("`{}`", p.port))).and_then(|p| p.pin.as_deref()) { if let Some(why) = board.reserved(p) { m.text += &format!(": it belongs to {why}"); } } }
        out.push(m);
    }
    // voltages: the board fixes the supply of each bank, so one bank cannot hold two of them
    let mut banks: BTreeMap<u32, Vec<(&XdcPin, &'static str)>> = BTreeMap::new();
    for p in &pins {
        let (Some(r), Some(t)) = (p.pin.as_deref().and_then(|n| board.by_pin(n)), p.std.as_deref()) else { continue };
        let Some(v) = volts(t) else { continue };
        if let Some(b) = r.bank { banks.entry(b).or_default().push((p, v)); }
        if let Some(want) = volts(&r.std).filter(|w| *w != v) {
            let mut m = msg("PIN-009", "pin-voltage", Sev::Warning, format!("`{}` on pin {} is set to {t} ({v}), but the board supplies that pin with {want}: use IO_TYPE={}", p.port, r.pin, r.std));
            m.loc = line_of(&p.port);
            out.push(m);
        }
    }
    for (b, v) in banks {
        let (first, volt) = v[0];
        if let Some((other, ov)) = v.iter().find(|x| x.1 != volt) {
            let mut m = msg("PIN-009", "pin-voltage", Sev::Error, format!("`{}` ({volt}) and `{}` ({ov}) are in the same pin bank {b}, which has only one supply voltage: give all its pins the same IO_TYPE", first.port, other.port));
            m.loc = line_of(&other.port);
            out.push(m);
        }
    }
    out
}

/// The lines of one port on a resource of the board.
pub fn port_lines(port: &str, r: &crate::board::Resource) -> String {
    let mut s = format!("IO_LOC \"{port}\" {};\nIO_PORT \"{port}\" IO_TYPE={}", r.pin, r.std);
    if !r.pull.is_empty() { s += &format!(" PULL_MODE={}", r.pull); }
    if let Some(d) = r.drive { s += &format!(" DRIVE={d}"); }
    s + ";\n"
}

/// The pin file of an assignment, one pin line and one settings line per port bit.
pub fn write(t: &PinTable, b: &BoardPack) -> String {
    let mut o = format!("// Pins written by SIMILERA for the {}. Copyright (c) 2026 Sajid Muhaimin Choudhury.\n", b.title);
    for bit in &t.bits { if let Some(r) = t.assign.get(&bit.name).and_then(|id| b.by_id(id)) { o += &port_lines(&bit.name, r); } }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    const LED6: &str = include_str!("../examples/tang_nano_9k/led6/NAME.cst");
    const MINI: &str = include_str!("../examples/tang_nano_9k/mini-cpu/mini_tang.cst");

    fn board() -> BoardPack { BoardPack::builtin("tang_nano_9k").unwrap() }
    fn port(name: &str, width: u8, input: bool) -> crate::project::Port { crate::project::Port { name: name.into(), width, input, ..Default::default() } }
    fn led6() -> Vec<PortBit> { crate::board::port_bits(&[port("clk", 1, true), port("led", 6, false)]) }
    fn ids(text: &str) -> Vec<String> { check(text, "a.cst", led6(), &board()).into_iter().map(|m| format!("{}{}", m.id, if m.sev == Sev::Error { "" } else { "w" })).collect() }
    /// The example with `from` replaced once.
    fn with(from: &str, to: &str) -> String { assert!(LED6.contains(from), "{from}"); LED6.replacen(from, to, 1) }

    #[test]
    fn the_examples_are_what_the_writer_writes() {
        for (text, ports) in [(LED6, led6()), (MINI, crate::board::port_bits(&[port("clk", 1, true), port("btn_s1", 1, true), port("btn_s2", 1, true), port("led", 6, false)]))] {
            let mut t = PinTable { bits: ports.clone(), ..Default::default() };
            assert!(t.auto_assign(&board()).is_empty(), "every port has the name of a part of the board");
            let written = write(&t, &board());
            assert_eq!(written.lines().skip(1).collect::<Vec<_>>(), text.lines().skip(1).collect::<Vec<_>>());
            assert!(check(text, "a.cst", ports.clone(), &board()).is_empty());
            // and back: the same table
            assert_eq!(PinTable::from_pins(ports, &board(), &read(text)).assign, t.assign);
        }
        assert_eq!(pullups(MINI).len(), 9);
    }

    #[test]
    fn each_wrong_file_is_named_once_with_its_line() {
        assert!(ids(LED6).is_empty());
        for (text, want) in [
            (with("\"led[0]\" 10;", "\"led[0]\" 99;"), "PIN-004"), (with("\"led[0]\" 10;", "\"led[0]\" 60;"), "PIN-004"),
            (with("\"led[0]\" 10;", "\"led[0]\" 11;"), "PIN-002"), (with("\"led[0]\" 10;", "\"led[0]\" 10"), "PIN-007"), (with("\"led[0]\" 10;", "led[0] 10;"), "PIN-007"),
            (with("IO_LOC \"clk\" 52;", "set_property PACKAGE_PIN 52 [get_ports clk]"), "PIN-007"), (with("IO_LOC \"clk\" 52;", "IO_LOC \"clk\" 52; IO_LOC \"led[0]\" 10;"), "PIN-007"),
            (with("IO_LOC \"clk\" 52;", "IO_LOK \"clk\" 52;"), "PIN-007"), (with("\"led[0]\" IO_TYPE=LVCMOS18", "\"led[0]\" IO_TYPE=LVCMOS99"), "PIN-008"),
            (with("DRIVE=8;", "DRIVE=9;"), "PIN-008"), (with("PULL_MODE=UP;", "PULL_MODE=SIDEWAYS;"), "PIN-008"), (with("PULL_MODE=UP;", "PULL_MODE = UP;"), "PIN-007"),
        ] { assert_eq!(ids(&text), [want], "{text}"); assert!(check(&text, "a.cst", led6(), &board())[0].loc.is_some(), "{want} has a line"); }
        // no line at all for a port, and a line for a port the design does not have
        let none: String = LED6.lines().filter(|l| !l.contains("led[0]")).collect::<Vec<_>>().join("\n");
        assert_eq!(ids(&none), ["PIN-001"]);
        let mut v = ids(&LED6.replace("led[0]", "lamp")); v.sort();
        assert_eq!(v, ["PIN-001", "PIN-005w"]);
        assert!(check(&with("\"led[0]\" 10;", "\"led[0]\" 60;"), "a.cst", led6(), &board())[0].text.contains("flash memory"));
    }

    #[test]
    fn voltages() {
        // one LED at another voltage: the packer would stop; all six: it would build, and the board supplies 1.8 V
        assert_eq!(ids(&with("\"led[0]\" IO_TYPE=LVCMOS18", "\"led[0]\" IO_TYPE=LVCMOS33")), ["PIN-009w", "PIN-009"]);
        assert_eq!(ids(&LED6.replace("LVCMOS18", "LVCMOS33")), ["PIN-009w"; 6]);
        assert!(ids(&LED6.replace(" IO_TYPE=LVCMOS18", "")).is_empty(), "no IO_TYPE: the tools' own default");
        assert!(ids(&LED6.replace("LVCMOS33", "LVTTL33")).is_empty());
    }

    #[test]
    fn comments_other_statements_and_pairs() {
        let t = "// IO_LOC \"x\" 1;\n\n  IO_LOC \"clk\" 52; // the clock\nCLOCK_LOC \"clk\" BUFG;\nIO_LOC \"p\" 69,68;\nIO_PORT \"p\" IO_TYPE=LVDS25E;\n";
        assert!(lines(t, "a.cst").is_empty());
        let v = read(t);
        assert_eq!(v.iter().map(|p| (p.port.as_str(), p.pin.as_deref(), p.line)).collect::<Vec<_>>(), [("clk", Some("52"), 3), ("p", Some("69"), 5)]);
        assert_eq!(lines("IO_LOC \"a\" 10;\nIO_LOC \"a\" 11;", "a.cst").len(), 1);
        assert!(read("").is_empty() && read("rubbish \"\" ;;\nIO_LOC\nIO_PORT \"").is_empty());
    }

    #[test]
    fn the_board_data_hold_together() {
        let b = board();
        assert!(b.duplicate_pins().is_empty());
        for g in ["leds", "buttons", "clock_signal"] { assert!(b.resources.iter().any(|r| r.group == g) && crate::boardsim::BASIC_GROUPS.contains(&g), "{g}: simulated in the browser as well"); }
        // bank 3 is the 1.8 V one, every other pin has 3.3 V; no pin is both offered and kept
        for r in &b.resources { assert_eq!(r.std, if r.bank == Some(3) { "LVCMOS18" } else { "LVCMOS33" }, "{}", r.id); assert!(b.reserved(&r.pin).is_none(), "{}", r.id); }
        assert_eq!((b.by_id("led5").unwrap().pin.as_str(), b.by_id("btn_s1").unwrap().pin.as_str(), b.by_id("btn_s2").unwrap().pin.as_str()), ("16", "4", "3"));
        assert!(b.resources.iter().filter(|r| r.group == "leds" || r.group == "buttons").all(|r| r.active_low()));
    }
}
