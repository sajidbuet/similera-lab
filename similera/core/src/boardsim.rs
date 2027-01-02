// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board-level simulator, core part (GS-21 slice a, report 55 slice B1): the map from the top module's port bits to the board's resources (through
// the project's XDC: port bit -> PACKAGE_PIN -> `board.json` resource, matched by pin), the list of unmapped port bits, a stimulus timeline of
// switch and button changes, and the generated stimulus testbench (clock from `board.json`, parameter overrides on the instance, a dump list of the
// mapped outputs and the inputs, never the clock). No egui; `similera-cli board-sim` drives it headless.
//
// What it is (spec 7.1 GS-21, fixed there): a design-level simulation wired to the board picture. It never writes to a board and has no
// connection to the programmer; the picture says "Simulation, not the board" while it shows simulated values.
use crate::fsx::PathExt as _;
use crate::board::{BoardPack, PinTable, PortBit};
use crate::project::{module_names, parse_ports, Kind, Port, Project};
use std::collections::BTreeMap;
use std::path::Path;

pub mod bridge;
pub mod eth;
pub mod fat;
pub mod harness;
pub mod parts;
pub mod ps2;
pub mod qspi;
pub mod wav;

/// The module name of the generated testbench (never a name a student is likely to use).
pub const TB_MODULE: &str = "similera_board_tb";

/// One mapped port bit.
#[derive(Clone, Debug, PartialEq)]
pub struct MapBit {
    /// as the simulator names it: `led[0]`, `clk`; a vector's bits by their place above the LSB (`JA[4:1]`'s JA[4] is `JA[3]`)
    pub bit: String,
    /// as the design and the XDC name it (`JA[4]`): shown to the user; equal to `bit` for ports declared `[W-1:0]`
    pub name: String,
    /// the port: `led`
    pub port: String,
    /// the bit's place above the LSB (`None` for a scalar)
    pub index: Option<usize>,
    pub input: bool,
    /// an `inout` port of the design (`input` is false): shown, not set by a click (report 63 3.3)
    pub inout: bool,
    /// board resource id (`led0`), its pin and label
    pub res: String,
    pub pin: String,
    pub label: String,
}

/// The map of one project on one board.
#[derive(Clone, Debug, Default)]
pub struct BoardMap {
    pub board: String,
    pub top: String,
    pub ports: Vec<Port>,
    pub bits: Vec<MapBit>,
    /// port bits with no pin in the XDC (or a pin the board does not have): listed, not drawn (GS-21 acceptance 4)
    pub unmapped: Vec<String>,
    /// the input port on the board's clock resource, if any
    pub clock: Option<String>,
    pub clock_mhz: f64,
    /// problems from reading the XDC (PIN-004, PIN-005) as text
    pub notes: Vec<String>,
    /// the parts the board pack declares (report 61; bound to the design by `parts::bound`)
    pub parts: Vec<crate::board::PartDecl>,
    /// vendor port names (`base`: `TMP_SCL`, `VGA_R`) of the resources the parts name, for the words shown to the user
    pub part_names: BTreeMap<String, String>,
    /// the board's resources that are active low (`board.json` `active`: `cpu_resetn`, the 7-segment lines)
    pub active_low: std::collections::BTreeSet<String>,
    /// the ports the constraints file gives a pull-up, `PULLTYPE PULLUP` or `PULLUP true` (the PS/2 lines need it on the board: report 62)
    pub pullups: std::collections::BTreeSet<String>,
    /// the 7-series primitives the design uses and does not define (`xprims::needed`); a part kind with `prim` binds on these (report 66)
    pub prims: Vec<&'static str>,
    /// the project asks for the parts' clock lines in the VCD (`VCD_CLOCKS_KEY`; default no: ETH_REFCLK alone was 85 % of a run's VCD, report 69)
    pub vcd_clocks: bool,
    /// SIMILERA Web (author 2026-12-23, `basic`): the port bits left out of the map because their part is not simulated in the browser, as
    /// (bit, idle level of an input, the part in words); empty on the desktop
    pub left_out: Vec<(String, bool, String)>,
}

/// Project key: 1 records the parts' clock lines (`Dump::Clock`: ETH_REFCLK) in the VCD of runs that are not live (author 2026-12-09).
pub const VCD_CLOCKS_KEY: &str = "board_vcd_eth_refclk";

impl BoardMap {
    pub fn by_res(&self, res: &str) -> Option<&MapBit> { self.bits.iter().find(|b| b.res == res) }
    pub fn by_bit(&self, bit: &str) -> Option<&MapBit> { self.bits.iter().find(|b| b.bit == bit) }
    pub fn outputs(&self) -> impl Iterator<Item = &MapBit> { self.bits.iter().filter(|b| !b.input) }
    pub fn inputs(&self) -> impl Iterator<Item = &MapBit> { self.bits.iter().filter(|b| b.input) }
}

/// Port list of the project's top module.
pub fn top_ports(p: &Project) -> Vec<Port> {
    p.docs.iter().find(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|m| *m == p.top)).map(|d| parse_ports(&d.text, &p.top)).unwrap_or_default()
}

/// Parameter names and default texts of `module`'s `#( ... )` header (`parameter int SLOW_BITS = 22` -> `("SLOW_BITS", "22")`).
pub fn top_params(text: &str, module: &str) -> Vec<(String, String)> {
    let clean: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join(" ");
    let Some(m) = clean.find(&format!("module {module}")) else { return vec![] };
    let rest = clean[m + 7 + module.len()..].trim_start();
    let Some(rest) = rest.strip_prefix('#') else { return vec![] };
    let Some(st) = rest.find('(') else { return vec![] };
    let (mut d, mut end) = (0, None);
    for (i, c) in rest[st..].char_indices() { if c == '(' { d += 1; } if c == ')' { d -= 1; if d == 0 { end = Some(st + i); break; } } }
    let Some(end) = end else { return vec![] };
    let body = &rest[st + 1..end];
    let (mut items, mut cur, mut depth) = (vec![], String::new(), 0);
    for c in body.chars() { match c { '(' | '[' | '{' => { depth += 1; cur.push(c); } ')' | ']' | '}' => { depth -= 1; cur.push(c); } ',' if depth == 0 => items.push(std::mem::take(&mut cur)), _ => cur.push(c) } }
    items.push(cur);
    items.iter().filter_map(|it| {
        let (lhs, rhs) = it.split_once('=')?;
        let name: String = lhs.split_whitespace().last()?.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() { None } else { Some((name, rhs.trim().to_string())) }
    }).collect()
}

/// A6 "Speed up": how many times sooner the shortened counters run over.
pub const SPEED_UP: i64 = 64;

/// A6: simulation-only values that shorten the counters of `module` 64 times, for parameters that are clearly the length of a slow counter
/// (`SLOW_BITS = 22` -> 16, `DEBOUNCE_CYCLES = 1_000_000` -> 15625, and any `N` with `reg [N-1:0] cnt` and `cnt <= cnt + 1`). Short counters stay
/// (display scan, serial clocks, baud rates), and so does every parameter that sets the width of a port. All are shortened by the same factor, so
/// their proportions stay. Empty: the design has no such parameter.
pub fn speed_up(text: &str, module: &str) -> Vec<(String, String)> {
    let clean: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let words = |t: &str| -> Vec<String> { t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(|x| x.to_string()).collect() };
    // the module's own text: parameters, then ports, then body
    let Some(at) = clean.find(&format!("module {module}")) else { return vec![] };
    let own = &clean[at..]; let own = &own[..own.find("endmodule").unwrap_or(own.len())];
    let (head, body) = own.split_at(own.find(';').unwrap_or(own.len()));
    // the ports are what follows the parameter list: from the first direction word
    let ports = ["input", "output", "inout"].iter().filter_map(|d| head.find(d)).min().map_or("", |i| &head[i..]);
    let in_ports = words(ports);
    let tight: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let counts = |name: &str| -> bool {
        let pat = format!("[{name}-1:0]");
        tight.match_indices(&pat).any(|(i, _)| {
            let decl = tight[i + pat.len()..].split(';').next().unwrap_or("");
            decl.split(',').map(|d| d.split('=').next().unwrap_or("")).filter(|d| ident_ok(d)).any(|d| tight.contains(&format!("{d}<={d}+")))
        })
    };
    top_params(text, module).into_iter().filter_map(|(n, d)| {
        if in_ports.contains(&n) { return None; }
        let v = crate::project::eval_expr(&d, &[])?;
        let up = n.to_ascii_uppercase(); let parts: Vec<&str> = up.split('_').collect();
        let has = |l: &[&str]| parts.iter().any(|x| l.contains(x));
        let slow = has(&["SLOW", "DEBOUNCE", "TICK", "TICKS", "BLINK", "PRESCALE", "PRESCALER", "DIV", "DIVIDER", "COUNT", "COUNTER", "CNT", "DELAY"]) && !has(&["HZ", "BAUD", "UART", "SCAN", "POLL"]);
        let bits = has(&["BITS", "WIDTH", "W"]);
        if (18..=48).contains(&v) && ((slow && bits) || counts(&n)) { return Some((n, (v - SPEED_UP.trailing_zeros() as i64).to_string())); }
        if v >= 100_000 && slow && !bits { return Some((n, (v / SPEED_UP).to_string())); }
        None
    }).collect()
}

/// Map a project's top-level port bits to the board's resources through its XDC (GS-21: by pin, not by name).
pub fn map(p: &Project, b: &BoardPack) -> BoardMap {
    // the circuit on the virtual breadboard is part of the top module the simulation runs (`breadboard::verilog`)
    match crate::breadboard::verilog::applied(p, b) {
        None => {}
        Some(Ok(a)) => { let mut m = map(&a.project, &a.pack); m.unmapped.retain(|x| !a.inside.contains(x)); m.notes.extend(a.notes); return m; }
        Some(Err(e)) => { let mut q = p.clone(); q.dir = Default::default(); let mut m = map(&q, b); m.notes.push(e); return m; }
    }
    let ports = top_ports(p);
    let t = PinTable::from_project(p, b);
    let mut m = map_table(&p.top, ports, &t, b);
    m.prims = prims_of(p);
    m.vcd_clocks = p.get(VCD_CLOCKS_KEY).map_or(false, |v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"));
    let xdc =p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
    m.pullups = xdc.map(|d| crate::board::pullups(&d.name, &d.text)).unwrap_or_default().iter().map(|n| internal_name(&t, n)).collect();
    // the PS/2 lines are open drain and the board has no pull-ups on them (report 62): the design's constraints must set PULLUP
    let missing: Vec<String> = parts::first(&m, "ps2-hid").map_or(vec![], |b| ["clk", "data"].iter().filter_map(|r| b.bit(r)).filter(|x| !m.pullups.contains(*x)).map(|x| x.to_string()).collect());
    for x in missing { m.notes.push(format!("warning: `{x}` has no PULLUP in the constraints file: on the board this PS/2 line would float (add `set_property PULLTYPE PULLUP [get_ports {x}]`); the simulation pulls it up")); }
    // report 63 section 3.5: a Pmod inout without PULLUP reads Z when the design releases it
    let loose: Vec<String> = m.bits.iter().filter(|b| b.inout && !pulled_up(&m, &b.bit)).filter_map(|b| parts::pmod_pin(&m, &b.res).map(|p| format!("{} ({})", p.0, b.bit))).collect();
    for x in loose { m.notes.push(format!("{x} is an inout with no PULLUP: when released it reads Z in Icarus and 0 in Verilator (on the board it floats)")); }
    // report 65 section 3.1: the card's power and its detect switch
    if let Some(sd) = parts::first(&m, "sd-spi") {
        let name = |role: &str| parts::role_res(&m, "sd-spi", role).map(|r| m.part_names.get(&r).cloned().unwrap_or_else(|| r.to_uppercase())).unwrap_or_else(|| role.to_uppercase());
        let (reset, cd) = (name("reset"), name("cd"));
        if sd.bit("reset").is_none() { m.notes.push(format!("the design does not drive {reset} low: on the board the card has no power (the simulated card still answers)")); }
        if sd.bit("cd").is_some() { m.notes.push(format!("{cd} is simulated as 1 = card inserted; this level has not been checked on a board")); }
    }
    // report 66 section 3.1: the XADC
    if m.prims.contains(&"XADC") {
        m.notes.push("the XADC is SIMILERA's model (UG480's text, not the silicon); Build places it, with its analog inputs tied to 0 (the open place-and-route cannot route them from the pins yet; report 66)".into());
        if !parts::has(&m, "xadc") { m.notes.push("this board pack has no XADC part: the XADC reads fixed values (25 C, VAUX 0 V)".into()); }
        let srcs: Vec<&str> = p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.text.as_str()).collect();
        if crate::xprims::instances(&srcs, "XADC") > 1 { m.notes.push("the device has one XADC; every XADC instance in the design gets the same inputs".into()); }
        if !crate::xprims::monitor_files(&srcs).is_empty() { m.notes.push("SIM_MONITOR_FILE is not read in the board simulation: the XADC section's controls set the inputs".into()); }
    }
    // report 67 section 3.1: the flash's pins without STARTUPE2, and more than one STARTUPE2
    if let Some(n) = qspi_note(p, &m) { m.notes.push(n); }
    if let Err(e) = startup_count(p) { m.notes.push(e); }
    // author 2026-12-09: ETH_REFCLK is not in the VCD unless the project asks
    if parts::has(&m, "eth-rmii") && !m.vcd_clocks { m.notes.push(format!("ETH_REFCLK is not recorded in the run's VCD (it would be most of the file); the project key {VCD_CLOCKS_KEY} = 1 records it")); }
    // report 68 section 3.1: Ethernet pins without ETH_REFCLK
    if !parts::has(&m, "eth-rmii") {
        if let Some(d) = m.parts.iter().find(|d| d.model == "eth-rmii") {
            if d.roles.values().flat_map(|r| r.list()).any(|res| m.by_res(res).is_some()) {
                m.notes.push("the design does not drive ETH_REFCLK: on the board the PHY gets no clock (its CLKIN comes from the FPGA); the Ethernet PHY is not simulated".into());
            }
        }
    }
    m
}

/// Why the flash is not bound although the design has a port on its lines (report 67 section 3.1): the design has no STARTUPE2, or defines
/// its own STARTUPE2 module.
fn qspi_note(p: &Project, m: &BoardMap) -> Option<String> {
    if m.prims.contains(&"STARTUPE2") { return None; }
    let d = m.parts.iter().find(|d| d.model == "qspi-flash")?;
    let k = parts::kind("qspi-flash")?;
    let on = k.roles.iter().filter(|r| r.need == parts::Need::Required).all(|r| d.roles.get(r.name).and_then(|x| x.list().first().map(|s| s.to_string())).map_or(false, |res| m.by_res(&res).is_some()));
    if !on { return None; }
    let own = design_srcs(p).iter().any(|s| module_names(s).iter().any(|x| *x == "STARTUPE2"));
    Some(if own { "the design defines its own STARTUPE2 module: on the board the flash gets no clock (SCK is the configuration pin CCLK, reached only through STARTUPE2); the Quad-SPI flash is not simulated".into() }
         else { "the design has no STARTUPE2: on the board the flash gets no clock (SCK is the configuration pin CCLK, reached only through STARTUPE2); the Quad-SPI flash is not simulated".into() })
}

/// Err: the design has more than one STARTUPE2 (the device has one; report 67 section 3.1).
pub fn startup_count(p: &Project) -> Result<(), String> {
    let n = crate::xprims::instances(&design_srcs(p), "STARTUPE2");
    if n > 1 { Err(format!("the design has {n} STARTUPE2 instances; the device has one")) } else { Ok(()) }
}

fn map_table(top: &str, ports: Vec<Port>, t: &PinTable, b: &BoardPack) -> BoardMap {
    let mut m = BoardMap { board: b.id.clone(), top: top.to_string(), ports, clock_mhz: b.clock.mhz, parts: b.parts.clone(), ..Default::default() };
    m.part_names = b.parts.iter().flat_map(|p| p.roles.values().flat_map(|r| r.list())).filter_map(|id| b.by_id(id).map(|r| (id.to_string(), r.base_name()))).collect();
    m.active_low = b.resources.iter().filter(|r| r.active_low()).map(|r| r.id.clone()).collect();
    m.notes = t.import_msgs.iter().map(|x| format!("{} {}", x.id, x.text)).collect();
    // the simulator names a vector's bits by their place above the LSB (`JA[4:1]`'s JA[4] is `JA[3]` in the testbench), the pin table by the
    // declared index; the constraints' PULLUP names are turned into the simulator's names too
    let internal = |pb: &PortBit| pb.off.map_or_else(|| pb.base.clone(), |o| format!("{}[{o}]", pb.base));
    for pb in &t.bits {
        let PortBit { name, base, off, input, inout, .. } = pb;
        match t.assign.get(name).and_then(|id| b.by_id(id)) {
            Some(r) => {
                if *input && r.id == b.clock.resource { m.clock = Some(internal(pb)); }
                m.bits.push(MapBit { bit: internal(pb), name: name.clone(), port: base.clone(), index: *off, input: *input, inout: *inout, res: r.id.clone(), pin: r.pin.clone(), label: r.label.clone() });
            }
            None => m.unmapped.push(name.clone()),
        }
    }
    m
}

// ------------------------------------------------------------------------------------------------------------------------- basic parts
/// The board resource groups (`board.json` `group`) the browser's board simulation keeps (author 2026-12-23): the 16 LEDs, the seven-segment
/// display, the push buttons, the CPU reset button, the slide switches, and the clock; since 2.0.0 the RGB LEDs, the USB-UART and the VGA picture too
/// (author 2026-12-31, DEC-142). Every other part (audio, microphone,
/// Ethernet, PS/2, microSD, Quad-SPI flash, the sensors, the Pmod headers) is left out.
pub const BASIC_GROUPS: &[&str] = &["leds", "rgb_leds", "7_segment_display", "buttons", "cpu_reset_button", "switches", "clock_signal", "usb_rs232_interface", "usb_uart", "vga_connector"];
/// The part models kept with them: the PC's arrow keys press the buttons, and `uart` names the serial lines for the Serial Monitor (neither has a
/// model in the testbench); `vga` captures the picture (Celox has the same monitor in web/js/fast/vga.js).
pub const BASIC_PART_MODELS: &[&str] = &["arrow-keys", "uart", "vga"];

/// A resource group in words, for the line that names what is not simulated.
pub fn group_words(group: &str) -> String {
    match group {
        "rgb_leds" => "RGB LEDs".into(), "vga_connector" => "VGA".into(), "pwm_audio_amplifier" => "audio output".into(),
        "omnidirectional_microphone" => "microphone".into(), "smsc_ethernet_phy" => "Ethernet".into(), "usb_hid_ps_2" => "PS/2".into(),
        "micro_sd_connector" => "microSD".into(), "quad_spi_flash" => "Quad-SPI flash".into(), "temperature_sensor" => "temperature sensor".into(),
        "accelerometer" => "accelerometer".into(), "usb_rs232_interface" => "USB-UART".into(), "pmod_header_jxadc" => "XADC header JXADC".into(),
        g if g.starts_with("pmod_header_") => format!("Pmod {}", g.trim_start_matches("pmod_header_").to_uppercase()),
        "" => "other pins".into(),
        g => g.replace('_', " "),
    }
}

/// The map with only the basic parts (`BASIC_GROUPS`): the bits on other resources move to `left_out` (with the idle level an input keeps, so
/// the testbench ties it there), the parts other than `BASIC_PART_MODELS` are dropped (none of their models is in the testbench) and the notes
/// about them go. A design that uses a left-out part still simulates; its lines are not drawn or driven.
pub fn basic(m: &BoardMap, b: &BoardPack) -> BoardMap {
    // a breadboard's parts are simulated in the browser too, and with them the header pins
    let bb = m.bits.iter().any(|x| x.res.starts_with("bb:"));
    let keep = |res: &str| res.starts_with("bb:") || b.by_id(res).map_or(false, |r| BASIC_GROUPS.contains(&r.group.as_str()) || bb && (r.group == "pins" || r.group.starts_with("pmod_header_") && r.group != "pmod_header_jxadc"));
    let mut o = m.clone();
    // a line with a pull-up (I2C) and a PS/2 line without a keyboard's frame rest high as well
    let high = |res: &str| idle_level(m, res) || parts::claims(m, res).any(|(_, k, r)| r.pull_up || k.name == "ps2-hid");
    o.left_out = m.bits.iter().filter(|x| !keep(&x.res)).map(|x| (x.bit.clone(), x.input && high(&x.res), group_words(b.by_id(&x.res).map_or("", |r| r.group.as_str())))).collect();
    o.bits.retain(|x| keep(&x.res));
    o.parts.retain(|d| BASIC_PART_MODELS.contains(&d.model.as_str()));
    // the notes of `map` are about the parts (pull-ups, the card, the flash, the PHY, the XADC) but those of reading the XDC
    o.notes.retain(|n| n.starts_with("PIN-"));
    if m.prims.contains(&"XADC") { o.left_out.push((String::new(), false, "XADC (it reads fixed values: 25 C, 0 V)".into())); }
    o
}

/// The one line about what `basic` left out (WEB-002), or None when the design uses only the basic parts.
pub fn left_out_text(m: &BoardMap) -> Option<String> {
    if m.left_out.is_empty() { return None; }
    let mut parts: Vec<String> = vec![];
    for (_, _, w) in &m.left_out { if !parts.contains(w) { parts.push(w.clone()); } }
    let bits: Vec<&str> = m.left_out.iter().map(|x| x.0.as_str()).filter(|b| !b.is_empty()).collect();
    let list = if bits.len() <= 6 { bits.join(", ") } else { format!("{} and {} more", bits[..6].join(", "), bits.len() - 6) };
    Some(format!("Not simulated in the browser: {}{}. SIMILERA Web simulates the LEDs, the RGB LEDs, the seven-segment display, the buttons, the slide switches, the serial lines (Serial Monitor) and the VGA picture; inputs of the other parts are held at their idle level, outputs are not shown. The desktop SIMILERA simulates every part.",
                 parts.join(", "), if list.is_empty() { String::new() } else { format!(" ({list})") }))
}

/// The simulator's name of the port bit the constraints file calls `xdc_name` (unchanged when it is not a port bit or the names agree).
fn internal_name(t: &PinTable, xdc_name: &str) -> String {
    t.bits.iter().find(|b| b.name == xdc_name).map_or_else(|| xdc_name.to_string(), |b| b.off.map_or_else(|| b.base.clone(), |o| format!("{}[{o}]", b.base)))
}

// ------------------------------------------------------------------------------------------------------------------------- stimulus
/// One change of an input at an absolute simulated time.
#[derive(Clone, Debug, PartialEq)]
pub struct Change { pub t_ns: u64, pub bit: String, pub value: bool }

/// The stimulus timeline: changes of input port bits. Clicks on the picture are recorded by resource (`sw3`, `btnc`) and turned into port bits
/// through the map, so the testbench names the design's own ports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    pub changes: Vec<Change>,
    /// ambient temperature (degrees C) from each time on, for the temperature sensor model (before the first entry: `DEFAULT_TEMP_C`)
    pub temp: Vec<(u64, f64)>,
    /// board tilt from each time on, (time, roll, pitch) in degrees, for the accelerometer model: roll > 0 = right edge down, pitch > 0 = far
    /// edge down (the board flat before the first entry)
    pub tilt: Vec<(u64, f64, f64)>,
    /// what the microphone hears
    pub mic: Mic,
    /// the PS/2 keyboard (report 62): plugged in or not, the fast clock, the key packets (each one key's make or break), by time
    pub ps2: Vec<(u64, Ps2Ev)>,
    /// clock generators on Pmod input pins (report 63 section 3.4), at most one per port bit
    pub gens: Vec<Gen>,
    /// the microSD card (report 65; `None`: the default card, in from the start)
    pub sd: Option<SdCard>,
    /// the XADC's inputs (report 66): (time, input, wave) with input 0..15 a VAUX channel (VAUXP - VAUXN, volts) or `xprims::XADC_DIE` the
    /// die temperature (degrees C); each holds from its time on
    pub xadc: Vec<(u64, u8, Wave)>,
    /// the Quad-SPI flash's settings (report 67; `None`: the defaults: blank source, S25FL128S, scaled timing)
    pub qspi: Option<qspi::FlashCfg>,
    /// the Ethernet PHY's settings, the frames the virtual PC sends and the cable (report 68; `None`: the defaults, no frames, cable in)
    pub eth: Option<eth::EthCfg>,
}

/// The shape of an XADC input's value over time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveShape { Dc, Sine, Triangle, Square }
impl WaveShape {
    pub fn code(self) -> i64 { match self { WaveShape::Dc => 0, WaveShape::Sine => 1, WaveShape::Triangle => 2, WaveShape::Square => 3 } }
    pub fn name(self) -> &'static str { match self { WaveShape::Dc => "dc", WaveShape::Sine => "sine", WaveShape::Triangle => "triangle", WaveShape::Square => "square" } }
    pub fn from_name(s: &str) -> Option<WaveShape> { [WaveShape::Dc, WaveShape::Sine, WaveShape::Triangle, WaveShape::Square].into_iter().find(|w| w.name().eq_ignore_ascii_case(s)) }
}
/// An XADC input: `off` (DC) plus `amp` times the shape, of period `period_ns` (phase 0 at time 0); volts, or degrees C for the die.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave { pub shape: WaveShape, pub off: f64, pub amp: f64, pub period_ns: u64 }
impl Wave {
    pub fn dc(v: f64) -> Wave { Wave { shape: WaveShape::Dc, off: v, amp: 0.0, period_ns: 0 } }
    /// The value at `t_ns` (as the model computes it).
    pub fn at(&self, t_ns: f64) -> f64 {
        if self.shape == WaveShape::Dc || self.period_ns == 0 { return self.off; }
        let t = t_ns / self.period_ns as f64;
        let x = t - t.floor();
        self.off + self.amp * match self.shape {
            WaveShape::Sine => (std::f64::consts::TAU * x).sin(),
            WaveShape::Triangle => if x < 0.25 { 4.0 * x } else if x < 0.75 { 2.0 - 4.0 * x } else { 4.0 * x - 4.0 },
            _ => if x < 0.5 { 1.0 } else { -1.0 },
        }
    }
    /// The text of `--xadc` / `--die-temp` and of the hooks (`0.5`, `sine:0.5,0.4,1ms`).
    pub fn text(&self) -> String {
        if self.shape == WaveShape::Dc { return fmt_num(self.off); }
        format!("{}:{},{},{}", self.shape.name(), fmt_num(self.off), fmt_num(self.amp), ns_text(self.period_ns))
    }
    /// Parse `<value>` or `<shape>:<offset>,<amplitude>,<period>`.
    pub fn parse(s: &str) -> Result<Wave, String> {
        let num = |x: &str| x.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("`{x}` is not a number"));
        match s.split_once(':') {
            None => Ok(Wave::dc(num(s)?)),
            Some((sh, rest)) => {
                let shape = WaveShape::from_name(sh.trim()).filter(|w| *w != WaveShape::Dc).ok_or(format!("`{sh}` is not a wave (sine, triangle or square)"))?;
                let p: Vec<&str> = rest.split(',').collect();
                if p.len() != 3 { return Err(format!("`{s}`: expected {sh}:<offset>,<amplitude>,<period>")); }
                let period_ns = parse_time(p[2].trim())?;
                if period_ns == 0 || period_ns > GEN_MAX_PERIOD_NS { return Err(format!("the period `{}` is not between 1 ns and 1 s", p[2].trim())); }
                Ok(Wave { shape, off: num(p[0])?, amp: num(p[1])?, period_ns })
            }
        }
    }
}
/// The XADC's die temperature before any setting (degrees C), and the range of its control.
pub const XADC_DIE_DEFAULT_C: f64 = 25.0;
pub const XADC_DIE_MIN_C: f64 = -40.0;
pub const XADC_DIE_MAX_C: f64 = 125.0;
/// The range of a JXADC pair's control (VAUXP - VAUXN, volts): wider than the unipolar range so the clamp can be seen.
pub const XADC_V_MIN: f64 = -0.5;
pub const XADC_V_MAX: f64 = 1.0;

/// Where the microSD card's blocks come from (report 65 section 3.2).
#[derive(Clone, Debug, PartialEq)]
pub enum SdSrc {
    /// a folder, made into a FAT16 image in the build folder (`fat`)
    Folder(std::path::PathBuf),
    /// an image file, read as it is (never written)
    Image(std::path::PathBuf),
    /// a blank card of this many bytes (no file: unwritten blocks read 00)
    Blank(u64),
    /// no card in the slot
    None,
}
/// The microSD card of a run: its source (`None`: the default, the project's `sdcard/` folder if there is one, else a blank 64 MiB card), SDHC
/// (else SDSC), and the times it is put in or taken out (in from the start unless an entry says otherwise).
#[derive(Clone, Debug, PartialEq)]
pub struct SdCard { pub src: Option<SdSrc>, pub hc: bool, pub inserted: Vec<(u64, bool)> }
impl Default for SdCard { fn default() -> Self { SdCard { src: None, hc: true, inserted: vec![] } } }
/// The default blank card when the project has no `sdcard/` folder.
pub const SD_DEFAULT_BLANK: u64 = 64 * 1024 * 1024;
/// The project's folder that is the default card.
pub const SD_DIR: &str = "sdcard";
/// In the build folder: the card's log (the model writes it; copied into the run folder), its journal of written blocks, the folder's image
/// and what the last run's card was (for Save card image).
pub const SD_LOG: &str = "board_sd.log";
pub const SD_JNL: &str = "board_sd.jnl";
pub const SD_BASE: &str = "board_sd_base.img";
pub const SD_INFO: &str = "board_sd.src";
/// Images from 512 bytes up to (not including) 2 GiB: the simulators' seek offsets are 32-bit (report 65 section 2.3).
pub const SD_MAX_IMAGE: u64 = 2 * 1024 * 1024 * 1024;

/// A clock generator on an input bit (report 63 section 3.4): from `start_ns` to `stop_ns` (none: to the end) the bit is high for `high_ns`
/// of each `period_ns`, starting high; outside that span it has its timeline level. All four are whole board-clock cycles (`Timeline::set_gen`
/// rounds them), and the level changes at the clock's falling edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Gen { pub bit: String, pub start_ns: u64, pub stop_ns: Option<u64>, pub period_ns: u64, pub high_ns: u64 }

/// Longest generator period (ns).
pub const GEN_MAX_PERIOD_NS: u64 = 1_000_000_000;

impl Gen {
    /// The generator's level at `t_ns`, `None` outside its span (as the model: falling edge n at n cycles; `cyc_ns` the clock period).
    pub fn level_at(&self, t_ns: u64, cyc_ns: f64) -> Option<bool> {
        let c = |ns: u64| (ns as f64 / cyc_ns).round() as u64;
        let (n, start, period, high) = ((t_ns as f64 / cyc_ns + 1e-9).floor() as u64, c(self.start_ns).max(1), c(self.period_ns).max(1), c(self.high_ns));
        if n < start || self.stop_ns.map_or(false, |s| n >= c(s)) { return None; }
        Some((n - start) % period < high)
    }
    /// The text of `--gen` and the hook `gen=` for this generator, by resource (`jb2=1us,50%@10us-110us`).
    pub fn text(&self, res: &str) -> String {
        let duty = (self.high_ns as f64 * 100.0 / self.period_ns.max(1) as f64 * 10.0).round() / 10.0;
        format!("{res}={},{duty}%@{}{}", ns_text(self.period_ns), ns_text(self.start_ns), self.stop_ns.map_or(String::new(), |s| format!("-{}", ns_text(s))))
    }
}

/// A time in ns in the units of `--gen` (`1us`, `40ns`, `2.5ms`).
pub fn ns_text(ns: u64) -> String {
    for (u, k) in [("s", 1_000_000_000u64), ("ms", 1_000_000), ("us", 1_000)] { if ns >= k && ns % (k / 1000).max(1) == 0 { let v = ns as f64 / k as f64; return format!("{}{u}", fmt_num(v)); } }
    format!("{ns}ns")
}
fn fmt_num(v: f64) -> String { let s = format!("{v:.3}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// A change of the PS/2 device in the timeline (the keyboard, report 62; the mouse, report 72).
#[derive(Clone, Debug, PartialEq)]
pub enum Ps2Ev {
    Plug(bool),
    Fast(bool),
    /** one key's make or break: 1 to 3 bytes */ Bytes(Vec<u8>),
    /** the mouse instead of the keyboard from here on (as plugging the other device into the board) */ Mouse(bool),
    /** the mouse may take the wheel (IntelliMouse ID 03; not the board) */ Wheel(bool),
    /** a mouse move: counts (dY up positive), and the buttons held (bit 0 left, 1 right, 2 middle) */ Move { dx: i32, dy: i32, dz: i32, buttons: u8 },
}
impl Ps2Ev {
    /// A packet the model takes through `pkt` (a key or a move).
    pub fn is_packet(&self) -> bool { matches!(self, Ps2Ev::Bytes(_) | Ps2Ev::Move { .. }) }
}
/// A mouse move as text, `<dx>,<dy>[,<buttons>][,<dz>]` (the buttons held as letters L, R, M, or none; dY up positive): (dx, dy, dz, buttons
/// with bit 0 left, 1 right, 2 middle).
pub fn parse_mouse_move(mv: &str) -> Result<(i32, i32, i32, u8), String> {
    let f: Vec<&str> = mv.split(',').map(str::trim).collect();
    if f.len() < 2 || f.len() > 4 { return Err("expected <dx>,<dy>[,<buttons>][,<dz>]".into()); }
    let num = |x: &str| x.parse::<i32>().map_err(|_| format!("`{x}` is not a whole number"));
    let mut buttons = 0u8;
    if let Some(b) = f.get(2).filter(|b| !(b.is_empty() || b.eq_ignore_ascii_case("none") || **b == "0")) {
        for c in b.chars() { buttons |= match c.to_ascii_uppercase() { 'L' => 1, 'R' => 2, 'M' => 4, _ => return Err("the buttons are letters L, R, M or none".into()) }; }
    }
    let dz = match f.get(3) { Some(z) => num(z)?, None => 0 };
    Ok((num(f[0])?, num(f[1])?, dz, buttons))
}
/// The largest move of one `Move` entry (the model's dX and dY are 9-bit, dZ 4-bit).
pub const PS2_MOVE_MAX: i32 = 255;
pub const PS2_WHEEL_MAX: i32 = 7;

/// Least time between two key packets: two polls of a live run, so a live run takes each one (report 62 section 4.2).
pub const PS2_GAP_NS: u64 = 2 * LIVE_POLL_NS;
/// Earliest time of a key packet (the values at time 0 are parameters, not timed statements).
pub const PS2_FIRST_NS: u64 = 1_000;
/// Default hold of a key from the command line (`--key a@2ms`).
pub const PS2_HOLD_NS: u64 = 100_000_000;

/// The microphone's sound in a run (report 71).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mic {
    #[default]
    Silence,
    /// a WAV file from time 0 (silence after its end; a live run loops it): its path as given, relative to the project folder unless
    /// absolute; `run` reads the samples
    Wav { path: String },
    /// the generator in the microphone's model: a sine or a square of `level` 0..1 of full scale, its frequency set by segments (time,
    /// segment) in time order
    Synth { square: bool, level: f64, freq: Vec<(u64, Seg)> },
}
/// A piece of the generator's frequency, from its time on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    /// this frequency (Hz)
    Hold(f64),
    /// from the frequency before to `to_hz` over `dur_ns`, linear or logarithmic, then held
    Ramp { to_hz: f64, dur_ns: u64, log: bool },
}
/// A segment as the model takes it: from `t_ns`, start and end frequency in 0.01 Hz, the ramp's length in microseconds (0: none), logarithmic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicSeg { pub t_ns: u64, pub hz100: i64, pub to_hz100: i64, pub dur_us: i64, pub log: bool }
impl MicSeg {
    /// The frequency (Hz) at `t_ns` (the ramp timed from the segment's time).
    pub fn hz_at(&self, t_ns: u64) -> f64 {
        let u = if self.dur_us <= 0 { 1.0 } else { (t_ns.saturating_sub(self.t_ns) as f64 / (self.dur_us as f64 * 1000.0)).clamp(0.0, 1.0) };
        let (a, b) = (self.hz100 as f64, self.to_hz100 as f64);
        (if self.log { a * (b / a).powf(u) } else { a + (b - a) * u }) / 100.0
    }
}
/// The generator's frequency range (Hz), its frequency and level by default.
pub const MIC_HZ_MIN: f64 = 20.0;
pub const MIC_HZ_MAX: f64 = 20_000.0;
pub const MIC_DEFAULT_HZ: f64 = 1000.0;
pub const MIC_DEFAULT_LEVEL: f64 = 0.5;
impl Mic {
    /// A sine of `hz` from time 0.
    pub fn tone(hz: f64, level: f64) -> Mic { Mic::Synth { square: false, level: level.clamp(0.0, 1.0), freq: vec![(0, Seg::Hold(hz.clamp(MIC_HZ_MIN, MIC_HZ_MAX)))] } }
    /// The generator's segments as the model takes them (a ramp starts from the frequency the segments before give at its time).
    pub fn model_segs(&self) -> Vec<MicSeg> {
        let Mic::Synth { freq, .. } = self else { return vec![] };
        let c = |h: f64| (h.clamp(MIC_HZ_MIN, MIC_HZ_MAX) * 100.0).round() as i64;
        let mut out: Vec<MicSeg> = vec![];
        for (t, s) in freq {
            let before = out.last().map_or(MIC_DEFAULT_HZ, |p| p.hz_at(*t));
            out.push(match *s {
                Seg::Hold(h) => MicSeg { t_ns: *t, hz100: c(h), to_hz100: c(h), dur_us: 0, log: false },
                Seg::Ramp { to_hz, dur_ns, log } => MicSeg { t_ns: *t, hz100: c(before), to_hz100: c(to_hz), dur_us: (dur_ns / 1000).min(i32::MAX as u64) as i64, log },
            });
        }
        out
    }
}

/// One `--mic` setting (also the GUI's `mic=` hook) applied to `tl`: `sine|square:<hz>[,<level>]` (`tone` for sine; the level also after
/// a colon), `hold:<hz>@<t>`, `ramp:<to_hz>,<dur>[,log]@<t>`, `wav:<file>` or `silence`. `base`: the folder a relative WAV path is resolved
/// against (the CLI's current folder; `None`: kept as given, relative to the project).
pub fn parse_mic(tl: &mut Timeline, v: &str, base: Option<&Path>) -> Result<(), String> {
    let bad = || format!("--mic {v}: expected sine|square:<hz>[,<level>], hold:<hz>@<t>, ramp:<hz>,<dur>@<t> or wav:<file>");
    let hz = |s: &str| s.trim().parse::<f64>().ok().filter(|h| h.is_finite() && *h > 0.0).ok_or_else(bad);
    let (kind, rest) = v.split_once(':').unwrap_or((v, ""));
    match kind.trim() {
        "silence" | "off" if rest.is_empty() => tl.mic = Mic::Silence,
        "sine" | "tone" | "square" => {
            let mut it = rest.splitn(2, |c| c == ',' || c == ':');
            let h = match it.next() { Some(s) if !s.trim().is_empty() => hz(s)?, _ => MIC_DEFAULT_HZ };
            let level = match it.next() { Some(s) => s.trim().parse::<f64>().ok().filter(|l| (0.0..=1.0).contains(l)).ok_or_else(bad)?, None => MIC_DEFAULT_LEVEL };
            tl.mic = Mic::Synth { square: kind.trim() == "square", level, freq: vec![(0, Seg::Hold(h.clamp(MIC_HZ_MIN, MIC_HZ_MAX)))] };
        }
        "hold" | "ramp" => {
            let (body, at) = rest.rsplit_once('@').ok_or_else(bad)?;
            let t = parse_time(at.trim()).map_err(|_| bad())?;
            if kind.trim() == "hold" { tl.mic_hold(t, hz(body)?); } else {
                let p: Vec<&str> = body.split(',').map(str::trim).collect();
                let (to, dur, log) = match p.as_slice() { [h, d] => (hz(h)?, d, false), [h, d, "log"] => (hz(h)?, d, true), [h, d, "lin"] => (hz(h)?, d, false), _ => return Err(bad()) };
                tl.mic_ramp(t, to, parse_time(dur).map_err(|_| bad())?, log);
            }
        }
        "wav" if !rest.trim().is_empty() => {
            let p = Path::new(rest.trim());
            let path = match base { Some(b) if p.is_relative() => b.join(p).display().to_string(), _ => rest.trim().to_string() };
            tl.mic = Mic::Wav { path };
        }
        _ => return Err(bad()),
    }
    Ok(())
}

/// Ambient temperature before the first setting (degrees C).
pub const DEFAULT_TEMP_C: f64 = 25.0;
/// Sample rate of a tone sent to the microphone model.
pub const MIC_RATE: u32 = 48_000;

/// Default press length of a button (ns): long enough for a debouncer of about 1 ms (report 55 section 3, editable).
pub const DEFAULT_PRESS_NS: u64 = 1_000_000;

impl Timeline {
    /// Set resource `res` (a switch, a button, reset) to `value` (the level on the pin) at `t_ns`.
    pub fn set(&mut self, m: &BoardMap, res: &str, t_ns: u64, value: bool) -> Result<(), String> {
        let b = m.by_res(res).ok_or_else(|| format!("`{res}` is not connected to a port of `{}` (no pin in the constraints file)", m.top))?;
        if !b.input { return Err(format!("`{res}` is connected to the output `{}`; only inputs can be set", b.bit)); }
        if m.clock.as_deref() == Some(b.bit.as_str()) { return Err(format!("`{res}` is the clock; the testbench drives it")); }
        if model_driven(m, res) { return Err(format!("`{res}` is driven by the board's sensor model; set the temperature, tilt or sound instead")); }
        if parts::analog(m, res) { return Err(format!("`{res}` is an analog input of the XADC in this design; set its voltage in the XADC section (--xadc)")); }
        self.changes.push(Change { t_ns, bit: b.bit.clone(), value });
        self.changes.sort_by_key(|c| c.t_ns); // stable: equal times keep the order of the clicks
        Ok(())
    }
    /// A button press: the pin goes to its active level at `t_ns` and back to idle `width_ns` later.
    pub fn press(&mut self, m: &BoardMap, res: &str, t_ns: u64, width_ns: u64, idle: bool) -> Result<(), String> {
        self.set(m, res, t_ns, !idle)?;
        self.set(m, res, t_ns + width_ns.max(1), idle)
    }
    pub fn last_ns(&self) -> u64 { self.changes.iter().map(|c| c.t_ns).max().unwrap_or(0) }
    /// Level of the input `b` at `t_ns`: the last change at or before `t_ns`, else `initial` (the idle level, or the spec's initial value).
    pub fn level_at(&self, bit: &str, t_ns: u64, initial: bool) -> bool {
        self.changes.iter().filter(|c| c.bit == bit && c.t_ns <= t_ns).last().map_or(initial, |c| c.value)
    }
    /// Remove change `i` (the timeline editor's delete); a button press is two changes and each can be removed.
    pub fn remove(&mut self, i: usize) { if i < self.changes.len() { self.changes.remove(i); } }
    /// The ambient temperature from `t_ns` on (an entry at the same time is replaced).
    pub fn set_temp(&mut self, t_ns: u64, c: f64) {
        self.temp.retain(|e| e.0 != t_ns);
        self.temp.push((t_ns, c.clamp(TEMP_MIN_C, TEMP_MAX_C)));
        self.temp.sort_by_key(|e| e.0);
    }
    /// The board tilt from `t_ns` on, roll (-180..180, so the board can be turned over) and pitch (-90..90) in degrees (an entry at the same time
    /// is replaced).
    pub fn set_tilt(&mut self, t_ns: u64, roll: f64, pitch: f64) {
        self.tilt.retain(|e| e.0 != t_ns);
        self.tilt.push((t_ns, roll.clamp(-180.0, 180.0), pitch.clamp(-90.0, 90.0)));
        self.tilt.sort_by_key(|e| e.0);
    }
    /// The ambient temperature at `t_ns`.
    pub fn temp_at(&self, t_ns: u64) -> f64 { self.temp.iter().filter(|e| e.0 <= t_ns).last().map_or(DEFAULT_TEMP_C, |e| e.1) }
    /// The tilt (roll, pitch) at `t_ns`.
    pub fn tilt_at(&self, t_ns: u64) -> (f64, f64) { self.tilt.iter().filter(|e| e.0 <= t_ns).last().map_or((0.0, 0.0), |e| (e.1, e.2)) }
    /// The generator's segments, the generator made the source first (a sine of 1 000 Hz at level 0.5) when it is not.
    fn mic_synth(&mut self) -> &mut Vec<(u64, Seg)> {
        if !matches!(self.mic, Mic::Synth { .. }) { self.mic = Mic::tone(MIC_DEFAULT_HZ, MIC_DEFAULT_LEVEL); }
        match &mut self.mic { Mic::Synth { freq, .. } => freq, _ => unreachable!() }
    }
    /// The generator's frequency `hz` from `t_ns` on (an entry at the same time is replaced; 20-20 000 Hz).
    pub fn mic_hold(&mut self, t_ns: u64, hz: f64) { self.mic_seg(t_ns, Seg::Hold(hz.clamp(MIC_HZ_MIN, MIC_HZ_MAX))); }
    /// A sweep from `t_ns` to `to_hz` over `dur_ns`, linear or logarithmic (an entry at the same time is replaced; 20-20 000 Hz).
    pub fn mic_ramp(&mut self, t_ns: u64, to_hz: f64, dur_ns: u64, log: bool) { self.mic_seg(t_ns, Seg::Ramp { to_hz: to_hz.clamp(MIC_HZ_MIN, MIC_HZ_MAX), dur_ns, log }); }
    fn mic_seg(&mut self, t_ns: u64, s: Seg) {
        let f = self.mic_synth();
        f.retain(|e| e.0 != t_ns);
        f.push((t_ns, s));
        f.sort_by_key(|e| e.0);
    }
    /// The generator's frequency (Hz) at `t_ns`; `None` when the generator is not the source.
    pub fn mic_hz_at(&self, t_ns: u64) -> Option<f64> {
        if !matches!(self.mic, Mic::Synth { .. }) { return None; }
        Some(self.mic.model_segs().iter().filter(|s| s.t_ns <= t_ns).last().map_or(MIC_DEFAULT_HZ, |s| s.hz_at(t_ns)))
    }
    /// The keyboard plugged in (`true`) or not from `t_ns` on (an entry of the same kind at the same time is replaced).
    pub fn ps2_plug(&mut self, t_ns: u64, on: bool) { self.ps2.retain(|e| !(e.0 == t_ns && matches!(e.1, Ps2Ev::Plug(_)))); self.ps2.push((t_ns, Ps2Ev::Plug(on))); self.ps2.sort_by_key(|e| e.0); }
    /// The fast PS/2 clock (not the board's) on or off from `t_ns` on.
    pub fn ps2_fast(&mut self, t_ns: u64, on: bool) { self.ps2.retain(|e| !(e.0 == t_ns && matches!(e.1, Ps2Ev::Fast(_)))); self.ps2.push((t_ns, Ps2Ev::Fast(on))); self.ps2.sort_by_key(|e| e.0); }
    /// One key packet (1 to 3 bytes) at `t_ns` or, when another packet is nearer than `PS2_GAP_NS`, at the first free time after it. Returns
    /// the time used.
    pub fn ps2_bytes(&mut self, t_ns: u64, bytes: &[u8]) -> u64 { self.ps2_packet(t_ns, Ps2Ev::Bytes(bytes.iter().take(3).copied().collect())) }
    fn ps2_packet(&mut self, t_ns: u64, ev: Ps2Ev) -> u64 {
        let mut t = t_ns.max(PS2_FIRST_NS);
        while let Some(u) = self.ps2.iter().filter(|e| e.1.is_packet() && e.0 + PS2_GAP_NS > t && t + PS2_GAP_NS > e.0).map(|e| e.0).max() { t = u + PS2_GAP_NS; }
        self.ps2.push((t, ev));
        self.ps2.sort_by_key(|e| e.0);
        t
    }
    /// The mouse instead of the keyboard (`true`) or the keyboard again, from `t_ns` on.
    pub fn ps2_mouse(&mut self, t_ns: u64, on: bool) { self.ps2.retain(|e| !(e.0 == t_ns && matches!(e.1, Ps2Ev::Mouse(_)))); self.ps2.push((t_ns, Ps2Ev::Mouse(on))); self.ps2.sort_by_key(|e| e.0); }
    /// The wheel option (not the board) on or off from `t_ns` on.
    pub fn ps2_wheel(&mut self, t_ns: u64, on: bool) { self.ps2.retain(|e| !(e.0 == t_ns && matches!(e.1, Ps2Ev::Wheel(_)))); self.ps2.push((t_ns, Ps2Ev::Wheel(on))); self.ps2.sort_by_key(|e| e.0); }
    /// A mouse move from `t_ns` on: split into entries of at most 255 counts (7 for the wheel), each `PS2_GAP_NS` after the one before (the
    /// buttons in every entry). Returns the time of the last entry.
    pub fn ps2_move(&mut self, t_ns: u64, dx: i32, dy: i32, dz: i32, buttons: u8) -> u64 {
        let (mut rx, mut ry, mut rz) = (dx, dy, dz);
        let mut t = t_ns;
        loop {
            let (sx, sy, sz) = (rx.clamp(-PS2_MOVE_MAX, PS2_MOVE_MAX), ry.clamp(-PS2_MOVE_MAX, PS2_MOVE_MAX), rz.clamp(-PS2_WHEEL_MAX - 1, PS2_WHEEL_MAX));
            t = self.ps2_packet(t, Ps2Ev::Move { dx: sx, dy: sy, dz: sz, buttons: buttons & 7 });
            rx -= sx; ry -= sy; rz -= sz;
            if rx == 0 && ry == 0 && rz == 0 { return t; }
        }
    }
    /// A mouse move of a live run at the live end `t_ns`: added to the last move when that one is still ahead of `t_ns` (one at `t_ns` itself is already with the simulator: what is added to it would be lost), has
    /// the same buttons and stays within 255 counts (7 for the wheel), so that a fast hand does not queue moves far ahead of the run;
    /// otherwise a new move as `ps2_move`.
    pub fn ps2_move_live(&mut self, t_ns: u64, dx: i32, dy: i32, dz: i32, buttons: u8) -> u64 {
        if let Some(e) = self.ps2.iter_mut().rev().find(|e| e.1.is_packet()) {
            if let (t, Ps2Ev::Move { dx: x, dy: y, dz: z, buttons: b }) = (e.0, &mut e.1) {
                let (nx, ny, nz) = (*x + dx, *y + dy, *z + dz);
                if t > t_ns && *b == buttons & 7 && nx.abs() <= PS2_MOVE_MAX && ny.abs() <= PS2_MOVE_MAX && (-PS2_WHEEL_MAX - 1..=PS2_WHEEL_MAX).contains(&nz) {
                    (*x, *y, *z) = (nx, ny, nz);
                    return t;
                }
            }
        }
        self.ps2_move(t_ns, dx, dy, dz, buttons)
    }
    /// The buttons held at `t_ns` (the last move's).
    pub fn ps2_buttons_at(&self, t_ns: u64) -> u8 { self.ps2.iter().filter(|e| e.0 <= t_ns).filter_map(|e| if let Ps2Ev::Move { buttons, .. } = e.1 { Some(buttons) } else { None }).last().unwrap_or(0) }
    /// The mouse is the device at `t_ns`.
    pub fn ps2_is_mouse_at(&self, t_ns: u64) -> bool { self.ps2_mode_at(t_ns) & 4 != 0 }
    /// A key pressed at `t_ns` and released `hold_ns` later (make and break). Returns the time of the release.
    pub fn ps2_key(&mut self, t_ns: u64, key: &str, hold_ns: u64) -> Result<u64, String> {
        let k = ps2::key(key).ok_or_else(|| format!("`{key}` is not a key name (known: {})", ps2::key_names().join(", ")))?;
        let t = self.ps2_bytes(t_ns, &k.make());
        Ok(self.ps2_bytes(t + hold_ns.max(PS2_GAP_NS), &k.brk()))
    }
    /// Text typed from `t_ns` on, one packet after another. Returns the time of the last packet.
    pub fn ps2_type(&mut self, t_ns: u64, text: &str) -> Result<u64, String> {
        let mut t = t_ns;
        for p in ps2::type_packets(text)? { t = self.ps2_bytes(t, &p); }
        Ok(t)
    }
    /// The device's mode at `t_ns`: bits 1..0 0 unplugged, 1 plugged, 2 plugged with the fast clock (plugged and the board's clock before any
    /// entry); bit 2 the mouse, bit 3 the wheel option (both off before any entry, so a keyboard's values are 0, 1 and 2 as before).
    pub fn ps2_mode_at(&self, t_ns: u64) -> i64 {
        let before = || self.ps2.iter().filter(move |e| e.0 <= t_ns);
        let plug = before().filter_map(|e| if let Ps2Ev::Plug(v) = e.1 { Some(v) } else { None }).last().unwrap_or(true);
        let fast = before().filter_map(|e| if let Ps2Ev::Fast(v) = e.1 { Some(v) } else { None }).last().unwrap_or(false);
        let mouse = before().filter_map(|e| if let Ps2Ev::Mouse(v) = e.1 { Some(v) } else { None }).last().unwrap_or(false);
        let wheel = before().filter_map(|e| if let Ps2Ev::Wheel(v) = e.1 { Some(v) } else { None }).last().unwrap_or(false);
        (if !plug { 0 } else if fast { 2 } else { 1 }) | (mouse as i64) << 2 | (wheel as i64) << 3
    }
    /// The last packet at `t_ns` as the model reads it, 0 before the first: bits 30..26 its sequence number (1..31, then 1 again; keys and
    /// moves count together); a key: 25..24 its byte count, then the third, second and first byte; a move: 25..23 the buttons (middle,
    /// right, left), 22..19 dZ, 18..10 dY, 9..1 dX (two's complement).
    pub fn ps2_packet_at(&self, t_ns: u64) -> i64 {
        let pk: Vec<&(u64, Ps2Ev)> = self.ps2.iter().filter(|e| e.1.is_packet()).collect();
        let Some(i) = pk.iter().rposition(|p| p.0 <= t_ns) else { return 0 };
        let seq = (i % 31 + 1) as i64;
        match &pk[i].1 {
            Ps2Ev::Bytes(b) => {
                let bytes = b.iter().enumerate().fold(0i64, |a, (k, x)| a | (*x as i64) << (8 * k));
                seq << 26 | (b.len().min(3) as i64) << 24 | bytes
            }
            Ps2Ev::Move { dx, dy, dz, buttons } => {
                let f = |v: i32, bits: u32| (v as i64) & ((1i64 << bits) - 1);
                seq << 26 | (*buttons as i64 & 7) << 23 | f(*dz, 4) << 19 | f(*dy, 9) << 10 | f(*dx, 9) << 1
            }
            _ => 0,
        }
    }
    /// The key packets (time, bytes).
    pub fn ps2_packets(&self) -> Vec<(u64, Vec<u8>)> { self.ps2.iter().filter_map(|e| if let Ps2Ev::Bytes(b) = &e.1 { Some((e.0, b.clone())) } else { None }).collect() }
    /// Serial text into the design (GS-21u): `bytes` as 8N1 frames on resource `res` (the UART input, `uart_txd_in`) from `t_ns` on, back to
    /// back at `baud`, least significant bit first. Only level changes are recorded. Returns the time the last stop bit ends.
    pub fn serial(&mut self, m: &BoardMap, res: &str, t_ns: u64, bytes: &[u8], baud: u32) -> Result<u64, String> {
        if baud == 0 { return Err("the baud rate is zero".into()); }
        let tb = bit_ns(baud);
        let bit = m.by_res(res).map(|b| b.bit.clone()).ok_or_else(|| format!("`{res}` is not connected to a port of `{}` (no pin in the constraints file)", m.top))?;
        Timeline::default().set(m, res, t_ns, true)?; // the same checks as a click: an input, not the clock
        let mut cur = self.level_at(&bit, t_ns, true);
        // a line held low before the text is first raised to idle for one bit, so the first start bit is seen
        let mut k = if cur { 0u64 } else { self.changes.push(Change { t_ns, bit: bit.clone(), value: true }); cur = true; 1 };
        for &byte in bytes {
            for i in 0..10u32 {
                let v = match i { 0 => false, 9 => true, d => (byte >> (d - 1)) & 1 == 1 };
                if v != cur { self.changes.push(Change { t_ns: t_ns + (k as f64 * tb).round() as u64, bit: bit.clone(), value: v }); cur = v; }
                k += 1;
            }
        }
        self.changes.sort_by_key(|c| c.t_ns);
        Ok(t_ns + (k as f64 * tb).round() as u64)
    }
    /// A clock generator on the Pmod input `res` (report 63 section 3.4), replacing one already on it: the period, the high time (`duty_pct`
    /// of the period), the start and the stop are rounded to whole board-clock cycles; the high time is kept from one cycle to the period less
    /// one. Returns the generator as stored and the roundings in words ("the period 33 ns is rounded to 30 ns (whole cycles of 10 ns)").
    pub fn set_gen(&mut self, m: &BoardMap, res: &str, period_ns: f64, duty_pct: f64, start_ns: u64, stop_ns: Option<u64>) -> Result<(Gen, Vec<String>), String> {
        let b = gen_bits(m).into_iter().find(|b| b.res == res).ok_or_else(|| gen_refusal(m, res))?;
        let cyc = cycle_ns(m);
        let c = |ns: f64| (ns / cyc).round().max(0.0) as u64;
        let ns = |n: u64| (n as f64 * cyc).round() as u64;
        let mut notes = vec![];
        let per = c(period_ns);
        if per < 2 { return Err(format!("the period {} is shorter than two board-clock cycles ({} ns)", ns_text(period_ns.round() as u64), ns(2))); }
        if ns(per) > GEN_MAX_PERIOD_NS { return Err(format!("the period {} is longer than 1 s", ns_text(period_ns.round() as u64))); }
        if !(duty_pct > 0.0 && duty_pct < 100.0) { return Err(format!("the duty cycle {duty_pct}% is not between 0 and 100 %")); }
        let high = ((per as f64 * duty_pct / 100.0).round() as u64).clamp(1, per - 1);
        let start = c(start_ns as f64).max(1);
        let stop = stop_ns.map(|s| c(s as f64));
        if let Some(s) = stop { if s <= start { return Err(format!("the stop {} is not after the start {}", ns_text(stop_ns.unwrap_or(0)), ns_text(ns(start)))); } }
        let unit = format!("whole cycles of {} ns", fmt_num(cyc));
        if (ns(per) as f64 - period_ns).abs() > 0.5 { notes.push(format!("the period {} is rounded to {} ({unit})", ns_text(period_ns.round() as u64), ns_text(ns(per)))); }
        let want_high = per as f64 * cyc * duty_pct / 100.0;
        if (ns(high) as f64 - want_high).abs() > 0.5 { notes.push(format!("the high time {} is rounded to {} ({unit})", ns_text(want_high.round() as u64), ns_text(ns(high)))); }
        if ns(start) != start_ns && start_ns != 0 { notes.push(format!("the start {} is rounded to {} ({unit}; the earliest is one cycle)", ns_text(start_ns), ns_text(ns(start)))); }
        if let (Some(s), Some(raw)) = (stop, stop_ns) { if ns(s) != raw { notes.push(format!("the stop {} is rounded to {} ({unit})", ns_text(raw), ns_text(ns(s)))); } }
        let g = Gen { bit: b.bit.clone(), start_ns: ns(start), stop_ns: stop.map(ns), period_ns: ns(per), high_ns: ns(high) };
        self.gens.retain(|x| x.bit != g.bit);
        self.gens.push(g.clone());
        Ok((g, notes))
    }
    /// Remove the generator on port bit `bit` (none: nothing happens).
    pub fn remove_gen(&mut self, bit: &str) { self.gens.retain(|g| g.bit != bit); }
    /// The generator on port bit `bit`.
    pub fn gen_of(&self, bit: &str) -> Option<&Gen> { self.gens.iter().find(|g| g.bit == bit) }
    /// The level of input `bit` at `t_ns` with its generator: the generator's level inside its span, else the timeline's.
    pub fn level_with_gen(&self, m: &BoardMap, bit: &str, t_ns: u64, initial: bool) -> bool {
        self.gen_of(bit).and_then(|g| g.level_at(t_ns, cycle_ns(m))).unwrap_or_else(|| self.level_at(bit, t_ns, initial))
    }
    /// An XADC input (`ch` 0..15 a VAUX channel, `xprims::XADC_DIE` the die temperature) from `t_ns` on (an entry of the same input at the same
    /// time is replaced). A DC value is clamped to the control's range.
    pub fn set_xadc(&mut self, t_ns: u64, ch: u8, w: Wave) {
        let mut w = w;
        if w.shape == WaveShape::Dc {
            w.off = if ch == crate::xprims::XADC_DIE { w.off.clamp(XADC_DIE_MIN_C, XADC_DIE_MAX_C) } else { w.off.clamp(XADC_V_MIN, XADC_V_MAX) };
        }
        self.xadc.retain(|e| !(e.0 == t_ns && e.1 == ch));
        self.xadc.push((t_ns, ch, w));
        self.xadc.sort_by_key(|e| e.0);
    }
    /// The wave of an XADC input at `t_ns` (0 V, or 25 degrees C for the die, before any setting).
    pub fn xadc_at(&self, ch: u8, t_ns: u64) -> Wave {
        self.xadc.iter().filter(|e| e.1 == ch && e.0 <= t_ns).last().map_or_else(|| Wave::dc(if ch == crate::xprims::XADC_DIE { XADC_DIE_DEFAULT_C } else { 0.0 }), |e| e.2)
    }
    /// The microSD card, made the default one if the timeline has none yet.
    pub fn sd_card(&mut self) -> &mut SdCard { self.sd.get_or_insert_with(SdCard::default) }
    /// The card put in (`true`) or taken out from `t_ns` on (an entry at the same time is replaced).
    pub fn sd_insert(&mut self, t_ns: u64, on: bool) {
        let c = self.sd_card();
        c.inserted.retain(|e| e.0 != t_ns);
        c.inserted.push((t_ns, on));
        c.inserted.sort_by_key(|e| e.0);
    }
    /// Whether a card is in the slot at `t_ns` (never with the source "none").
    pub fn sd_inserted_at(&self, t_ns: u64) -> bool {
        match &self.sd {
            None => true,
            Some(c) => c.src != Some(SdSrc::None) && c.inserted.iter().filter(|e| e.0 <= t_ns).last().map_or(true, |e| e.1),
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------- microSD (report 65)
/// `--sd` and the hook `sd=`: a folder, an image file, `blank:<n>MiB` or `blank:<n>GiB` (1 MiB to 2047 MiB) or `none`; a relative path is
/// taken from `base`.
pub fn parse_sd(s: &str, base: &Path) -> Result<SdSrc, String> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") { return Ok(SdSrc::None); }
    if let Some(n) = s.strip_prefix("blank:") {
        let n = n.trim();
        let (num, mul) = if let Some(x) = n.strip_suffix("GiB") { (x, 1024u64) } else if let Some(x) = n.strip_suffix("MiB") { (x, 1) } else { return Err(format!("`{s}`: a blank card is blank:<n>MiB or blank:<n>GiB")) };
        let mib = num.trim().parse::<u64>().map_err(|_| format!("`{s}`: {num} is not a whole number"))? * mul;
        if !(1..=2047).contains(&mib) { return Err(format!("`{s}`: a blank card has 1 MiB to 2047 MiB")); }
        return Ok(SdSrc::Blank(mib * 1024 * 1024));
    }
    if s.is_empty() { return Err("the card's source is empty (a folder, an image file, blank:<n>MiB or none)".into()); }
    let p = Path::new(s);
    let p = if p.is_absolute() { p.to_path_buf() } else { base.join(p) };
    if p.fs_is_dir() { Ok(SdSrc::Folder(p)) } else if p.fs_is_file() { Ok(SdSrc::Image(p)) } else { Err(format!("{} is neither a folder nor a file", p.display())) }
}

/// The card's source in the words of `--sd` (paths as they are).
pub fn sd_text(src: &SdSrc) -> String {
    match src {
        SdSrc::Folder(p) | SdSrc::Image(p) => p.display().to_string(),
        SdSrc::Blank(n) => if n % (1 << 30) == 0 { format!("blank:{}GiB", n >> 30) } else { format!("blank:{}MiB", n >> 20) },
        SdSrc::None => "none".into(),
    }
}

/// The card of a run, resolved: the image the model reads (none: blank), its 512-byte blocks, SDHC, whether a card is in the slot at all,
/// and the card in words ("folder sdcard/ (found in the project): FAT16 image of 32 MiB").
#[derive(Clone, Debug, PartialEq)]
pub struct SdResolved { pub image: Option<std::path::PathBuf>, pub blocks: u64, pub hc: bool, pub present: bool, pub text: String, pub notes: Vec<String> }
impl SdResolved {
    /// The model's run-time values (report 65 section 3.2).
    pub fn plusargs(&self) -> Vec<String> {
        let mut v = vec![];
        if let Some(i) = &self.image { v.push(format!("+similera_sd_src={}", crate::exec::fwd(i))); }
        v.push(format!("+similera_sd_blocks={}", self.blocks));
        v.push(format!("+similera_sd_hc={}", self.hc as u8));
        v
    }
}

/// The card of a run in project `dir` (build folder `build`, where a folder's image is made): checks the source and the size.
pub fn sd_resolve(dir: &Path, build: &Path, card: Option<&SdCard>) -> Result<SdResolved, String> {
    let hc = card.map_or(true, |c| c.hc);
    let kind = if hc { "SDHC" } else { "SDSC" };
    let (src, how) = match card.and_then(|c| c.src.clone()) {
        Some(s) => (s, ""),
        None if dir.join(SD_DIR).fs_is_dir() => (SdSrc::Folder(dir.join(SD_DIR)), " (found in the project)"),
        None => (SdSrc::Blank(SD_DEFAULT_BLANK), " (the project has no sdcard/ folder)"),
    };
    let rel = |p: &Path| p.strip_prefix(dir).map(|r| format!("{}/", r.display())).unwrap_or_else(|_| p.display().to_string());
    let mib = |b: u64| if b % (1 << 20) == 0 { format!("{} MiB", b >> 20) } else { format!("{} bytes", crate::simnet::grp(b)) };
    let mut r = match &src {
        SdSrc::None => SdResolved { image: None, blocks: SD_DEFAULT_BLANK / 512, hc, present: false, text: "no card in the slot".into(), notes: vec![] },
        SdSrc::Blank(n) => SdResolved { image: None, blocks: n / 512, hc, present: true, text: format!("blank card of {}{how}", mib(*n)), notes: vec![] },
        SdSrc::Folder(p) => {
            crate::fsx::create_dir_all(build).map_err(|e| format!("cannot create {}: {e}", build.display()))?;
            let img = fat::folder_image(p, &build.join(SD_BASE))?;
            SdResolved { image: Some(img.path.clone()), blocks: img.bytes / 512, hc, present: true, text: format!("folder {}{how}: FAT16 image of {}{}", rel(p), mib(img.bytes), if img.rebuilt { "" } else { ", unchanged" }), notes: img.notes }
        }
        SdSrc::Image(p) => {
            if !crate::ascii_path::is_ascii_path(p) { return Err(format!("the card image {} has a path with letters other than ASCII, which the simulators cannot open; copy it to a folder whose path has only ASCII letters", p.display())); }
            let n = crate::fsx::metadata(p).map_err(|e| format!("cannot read the card image {}: {e}", p.display()))?.len();
            if n < 512 || n % 512 != 0 { return Err(format!("the card image {} has {} bytes; an image is a whole number of 512-byte blocks", p.display(), crate::simnet::grp(n))); }
            if n >= SD_MAX_IMAGE { return Err(format!("the card image {} has {} bytes; images must be smaller than 2 GiB (the simulators' file offsets are 32-bit)", p.display(), crate::simnet::grp(n))); }
            SdResolved { image: Some(p.clone()), blocks: n / 512, hc, present: true, text: format!("image {}", rel(p)), notes: vec![] }
        }
    };
    if r.present && hc && r.blocks < 1024 { return Err(format!("an SDHC card states its size in steps of 512 KiB; this card has {} bytes (choose SDSC for a smaller image)", crate::simnet::grp(r.blocks * 512))); }
    if r.present && !hc && r.blocks < 4 { return Err("an SDSC card needs at least 2 KiB".into()); }
    if r.present { r.text = format!("{kind}, {}", r.text); }
    Ok(r)
}

/// Save card image: the source of the last run's card (`SD_INFO`) with the journal's blocks over it (in a live run: up to the last flushed
/// block), into `out`. Returns the number of journal blocks applied.
pub fn sd_save(build: &Path, out: &Path) -> Result<usize, String> {
    use std::io::{Seek, SeekFrom, Write};
    let info = crate::fsx::read_to_string(build.join(SD_INFO)).map_err(|_| "no simulation run has used the microSD card yet".to_string())?;
    let get = |k: &str| info.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(|v| v.trim().to_string());
    let blocks: u64 = get("blocks").and_then(|v| v.parse().ok()).ok_or("the card's description in the build folder is damaged")?;
    let image = get("image").filter(|v| !v.is_empty());
    if let Some(i) = &image {
        if Path::new(i) == out { return Err("Save card image cannot write over the card's source".into()); }
        crate::fsx::copy(i, out).map_err(|e| format!("cannot copy {i} to {}: {e}", out.display()))?;
    }
    let mut f = crate::fsx::OpenOptions::new().write(true).create(true).truncate(image.is_none()).open(out).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    f.set_len(blocks * 512).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    let jnl = crate::fsx::read(build.join(SD_JNL)).unwrap_or_default();
    let mut n = 0;
    for ch in jnl.chunks_exact(516) {
        let b = u32::from_be_bytes([ch[0], ch[1], ch[2], ch[3]]) as u64;
        if b >= blocks { continue; }
        f.seek(SeekFrom::Start(b * 512)).and_then(|_| f.write_all(&ch[4..])).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
        n += 1;
    }
    f.flush().map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(n)
}

/// `--sd-type` and the hook `sdtype=`: SDHC (`true`) or SDSC.
pub fn parse_sd_type(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() { "sdhc" | "hc" => Some(true), "sdsc" | "sc" => Some(false), _ => None }
}

/// Why a card setting cannot apply: "the design has no port on the microSD card's lines (SD_SCK, SD_CMD, SD_DAT[0], SD_DAT[3])", with the
/// pack's names of the required lines.
pub fn sd_unbound_text(b: &BoardPack) -> String {
    let names: Vec<String> = b.parts.iter().find(|d| d.model == "sd-spi").map_or(vec![], |d| ["sck", "cmd", "dat0", "cs"].iter().filter_map(|r| d.roles.get(*r).and_then(|x| x.list().first().map(|s| s.to_string())))
        .map(|id| b.by_id(&id).map_or(id.to_uppercase(), |r| if r.port.is_empty() { r.id.to_uppercase() } else { r.port.clone() })).collect());
    if names.is_empty() { "the board has no microSD slot (a `sd-spi` part)".into() } else { format!("the design has no port on the microSD card's lines ({})", names.join(", ")) }
}

/// An XADC setting of `--xadc`, `--die-temp` and the hooks `xadc=`, `dietemp=` (report 66 section 3.5): the input (`vaux<n>`, or `die`) and
/// `<wave>@<time>`. Err when the design has no XADC, or the channel no pair on this board.
pub fn parse_xadc(m: &BoardMap, input: &str, wave_at: &str) -> Result<(u8, Wave, u64), String> {
    if !parts::has(m, "xadc") { return Err(if m.parts.iter().any(|d| d.model == "xadc") { "the design has no XADC instance".into() } else { "the board pack has no XADC part".into() }); }
    let ch = if input.trim().eq_ignore_ascii_case("die") { crate::xprims::XADC_DIE } else {
        let c = input.trim().to_ascii_lowercase().strip_prefix("vaux").and_then(|n| n.parse::<u8>().ok()).filter(|c| *c < 16).ok_or(format!("`{input}` is not an XADC input (vaux0 .. vaux15)"))?;
        if !parts::xadc_pairs(m).iter().any(|p| p.0 == c) {
            let have: Vec<String> = parts::xadc_pairs(m).iter().map(|p| format!("vaux{} ({})", p.0, p.1)).collect();
            return Err(format!("VAUX{c} has no pair on this board (the board's: {})", have.join(", ")));
        }
        c
    };
    let (w, t) = wave_at.rsplit_once('@').ok_or("expected <wave>@<time>")?;
    Ok((ch, Wave::parse(w.trim())?, parse_time(t.trim())?))
}

/// The lines of a card log (`SD_LOG`) up to `t_ns` (all: `u64::MAX`), as they are.
pub fn sd_log_until(text: &str, t_ns: u64) -> Vec<String> {
    text.lines().filter(|l| l.split('\t').next().and_then(|t| t.parse::<u64>().ok()).map_or(true, |ps| ps <= t_ns.saturating_mul(1000))).map(String::from).collect()
}

/// The board clock's period (ns; 10 ns when the pack gives no frequency).
pub fn cycle_ns(m: &BoardMap) -> f64 { 1000.0 / if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 } }

/// The input bits a clock generator can drive (report 63 section 3.4): inputs of the design on a Pmod pin, not the clock, not a line a
/// part's model or the PC drives; none when the design has no port on the board clock (the generator counts it).
pub fn gen_bits(m: &BoardMap) -> Vec<&MapBit> {
    if m.clock.is_none() { return vec![]; }
    m.inputs().filter(|b| parts::pmod_pin(m, &b.res).is_some() && m.clock.as_deref() != Some(b.bit.as_str()) && !model_driven(m, &b.res) && parts::driver_of(m, &b.res).is_none() && !parts::analog(m, &b.res)).collect()
}
/// The ports with a bit a generator can drive: in the testbench they are wires, driven from the generator or from their level register
/// `similera_lvl_<port>` (which the timeline sets).
pub fn gen_ports(m: &BoardMap) -> Vec<String> {
    let mut v: Vec<String> = gen_bits(m).iter().map(|b| b.port.clone()).collect();
    v.dedup();
    v
}
/// Why a generator cannot go on `res`, in words.
fn gen_refusal(m: &BoardMap, res: &str) -> String {
    let pin = parts::pmod_pin(m, res).map(|p| p.0);
    let name = pin.clone().unwrap_or_else(|| res.to_string());
    match m.by_res(res) {
        _ if pin.is_none() => format!("`{res}` is not a Pmod pin; a clock generator goes on a Pmod input"),
        None => format!("{name}: no port of {} is on it", m.top),
        Some(_) if m.clock.is_none() => format!("{name}: the design has no port on the board's clock, which the generator counts"),
        Some(b) if b.inout => format!("{name} ({}): an inout of the design; it is shown, not set", b.bit),
        Some(b) if !b.input => format!("{name} ({}): an output of the design; it is shown, not set", b.bit),
        Some(b) if parts::analog(m, res) => format!("{name} ({}): an analog input of the XADC; set its voltage in the XADC section", b.bit),
        Some(b) => match parts::driver_of(m, res) { Some(p) => format!("{name}: set by {p}"), None => format!("{name} ({}): the testbench drives it", b.bit) },
    }
}
/// Whether the constraints file gives `PULLUP true` to port bit `bit` (by the bit or by its whole port).
pub fn pulled_up(m: &BoardMap, bit: &str) -> bool { m.pullups.contains(bit) || m.pullups.contains(bit.split('[').next().unwrap_or(bit)) }

/// The text of `--gen` and the hook `gen=`: `<res>=<period>[,<duty>%]@<start>[-<stop>]`, the period as a time or a frequency (`1us`, `25MHz`).
/// Returns (resource, period ns, duty %, start ns, stop ns).
pub fn parse_gen(s: &str) -> Result<(String, f64, f64, u64, Option<u64>), String> {
    let bad = || format!("--gen {s}: expected <res>=<period>[,<duty>%][@<start>[-<stop>]] (e.g. jb2=1us,50%@10us-110us or jb2=25MHz)");
    let (res, rest) = s.split_once('=').ok_or_else(bad)?;
    let (pd, when) = match rest.split_once('@') { Some((a, b)) => (a, Some(b)), None => (rest, None) };
    let (per, duty) = match pd.split_once(',') { Some((p, d)) => (p, d.trim().trim_end_matches('%').trim().parse::<f64>().map_err(|_| bad())?), None => (pd, 50.0) };
    let per = per.trim();
    let lower = per.to_ascii_lowercase();
    let period_ns = if let Some(f) = lower.strip_suffix("hz") {
        let (num, k) = if let Some(n) = f.strip_suffix('m') { (n, 1e6) } else if let Some(n) = f.strip_suffix('k') { (n, 1e3) } else if let Some(n) = f.strip_suffix('g') { (n, 1e9) } else { (f, 1.0) };
        let hz = num.trim().parse::<f64>().map_err(|_| bad())? * k;
        if hz <= 0.0 { return Err(bad()); }
        1e9 / hz
    } else {
        let (num, mul) = if let Some(n) = per.strip_suffix("ms") { (n, 1e6) } else if let Some(n) = per.strip_suffix("us") { (n, 1e3) } else if let Some(n) = per.strip_suffix("ns") { (n, 1.0) } else if let Some(n) = per.strip_suffix('s') { (n, 1e9) } else { (per, 1.0) };
        num.trim().parse::<f64>().map_err(|_| bad())? * mul
    };
    let (start, stop) = match when { None => (0, None), Some(w) => match w.split_once('-') { Some((a, b)) => (parse_time(a)?, Some(parse_time(b)?)), None => (parse_time(w)?, None) } };
    Ok((res.trim().to_string(), period_ns, duty, start, stop))
}

/// Range of the ambient temperature setting (degrees C).
pub const TEMP_MIN_C: f64 = -40.0;
pub const TEMP_MAX_C: f64 = 125.0;

/// What the accelerometer measures on a board at rest with the given tilt (degrees), in g along the board's x (to the right), y (to the far edge)
/// and z (out of the top face): 1 g opposite to gravity, turned into the board's frame. Flat: (0, 0, 1). Roll > 0 (right edge down) gives x < 0,
/// pitch > 0 (far edge down) gives y < 0. How the chip's own axes sit on the real board: not checked (report Q2).
pub fn accel_g(roll_deg: f64, pitch_deg: f64) -> [f64; 3] {
    let (r, p) = (roll_deg.to_radians(), pitch_deg.to_radians());
    [-p.cos() * r.sin(), -p.sin(), p.cos() * r.cos()]
}

// ------------------------------------------------------------------------------------------------------------------------- on-board parts
// The parts the board simulation models (temperature sensor, accelerometer, microphone, audio output, VGA connector, USB-UART, arrow keys)
// are declared by the board pack and bound in `parts` (report 61).

/// The port bits on the VGA connector: the sync lines and the twelve colour bits (R3..R0, G3..G0, B3..B0; `None` where no port bit is).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vga { pub hs: String, pub vs: String, pub rgb: [Option<String>; 12] }

// ------------------------------------------------------------------------------------------------------------------------- VGA monitor
/// One VGA mode the monitor model recognises: visible size, total pixels per line, sync + back porch (pixels), total lines, vertical sync +
/// back porch (lines), pixel clock (MHz). Timings documented by Project F, "Video Timings: VGA, SVGA, 720p, 1080p"
/// (https://projectf.io/posts/video-timings-vga-720p-1080p/, read 2026-12-07) [D]; the line frequency is computed from them [I].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VgaMode { pub name: &'static str, pub w: u32, pub h: u32, pub ht: u32, pub hsb: u32, pub vt: u32, pub vsb: u32, pub mhz: f64 }
impl VgaMode {
    /// Line frequency (kHz) and frame rate (Hz).
    pub fn khz(&self) -> f64 { self.mhz * 1000.0 / self.ht as f64 }
    pub fn hz(&self) -> f64 { self.mhz * 1e6 / (self.ht as f64 * self.vt as f64) }
}
pub const VGA_MODES: [VgaMode; 8] = [
    VgaMode { name: "640x480 at 60 Hz", w: 640, h: 480, ht: 800, hsb: 96 + 48, vt: 525, vsb: 2 + 33, mhz: 25.175 },
    VgaMode { name: "800x600 at 60 Hz", w: 800, h: 600, ht: 1056, hsb: 128 + 88, vt: 628, vsb: 4 + 23, mhz: 40.0 },
    VgaMode { name: "1024x768 at 60 Hz", w: 1024, h: 768, ht: 1344, hsb: 136 + 160, vt: 806, vsb: 6 + 29, mhz: 65.0 },
    VgaMode { name: "1280x720 at 60 Hz", w: 1280, h: 720, ht: 1650, hsb: 40 + 220, vt: 750, vsb: 5 + 20, mhz: 74.25 },
    VgaMode { name: "1920x1080 at 60 Hz", w: 1920, h: 1080, ht: 2200, hsb: 44 + 148, vt: 1125, vsb: 5 + 36, mhz: 148.5 },
    VgaMode { name: "1920x1080 at 30 Hz", w: 1920, h: 1080, ht: 2200, hsb: 44 + 148, vt: 1125, vsb: 5 + 36, mhz: 74.25 },
    // SIMILERA's own simulation mode (not a monitor's): a pixel every clock of a 100 MHz clock, short blanking (front porch 8, sync 16, back
    // porch 16 pixels; 2, 2, 6 lines), so a frame is 90 000 clocks; a design shows it only in simulation (see `vga-paddle320`).
    VgaMode { name: "320x240 simulation mode", w: 320, h: 240, ht: 360, hsb: 16 + 16, vt: 250, vsb: 2 + 6, mhz: 100.0 },
    // the same at 640x480 (report 69, the lab station): the same porches and sync, 680 x 490 = 333 200 clocks a frame (line 147 kHz)
    VgaMode { name: "640x480 simulation mode", w: 640, h: 480, ht: 680, hsb: 16 + 16, vt: 490, vsb: 2 + 6, mhz: 100.0 },
];
/// The index of the 320x240 simulation mode in `VGA_MODES`.
pub const VGA_SIM_MODE: usize = 6;
/// The index of the 640x480 simulation mode in `VGA_MODES`.
pub const VGA_SIM_MODE_640: usize = 7;
/// The macro the board simulator defines when it compiles a design (Icarus and Verilator), so a design can choose a simulation-only setting
/// such as the 320x240 simulation mode: `` `ifdef SIMILERA_BOARD_SIM ``.
pub const SIM_DEFINE: &str = "SIMILERA_BOARD_SIM";
/// A mode is recognised when the line frequency is within this share of the table's (a 25 MHz pixel clock from 100 MHz / 4 is 0.7 % off
/// 640x480's 25.175 MHz) and, from the second frame on, the lines per frame are the table's.
pub const VGA_TOL: f64 = 0.03;
/// Folder of the captured frames in the build folder, and its index file.
pub const VGA_DIR: &str = "board_vga";
pub const VGA_INDEX: &str = "index.txt";

/// What the monitor model wrote: a whole frame (number, simulated time at its last pixel, index into `VGA_MODES`), or sync timing it does not
/// know (time, lines per frame, line frequency in Hz).
#[derive(Clone, Debug, PartialEq)]
pub enum VgaEvent { Frame { n: u64, t_ns: u64, mode: usize }, Unknown { t_ns: u64, lines: u32, hz: u32 } }

/// The events of index lines (whole lines only; a line the model has not finished is left for the next read).
pub fn vga_index(text: &str) -> Vec<VgaEvent> {
    text.lines().filter_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok());
        match f.first().copied() {
            Some("frame") => Some(VgaEvent::Frame { n: n(1)?, t_ns: n(2)?, mode: n(3).filter(|m| (*m as usize) < VGA_MODES.len())? as usize }),
            Some("unknown") => Some(VgaEvent::Unknown { t_ns: n(1)?, lines: n(2)? as u32, hz: n(3)? as u32 }),
            _ => None,
        }
    }).collect()
}

/// File of frame `n` in the folder of the captured frames.
pub fn vga_file(dir: &Path, n: u64) -> std::path::PathBuf { dir.join(format!("f{n}.txt")) }

/// A captured frame as RGB bytes (`w` x `h` x 3; each 4-bit level times 17), and the number of pixels that were X or Z (drawn black).
pub fn vga_frame(text: &str, w: u32, h: u32) -> (Vec<u8>, usize) {
    let (w, h) = (w as usize, h as usize);
    let mut px = vec![0u8; w * h * 3];
    let mut bad = 0;
    for (y, line) in text.lines().take(h).enumerate() {
        let b = line.as_bytes();
        for x in 0..w.min(b.len() / 3) {
            for c in 0..3 {
                let v = match b[x * 3 + c] { d @ b'0'..=b'9' => d - b'0', d @ b'a'..=b'f' => d - b'a' + 10, d @ b'A'..=b'F' => d - b'A' + 10, _ => { bad += 1; 0 } };
                px[(y * w + x) * 3 + c] = v * 17;
            }
        }
    }
    (px, bad / 3)
}

/// Lines a part's model drives (never the timeline): on the Nexys A7 the temperature sensor's SDA, the accelerometer's MISO and the microphone's data.
pub fn model_driven(m: &BoardMap, res: &str) -> bool { parts::claims(m, res).any(|(_, _, r)| matches!(r.drive, parts::Drive::Part | parts::Drive::Both)) }

/// Temperature in the sensor model's unit (1/128 degree C, 16-bit two's complement).
fn t16(c: f64) -> i64 { (c * 128.0).round().clamp(-32768.0, 32767.0) as i64 }
/// Acceleration in the model's unit (mg).
fn mg(g: f64) -> i64 { (g * 1000.0).round() as i64 }

/// The microphone's WAV samples of a run (report 71 section 3.3): the file of `Mic::Wav` read (a relative path against the project folder
/// `dir`), cut to the run's length (a live run keeps the whole file, which the model loops) and in Verilator to `MIC_MAXN`, with notes for
/// the log: (rate, samples, notes). `None`: the sound is not a file.
fn mic_wav(dir: &Path, spec: &SimSpec) -> Result<Option<(u32, Vec<i16>, Vec<String>)>, String> {
    let Mic::Wav { path } = &spec.timeline.mic else { return Ok(None) };
    let p = Path::new(path);
    let w = wav::read(&if p.is_relative() { dir.join(p) } else { p.to_path_buf() })?;
    let (rate, mut s, mut notes) = (w.info.rate, w.samples, w.notes);
    if spec.live.is_none() { s.truncate((spec.run_ns as f64 * rate as f64 / 1e9).ceil() as usize + 1); }
    if spec.engine == Engine::Verilator && s.len() > MIC_MAXN {
        s.truncate(MIC_MAXN);
        notes.push(format!("the WAV file is cut to its first {MIC_MAXN} samples ({:.1} s), the Verilator program's limit", MIC_MAXN as f64 / rate as f64));
    }
    Ok(Some((rate, s, notes)))
}
/// The file the microphone's model writes its samples to when `SimSpec::mic_trace` is set, in the build folder: the generator's as `idx x`
/// lines and `seg n t_ns` when it takes a new segment; a WAV file's as `w idx x`.
pub const MIC_TRACE: &str = "board_mic_trace.txt";

/// The models, time tables and pull-ups of the bound parts in the testbench: (declarations after the instance, model modules, notes, port
/// names the models drive and so must be wires).
fn periph_tb(m: &BoardMap, spec: &SimSpec) -> (String, String, Vec<String>, Vec<String>) {
    // Verilator: the values at time 0 and the changes come from the stimulus or control file at run time (the program does not depend on them)
    let vlt = spec.engine == Engine::Verilator;
    let none = Timeline::default();
    let cx = parts::TbCx { m, spec, tl: if vlt { &none } else { &spec.timeline }, vlt };
    let mut o = parts::TbOut::default();
    for b in parts::bound(m) { b.kind.model.tb(&b, &cx, &mut o); }
    for d in parts::unknown(m) { o.notes.push(format!("the board's part `{}` uses the model `{}`, which this SIMILERA does not know; it is not simulated", d.id, d.model)); }
    (o.inst, o.mods, o.notes, o.wires.iter().map(|w| w.split('[').next().unwrap_or(w).to_string()).collect())
}

/// A model file without its first line (the copyright line of the source file; the generated testbench names SIMILERA in its own header).
const fn model_body(file: &'static str) -> &'static str {
    let b = file.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i] != b'\n' { i += 1; }
    file.split_at(i).1
}

/// Own behavioural models of the board's parts for the generated testbench (Verilog-2005; written for SIMILERA, see the models' comments for
/// what they follow and what is not modelled), in `boardsim/models/` (report 61).
const MODEL_TMP: &str = model_body(include_str!("boardsim/models/adt7420.v"));

const MODEL_ACL: &str = model_body(include_str!("boardsim/models/adxl362.v"));

const MODEL_MIC: &str = model_body(include_str!("boardsim/models/pdm_mic.v"));

/// Largest number of microphone samples a Verilator run reads (its memory is fixed when compiled): 43 s at 48 000 per second.
pub const MIC_MAXN: usize = 1 << 21;

const MODEL_MIC_RT: &str = model_body(include_str!("boardsim/models/pdm_mic_rt.v"));

const MODEL_VGA: &str = model_body(include_str!("boardsim/models/vga.v"));
/// The PS/2 keyboard of the board's USB HID host (report 62; `parts::Ps2Hid`).
const MODEL_PS2: &str = model_body(include_str!("boardsim/models/ps2_hid.v"));
/// The clock generator on a Pmod input (report 63; `parts::PmodPins`).
const MODEL_GEN: &str = model_body(include_str!("boardsim/models/gen.v"));
/// The microSD card in SPI mode (report 65; `parts::SdSpi`).
const MODEL_SD: &str = model_body(include_str!("boardsim/models/sd_spi.v"));

/// The sound on the audio output of a run (the `pwm-audio` part): the PWM line's level averaged over windows of 1/`rate` s (the board's low-pass
/// filter after the PWM pin [I]), from 0..1 to -1..1 with the mean removed. A released (Z) line reads high through the testbench's pull-up. With
/// the shutdown line (`sd`) connected and low the amplifier is off and the sound is 0 (high = on, as in Digilent's audio demo). `None` when the
/// part is not bound.
pub fn pwm_audio(r: &Replay, rate: u32) -> Option<Vec<f32>> {
    let part = parts::first(&r.map, "pwm-audio")?;
    let a = r.map.by_bit(part.bit("pwm")?)?.clone();
    let sd = part.bit("sd").and_then(|b| r.map.by_bit(b)).cloned();
    let n = (r.end_ns as f64 * rate as f64 / 1e9).floor() as usize;
    let step = 1e9 / rate as f64;
    let mut v: Vec<f32> = (0..n).map(|k| {
        let (t0, t1) = ((k as f64 * step) as u64, ((k + 1) as f64 * step) as u64);
        if sd.as_ref().map_or(false, |s| r.bit_at(s, (t0 + t1) / 2) != crate::value4::Bit4::H) { return f32::NAN; }
        (2.0 * r.both_fraction(&a, true, &a, true, t0, t1) - 1.0) as f32
    }).collect();
    let on: Vec<f32> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    let mean = if on.is_empty() { 0.0 } else { on.iter().sum::<f32>() / on.len() as f32 };
    for x in v.iter_mut() { *x = if x.is_nan() { 0.0 } else { *x - mean }; }
    Some(v)
}

/// The main frequency of a sound (Hz), from its zero crossings with hysteresis; `None` for silence or fewer than two crossings.
pub fn tone_hz(s: &[f32], rate: u32) -> Option<f64> {
    let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if peak < 1e-3 { return None; }
    let h = peak * 0.2;
    let (mut state, mut ups) = (0i8, vec![]);
    for (i, x) in s.iter().enumerate() {
        if *x > h && state <= 0 { if state < 0 { ups.push(i); } state = 1; } else if *x < -h { state = -1; }
    }
    if ups.len() < 2 { return None; }
    Some((ups.len() - 1) as f64 * rate as f64 / (ups[ups.len() - 1] - ups[0]) as f64)
}

// ------------------------------------------------------------------------------------------------------------------------- serial (U)
/// The USB-UART lines (the pack's `uart` part, report 61): the resource the PC sends on (`to_fpga`; `uart_txd_in` on the Nexys A7) and the
/// one the design sends on (`from_fpga`; `uart_rxd_out`), bound to the design or not.
pub fn uart_in(m: &BoardMap) -> Option<String> { parts::role_res(m, "uart", "to_fpga") }
pub fn uart_out(m: &BoardMap) -> Option<String> { parts::role_res(m, "uart", "from_fpga") }
/// Default baud rate of the serial pane (8 data bits, no parity, 1 stop bit).
pub const DEFAULT_BAUD: u32 = 115_200;

/// Length of one bit (ns) at `baud`.
pub fn bit_ns(baud: u32) -> f64 { 1e9 / baud.max(1) as f64 }

/// One byte read from a serial line.
#[derive(Clone, Debug, PartialEq)]
pub struct SerialByte {
    /// the falling edge of the start bit, and the end of the stop bit (ns)
    pub t_ns: u64,
    pub end_ns: u64,
    pub byte: u8,
    /// false: the stop bit was not high, or a data bit was X or Z (a framing error; often a wrong baud rate)
    pub ok: bool,
}

/// 8N1 decoder on the level changes `tr` (time ns, level; consecutive levels differ) of a line that idles high: a start bit is a fall from
/// high that is still low half a bit later; data bits are sampled in their middle, least significant first; the stop bit is sampled in its
/// middle. A frame whose stop bit lies after `end_ns` is left out (cut off by the end of the run).
pub fn decode_8n1(tr: &[(u64, crate::value4::Bit4)], end_ns: u64, t_bit: f64) -> Vec<SerialByte> {
    use crate::value4::Bit4;
    let at = |t: f64| -> Bit4 { let t = t.round() as u64; let k = tr.partition_point(|c| c.0 <= t); if k == 0 { Bit4::X } else { tr[k - 1].1 } };
    let mut out = vec![];
    let mut k = 1;
    while k < tr.len() {
        if !(tr[k].1 == Bit4::L && tr[k - 1].1 == Bit4::H) { k += 1; continue; }
        let t0 = tr[k].0 as f64;
        let stop = t0 + 9.5 * t_bit;
        if stop > end_ns as f64 { break; }
        if at(t0 + 0.5 * t_bit) != Bit4::L { k += 1; continue; } // a glitch, not a start bit
        let (mut byte, mut ok) = (0u8, true);
        for i in 0..8 { match at(t0 + (1.5 + i as f64) * t_bit) { Bit4::H => byte |= 1 << i, Bit4::L => {} _ => ok = false } }
        if at(stop) != Bit4::H { ok = false; }
        out.push(SerialByte { t_ns: tr[k].0, end_ns: (t0 + 10.0 * t_bit).round() as u64, byte, ok });
        k = tr.partition_point(|c| (c.0 as f64) <= stop).max(k + 1);
    }
    out
}

/// Typed text to bytes: `\n`, `\r`, `\t`, `\\` and `\xNN` are escapes, everything else is sent as UTF-8.
pub fn unescape(s: &str) -> Vec<u8> {
    let (mut out, b) = (vec![], s.as_bytes());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'n' => { out.push(b'\n'); i += 2; continue; }
                b'r' => { out.push(b'\r'); i += 2; continue; }
                b't' => { out.push(b'\t'); i += 2; continue; }
                b'\\' => { out.push(b'\\'); i += 2; continue; }
                b'x' if i + 4 <= b.len() => {
                    if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 2..i + 4]).unwrap_or("zz"), 16) { out.push(v); i += 4; continue; }
                }
                _ => {}
            }
        }
        out.push(b[i]); i += 1;
    }
    out
}

/// Bytes as one line of text: printable ASCII as it is, `\n` `\r` `\t` `\\` and `\xNN` for the rest (the inverse of `unescape`).
pub fn escape(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &c in bytes {
        match c { b'\n' => s.push_str("\\n"), b'\r' => s.push_str("\\r"), b'\t' => s.push_str("\\t"), b'\\' => s.push_str("\\\\"), 0x20..=0x7e => s.push(c as char), _ => s.push_str(&format!("\\x{c:02x}")) }
    }
    s
}

/// Idle level of an input resource: high on a part's role that idles high (the UART input: mark; low for a frame is a start bit) and on an
/// active-low resource (`board.json` `active`: `cpu_resetn`), else 0. Board data, not the drawing (report 61 L3: a board without a drawing,
/// such as the Nexys A7-50T before 2026-12-08, held its design in reset).
/// A Pmod input whose port the constraints file gives `PULLUP true` starts high (report 63 section 3.3; on the board an unconnected pin floats).
pub fn idle_level(m: &BoardMap, res: &str) -> bool {
    parts::claims(m, res).any(|(_, _, r)| r.idle_high) || m.active_low.contains(res)
        || (parts::pmod_pin(m, res).is_some() && m.by_res(res).map_or(false, |b| pulled_up(m, &b.bit)))
}

// ------------------------------------------------------------------------------------------------------------------------- testbench
/// The simulator that runs the board testbench (author decision 2026-12-07: Verilator as an optional fast engine beside Icarus).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    #[default]
    Icarus,
    /// the same testbench, verilated with `--timing` (see `vlt`); the stimulus comes from a file, so a timeline edit needs no new compile
    Verilator,
}
impl Engine {
    pub fn name(self) -> &'static str { match self { Engine::Icarus => "Icarus Verilog", Engine::Verilator => "Verilator" } }
    pub fn key(self) -> &'static str { match self { Engine::Icarus => "icarus", Engine::Verilator => "verilator" } }
    pub fn from_key(s: &str) -> Engine { if s.eq_ignore_ascii_case("verilator") { Engine::Verilator } else { Engine::Icarus } }
}

/// What one run asks for.
#[derive(Clone, Debug, Default)]
pub struct SimSpec {
    pub run_ns: u64,
    /// the simulator (Icarus unless chosen)
    pub engine: Engine,
    /// Verilator only: the stimulus file the testbench reads (`run` writes it; empty: `board_stim.txt`)
    pub stim_file: String,
    /// Verilator only: the control file of live runs (`run` sets the build folder's `board_live.txt`)
    pub ctl_file: String,
    /// parameter overrides on the instance (`SLOW_BITS` -> `8`): "Simulation only: overrides the parameter in the generated testbench, not in
    /// your source"
    pub overrides: Vec<(String, String)>,
    pub timeline: Timeline,
    /// initial input levels by port bit; inputs not named start at their resource's idle level (`idle_level`), unmapped inputs at 0
    pub initial: BTreeMap<String, bool>,
    /// VCD file name written by the testbench (relative to the run folder)
    pub vcd: String,
    /// hex file of the microphone's samples read by its model (`run` writes it next to the testbench; empty: `board_mic.hex`)
    pub mic_file: String,
    /// the samples in `mic_file` and their rate (`run` sets them from the WAV file; 0: none)
    pub mic_n: usize,
    pub mic_rate: u32,
    /// the microphone's model writes the generator's samples to `MIC_TRACE` (the tests)
    pub mic_trace: bool,
    /// folder the VGA monitor model writes its frames to (`run` sets the build folder's `board_vga`; empty: `board_vga`)
    pub vga_dir: String,
    /// live mode: no end; the testbench reads the inputs, the temperature and the tilt from a control file while it runs
    pub live: Option<Live>,
    /// the build folder, with forward slashes (`run` sets it; empty: files next to the testbench): the microSD card's journal and log go there
    pub build: String,
    /// G-12: signals of the design a live run can force (paths below the design's instance: `cnt`, `u_core.state`, an input with no board pin);
    /// Icarus only. Whether each is forced, and to what, comes from `force_file` while the run goes (`force_line`).
    pub forces: Vec<String>,
    /// the force control file (`run` sets the build folder's `board_force.txt`)
    pub force_file: String,
}

/// G-12: the control file of the forced signals of a live run.
pub const FORCE_FILE: &str = "board_force.txt";
/// The most signals one live run can force.
pub const MAX_FORCES: usize = 16;

/// A force path: names separated by dots, each a plain Verilog identifier (no bit select, no escaped names).
pub fn force_path_ok(path: &str) -> Result<(), String> {
    if path.split('.').all(ident_ok) { Ok(()) }
    else { Err(format!("`{path}` is not a signal name: use the name in the design, with dots for a signal inside an instance (`cnt`, `u_core.state`); bit selects cannot be forced, force the whole signal")) }
}

/// A force value: decimal (`12`), hexadecimal (`0x1F`, `'hFF`, `8'hFF`), binary (`0b101`, `4'b0101`) or octal (`'o17`); `_` may separate digits.
pub fn parse_force_value(s: &str) -> Result<u64, String> {
    let t: String = s.trim().chars().filter(|c| *c != '_').collect();
    let low = t.to_ascii_lowercase();
    let (radix, digits) = if let Some(i) = low.find('\'') {
        let rest = low[i + 1..].trim_start_matches('s');
        match rest.chars().next() { Some('h') => (16, &rest[1..]), Some('b') => (2, &rest[1..]), Some('o') => (8, &rest[1..]), Some('d') => (10, &rest[1..]), _ => (10, rest) }
    } else if let Some(h) = low.strip_prefix("0x") { (16, h) } else if let Some(b) = low.strip_prefix("0b") { (2, b) } else { (10, low.as_str()) };
    if digits.is_empty() { return Err(format!("`{}` is not a value: write a number such as 5, 0x1F, 8'hFF or 4'b0101", s.trim())); }
    u64::from_str_radix(digits, radix).map_err(|_| format!("`{}` is not a value of at most 64 bits: write a number such as 5, 0x1F, 8'hFF or 4'b0101", s.trim()))
}

/// The force control line: `seq on1 value1 on2 value2 ... seq` (values in hexadecimal; the repeated sequence number shows a line read whole).
pub fn force_line(seq: u64, vals: &[(bool, u64)]) -> String {
    let v: Vec<String> = vals.iter().map(|(on, x)| format!("{} {:x}", *on as u8, x)).collect();
    if v.is_empty() { format!("{seq} {seq}\n") } else { format!("{seq} {} {seq}\n", v.join(" ")) }
}

/// The signals a design offers to force, from the netlist of the last Check Design (`lint::NETLIST` in the build folder; flattened, so a
/// signal inside an instance is `u_core.state`): (path, width), sorted. Empty when there is none (the force row then takes typed names).
pub fn force_candidates(build: &Path, top: &str) -> Vec<(String, u32)> {
    let Ok(text) = crate::fsx::read_to_string(build.join(crate::lint::NETLIST)) else { return vec![] };
    let Ok(j) = serde_json::from_str::<serde_json::Value>(&text) else { return vec![] };
    let Some(nets) = j.get("modules").and_then(|m| m.get(top)).and_then(|m| m.get("netnames")).and_then(|n| n.as_object()) else { return vec![] };
    let mut v: Vec<(String, u32)> = nets.iter()
        .filter(|(k, n)| force_path_ok(k).is_ok() && n.get("hide_name").and_then(|h| h.as_u64()) != Some(1))
        .map(|(k, n)| (k.clone(), n.get("bits").and_then(|b| b.as_array()).map_or(1, |b| b.len() as u32))).collect();
    v.sort();
    v
}

/// The force loop of a live run (Icarus): every poll it reads `file`; a new line forces each signal whose flag is 1 to its value (a force
/// follows later values while it holds) and releases each whose flag is 0. A released register keeps the forced value until the design next
/// assigns it; a released wire takes its driver's value at once (Verilog `release`).
fn force_block(forces: &[String], delay: &str, file: &str) -> String {
    let n = forces.len();
    let mut o = format!("  // G-12: forced signals, read every poll from {file} (Icarus force/release)\n");
    o.push_str("  integer similera_ffd, similera_fn, similera_fseq, similera_fseq2, similera_flast = -1;\n");
    for i in 0..n { o.push_str(&format!("  integer similera_fe{i}; reg [63:0] similera_ft{i}, similera_fv{i}; reg similera_fon{i} = 1'b0;\n")); }
    o.push_str(&format!("  initial forever begin\n    {delay};\n    similera_ffd = $fopen(\"{file}\", \"r\");\n    if (similera_ffd != 0) begin\n"));
    let fmt = std::iter::once("%d").chain((0..n).flat_map(|_| ["%d", "%h"])).chain(std::iter::once("%d")).collect::<Vec<_>>().join(" ");
    let args: Vec<String> = std::iter::once("similera_fseq".to_string()).chain((0..n).flat_map(|i| [format!("similera_fe{i}"), format!("similera_ft{i}")])).chain(std::iter::once("similera_fseq2".to_string())).collect();
    o.push_str(&format!("      similera_fn = $fscanf(similera_ffd, \"{fmt}\", {});\n      $fclose(similera_ffd);\n", args.join(", ")));
    o.push_str(&format!("      if (similera_fn == {} && similera_fseq == similera_fseq2 && similera_fseq != similera_flast) begin\n        similera_flast = similera_fseq;\n", 2 * n + 2));
    for (i, f) in forces.iter().enumerate() {
        o.push_str(&format!("        similera_fv{i} = similera_ft{i};\n"));
        o.push_str(&format!("        if (similera_fe{i} != 0 && !similera_fon{i}) begin force dut.{f} = similera_fv{i}; similera_fon{i} = 1'b1; end\n"));
        o.push_str(&format!("        else if (similera_fe{i} == 0 && similera_fon{i}) begin release dut.{f}; similera_fon{i} = 1'b0; end\n"));
    }
    o.push_str("      end\n    end\n  end\n");
    o
}

/// Live mode (polish 2026-12-07): the simulation runs until it is stopped. Every `poll_ns` of simulated time the testbench reads the control file
/// `ctl` (one line written by `live_line`), applies the values when its sequence number is new, toggles the heartbeat `similera_live_t` (so the
/// VCD shows how far the simulation has got even when no output changes) and flushes the VCD. The sensor buses, the microphone and the audio
/// output are not dumped (too many changes for a run without an end), so a live run has no sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Live { pub ctl: String, pub poll_ns: u64 }
/// Default polling period of the control file (simulated ns).
pub const LIVE_POLL_NS: u64 = 200_000;
/// The heartbeat register of a live testbench.
pub const LIVE_TICK: &str = "similera_live_t";

/// One value of the live control line: an input bit, or a value a part's model reads (the temperature, an axis of the tilt).
#[derive(Clone, Debug, PartialEq)]
pub enum LiveField { Bit(String), Var(parts::Var) }

/// Lines not dumped in live mode (the sensor buses: a role marked `NotLive`; the parts' clocks, `Clock`).
fn not_live(m: &BoardMap, res: &str) -> bool { parts::claims(m, res).any(|(_, _, r)| matches!(r.dump, parts::Dump::NotLive | parts::Dump::Clock)) }

/// The values of the live control line, in order: every input port bit the timeline can set, then the values the bound parts' models read
/// (`parts::vars`: the temperature, the three axes).
pub fn live_fields(m: &BoardMap) -> Vec<LiveField> {
    let mut v: Vec<LiveField> = m.inputs().filter(|b| m.clock.as_deref() != Some(b.bit.as_str()) && !model_driven(m, &b.res)).map(|b| LiveField::Bit(b.bit.clone())).collect();
    v.extend(parts::vars(m).into_iter().map(LiveField::Var));
    v
}

/// The control line for the timeline's values at `t_ns`: `seq v1 v2 ... seq` (the repeated sequence number shows a line read whole).
pub fn live_line(m: &BoardMap, fields: &[LiveField], seq: u64, tl: &Timeline, t_ns: u64) -> String {
    let vals: Vec<String> = fields.iter().map(|f| match f {
        LiveField::Bit(b) => (tl.level_at(b, t_ns, m.by_bit(b).map_or(false, |x| idle_level(m, &x.res))) as u8).to_string(),
        LiveField::Var(v) => v.env.at(tl, t_ns).to_string(),
    }).collect();
    format!("{seq} {} {seq}\n", vals.join(" "))
}

fn ident_ok(s: &str) -> bool { !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !s.starts_with(|c: char| c.is_ascii_digit()) }
fn value_ok(s: &str) -> bool { !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_'.+-*() ".contains(c)) }

/// Check the overrides against the top's parameters: unknown names and values that are not simple literals or expressions are refused.
pub fn check_overrides(params: &[(String, String)], ov: &[(String, String)]) -> Result<(), String> {
    for (n, v) in ov {
        if !ident_ok(n) || !params.iter().any(|(p, _)| p == n) {
            let known: Vec<&str> = params.iter().map(|(p, _)| p.as_str()).collect();
            return Err(if known.is_empty() { format!("the top module has no parameters, so `{n}` cannot be overridden (a design without top-level parameters cannot use a scaled clock)") }
                       else { format!("`{n}` is not a parameter of the top module (it has: {})", known.join(", ")) });
        }
        if !value_ok(v) { return Err(format!("value `{v}` of `{n}` is not a plain number or expression")); }
    }
    Ok(())
}

fn bit_ref(bit: &str) -> String { bit.to_string() } // `sw[3]` and `btnc` are already valid Verilog lvalues
/// Where the timeline sets an input bit: its level register when a generator can drive its port (`jb[2]` -> `similera_lvl_jb[2]`), else the bit.
fn lvl_ref(gp: &[String], bit: &str) -> String {
    if gp.iter().any(|p| p == bit.split('[').next().unwrap_or(bit)) { format!("similera_lvl_{bit}") } else { bit_ref(bit) }
}
/// The drivers of the generator ports (report 63 section 3.4): each bit from its generator while that runs, else from `src` (`similera_lvl_jb`
/// in the testbench, `in_jb` in the harness). After the generators' instances.
fn gen_assigns(m: &BoardMap, src: &dyn Fn(&str) -> String) -> String {
    let mut o = String::new();
    for p in gen_ports(m) {
        let Some(pt) = m.ports.iter().find(|x| x.name == p) else { continue };
        let gens: Vec<(String, String)> = gen_bits(m).iter().filter(|b| b.port == p).filter_map(|b| parts::gen_inst(m, &b.res).map(|i| (b.bit.clone(), i))).collect();
        let one = |bit: String, idx: String| match gens.iter().find(|g| g.0 == bit) {
            Some((_, i)) => format!("  assign {bit} = {i}_on ? {i}_out : {}{idx};\n", src(&p)),
            None => format!("  assign {bit} = {}{idx};\n", src(&p)),
        };
        if pt.width > 1 { for i in 0..pt.width { o.push_str(&one(format!("{p}[{i}]"), format!("[{i}]"))); } } else { o.push_str(&one(p.clone(), String::new())); }
    }
    o
}

/// The input bits the stimulus file can set (Verilator testbench): every bit of each input port but the clock and the ports a sensor model drives.
pub fn stim_bits(m: &BoardMap, wires: &[String]) -> Vec<String> {
    let mut v = vec![];
    for p in m.ports.iter().filter(|p| p.input && !wires.contains(&p.name) && m.clock.as_deref() != Some(p.name.as_str())) {
        if p.width > 1 { for i in 0..p.width { v.push(format!("{}[{i}]", p.name)); } } else { v.push(p.name.clone()); }
    }
    v
}

/// The stimulus file of a Verilator run: one "delay index value" line per change up to the run's end (delays in ns), then "delay -1 0" for the
/// end. Index: into `stim_bits` (value 0 or 1; the initial levels that differ from the idle ones come first, at time 0), or `parts::stim_var`
/// for a value a part's model reads (`parts::vars`: 1/128 degree C, mg; their values at time 0 included).
pub fn stim_text(m: &BoardMap, spec: &SimSpec) -> Result<String, String> {
    let mut vs = spec.clone();
    vs.engine = Engine::Verilator;
    let (_, _, _, wires) = periph_tb(m, &vs);
    let bits = stim_bits(m, &wires);
    let mut ev: Vec<(u64, i64, i64)> = vec![];
    for (bit, lvl) in &spec.initial {
        let idle = m.by_bit(bit).map_or(false, |b| idle_level(m, &b.res));
        if *lvl != idle { if let Some(i) = bits.iter().position(|b| b == bit) { ev.push((0, i as i64, *lvl as i64)); } }
    }
    for v in parts::vars(m) { for (t, x) in v.env.events(&spec.timeline) { ev.push((t, parts::stim_var(v.k), x)); } }
    for c in &spec.timeline.changes {
        let i = bits.iter().position(|b| *b == c.bit).ok_or_else(|| format!("timeline names `{}`, which is not an input of `{}` the testbench can set", c.bit, m.top))?;
        ev.push((c.t_ns, i as i64, c.value as i64));
    }
    ev.sort_by_key(|e| e.0);   // stable: the initial levels and the sensor values stay before the changes at the same time
    let (mut o, mut now) = (String::new(), 0u64);
    for (t, i, v) in ev.into_iter().filter(|e| e.0 <= spec.run_ns) {
        o.push_str(&format!("{} {i} {v}\n", t - now));
        now = t;
    }
    o.push_str(&format!("{} -1 0\n", spec.run_ns.saturating_sub(now)));
    Ok(o)
}

/// The generated stimulus testbench (Verilog-2005, accepted by Icarus with `-g2012`). With `Engine::Verilator` the run-time variant of
/// `testbench_vlt` (one compiled program for Simulate and Live).
pub fn testbench(m: &BoardMap, spec: &SimSpec) -> Result<String, String> {
    if spec.engine == Engine::Verilator { return testbench_vlt(m, spec); }
    if m.ports.is_empty() { return Err(format!("no ports found for the top module `{}` (ANSI port list expected)", m.top)); }
    let mut o = String::new();
    o.push_str(&format!("// Generated by SIMILERA (board-level simulator, GS-21) for top `{}` on board `{}`. Simulation only, not the board.\n", m.top, m.board));
    o.push_str("// Inputs come from the stimulus timeline; outputs are read from the VCD. Do not edit: the file is written again before each run.\n");
    if !spec.overrides.is_empty() { o.push_str("// Simulation only: the parameter overrides below change the instance in this testbench, not your source.\n"); }
    if !m.unmapped.is_empty() { o.push_str(&format!("// Not on a board pin (listed, not drawn): {}\n", m.unmapped.join(", "))); }
    let (models, model_src, notes, wires) = periph_tb(m, spec);
    let gp = gen_ports(m);
    for n in &notes { o.push_str(&format!("// Note: {n}\n")); }
    o.push_str("`timescale 1ns/1ps\n");
    o.push_str(&format!("module {TB_MODULE};\n"));
    // declarations: inputs as reg with their initial value, outputs (and inputs driven by a sensor model) as wire
    for p in &m.ports {
        let rng = if p.width > 1 { format!("[{}:0] ", p.width - 1) } else { String::new() };
        if p.input && !wires.contains(&p.name) {
            let mut v: u64 = 0;
            for i in 0..p.width as usize {
                let bit = if p.width > 1 { format!("{}[{i}]", p.name) } else { p.name.clone() };
                // a bit `basic` left out keeps its part's idle level (SIMILERA Web)
                let lvl = spec.initial.get(&bit).copied().or_else(|| m.left_out.iter().find(|x| x.0 == bit).map(|x| x.1))
                    .unwrap_or_else(|| m.by_bit(&bit).map_or(false, |b| idle_level(m, &b.res)));
                if lvl { v |= 1 << i; }
            }
            o.push_str(&format!("  reg  {rng}{}{} = {}'b{:0w$b};\n", if gp.contains(&p.name) { "similera_lvl_" } else { "" }, p.name, p.width, v, w = p.width as usize));
            if gp.contains(&p.name) { o.push_str(&format!("  wire {rng}{};\n", p.name)); }
        } else {
            o.push_str(&format!("  wire {rng}{};\n", p.name));
        }
    }
    o.push_str(&qspi_roots(m));
    instance_and_clock(&mut o, m, spec);
    o.push_str(&models);
    o.push_str(&gen_assigns(m, &|p| format!("similera_lvl_{p}")));
    let mut dump = dump_list(m, spec.live.is_some());
    if m.prims.contains(&"STARTUPE2") && spec.live.is_none() { dump.push(format!("{TB_MODULE}.{}", crate::xprims::QSPI_CCLK)); }
    if let Some(lv) = &spec.live {
        // live mode: the control file is read every poll; the heartbeat shows the simulated time in the VCD
        o.push_str(&format!("  // live mode: every {} ns the inputs, the temperature and the tilt are read from {}\n", lv.poll_ns, lv.ctl));
        o.push_str(&format!("  reg {LIVE_TICK} = 1'b0;\n"));
        o.push_str(&live_block(m, &format!("#{}", lv.poll_ns.max(1)), &lv.ctl, "  initial forever begin\n"));
        if !spec.forces.is_empty() { o.push_str(&force_block(&spec.forces, &format!("#{}", lv.poll_ns.max(1)), if spec.force_file.is_empty() { FORCE_FILE } else { &spec.force_file })); }
        dump.push(format!("{TB_MODULE}.{LIVE_TICK}"));
    }
    o.push_str("  initial begin\n");
    o.push_str(&format!("    $dumpfile(\"{}\");\n", if spec.vcd.is_empty() { "board.vcd" } else { &spec.vcd }));
    if dump.is_empty() { o.push_str("    // nothing mapped to dump\n"); } else { o.push_str(&format!("    $dumpvars(0, {});\n", dump.join(", "))); }
    let mut now: u64 = 0;
    for c in spec.timeline.changes.iter().filter(|_| spec.live.is_none()) {
        if c.t_ns > spec.run_ns { break; }
        if m.ports.iter().all(|p| p.name != c.bit.split('[').next().unwrap_or("")) { return Err(format!("timeline names `{}`, which is not a port of `{}`", c.bit, m.top)); }
        o.push_str(&format!("    #{} {} = 1'b{};  // t = {} ns\n", c.t_ns - now, lvl_ref(&gp, &c.bit), c.value as u8, c.t_ns));
        now = c.t_ns;
    }
    if spec.live.is_none() { o.push_str(&format!("    #{} $finish;  // t = {} ns\n", spec.run_ns.saturating_sub(now), spec.run_ns)); }
    else { o.push_str("    // live mode: no end (Stop ends the run)\n"); }
    o.push_str("  end\nendmodule\n");
    o.push_str(&model_src);
    Ok(o)
}

/// The registers STARTUPE2's model writes when the design uses it (report 67 section 3.2): the clock the flash sees and the warning flags.
/// Declared whether or not the flash is bound, so that the model's upward write always has its target.
pub fn qspi_roots(m: &BoardMap) -> String {
    if !m.prims.contains(&"STARTUPE2") { return String::new(); }
    format!("  // CCLK as STARTUPE2 gives it to the flash, and STARTUPE2's warning flags (written by its model)\n  reg {} = 1'b0;\n  reg [2:0] {} = 3'b000;\n", crate::xprims::QSPI_CCLK, crate::xprims::QSPI_WFL)
}

/// The design's instance (with the parameter overrides) and the board clock.
fn instance_and_clock(o: &mut String, m: &BoardMap, spec: &SimSpec) {
    let params = if spec.overrides.is_empty() { String::new() } else { format!(" #({})", spec.overrides.iter().map(|(n, v)| format!(".{n}({v})")).collect::<Vec<_>>().join(", ")) };
    o.push_str(&format!("  {}{} dut ({});\n", m.top, params, m.ports.iter().map(|p| format!(".{0}({0})", p.name)).collect::<Vec<_>>().join(", ")));
    if let Some(c) = &m.clock {
        let mhz = if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 };
        o.push_str(&format!("  always #{:.3} {} = ~{};  // {} MHz from board.json\n", 500.0 / mhz, bit_ref(c), bit_ref(c), mhz));
    }
}

/// The ports the VCD gets: those with a mapped bit, never the clock (report 55 section 4: the clock fills the VCD cap in about 38 ms), never the
/// VGA lines (they go to the monitor model: a colour bit may change every pixel), the parts' clocks unless the project asks (`vcd_clocks`),
/// and in live mode not the sensor buses.
fn dump_list(m: &BoardMap, live: bool) -> Vec<String> {
    // the lines of a bound part that are never dumped (`Dump::Never`: the VGA connector; `Dump::Clock` unless asked: ETH_REFCLK)
    let never: Vec<String> = parts::bound(m).iter().flat_map(|b| b.kind.roles.iter().filter(|r| r.dump == parts::Dump::Never || (r.dump == parts::Dump::Clock && !m.vcd_clocks)).flat_map(|r| b.bits(r.name).iter().flatten().cloned()).collect::<Vec<_>>()).collect();
    m.ports.iter().filter(|p| m.clock.as_deref() != Some(p.name.as_str()))
        .filter(|p| !m.bits.iter().any(|b| b.port == p.name && never.contains(&b.bit)))
        .filter(|p| !(live && m.bits.iter().any(|b| b.port == p.name && not_live(m, &b.res))))
        .filter(|p| m.bits.iter().any(|b| b.port == p.name))
        .map(|p| format!("{TB_MODULE}.{}", p.name)).collect()
}

/// The loop of a live run: wait `delay`, toggle the heartbeat, read the control file `ctl` and apply a new line; `head` opens the loop.
fn live_block(m: &BoardMap, delay: &str, ctl: &str, head: &str) -> String {
    let fields = live_fields(m);
    let gp = gen_ports(m);
    let mut o = String::from("  integer similera_fd, similera_n, similera_seq, similera_seq2, similera_last = -1;\n");
    for i in 0..fields.len() { o.push_str(&format!("  integer similera_v{i};\n")); }
    o.push_str(head);
    o.push_str(&format!("    {delay};\n    {LIVE_TICK} = ~{LIVE_TICK};\n"));
    o.push_str(&format!("    similera_fd = $fopen(\"{ctl}\", \"r\");\n    if (similera_fd != 0) begin\n"));
    let fmt = vec!["%d"; fields.len() + 2].join(" ");
    let args: Vec<String> = std::iter::once("similera_seq".to_string()).chain((0..fields.len()).map(|i| format!("similera_v{i}"))).chain(std::iter::once("similera_seq2".to_string())).collect();
    o.push_str(&format!("      similera_n = $fscanf(similera_fd, \"{fmt}\", {});\n      $fclose(similera_fd);\n", args.join(", ")));
    o.push_str(&format!("      if (similera_n == {} && similera_seq == similera_seq2 && similera_seq != similera_last) begin\n        similera_last = similera_seq;\n", fields.len() + 2));
    for (i, f) in fields.iter().enumerate() {
        match f {
            LiveField::Bit(b) => o.push_str(&format!("        {} = similera_v{i};\n", lvl_ref(&gp, b))),
            LiveField::Var(v) => o.push_str(&format!("        {} = similera_v{i};\n", v.target)),
        }
    }
    o.push_str("      end\n    end\n    $dumpflush;\n  end\n");
    o
}


/// The Verilator testbench: one program for Simulate and Live, which depends only on the design, the board and the parameter overrides. What a
/// run changes comes at run time: `+similera_live` (with `+similera_poll=<ns>`) reads the control file `ctl_file`; otherwise the stimulus file
/// `stim_file` ("delay index value" lines, see `stim_text`) sets the inputs, the temperature and the tilt and ends the run; the microphone's
/// samples come from `mic_file` (`+similera_mic_n`, `+similera_mic_rate`). Verilator traces every signal of the module whatever `$dumpvars`
/// lists, so the signals not dumped are marked `tracing_off`; the sensor buses are dumped in live runs too (the trace is fixed when compiled).
/// Verilator generates nothing for `$dumpflush` (5.053 devel [M]: the VCD reached the disk in 48 KB pieces only); a live run flushes it with
/// `$c("Verilated::runFlushCallbacks();")`, which reaches the VCD writer's flush callback.
fn testbench_vlt(m: &BoardMap, spec: &SimSpec) -> Result<String, String> {
    if m.ports.is_empty() { return Err(format!("no ports found for the top module `{}` (ANSI port list expected)", m.top)); }
    let mut o = String::new();
    o.push_str(&format!("// Generated by SIMILERA (board-level simulator, GS-21) for top `{}` on board `{}`, for Verilator. Simulation only, not the board.\n", m.top, m.board));
    o.push_str("// One compiled program serves Simulate and Live: the inputs, the temperature, the tilt and the microphone come at run time. Do not edit.\n");
    if !spec.overrides.is_empty() { o.push_str("// Simulation only: the parameter overrides below change the instance in this testbench, not your source.\n"); }
    if !m.unmapped.is_empty() { o.push_str(&format!("// Not on a board pin (listed, not drawn): {}\n", m.unmapped.join(", "))); }
    let (models, model_src, notes, wires) = periph_tb(m, spec);
    let gp = gen_ports(m);
    for n in &notes { o.push_str(&format!("// Note: {n}\n")); }
    o.push_str("`timescale 1ns/1ps\n");
    o.push_str(&format!("module {TB_MODULE};\n"));
    let (on, off) = ("  /*verilator tracing_on*/\n", "  /*verilator tracing_off*/\n");
    o.push_str(off);
    let dump = dump_list(m, false);
    for p in &m.ports {
        let traced = dump.iter().any(|d| d.strip_prefix(&format!("{TB_MODULE}.")) == Some(p.name.as_str()));
        let rng = if p.width > 1 { format!("[{}:0] ", p.width - 1) } else { String::new() };
        // a generator port: its level register (not traced) and the port as a wire (report 63 section 3.4)
        let lvl = gp.contains(&p.name) && p.input && !wires.contains(&p.name);
        if traced && !lvl { o.push_str(on); }
        if p.input && !wires.contains(&p.name) {
            let mut v: u64 = 0;
            for i in 0..p.width as usize {
                let bit = if p.width > 1 { format!("{}[{i}]", p.name) } else { p.name.clone() };
                if m.by_bit(&bit).map_or(false, |b| idle_level(m, &b.res)) { v |= 1 << i; }
            }
            o.push_str(&format!("  reg  {rng}{}{} = {}'b{:0w$b};\n", if lvl { "similera_lvl_" } else { "" }, p.name, p.width, v, w = p.width as usize));
            if lvl { if traced { o.push_str(on); } o.push_str(&format!("  wire {rng}{};\n", p.name)); }
        } else {
            o.push_str(&format!("  wire {rng}{};\n", p.name));
        }
        if traced { o.push_str(off); }
    }
    if m.prims.contains(&"STARTUPE2") { o.push_str(on); o.push_str(&qspi_roots(m)); o.push_str(off); }
    instance_and_clock(&mut o, m, spec);
    o.push_str(&models);
    o.push_str(&gen_assigns(m, &|p| format!("similera_lvl_{p}")));
    let ctl = if spec.ctl_file.is_empty() { "board_live.txt" } else { &spec.ctl_file };
    o.push_str(&format!("  // live runs (+similera_live): every +similera_poll ns (default {LIVE_POLL_NS}) the inputs, the temperature and the tilt are read from {ctl}\n"));
    o.push_str(&format!("{on}  reg {LIVE_TICK} = 1'b0;\n{off}  integer similera_poll;\n"));
    o.push_str(&live_block(m, "#(similera_poll)", ctl, &format!("  initial if ($test$plusargs(\"similera_live\")) begin\n    if (!$value$plusargs(\"similera_poll=%d\", similera_poll)) similera_poll = {LIVE_POLL_NS};\n    forever begin\n")).replacen("    $dumpflush;\n  end\n", "    $c(\"Verilated::runFlushCallbacks();\");\n    end\n  end\n", 1));
    o.push_str("  integer similera_sf, similera_sn, similera_si, similera_sv;\n  reg [63:0] similera_dt;\n");
    o.push_str("  initial begin\n");
    o.push_str(&format!("    $dumpfile(\"{}\");\n", if spec.vcd.is_empty() { "board.vcd" } else { &spec.vcd }));
    let mut all = dump.clone();
    all.push(format!("{TB_MODULE}.{LIVE_TICK}"));
    if m.prims.contains(&"STARTUPE2") { all.push(format!("{TB_MODULE}.{}", crate::xprims::QSPI_CCLK)); }
    o.push_str(&format!("    $dumpvars(0, {});\n", all.join(", ")));
    let f = if spec.stim_file.is_empty() { "board_stim.txt" } else { &spec.stim_file };
    o.push_str("    if (!$test$plusargs(\"similera_live\")) begin\n");
    o.push_str(&format!("      similera_sf = $fopen(\"{f}\", \"r\");\n"));
    o.push_str(&format!("      if (similera_sf == 0) begin $display(\"SIMILERA error: cannot read the stimulus file {f}\"); $finish; end\n"));
    o.push_str("      forever begin\n        similera_sn = $fscanf(similera_sf, \"%d %d %d\\n\", similera_dt, similera_si, similera_sv);\n");
    o.push_str("        if (similera_sn != 3) begin $display(\"SIMILERA error: the stimulus file ends early\"); $finish; end\n");
    o.push_str("        #(similera_dt);\n        case (similera_si)\n");
    for (i, b) in stim_bits(m, &wires).iter().enumerate() { o.push_str(&format!("          {i}: {} = similera_sv[0];\n", lvl_ref(&gp, b))); }
    for v in parts::vars(m) { o.push_str(&format!("          {}: {} = similera_sv;\n", parts::stim_var(v.k), v.target)); }
    o.push_str("          default: $finish;\n        endcase\n      end\n    end\n");
    o.push_str("  end\nendmodule\n");
    o.push_str(&model_src);
    Ok(o)
}

/// Clock cycles of a run (for the run-time estimate of slice B2).
pub fn cycles(m: &BoardMap, run_ns: u64) -> u64 { (run_ns as f64 * if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 } / 1000.0) as u64 }

// ------------------------------------------------------------------------------------------------------------------------- run (B2)
/// Clock cycles per wall second assumed before the first run on this PC: MINI-CPU, report 55 probe P5 (0.4 x 10^6, rc.3 Icarus, this PC) [M].
pub const FALLBACK_RATE: f64 = 0.4e6;
/// File in the build folder that keeps the rate of the last finished run (cycles per wall second of `vvp`).
pub const RATE_FILE: &str = "board_sim_rate.txt";
/// Shortest `vvp` time whose rate is stored for the estimate.
pub const MIN_RATE_SECS: f32 = 2.0;

/// What one run of the board-level simulator needs besides the spec.
#[derive(Clone, Debug)]
pub struct RunOpts {
    pub vcd_cap: u64, pub record: bool, pub timeout: Option<std::time::Duration>, /** vvp below normal priority (live mode on a slow PC) */ pub low_priority: bool,
    /// G-13: simulate this mapped netlist and its cell models instead of the design sources (Icarus only; files `board_net_*`)
    pub netlist: Option<(std::path::PathBuf, std::path::PathBuf)>,
    /// report 74, "waveform detail: coarse": Verilator's fast path records the outputs every `harness::WAVE_COARSE_EVERY`-th evaluation (and
    /// when an input changes) instead of after each; the design itself is still simulated clock for clock, only the VCD's timing is coarser
    pub coarse_wave: bool,
    /// SIMILERA Web (author 2026-12-23): simulate only the LEDs, the seven-segment display, the buttons and the slide switches (`basic`);
    /// Icarus only, no netlist run
    pub basic: bool,
    /// Phase 9h: a live run goes to Celox when the design is in its checked set, else to Icarus (`celox`); desktop only, engine Icarus
    pub celox: bool,
}
impl Default for RunOpts { fn default() -> Self { RunOpts { vcd_cap: crate::simnet::DEFAULT_VCD_CAP, record: true, timeout: None, low_priority: false, netlist: None, coarse_wave: false, basic: false, celox: false } } }

impl RunOpts {
    /// The VCD cap of a project: `board_vcd_cap_mb`, else `netlist_vcd_cap_mb` (the cap of DEC-28 shared with GS-14 b), else 200 MiB.
    pub fn for_project(p: &Project) -> RunOpts {
        let mb = p.get("board_vcd_cap_mb").or_else(|| p.get("netlist_vcd_cap_mb")).and_then(|v| v.trim().parse::<u64>().ok());
        RunOpts { vcd_cap: mb.map_or(crate::simnet::DEFAULT_VCD_CAP, |m| m * 1024 * 1024), ..Default::default() }
    }
}

/// How a run ended when it did not end by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Stopped { Cap, Cancelled, Timeout }

#[derive(Clone, Debug, Default)]
pub struct BoardRun {
    pub map: BoardMap,
    pub tb: std::path::PathBuf,
    pub vcd: std::path::PathBuf,
    pub vcd_bytes: u64,
    pub compile_s: f32,
    pub sim_s: f32,
    pub cycles: u64,
    /// measured cycles per wall second of this run (`None` if it did not finish)
    pub rate: Option<f64>,
    pub stopped: Option<Stopped>,
    pub msgs: Vec<crate::messages::Msg>,
    pub run_dir: Option<std::path::PathBuf>,
    pub exit: i32,
    /// the microSD card of the run, when a `sd-spi` part is bound (its log is `SD_LOG` in the build folder and in the run folder)
    pub sd: Option<SdResolved>,
    /// the Quad-SPI flash of the run, when a `qspi-flash` part is bound (its log is `parts::QSPI_LOG` in the build folder and in the run folder)
    pub qspi: Option<qspi::Resolved>,
    /// the Ethernet PHY's settings in words, when an `eth-rmii` part is bound (its log `eth::LOG` and journal `eth::JNL` are in the build folder
    /// and in the run folder)
    pub eth: Option<String>,
}

/// Estimated wall time of a run of `cycles` clock cycles: from the rate of the last finished run in this project's build folder, else the
/// fallback rate. Returns (seconds, where the rate came from).
/// File of the stored rate of the Verilator engine (its rate differs from Icarus' by a factor of several).
pub const RATE_FILE_VLT: &str = "board_sim_rate_vlt.txt";
fn rate_file(e: Engine) -> &'static str { if e == Engine::Verilator { RATE_FILE_VLT } else { RATE_FILE } }

pub fn estimate(build: &Path, cycles: u64) -> (f64, String) { estimate_for(build, cycles, Engine::Icarus) }

/// [`estimate`] for an engine (each keeps its own stored rate; before its first run Verilator assumes 5 times the Icarus fallback).
pub fn estimate_for(build: &Path, cycles: u64, e: Engine) -> (f64, String) {
    let stored = crate::fsx::read_to_string(build.join(rate_file(e))).ok().and_then(|t| t.trim().strip_prefix("cycles_per_s=").and_then(|v| v.trim().parse::<f64>().ok())).filter(|r| *r > 0.0);
    match stored {
        Some(r) => (cycles as f64 / r, format!("the last run here ({:.2} million cycles per second)", r / 1e6)),
        None if e == Engine::Verilator => (cycles as f64 / (5.0 * FALLBACK_RATE), format!("no Verilator run yet; assumed {:.1} million cycles per second", 5.0 * FALLBACK_RATE / 1e6)),
        None => (cycles as f64 / FALLBACK_RATE, format!("no run yet; assumed {:.1} million cycles per second (measured for MINI-CPU on the development PC)", FALLBACK_RATE / 1e6)),
    }
}

fn file_len(p: &Path) -> u64 { crate::fsx::metadata(p).map(|m| m.len()).unwrap_or(0) }
fn now_hms() -> String { crate::timeutil::now().hms() }
pub fn bsim_msg(id: &str, sev: crate::messages::Sev, text: String) -> crate::messages::Msg {
    crate::messages::Msg { id: id.into(), key: if id == "SIM-004" { "vcd-too-large".into() } else { "board-sim".into() }, sev, tool: "board-sim".into(), text, t: now_hms(), loc: None, col: None, log_ref: None }
}

/// One tool step with the cancel flag and (for `vvp`) a watcher on the VCD size; returns the result, the output lines and whether the cap was hit.
pub(crate) fn watched(run: &mut Option<crate::runlog::Run>, tool: &str, exe: &Path, args: &[String], cwd: &Path, timeout: Option<std::time::Duration>,
           cancel: Option<&std::sync::atomic::AtomicBool>, watch: Option<(&Path, u64)>, low: bool) -> (crate::exec::ExecResult, Vec<(String, Option<(u32, u32)>)>, bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    let buf: Arc<Mutex<Vec<(String, Option<(u32, u32)>)>>> = Arc::new(Mutex::new(vec![]));
    let b2 = buf.clone();
    let make = move |_e: bool| -> crate::exec::LineSink { let b = b2.clone(); Box::new(move |t: &str, n: Option<(u32, u32)>| b.lock().unwrap().push((t.trim_end().to_string(), n))) };
    let (local, done, capped) = (AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false));
    let r = std::thread::scope(|sc| {
        // SIMILERA Web: no threads in a browser; there the host stops vvp at the cap (webproto::set_watch) and the size is checked after
        if crate::task::THREADS { sc.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                if cancel.map_or(false, |c| c.load(Ordering::Relaxed)) { local.store(true, Ordering::Relaxed); }
                if let Some((f, cap)) = watch { if file_len(f) > cap { capped.store(true, Ordering::Relaxed); local.store(true, Ordering::Relaxed); } }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }); } else if let Some((f, cap)) = watch { crate::webproto::set_watch(Some((crate::exec::fwd(f), cap))); }
        let x = crate::exec::Exec { tool, exe, args, cwd, stdin: None, stdout_file: None, timeout, cancel: Some(&local), low_priority: low, env: &[] };
        let r = crate::exec::run(run, &x, &make);
        done.store(true, Ordering::Relaxed);
        r
    });
    let lines = buf.lock().unwrap().clone();
    let over = watch.map_or(false, |(f, cap)| file_len(f) > cap);
    (r, lines, capped.load(Ordering::Relaxed) || over)
}

/// The VGA pictures of a live run on the disk: at most this much (the window keeps its newest 256 MiB itself, but reads nothing while it is minimised).
pub const LIVE_PICTURE_BYTES: u64 = 320 << 20;
/// Deletes the oldest pictures of a live run, on a thread of its own until it is dropped.
struct PictureSweep(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl PictureSweep {
    fn start(dir: std::path::PathBuf, keep: u64) -> PictureSweep {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); let end = stop.clone();
        std::thread::spawn(move || while !end.load(std::sync::atomic::Ordering::Relaxed) { sweep_pictures(&dir, keep); std::thread::sleep(std::time::Duration::from_millis(500)); });
        PictureSweep(stop)
    }
}
impl Drop for PictureSweep { fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); } }
/// Deletes the oldest pictures `f<n>.txt` until the others have at most `keep` bytes; the newest one stays (it may be being written). The numbers can
/// have gaps: Celox counts the pictures that it does not write.
pub fn sweep_pictures(dir: &Path, keep: u64) {
    let Ok(rd) = crate::fsx::read_dir(dir) else { return };
    let mut f: Vec<(u64, u64)> = rd.flatten().filter_map(|e| Some((e.file_name().to_str()?.strip_prefix('f')?.strip_suffix(".txt")?.parse().ok()?, e.metadata().ok()?.len()))).collect();
    f.sort_unstable(); let mut sum: u64 = f.iter().map(|x| x.1).sum();
    for (n, bytes) in f.iter().take(f.len().saturating_sub(1)) { if sum <= keep { break; } if crate::fsx::remove_file(vga_file(dir, *n)).is_ok() { sum -= bytes; } }
}

/// Generate the testbench, compile it with the project's design sources and run it (GS-21 slice a, replay mode). The testbench and the VCD go
/// to the project's build folder (`board_tb.v`, `board.vcd`); the run is recorded in a run folder. Never touches a board.
pub fn run(p: &Project, b: &BoardPack, spec: &SimSpec, tools: &crate::bundle::Tools, o: &RunOpts, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<BoardRun, String> {
    if let Some(a) = crate::breadboard::verilog::applied(p, b) {
        let a = a?;
        if o.netlist.is_some() { return Err("the mapped netlist is not simulated together with the breadboard: take breadboard.json out of the project for that run".into()); }
        crate::breadboard::verilog::write(&a)?;
        log("  the circuit on the breadboard is simulated with the design (build/breadboard_top.v)");
        return run(&a.project, &a.pack, spec, tools, o, cancel, log);
    }
    use crate::messages::{Parser, Sev};
    let cfg = crate::flow::Cfg::from_project(p, tools);
    let m = if o.basic { basic(&map(p, b), b) } else { map(p, b) };
    if o.basic && spec.engine == Engine::Verilator { return Err("SIMILERA Web simulates the board with Icarus Verilog only".into()); }
    if o.basic && o.netlist.is_some() { return Err("SIMILERA Web does not simulate the mapped netlist (it needs Yosys)".into()); }
    if !o.basic { startup_count(p)?; }
    if let Some(t) = left_out_text(&m) { log(&format!("  {t}")); }
    let mut res = BoardRun { cycles: cycles(&m, spec.run_ns), ..Default::default() };
    if !spec.overrides.is_empty() {
        let text = p.docs.iter().find(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|x| *x == p.top)).map(|d| d.text.clone()).unwrap_or_default();
        check_overrides(&top_params(&text, &p.top), &spec.overrides)?;
    }
    crate::fsx::create_dir_all(&cfg.build).map_err(|e| format!("cannot create {}: {e}", cfg.build.display()))?;
    // G-13: the netlist run keeps its own files, so that the RTL run of the same stimulus stays for the compare
    let net = o.netlist.is_some();
    if net && spec.engine == Engine::Verilator { return Err("the netlist run uses Icarus: choose the Icarus engine".into()); }
    if net && !prims_of(p).is_empty() { return Err(format!("the design uses {}; the board simulator models them only for the RTL run, so the netlist run is not offered for it", prims_of(p).join(", "))); }
    // G-12: forcing needs a live Icarus run (the Verilator program is compiled once, without the forced signals)
    if !spec.forces.is_empty() {
        if spec.live.is_none() || net { return Err("signals can be forced only in a live run (Live)".into()); }
        if spec.engine == Engine::Verilator { return Err("forcing signals needs the Icarus simulator: the Verilator program is built once for every run, without them".into()); }
        if spec.forces.len() > MAX_FORCES { return Err(format!("at most {MAX_FORCES} signals can be forced in one run")); }
        for f in &spec.forces { force_path_ok(f)?; }
    }
    let stem = if net { "board_net" } else { "board" };
    res.tb = cfg.build.join(format!("{stem}_tb.v"));
    res.vcd = cfg.build.join(format!("{stem}.vcd"));
    let vvp_file = cfg.build.join(format!("{stem}.vvp"));
    let mut spec = spec.clone();
    spec.vcd = crate::exec::fwd(&res.vcd);
    let mic = cfg.build.join("board_mic.hex");
    spec.mic_file = crate::exec::fwd(&mic);
    if parts::has(&m, "pdm-mic") {
        if let Some((rate, s, notes)) = mic_wav(&p.dir, &spec)? {
            let hex: String = s.iter().map(|x| format!("{:04x}\n", *x as u16)).collect();
            crate::fsx::write(&mic, hex).map_err(|e| format!("cannot write {}: {e}", mic.display()))?;
            log(&format!("  microphone: {} samples at {rate} per second from the WAV file", s.len()));
            for n in &notes { log(&format!("  microphone: {n}")); }
            (spec.mic_n, spec.mic_rate) = (s.len(), rate);
        }
    }
    // the VGA monitor's frames: a fresh folder for each run
    let vga_dir = cfg.build.join(VGA_DIR);
    let _ = crate::fsx::remove_dir_all(&vga_dir);
    if parts::has(&m, "vga") { crate::fsx::create_dir_all(&vga_dir).map_err(|e| format!("cannot create {}: {e}", vga_dir.display()))?; }
    spec.vga_dir = crate::exec::fwd(&vga_dir);
    spec.build = crate::exec::fwd(&cfg.build);
    // the microSD card (report 65): what it holds comes in plusargs; the last run's log and journal go first
    let sd_log = cfg.build.join(SD_LOG);
    let _ = crate::fsx::remove_file(&sd_log);
    let xadc_log = cfg.build.join(crate::xprims::XADC_LOG_BOARD);
    let _ = crate::fsx::remove_file(&xadc_log);
    let _ = crate::fsx::remove_file(cfg.build.join(SD_JNL));
    if parts::has(&m, "sd-spi") {
        let r = sd_resolve(&p.dir, &cfg.build, spec.timeline.sd.as_ref())?;
        log(&format!("  microSD card: {}", r.text));
        for n in &r.notes { log(&format!("  microSD card: {n}")); }
        let info = format!("image={}\nblocks={}\nhc={}\ntext={}\n", r.image.as_ref().map_or(String::new(), |i| i.display().to_string()), r.blocks, r.hc as u8, r.text);
        crate::fsx::write(cfg.build.join(SD_INFO), info).map_err(|e| format!("cannot write {}: {e}", cfg.build.join(SD_INFO).display()))?;
        res.sd = Some(r);
    }
    let mut sd_args = res.sd.as_ref().map_or(vec![], |r| r.plusargs());
    // the Quad-SPI flash (report 67 section 3.4): the project's state copied to the build folder; the last run's journal and log go first
    let qspi_log = cfg.build.join(parts::QSPI_LOG);
    let _ = crate::fsx::remove_file(&qspi_log);
    let _ = crate::fsx::remove_file(cfg.build.join(parts::QSPI_JNL));
    if parts::has(&m, "qspi-flash") {
        let fc = spec.timeline.qspi.clone().unwrap_or_default();
        let r = qspi::resolve(&p.dir, &cfg.build, &fc, &cfg.build.join(format!("{}.bit", cfg.top)), qspi::device_bitend(&b.part.name))?;
        log(&format!("  Quad-SPI flash: {}", r.text));
        sd_args.extend(r.plusargs());
        res.qspi = Some(r);
    }
    // the Ethernet PHY (report 68 section 3.7): the frames the PC sends into the RX file, the settings in plusargs; the last run's files go first
    let eth_log = cfg.build.join(eth::LOG);
    let eth_jnl = cfg.build.join(eth::JNL);
    let _ = crate::fsx::remove_file(&eth_log);
    let _ = crate::fsx::remove_file(&eth_jnl);
    if parts::has(&m, "eth-rmii") {
        let ec = spec.timeline.eth.clone().unwrap_or_default();
        eth::write_rx(&cfg.build.join(eth::RX_FILE), &ec.frames)?;
        log(&format!("  Ethernet PHY: {}", ec.text()));
        if ec.timing == eth::Timing::Realistic { log("  Ethernet PHY: realistic timing: the link comes up after 1.5 s of simulated time (about 25 min of wall time in Icarus, about 3 min on the fast path at 100 MHz)"); }
        sd_args.extend(ec.plusargs());
        res.eth = Some(ec.text());
    }
    if spec.mic_trace {
        let t = cfg.build.join(MIC_TRACE);
        let _ = crate::fsx::remove_file(&t);
        sd_args.push(format!("+similera_mic_trace={}", crate::exec::fwd(&t)));
    }
    if spec.force_file.is_empty() { spec.force_file = crate::exec::fwd(&cfg.build.join(FORCE_FILE)); }
    let vlt = spec.engine == Engine::Verilator;
    let mut vlt_args: Vec<String> = sd_args.clone();
    let mut vplan: Option<(crate::vlt::VltTools, Vec<(std::path::PathBuf, String)>, VltPlan)> = None;
    let stim_f = cfg.build.join("board_stim.txt");
    let (tb, prims) = if vlt {
        // one compiled program for every run of the design: the stimulus, the live control and the microphone come at run time
        if spec.live.is_none() { crate::fsx::write(&stim_f, stim_text(&m, &spec)?).map_err(|e| format!("cannot write {}: {e}", stim_f.display()))?; }
        if spec.mic_n > 0 {
            vlt_args.push(format!("+similera_mic_n={}", spec.mic_n));
            vlt_args.push(format!("+similera_mic_rate={}", spec.mic_rate));
        }
        // a live run loops the WAV file (both Verilator programs; the Icarus testbench gets LOOP as a parameter)
        if spec.live.is_some() && parts::has(&m, "pdm-mic") { vlt_args.push("+similera_mic_loop".into()); }
        let vt = crate::vlt::find(&tools.root)?;
        let srcs = vlt_sources(p, &cfg);
        let plan = vlt_plan(p, &m, &cfg.build, &spec.overrides, &vt, &srcs, false)?;
        let r = (plan.top_text.clone(), plan.prims.clone());
        vplan = Some((vt, srcs, plan));
        r
    } else {
        let mut tb = testbench(&m, &spec)?;
        // models of the 7-series primitives the design uses (MMCM, PLL, clock and I/O buffers), when it does not define them itself
        let prims = prims_of(p);
        if !prims.is_empty() { tb.push_str(&crate::xprims::models_cfg(&prims, &parts::prim_cfg(&m, &crate::exec::fwd(&cfg.build), false, &design_srcs(p)))); }
        (tb, prims)
    };
    if !prims.is_empty() {
        log(&format!("simulation models added for {} (SIMILERA's behavioural models, not the silicon; their notes are the SIMILERA lines of the simulator output)", prims.join(", ")));
    }
    crate::fsx::write(&res.tb, &tb).map_err(|e| format!("cannot write {}: {e}", res.tb.display()))?;
    let mut run = if o.record { crate::runlog::Run::create(&p.dir, if net { "Board-level simulation of the mapped netlist" } else { "Board-level simulation" }, &p.top).ok() } else { None };
    res.run_dir = run.as_ref().map(|r| r.dir.clone());
    if let Some(r) = run.as_ref() { r.save_input(&res.tb, None); }
    let (est, src) = estimate_for(&cfg.build, res.cycles, spec.engine);
    log(&format!("board-level simulation of `{}` with {}: {} ns = {} cycles; estimated {:.1} s ({src})", p.top, spec.engine.name(), spec.run_ns, res.cycles, est));
    let s = |x: &Path| x.display().to_string();
    let finish = |run: &Option<crate::runlog::Run>, ok: bool| { if let Some(r) = run.as_ref() { r.finish(if ok { "ok" } else { "failed" }, if ok { None } else { r.steps.iter().rev().find(|x| x.rc != Some(0)).map(|x| x.n) }); } };
    let push = |res: &mut BoardRun, tool: &str, lines: &[(String, Option<(u32, u32)>)]| { let mut pz = Parser::new(tool); for (t, n) in lines { if let Some(mm) = pz.feed(t, &now_hms(), *n) { res.msgs.push(mm); } } };
    // compile
    let _ = crate::fsx::remove_file(&res.vcd);
    let (sim_exe, sim_args, sim_tool) = if let Some((vt, srcs, plan)) = vplan.take() {
        let built = vlt_build_plan(p, &m, &cfg.build, &spec.overrides, &vt, &srcs, plan, &res.tb, &cfg.dir, &mut run, cancel, log);
        match built {
            Ok((b, plan)) => {
                res.compile_s = b.secs;
                log(&if b.cached { "  Verilator: the design and the testbench are unchanged; the compiled simulation is reused".to_string() } else { format!("  Verilator: compiled in {:.1} s", b.secs) });
                let mut a = match plan.kind {
                    crate::vlt::Kind::Harness => harness::args(&crate::exec::fwd(&stim_f), spec.live.as_ref().map(|l| l.ctl.as_str()), &spec.vcd, &spec.vga_dir, if o.coarse_wave { harness::WAVE_COARSE_EVERY } else { 1 }),
                    crate::vlt::Kind::Timing | crate::vlt::Kind::Coverage => match &spec.live { Some(lv) => vec!["+similera_live".into(), format!("+similera_poll={}", lv.poll_ns.max(1))], None => vec![] },
                };
                a.extend(vlt_args.iter().cloned());
                (b.exe, a, "verilated")
            }
            Err(e) => {
                let stopped = cancel.map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed));
                for l in e.lines() { log(&format!("  {l}")); }
                res.msgs.push(bsim_msg("BSIM-001", Sev::Error, format!("compiling the design with Verilator failed: {}", e.lines().next().unwrap_or(""))));
                if stopped { res.stopped = Some(Stopped::Cancelled); }
                finish(&run, false); res.exit = 1; return Ok(res);
            }
        }
    } else {
        (tools.vvp.clone(), std::iter::once(s(&vvp_file)).chain(sd_args.iter().cloned()).collect(), "vvp")
    };
    let mut a: Vec<String> = vec!["-g2012".into(), format!("-D{SIM_DEFINE}"), "-s".into(), TB_MODULE.into(), "-o".into(), s(&vvp_file), "-I".into(), s(&cfg.dir), s(&res.tb)];
    match &o.netlist { Some((mapped, models)) => { a.push(s(mapped)); a.push(s(models)); } None => a.extend(cfg.designs.iter().map(|d| s(d))) }
    let (r, lines, _) = if vlt { (crate::exec::ExecResult { info: crate::exec::RunInfo { ok: true, rc: Some(0), secs: res.compile_s }, started: true, timed_out: false, cancelled: false, error: None }, vec![], false) }
        else { watched(&mut run, "iverilog", &tools.iverilog, &a, &cfg.dir, Some(std::time::Duration::from_secs(120)), cancel, None, false) };
    push(&mut res, "iverilog", &lines);
    res.compile_s = r.info.secs;
    if !r.info.ok {
        let why = r.error.clone().unwrap_or_else(|| if r.cancelled { "it was stopped".into() } else { format!("it exited with code {}", r.info.rc.map_or("none".into(), |c| c.to_string())) });
        res.msgs.push(bsim_msg("BSIM-001", Sev::Error, format!("compiling the design with the generated testbench failed: {why}")));
        // G-12: a forced name the design does not have (Icarus: "Could not find variable ``dut.x'' in ``similera_board_tb''")
        for f in spec.forces.iter().filter(|f| lines.iter().any(|(l, _)| l.contains(&format!("`dut.{f}'")))) {
            res.msgs.push(bsim_msg("BSIM-001", Sev::Error, format!("Force: `{f}` is not a signal of `{}` (a name inside an instance is written `instance.signal`; Check Design lists the names in the Force row)", p.top)));
        }
        if r.cancelled { res.stopped = Some(Stopped::Cancelled); }
        finish(&run, false); res.exit = 1; return Ok(res);
    }
    log(&format!("  compiled ({:.1} s); running ...", res.compile_s));
    let _sweep = (spec.live.is_some() && parts::has(&m, "vga") && crate::task::THREADS).then(|| PictureSweep::start(vga_dir.clone(), LIVE_PICTURE_BYTES));
    // simulate, with the VCD cap and Stop; a live run in Celox when it is chosen and takes the design
    let mut done = None;
    crate::celox::unused();
    if o.celox && spec.live.is_some() && !vlt && !net {
        let said: String = lines.iter().map(|(l, _)| format!("{l}\n")).collect();
        let why = match crate::celox::find(&tools.root) {
            None => format!("{} was not found in the tool bundle", crate::celox::EXE),
            Some(exe) => {
                let args = crate::celox::request(&cfg.build, &cfg.dir, &res.tb, &vvp_file, &cfg.designs, SIM_DEFINE, &said, o.vcd_cap)?;
                let x = watched(&mut run, "celox", &exe, &args, &cfg.dir, o.timeout, cancel, Some((&res.vcd, o.vcd_cap)), o.low_priority);
                if x.0.info.rc != Some(crate::celox::REFUSED) && x.0.started { done = Some(x); String::new() }
                else { x.0.error.clone().unwrap_or_else(|| crate::celox::refusal(x.1.iter().map(|l| l.0.as_str()))) }
            }
        };
        if done.is_none() { crate::celox::off(&why); log(&format!("  Celox does not run this design, so Icarus Verilog does: {why}")); }
    }
    let (r, lines, capped) = match done { Some(x) => x, None => watched(&mut run, sim_tool, &sim_exe, &sim_args, &cfg.dir, o.timeout, cancel, Some((&res.vcd, o.vcd_cap)), o.low_priority) };
    push(&mut res, "vvp", &lines);
    // the Quad-SPI flash: the run's writes become the project's flash state (also after Stop), its warnings the run's messages, its log goes
    // into the run folder
    if res.qspi.is_some() {
        match qspi::merge(&p.dir, &cfg.build) { Ok(n) => log(&format!("  Quad-SPI flash: {n} journal record(s) merged into {}", p.dir.join(qspi::STATE_DIR).display())), Err(e) => log(&format!("  Quad-SPI flash: {e}")) }
        if let (Some(rd), true) = (run.as_ref(), qspi_log.fs_is_file()) { let _ = crate::fsx::copy(&qspi_log, rd.dir.join(parts::QSPI_LOG)); }
    }
    let mut seen: Vec<&str> = vec![];
    for (l, _) in &lines {
        let Some(w) = l.trim_end().strip_prefix("SIMILERA qspi: ") else { continue };
        let w = w.split(" (at ").next().unwrap_or(w);
        if seen.contains(&w) { continue; }
        seen.push(w);
        res.msgs.push(bsim_msg("BSIM-007", Sev::Warning, format!("Quad-SPI flash: {w}")));
    }
    // the notes of the primitive models (lock, output frequencies, warnings) go to the log as they are
    for (l, _) in lines.iter().filter(|(l, _)| l.starts_with("SIMILERA ")) { log(l.trim_end()); }
    // the microSD card's warnings become the run's messages (each once); its log goes into the run folder
    let mut seen: Vec<&str> = vec![];
    for (l, _) in &lines {
        let Some(w) = l.trim_end().strip_prefix("SIMILERA sd: ") else { continue };
        if seen.contains(&w) { continue; }
        seen.push(w);
        res.msgs.push(bsim_msg("BSIM-005", Sev::Warning, format!("microSD card: {w}")));
    }
    if let (Some(rd), true) = (run.as_ref(), sd_log.fs_is_file()) { let _ = crate::fsx::copy(&sd_log, rd.dir.join(SD_LOG)); }
    // the XADC model's warnings (report 66), once each
    let mut seen: Vec<&str> = vec![];
    for (l, _) in &lines {
        let Some(w) = l.trim_end().strip_prefix("SIMILERA xadc: ") else { continue };
        let w = w.split(" (at ").next().unwrap_or(w);
        if seen.contains(&w) { continue; }
        seen.push(w);
        res.msgs.push(bsim_msg("BSIM-006", Sev::Warning, format!("XADC: {w}")));
    }
    if let (Some(rd), true) = (run.as_ref(), xadc_log.fs_is_file()) { let _ = crate::fsx::copy(&xadc_log, rd.dir.join(crate::xprims::XADC_LOG_BOARD)); }
    // the Ethernet PHY's warnings (once each) and notes; its log and journal into the run folder
    let mut seen: Vec<&str> = vec![];
    for (l, _) in &lines {
        let l = l.trim_end();
        let (w, sev) = match (l.strip_prefix("SIMILERA eth: "), l.strip_prefix("SIMILERA eth note: ")) { (Some(w), _) => (w, Sev::Warning), (_, Some(w)) => (w, Sev::Info), _ => continue };
        let w = w.split(" (at ").next().unwrap_or(w);
        if seen.contains(&w) { continue; }
        seen.push(w);
        res.msgs.push(bsim_msg("BSIM-008", sev, format!("Ethernet PHY: {w}")));
    }
    if let Some(rd) = run.as_ref() {
        if eth_log.fs_is_file() { let _ = crate::fsx::copy(&eth_log, rd.dir.join(eth::LOG)); }
        if eth_jnl.fs_is_file() { let _ = crate::fsx::copy(&eth_jnl, rd.dir.join(eth::JNL)); }
    }
    res.sim_s = r.info.secs;
    res.vcd_bytes = file_len(&res.vcd);
    res.map = m;
    let cap_txt = |c: u64| if c >= 1024 * 1024 { format!("{} MiB", c / (1024 * 1024)) } else { format!("{} bytes", crate::simnet::grp(c)) };
    if capped {
        res.stopped = Some(Stopped::Cap);
        res.msgs.push(bsim_msg("SIM-004", Sev::Error, format!("the board simulation's VCD passed the cap of {} ({} bytes written) and the simulation was stopped. Shorten the run, or raise the cap with the project key board_vcd_cap_mb.", cap_txt(o.vcd_cap), crate::simnet::grp(res.vcd_bytes))));
        finish(&run, false); res.exit = 1; return Ok(res);
    }
    if !r.info.ok {
        res.stopped = if r.cancelled { Some(Stopped::Cancelled) } else if r.timed_out { Some(Stopped::Timeout) } else { None };
        let why = match &res.stopped { Some(Stopped::Cancelled) => "it was stopped (Stop)".to_string(), Some(Stopped::Timeout) => "it took longer than the time limit and was stopped".into(), _ => r.error.clone().unwrap_or_else(|| format!("vvp exited with code {}", r.info.rc.map_or("none".into(), |c| c.to_string()))) };
        res.msgs.push(bsim_msg("BSIM-002", if res.stopped.is_some() { Sev::Warning } else { Sev::Error }, format!("the board simulation did not finish: {why}; the waveform so far is in {}", res.vcd.display())));
        finish(&run, false); res.exit = 1; return Ok(res);
    }
    if res.sim_s > 0.05 {
        let rate = res.cycles as f64 / res.sim_s as f64;
        res.rate = Some(rate);
        // start-up dominates short runs (1 ms of led4: 0.55 vs 1.68 million cycles per second [M]); only runs of 2 s or more set the estimate
        if res.sim_s >= MIN_RATE_SECS && !net { let _ = crate::fsx::write(cfg.build.join(rate_file(spec.engine)), format!("cycles_per_s={rate:.0}\n")); }
    }
    log(&format!("  finished: {:.1} s, VCD {} bytes", res.sim_s, crate::simnet::grp(res.vcd_bytes)));
    if parts::has(&res.map, "vga") {
        let ev = vga_index(&crate::fsx::read_to_string(vga_dir.join(VGA_INDEX)).unwrap_or_default());
        let frames: Vec<usize> = ev.iter().filter_map(|e| match e { VgaEvent::Frame { mode, .. } => Some(*mode), _ => None }).collect();
        match (frames.last(), ev.iter().rev().find_map(|e| match e { VgaEvent::Unknown { lines, hz, .. } => Some((*lines, *hz)), _ => None })) {
            (Some(m), _) => log(&format!("  VGA: {} frame(s), {} (in {})", frames.len(), VGA_MODES[*m].name, vga_dir.display())),
            (None, Some((l, hz))) => log(&format!("  VGA: sync timing not in the table ({l} lines per frame, {:.2} kHz lines)", hz as f64 / 1000.0)),
            (None, None) => log("  VGA: no whole frame (the first frame needs about two frame times: 33 ms at 640x480)"),
        }
    }
    finish(&run, true);
    crate::runlog::prune(&p.dir, cfg.keep_runs);
    Ok(res)
}

/// G-13 (report 64 section 6): the same board stimulus on the RTL and on the mapped netlist, and the board outputs of the two runs compared 1 ps
/// before each rising edge of the board clock (the first edge is not compared: the power-up state can be x in the netlist only). Catches what
/// synthesis changes (a latch, an uninitialised register, a simulation-only construct) before the board; it has no delays, so timing problems,
/// metastability and real bounce are not caught.
#[derive(Clone, Debug, Default)]
pub struct NetCompare {
    pub rtl: BoardRun,
    pub net: Option<BoardRun>,
    pub mapped: std::path::PathBuf,
    pub compare: Option<crate::simnet::Compare>,
    pub synth_s: f32,
    pub msgs: Vec<crate::messages::Msg>,
    pub exit: i32,
}

/// The board outputs the compare looks at: the mapped output ports that are dumped (never the VGA lines).
pub fn compared_outputs(m: &BoardMap) -> Vec<String> {
    let dumped: Vec<String> = dump_list(m, false).into_iter().map(|x| x.trim_start_matches(&format!("{TB_MODULE}.")).to_string()).collect();
    m.ports.iter().filter(|p| !p.input && dumped.contains(&p.name)).map(|p| p.name.clone()).collect()
}

/// Sample times (ps) of the compare: 1 ps before each rising edge of the board clock (it starts low at 0 and rises after half a period).
pub fn edge_times_ps(m: &BoardMap, run_ns: u64) -> Vec<u64> {
    let mhz = if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 };
    let half = (500_000.0 / mhz).round() as u64;
    let end = run_ns.saturating_mul(1000);
    (0..).map(|k: u64| (2 * k + 1) * half).take_while(|t| *t <= end).map(|t| t - 1).collect()
}

/// The overrides as the numbers that Yosys takes (`2*8` -> `16`): the netlist of a compare is built with the same values as the RTL run.
fn netlist_params(ov: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    ov.iter().map(|(n, v)| crate::project::eval_expr(v, &[]).map(|x| (n.clone(), x.to_string()))
        .ok_or_else(|| format!("the value `{v}` of `{n}` cannot be used for the mapped netlist: write it as a number"))).collect()
}

pub fn run_netlist_compare(p: &Project, b: &BoardPack, spec: &SimSpec, tools: &crate::bundle::Tools, o: &RunOpts, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<NetCompare, String> {
    use crate::messages::Sev;
    let mut out = NetCompare::default();
    let m = map(p, b);
    if m.clock.is_none() { return Err("the design has no input on the board clock: the compare samples at its edges".into()); }
    let outs = compared_outputs(&m);
    if outs.is_empty() { return Err("the design has no board output that the board simulation records (VGA lines go to the monitor model and are not compared)".into()); }
    // what the netlist run refuses is refused before the RTL run and the synthesis
    if spec.engine == Engine::Verilator { return Err("the netlist run uses Icarus: choose the Icarus engine".into()); }
    let params = netlist_params(&spec.overrides)?;
    if !prims_of(p).is_empty() { return Err(format!("the design uses {}; the board simulator models them only for the RTL run, so the netlist run is not offered for it", prims_of(p).join(", "))); }
    // 1. RTL
    log("1/3 RTL run on the board ...");
    out.rtl = run(p, b, spec, tools, &RunOpts { netlist: None, ..o.clone() }, cancel, log)?;
    if out.rtl.exit != 0 { out.msgs = out.rtl.msgs.clone(); out.exit = 1; return Ok(out); }
    // 2. the mapped netlist (Yosys)
    log("2/3 Yosys: the mapped netlist ...");
    let cfg = crate::flow::Cfg::from_project(p, tools);
    let mut srun = if o.record { crate::runlog::Run::create(&p.dir, "Mapped netlist for the board simulation", &p.top).ok() } else { None };
    let (ys, args) = crate::simnet::netlist_script(p, tools, &cfg, &p.top, &params, srun.as_ref().map(|r| r.dir.as_path()))?;
    out.mapped = cfg.build.join(format!("{}_mapped.v", p.top));
    let _ = crate::fsx::remove_file(&out.mapped);
    let (mut r, mut lines, _) = watched(&mut srun, "yosys", &tools.yosys, &args, &cfg.dir, Some(std::time::Duration::from_secs(600)), cancel, None, false);
    out.synth_s = r.info.secs;
    let blocks = if r.info.ok { crate::simnet::blocks_without_model(&out.mapped) } else { vec![] };
    if !blocks.is_empty() {
        log(&crate::simnet::blocks_note(&blocks));
        crate::simnet::without_blocks(&ys)?;
        let _ = crate::fsx::remove_file(&out.mapped);
        (r, lines, _) = watched(&mut srun, "yosys", &tools.yosys, &args, &cfg.dir, Some(std::time::Duration::from_secs(600)), cancel, None, false);
        out.synth_s += r.info.secs;
        let left = crate::simnet::blocks_without_model(&out.mapped);
        if !left.is_empty() { if let Some(rr) = srun.as_ref() { rr.finish("failed", None); } return Err(crate::simnet::blocks_refusal(&left)); }
    }
    if let Some(rr) = srun.as_ref() { rr.finish(if r.info.ok { "ok" } else { "failed" }, None); }
    if !r.info.ok || !out.mapped.fs_is_file() {
        let mut pz = crate::messages::Parser::new("yosys");
        for (t, n) in &lines { if let Some(mm) = pz.feed(t, &now_hms(), *n) { if mm.sev == Sev::Error { out.msgs.push(mm); } } }
        out.msgs.push(bsim_msg("BSIM-001", Sev::Error, "writing the mapped netlist failed (Yosys); see the run folder".into()));
        out.exit = 1; return Ok(out);
    }
    crate::simnet::write_params(&out.mapped, &p.top, &params)?;
    if !params.is_empty() { log(&format!("  simulation only: the netlist is built with {}", params.iter().map(|(n, v)| format!("{n} = {v}")).collect::<Vec<_>>().join(", "))); }
    log(&format!("  netlist written ({:.1} s): {}", out.synth_s, out.mapped.display()));
    // 3. the netlist on the same stimulus
    log("3/3 netlist run on the board ...");
    let models = crate::simnet::sim_models(p, tools)?;
    let nr = run(p, b, spec, tools, &RunOpts { netlist: Some((out.mapped.clone(), models)), ..o.clone() }, cancel, log)?;
    let failed = nr.exit != 0;
    out.msgs.extend(nr.msgs.iter().cloned());
    let (rv, nv) = (crate::simnet::read_vcd(&out.rtl.vcd), if failed { Err(String::new()) } else { crate::simnet::read_vcd(&nr.vcd) });
    out.net = Some(nr);
    if failed { out.exit = 1; return Ok(out); }
    let (rv, nv) = (rv?, nv?);
    let times = edge_times_ps(&m, spec.run_ns);
    let skip = 1.min(times.len());
    let c = crate::simnet::compare_at(&rv, &nv, &outs, &times[skip..], skip);
    for (sig, which) in &c.absent { let mut mm = bsim_msg("SIM-003", Sev::Error, format!("output `{sig}` is missing from the {which} VCD; nothing was compared")); mm.key = "signal-absent".into(); out.msgs.push(mm); }
    if c.absent.is_empty() && c.n_mismatches > 0 {
        // the first difference with known values on both sides says the most; an RTL value that is still x (never assigned yet) comes second
        let f = c.first_known.as_ref().or(c.first()).unwrap();
        let xnote = if c.first_known.as_ref().map_or(false, |k| Some(k) != c.first()) { format!(" (before that, from {} ns, the RTL value is unknown where the netlist has one)", c.first().unwrap().t_ps / 1000) } else { String::new() };
        let mut mm = bsim_msg("SIM-002", Sev::Important, format!("on the board, the mapped netlist differs from the RTL: {} is {} instead of {} at {} ns (clock edge {}){xnote}; {} differing samples in all. Synthesis built something other than what the RTL simulation shows: look for an incomplete sensitivity list, a latch, a register without a reset or initial value, or code that only simulation runs",
            f.signal, f.net, f.rtl, f.t_ps / 1000, f.edge, c.n_mismatches));
        mm.key = "netlist-mismatch".into();
        out.msgs.push(mm);
    }
    out.exit = if c.ok() { 0 } else { 1 };
    out.compare = Some(c);
    Ok(out)
}

/// The 7-series primitives the design uses and does not define (their models go into the testbench).
/// The flash model for students' testbenches is not one: a board run has the `qspi-flash` part's model instead (report 67).
fn prims_of(p: &Project) -> Vec<&'static str> {
    crate::xprims::needed(&design_srcs(p)).into_iter().filter(|x| *x != crate::xprims::QSPI_FLASH && *x != crate::xprims::ETH_PHY).collect()
}
/// The texts of the project's design sources.
fn design_srcs(p: &Project) -> Vec<&str> { p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| d.text.as_str()).collect() }

/// The design sources Verilator compiles, with their text (the project's, so unsaved edits count: the build state follows the editor).
pub fn vlt_sources(p: &Project, cfg: &crate::flow::Cfg) -> Vec<(std::path::PathBuf, String)> {
    let ok = |d: &&crate::project::Doc| d.kind == Kind::Design && d.path.extension().map_or(false, |e| e.eq_ignore_ascii_case("v") || e.eq_ignore_ascii_case("sv"));
    cfg.designs.iter().cloned().zip(p.docs.iter().filter(ok).map(|d| d.text.clone())).collect()
}

/// The key of the texts a board run reads (U-1): each design source (`.v`/`.sv`, name and text, the files `vlt_sources` takes) and the
/// constraints file the map uses (`map`). The GUI stores it when a run starts; a different key later means the sources changed since that run.
pub fn sources_key(p: &Project) -> String {
    let ok = |d: &&crate::project::Doc| d.kind == Kind::Design && d.path.extension().map_or(false, |e| e.eq_ignore_ascii_case("v") || e.eq_ignore_ascii_case("sv"));
    let mut texts: Vec<&str> = vec![];
    for d in p.docs.iter().filter(ok) { texts.push(&d.name); texts.push(&d.text); }
    let xdc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
    texts.push("xdc");
    texts.push(xdc.map_or("", |d| d.text.as_str()));
    let bb = crate::breadboard::Doc::load(&p.dir).and_then(|d| d.ok()).map(|d| d.text()).unwrap_or_default();
    if !bb.is_empty() { texts.push(&bb); }
    crate::vlt::key(&texts)
}

/// The Verilator testbench of the design (with the primitive models), which depends only on the design, the board and the overrides; and the
/// primitives it models.
pub fn vlt_tb(p: &Project, m: &BoardMap, build: &Path, overrides: &[(String, String)]) -> Result<(String, Vec<&'static str>), String> {
    let f = |n: &str| crate::exec::fwd(&build.join(n));
    let spec = SimSpec { engine: Engine::Verilator, overrides: overrides.to_vec(), vcd: f("board.vcd"), mic_file: f("board_mic.hex"), vga_dir: f(VGA_DIR),
                         stim_file: f("board_stim.txt"), ctl_file: f("board_live.txt"), build: crate::exec::fwd(build), ..Default::default() };
    let mut tb = testbench(m, &spec)?;
    let prims = prims_of(p);
    if !prims.is_empty() { tb.push_str(&crate::xprims::models_cfg(&prims, &parts::prim_cfg(m, &crate::exec::fwd(build), false, &design_srcs(p)))); }
    Ok((tb, prims))
}

/// What the Verilator build of a design is: the fast harness when the design allows it (and an earlier build did not find delays), else the
/// timing testbench.
pub struct VltPlan { pub kind: crate::vlt::Kind, pub top_text: String, pub top: &'static str, pub main: Option<String>, pub prims: Vec<&'static str>, pub key: String,
                     /** report 74: a profile-guided build of the harness (project key `board_pgo=1`) */ pub pgo: bool }

/// The project key that asks for a profile-guided (PGO) build of the Verilator harness (report 74): `board_pgo=1`.
pub const PGO_KEY: &str = "board_pgo";
/// Whether `p` asks for a PGO build of its Verilator harness.
pub fn pgo_of(p: &Project) -> bool { p.get(PGO_KEY).map_or(false, |v| v.trim() == "1") }

/// The marker of a harness build that found delays (the timing testbench is used for that design from then on).
fn timing_marker(cache: &Path, harness_key: &str) -> std::path::PathBuf { cache.join(format!("{harness_key}.timing")) }

/// The plan of `p`'s Verilator build (`force_timing`: skip the harness).
pub fn vlt_plan(p: &Project, m: &BoardMap, build: &Path, overrides: &[(String, String)], vt: &crate::vlt::VltTools, srcs: &[(std::path::PathBuf, String)],
                force_timing: bool) -> Result<VltPlan, String> {
    use crate::vlt::Kind as K;
    let prims = prims_of(p);
    if !force_timing && harness::eligible(m, &prims).is_ok() {
        // the clock cores' edges, and STARTUPE2's CFGMCLK when the design connects it (report 67), come from the C++ loop
        let pll = crate::xprims::has_clock_core(&prims) || (prims.contains(&"STARTUPE2") && crate::xprims::cfgmclk_used(&design_srcs(p)));
        // report 74: the harness runs in the project folder and names the build folder relative to it (the model files: microphone, card,
        // flash, XADC), so the program does not depend on where the project is and a sample's program can ship built (`prebuilt/`)
        let hb = if build == p.dir.join("build") { "build".to_string() } else { crate::exec::fwd(build) };
        let mut top_text = harness::wrapper(m, overrides, &hb, pll);
        if !prims.is_empty() { top_text.push_str(&crate::xprims::harness_models(&prims, &parts::prim_cfg(m, &hb, true, &design_srcs(p)))); }
        let mut main = harness::main_cpp(m, pll);
        let pgo = pgo_of(p);
        // a PGO build is another program: the line puts it under its own cache key
        if pgo { main.push_str("// SIMILERA: profile-guided build (board_pgo=1)\n"); }
        let key = crate::vlt::design_key(vt, K::Harness, &format!("{top_text}{main}"), srcs);
        if !timing_marker(&build.join("vlt"), &key).fs_is_file() {
            return Ok(VltPlan { kind: K::Harness, top_text, top: harness::TOP, main: Some(main), prims, key, pgo });
        }
    }
    let (tb, prims) = vlt_tb(p, m, build, overrides)?;
    let key = crate::vlt::design_key(vt, K::Timing, &tb, srcs);
    Ok(VltPlan { kind: K::Timing, top_text: tb, top: TB_MODULE, main: None, prims, key, pgo: false })
}

/// Build the plan's program (its top written to `top_file`); when the harness finds delays, mark the design and build the timing testbench
/// instead (rewriting `top_file`).
fn vlt_build_plan(p: &Project, m: &BoardMap, build: &Path, overrides: &[(String, String)], vt: &crate::vlt::VltTools, srcs: &[(std::path::PathBuf, String)],
                  plan: VltPlan, top_file: &Path, include: &Path, run: &mut Option<crate::runlog::Run>, cancel: Option<&std::sync::atomic::AtomicBool>,
                  log: &mut dyn FnMut(&str)) -> Result<(crate::vlt::Built, VltPlan), String> {
    let cache = build.join("vlt");
    crate::fsx::write(top_file, &plan.top_text).map_err(|e| format!("cannot write {}: {e}", top_file.display()))?;
    if plan.kind == crate::vlt::Kind::Harness && !crate::vlt::exe_path(&cache, &plan.key).fs_is_file() {
        if let Some(b) = use_prebuilt(p, &plan, srcs, &cache, log) { return Ok((b, plan)); }
    }
    match crate::vlt::build_pgo(vt, plan.kind, &cache, top_file, plan.top, plan.main.as_deref(), srcs, include, plan.pgo, run, cancel, log) {
        Err(e) if plan.kind == crate::vlt::Kind::Harness && e.starts_with(crate::vlt::NEEDS_TIMING) => {
            log(&format!("  Verilator: {e}; building the timing testbench (slower) instead"));
            let _ = crate::fsx::create_dir_all(&cache);
            let _ = crate::fsx::write(timing_marker(&cache, &plan.key), e.as_bytes());
            let tp = vlt_plan(p, m, build, overrides, vt, srcs, true)?;
            crate::fsx::write(top_file, &tp.top_text).map_err(|e| format!("cannot write {}: {e}", top_file.display()))?;
            let b = crate::vlt::build(vt, tp.kind, &cache, top_file, tp.top, None, srcs, include, run, cancel, log)?;
            Ok((b, tp))
        }
        r => r.map(|b| (b, plan)),
    }
}

/// A sample's Verilator program built with the bundle (report 74): `<project>/prebuilt/sim.exe`, and `prebuilt/manifest.txt` with its key.
pub const PREBUILT_DIR: &str = "prebuilt";

/// The key of a prebuilt harness program: what the program is made from, without the paths and the tools of the PC that built it (the
/// program is linked statically and needs no tools): SIMILERA's version, the harness top and C++ (the protocol, the model files relative to
/// the project folder, the PGO choice), and each design source (its path relative to the project folder, its text with LF line ends).
pub fn prebuilt_key(p: &Project, plan: &VltPlan, srcs: &[(std::path::PathBuf, String)]) -> String {
    let mut t = vec![format!("SIMILERA {}", env!("CARGO_PKG_VERSION")), format!("{:?}", plan.kind), plan.top_text.replace("\r\n", "\n"),
                     plan.main.clone().unwrap_or_default().replace("\r\n", "\n"), format!("-D{SIM_DEFINE}")];
    for (path, text) in srcs {
        t.push(path.strip_prefix(&p.dir).map(crate::exec::fwd).unwrap_or_else(|_| path.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string())));
        t.push(text.replace("\r\n", "\n"));
    }
    crate::vlt::key(&t.iter().map(|s| s.as_str()).collect::<Vec<_>>())
}

/// The prebuilt program of `p` when its manifest names this plan's key (else None: the design was changed, or another board or version).
fn prebuilt_for(p: &Project, plan: &VltPlan, srcs: &[(std::path::PathBuf, String)]) -> Option<std::path::PathBuf> {
    if plan.kind != crate::vlt::Kind::Harness { return None; }
    let d = p.dir.join(PREBUILT_DIR);
    let man = crate::fsx::read_to_string(d.join("manifest.txt")).ok()?;
    let k = man.lines().find_map(|l| l.trim().strip_prefix("key="))?.trim().to_string();
    (k == prebuilt_key(p, plan, srcs) && d.join("sim.exe").fs_is_file()).then(|| d.join("sim.exe"))
}

/// Put the prebuilt program into the build cache under the plan's key (the first build of an unchanged sample needs no compiler).
fn use_prebuilt(p: &Project, plan: &VltPlan, srcs: &[(std::path::PathBuf, String)], cache: &Path, log: &mut dyn FnMut(&str)) -> Option<crate::vlt::Built> {
    let src = prebuilt_for(p, plan, srcs)?;
    let exe = crate::vlt::exe_path(cache, &plan.key);
    let ok = exe.parent().map_or(false, |d| crate::fsx::create_dir_all(d).is_ok()) && crate::fsx::copy(&src, &exe).is_ok();
    if !ok { log("  Verilator: the sample's prebuilt program could not be copied; building it"); return None; }
    if let Some(d) = exe.parent() { let _ = crate::fsx::write(d.join("used"), ""); }
    log("  Verilator: the sample's prebuilt program is used (built with the SIMILERA bundle; no build needed until the design is changed)");
    Some(crate::vlt::Built { exe, cached: true, secs: 0.0, kind: plan.kind })
}

/// `similera-cli vlt-prebuild <project-dir> [--bundle <dir>]` (make-bundle, report 74): build the project's Verilator harness (with its PGO
/// choice) and put it into `<project>/prebuilt` with its manifest; the build's `build/` and `runs/` folders are removed after.
pub fn prebuild_cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|d| !d.starts_with("--")) else { eprintln!("usage: similera-cli vlt-prebuild <project-dir> [--bundle <dir>]"); return 2 };
    let explicit = a.iter().position(|x| x == "--bundle").and_then(|i| a.get(i + 1)).map(std::path::PathBuf::from);
    let Some(bd) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let r = (|| -> Result<String, String> {
        let p = Project::load(Path::new(dir))?;
        let board = BoardPack::for_part(&p.part).ok_or_else(|| format!("no shipped board for part {}", p.part))?;
        let tools = crate::bundle::Tools::from_bundle(&bd);
        let b = vlt_build(&p, &board, &[], &tools, None, &mut |l| println!("{l}"))?;
        if b.kind != crate::vlt::Kind::Harness { return Err("the design needs the timing testbench: only the harness program can ship".into()); }
        let vt = crate::vlt::find(&tools.root)?;
        let cfg = crate::flow::Cfg::base(&p, &tools);
        let srcs = vlt_sources(&p, &cfg);
        let plan = vlt_plan(&p, &map(&p, &board), &cfg.build, &[], &vt, &srcs, false)?;
        let k = prebuilt_key(&p, &plan, &srcs);
        let d = p.dir.join(PREBUILT_DIR);
        crate::fsx::create_dir_all(&d).map_err(|e| e.to_string())?;
        crate::fsx::copy(&b.exe, d.join("sim.exe")).map_err(|e| format!("cannot copy the program: {e}"))?;
        crate::fsx::write(d.join("manifest.txt"), format!("# The Verilator program of this sample, built with the SIMILERA bundle (similera-cli vlt-prebuild, report 74).\r\n# SIMILERA uses it while the design is unchanged; after a change it builds the program on this PC.\r\nkey={k}\r\nsimilera={}\r\nboard={}\r\npgo={}\r\n", env!("CARGO_PKG_VERSION"), board.id, pgo_of(&p) as u8)).map_err(|e| e.to_string())?;
        for f in ["build", "runs"] { let _ = crate::fsx::remove_dir_all(p.dir.join(f)); }
        Ok(k)
    })();
    match r { Ok(k) => { println!("prebuilt: {} (key {k})", Path::new(dir).join(PREBUILT_DIR).join("sim.exe").display()); 0 } Err(e) => { eprintln!("{e}"); 1 } }
}

/// Whether the Verilator program of the design is built (for the Build button): the tools, and the program that a build makes or made.
#[derive(Clone, Debug, PartialEq)]
pub struct VltStatus { pub tools: crate::vlt::VltTools, pub exe: std::path::PathBuf, pub built: bool, pub kind: crate::vlt::Kind }

/// The build state of `p` (its text in memory) with these overrides; Err: the tools are missing or the testbench cannot be made.
pub fn vlt_status(p: &Project, b: &BoardPack, overrides: &[(String, String)], tools: &crate::bundle::Tools) -> Result<VltStatus, String> {
    if let Some(a) = crate::breadboard::verilog::applied(p, b) { let a = a?; return vlt_status(&a.project, &a.pack, overrides, tools); }
    let vt = crate::vlt::find(&tools.root)?;
    let cfg = crate::flow::Cfg::base(p, tools);
    check_top_overrides(p, overrides)?;
    let plan = vlt_plan(p, &map(p, b), &cfg.build, overrides, &vt, &vlt_sources(p, &cfg), false)?;
    let exe = crate::vlt::exe_path(&cfg.build.join("vlt"), &plan.key);
    let built = exe.fs_is_file() || prebuilt_for(p, &plan, &vlt_sources(p, &cfg)).is_some();
    Ok(VltStatus { built, tools: vt, exe, kind: plan.kind })
}

fn check_top_overrides(p: &Project, overrides: &[(String, String)]) -> Result<(), String> {
    if overrides.is_empty() { return Ok(()); }
    let text = p.docs.iter().find(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|x| *x == p.top)).map(|d| d.text.clone()).unwrap_or_default();
    check_overrides(&top_params(&text, &p.top), overrides)
}

/// Build the Verilator program of `p` (Build in Verilator mode): write the testbench, verilate, compile and link (or find it built).
pub fn vlt_build(p: &Project, b: &BoardPack, overrides: &[(String, String)], tools: &crate::bundle::Tools, cancel: Option<&std::sync::atomic::AtomicBool>,
                 log: &mut dyn FnMut(&str)) -> Result<crate::vlt::Built, String> {
    if let Some(a) = crate::breadboard::verilog::applied(p, b) { let a = a?; crate::breadboard::verilog::write(&a)?; return vlt_build(&a.project, &a.pack, overrides, tools, cancel, log); }
    let vt = crate::vlt::find(&tools.root)?;
    let cfg = crate::flow::Cfg::base(p, tools);
    check_top_overrides(p, overrides)?;
    crate::fsx::create_dir_all(&cfg.build).map_err(|e| format!("cannot create {}: {e}", cfg.build.display()))?;
    let m = map(p, b);
    let srcs = vlt_sources(p, &cfg);
    let plan = vlt_plan(p, &m, &cfg.build, overrides, &vt, &srcs, false)?;
    if !plan.prims.is_empty() { log(&format!("simulation models added for {} (SIMILERA's behavioural models, not the silicon)", plan.prims.join(", "))); }
    let tbf = cfg.build.join("board_tb.v");
    let mut run = crate::runlog::Run::create(&p.dir, "Board-level simulation: Verilator build", &p.top).ok();
    let r = vlt_build_plan(p, &m, &cfg.build, overrides, &vt, &srcs, plan, &tbf, &cfg.dir, &mut run, cancel, log);
    if let Some(rr) = run.as_ref() { rr.save_input(&tbf, None); rr.finish(if r.is_ok() { "ok" } else { "failed" }, None); }
    let (b, plan) = r?;
    log(&format!("  Verilator: {}", match plan.kind { crate::vlt::Kind::Harness => "fast path (the clock and the inputs driven from C++)", crate::vlt::Kind::Timing | crate::vlt::Kind::Coverage => "timing testbench (the design has delays or clock models)" }));
    Ok(b)
}

/// Value of each mapped output port at the end of the VCD (for the command line and the tests): `(port, text)`.
pub fn final_outputs(r: &BoardRun) -> Vec<(String, String)> {
    let Ok(text) = crate::fsx::read_to_string(&r.vcd) else { return vec![] };
    let Ok(v) = crate::vcd::parse(&text) else { return vec![] };
    let mut out = vec![];
    for p in r.map.ports.iter().filter(|p| !p.input && r.map.bits.iter().any(|b| b.port == p.name)) {
        if let Some(i) = v.find(&p.name, None) {
            let val = v.ch[i].last().map(|x| x.1).unwrap_or_default();
            out.push((p.name.clone(), crate::vcd::vec_text(val, p.width)));
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------------------------------- replay (B3)
/// A finished run read back for the picture (GS-21 slice a, report 55 slice B3): the value of every mapped port bit at any simulated time,
/// from the run's VCD. The picture draws what this returns, under the stamp "Simulation, not the board".
pub struct Replay {
    pub map: BoardMap,
    vcd: crate::vcd::Vcd,
    /// port name -> VCD variable
    var: BTreeMap<String, usize>,
    /// last simulated time (ns): the run length, or the VCD's last time stamp if later
    pub end_ns: u64,
    /// report 63 step B: per resource, the level changes of its port bit (time ns, level), built on first use and extended with what `feed`
    /// added (the number of the VCD's changes of the port already read)
    edges: BTreeMap<String, (usize, Vec<(u64, crate::value4::Bit4)>)>,
}

/// Default window of the seven-segment persistence model (ns simulated) and its threshold (report 55 section 3; chosen, to be tuned [I]).
pub const PERSIST_WINDOW_NS: u64 = 16_000_000;
pub const PERSIST_THRESHOLD: f64 = 0.25;

fn level(b: bool) -> crate::value4::Bit4 { if b { crate::value4::Bit4::H } else { crate::value4::Bit4::L } }

/// The level at `t_ns` in a list of level changes (`Replay::edges`): X before the first.
pub fn level_in(edges: &[(u64, crate::value4::Bit4)], t_ns: u64) -> crate::value4::Bit4 {
    let k = edges.partition_point(|e| e.0 <= t_ns);
    if k == 0 { crate::value4::Bit4::X } else { edges[k - 1].1 }
}

impl Replay {
    pub fn new(map: BoardMap, vcd: crate::vcd::Vcd, run_ns: u64) -> Replay {
        let mut var = BTreeMap::new();
        for p in &map.ports {
            if let Some(i) = vcd.find(&p.name, Some(TB_MODULE)).or_else(|| vcd.find(&p.name, None)) { var.insert(p.name.clone(), i); }
        }
        let end_ns = (vcd.end_ns().round() as u64).max(run_ns);
        Replay { map, vcd, var, end_ns, edges: BTreeMap::new() }
    }
    /// The level changes of the port bit on resource `res` (time ns, level; the first entry is its first value), from the cache: built the
    /// first time, then extended by what the VCD gained since (a live run's `feed`). `None` when no port bit is on `res` or its port is not in
    /// the VCD. Search it with `partition_point` (`level_in`).
    pub fn edges(&mut self, res: &str) -> Option<&[(u64, crate::value4::Bit4)]> {
        let b = self.map.by_res(res)?;
        let (&i, bit) = (self.var.get(&b.port)?, b.index.unwrap_or(0) as u8);
        let ps = self.vcd.ps_per_unit;
        let ch = &self.vcd.ch[i];
        let e = self.edges.entry(res.to_string()).or_default();
        if e.0 < ch.len() {
            for c in &ch[e.0..] {
                let v = c.1.bit(bit);
                if e.1.last().map_or(true, |l| l.1 != v) { e.1.push(((c.0 as f64 * ps / 1000.0).round() as u64, v)); }
            }
            e.0 = ch.len();
        }
        Some(&e.1)
    }
    pub fn from_text(map: BoardMap, text: &str, run_ns: u64) -> Result<Replay, String> { Ok(Replay::new(map, crate::vcd::parse(text)?, run_ns)) }
    /// Live mode: reads the next piece of the VCD being written (whole time steps, see `vcd::feed`) into this replay, so each read costs what
    /// was added, not the whole run. Returns the times (ns) of the new output changes, ascending, without duplicates.
    pub fn feed(&mut self, rd: &mut crate::vcd::Reader, text: &str) -> Result<Vec<u64>, String> {
        let outs: Vec<usize> = self.map.ports.iter().filter(|p| !p.input).filter_map(|p| self.var.get(&p.name).copied()).collect();
        let before: Vec<usize> = outs.iter().map(|&i| self.vcd.ch[i].len()).collect();
        crate::vcd::feed(&mut self.vcd, rd, text)?;
        self.end_ns = self.end_ns.max(self.vcd.end_ns().round() as u64);
        let mut v: Vec<u64> = outs.iter().zip(before).flat_map(|(&i, b)| self.vcd.ch[i][b..].iter().map(|c| self.ns(c.0))).collect();
        v.sort_unstable(); v.dedup();
        Ok(v)
    }
    /// The replay of a finished run (reads its VCD).
    pub fn of_run(r: &BoardRun, run_ns: u64) -> Result<Replay, String> {
        let b = crate::fsx::read(&r.vcd).map_err(|e| format!("cannot read {}: {e}", r.vcd.display()))?;
        Replay::from_text(r.map.clone(), &String::from_utf8_lossy(&b), run_ns).map_err(|e| format!("{}: {e}", r.vcd.display()))
    }
    fn units(&self, t_ns: u64) -> u64 { (t_ns as f64 * 1000.0 / self.vcd.ps_per_unit + 1e-6).floor() as u64 }
    fn ns(&self, u: u64) -> u64 { (u as f64 * self.vcd.ps_per_unit / 1000.0).round() as u64 }
    /// Is the port of `b` in the VCD (mapped and dumped)?
    pub fn has(&self, b: &MapBit) -> bool { self.var.contains_key(&b.port) }
    /// Value of port bit `b` at `t_ns`: X before its first change and when its port is not in the VCD.
    pub fn bit_at(&self, b: &MapBit, t_ns: u64) -> crate::value4::Bit4 {
        let Some(&i) = self.var.get(&b.port) else { return crate::value4::Bit4::X };
        let ch = &self.vcd.ch[i];
        let k = ch.partition_point(|c| c.0 <= self.units(t_ns));
        if k == 0 { crate::value4::Bit4::X } else { ch[k - 1].1.bit(b.index.unwrap_or(0) as u8) }
    }
    /// Value of the port bit on board resource `res` at `t_ns` (`None` if no port bit is on it).
    pub fn res_at(&self, res: &str, t_ns: u64) -> Option<crate::value4::Bit4> { self.map.by_res(res).map(|b| self.bit_at(b, t_ns)) }
    /// The last `n` times at or before `t_ns` at which bit `b` went to level `l` (newest first): a digit enable's activations, from which the
    /// display's scan period is read.
    pub fn activations(&self, b: &MapBit, l: bool, t_ns: u64, n: usize) -> Vec<u64> {
        let Some(&i) = self.var.get(&b.port) else { return vec![] };
        let ch = &self.vcd.ch[i];
        let bit = b.index.unwrap_or(0) as u8;
        let mut out = vec![];
        let mut k = ch.partition_point(|c| c.0 <= self.units(t_ns));
        while k > 0 && out.len() < n {
            k -= 1;
            let now = ch[k].1.bit(bit) == level(l);
            let before = k > 0 && ch[k - 1].1.bit(bit) == level(l);
            if now && !before { out.push(self.ns(ch[k].0)); }
        }
        out
    }
    /// Whether segment `seg` of the digit enabled by `an` looks lit at `t_ns` (the seven-segment persistence model, polish 2026-12-07): the
    /// window is two scan periods of the digit (the time between its last two activations), at most `window_ns`; the segment is lit when the
    /// digit is enabled for at least 1 % of the window and the segment is on for more than `threshold` of the time the digit is enabled. Judged
    /// against the digit's own share, an eight-digit display (each digit on 1/8 of the time) lights as well as a two-digit one.
    pub fn segment_lit(&self, seg: &MapBit, ls: bool, an: &MapBit, la: bool, t_ns: u64, window_ns: u64, threshold: f64) -> bool {
        let on = self.activations(an, la, t_ns, 2);
        let w = if on.len() == 2 { (2 * (on[0] - on[1])).clamp(1, window_ns.max(1)) } else { window_ns };
        let t0 = t_ns.saturating_sub(w);
        if t_ns <= t0 { return self.bit_at(seg, t_ns) == level(ls) && self.bit_at(an, t_ns) == level(la); }
        let share = self.both_fraction(an, la, an, la, t0, t_ns);
        share >= 0.01 && self.both_fraction(seg, ls, an, la, t0, t_ns) > threshold * share
    }
    /// The duty cycle of bit `b` at level `l` at `t_ns` when it is pulsing (Q7, author 2026-12-09: an RGB LED driven by PWM shows its
    /// time-averaged brightness, as the eye sees it): `Some(d)` when the bit went to `l` at least twice in the `window_ns` before `t_ns`,
    /// averaged over two periods (twice the time between its last two activations, at most `window_ns`); `None` for a steady bit, which the
    /// picture shows at its level at `t_ns` (so a colour changed by a button shows at once, not after a window).
    pub fn pwm_duty(&self, b: &MapBit, l: bool, t_ns: u64, window_ns: u64) -> Option<f64> {
        let on = self.activations(b, l, t_ns, 2);
        if on.len() < 2 || t_ns - on[1] > window_ns { return None; }
        let w = (2 * (on[0] - on[1])).clamp(1, window_ns.max(1));
        Some(self.both_fraction(b, l, b, l, t_ns.saturating_sub(w), t_ns))
    }
    /// Fraction of `[t0, t1]` during which bit `a` is at level `la` and bit `b` at level `lb` (the seven-segment persistence model: a segment of a
    /// multiplexed display looks lit when its digit enable and its segment are both active for a large enough part of the window). An empty
    /// window gives the instant value at `t0` (1.0 or 0.0).
    pub fn both_fraction(&self, a: &MapBit, la: bool, b: &MapBit, lb: bool, t0: u64, t1: u64) -> f64 {
        let on = |t: u64| self.bit_at(a, t) == level(la) && self.bit_at(b, t) == level(lb);
        if t1 <= t0 { return if on(t0) { 1.0 } else { 0.0 }; }
        let mut pts = vec![t0, t1];
        let (u0, u1) = (self.units(t0), self.units(t1));
        for port in [&a.port, &b.port] {
            if let Some(&i) = self.var.get(port) {
                let ch = &self.vcd.ch[i];
                let (k0, k1) = (ch.partition_point(|c| c.0 <= u0), ch.partition_point(|c| c.0 < u1));
                pts.extend(ch[k0..k1.max(k0)].iter().map(|c| self.ns(c.0)).filter(|t| *t > t0 && *t < t1));
            }
        }
        pts.sort_unstable(); pts.dedup();
        let lit: u64 = pts.windows(2).filter(|w| on(w[0])).map(|w| w[1] - w[0]).sum();
        lit as f64 / (t1 - t0) as f64
    }
    /// The bytes on the serial line of resource `res` (GS-21u: `uart_rxd_out` for what the design sends) at `baud`, 8N1; `None` when no port bit
    /// is on `res` or its port is not in the VCD.
    pub fn serial(&self, res: &str, baud: u32) -> Option<Vec<SerialByte>> {
        let b = self.map.by_res(res)?;
        let &i = self.var.get(&b.port)?;
        let mut tr: Vec<(u64, crate::value4::Bit4)> = vec![];
        for c in &self.vcd.ch[i] { let v = c.1.bit(b.index.unwrap_or(0) as u8); if tr.last().map_or(true, |l| l.1 != v) { tr.push((self.ns(c.0), v)); } }
        Some(decode_8n1(&tr, self.end_ns, bit_ns(baud)))
    }
    /// The level changes of the port bit on resource `res` (time ns, level); `None` when no port bit is on it or it is not in the VCD.
    pub fn res_changes_of(&self, res: &str) -> Option<Vec<(u64, crate::value4::Bit4)>> {
        let b = self.map.by_res(res)?;
        let &i = self.var.get(&b.port)?;
        let mut tr: Vec<(u64, crate::value4::Bit4)> = vec![];
        for c in &self.vcd.ch[i] { let v = c.1.bit(b.index.unwrap_or(0) as u8); if tr.last().map_or(true, |l| l.1 != v) { tr.push((self.ns(c.0), v)); } }
        Some(tr)
    }
    /// The bytes on the PS/2 keyboard's lines (report 62), both directions; `None` when no `ps2-hid` part is bound or its lines are not in the VCD.
    pub fn ps2(&self) -> Option<Vec<ps2::Ps2Byte>> {
        let b = parts::first(&self.map, "ps2-hid")?;
        let res = |role: &str| self.map.by_bit(b.bit(role)?).map(|x| x.res.clone());
        let (c, d) = (self.res_changes_of(&res("clk")?)?, self.res_changes_of(&res("data")?)?);
        Some(ps2::decode(&c, &d))
    }
    /// Number of level changes of the port bit on resource `res` in the run (0 when no port bit is on it or it is not in the VCD).
    pub fn res_changes(&self, res: &str) -> usize {
        let Some(b) = self.map.by_res(res) else { return 0 };
        let Some(&i) = self.var.get(&b.port) else { return 0 };
        let mut last = None; let mut n = 0;
        for c in &self.vcd.ch[i] { let v = c.1.bit(b.index.unwrap_or(0) as u8); if last.is_some() && last != Some(v) { n += 1; } last = Some(v); }
        n
    }
    /// Times (ns) at which a mapped output port changes, ascending, without duplicates (Step goes from one to the next).
    pub fn output_changes(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.map.ports.iter().filter(|p| !p.input).filter_map(|p| self.var.get(&p.name)).flat_map(|&i| self.vcd.ch[i].iter().map(|c| self.ns(c.0))).collect();
        v.sort_unstable(); v.dedup();
        v
    }
}

// ------------------------------------------------------------------------------------------------------------------------- CLI
/// The Ethernet settings from the CLI's `--eth-*` options (report 68 section 3.8; relative pcap files from `dir`, the project folder).
fn eth_cfg(dir: &Path, vals: &dyn Fn(&str) -> Vec<String>) -> Result<eth::EthCfg, String> {
    let mut c = eth::EthCfg::default();
    if let Some(v) = vals("--eth-partner").last() { c.partner = eth::Partner::parse(v).ok_or(format!("--eth-partner {v}: expected 100fd, 100hd, 10fd or 10hd"))?; }
    if let Some(v) = vals("--eth-timing").last() { c.timing = eth::Timing::parse(v).ok_or(format!("--eth-timing {v}: expected scaled or realistic"))?; }
    if let Some(v) = vals("--eth-pc").last() { (c.pc_mac, c.pc_ip) = eth::parse_addr(v).map_err(|e| format!("--eth-pc {v}: {e}"))?; }
    if let Some(v) = vals("--eth-board").last() { (c.board_mac, c.board_ip) = eth::parse_addr(v).map_err(|e| format!("--eth-board {v}: {e}"))?; }
    if let Some(v) = vals("--eth-replies").last() { c.replies = match v.trim() { "on" => true, "off" => false, _ => return Err(format!("--eth-replies {v}: expected on or off")) }; }
    for v in vals("--eth-cable") { let (t, on) = eth::parse_cable(&v)?; c.set_cable(t, on); }
    for v in vals("--eth-send") {
        let (t, s) = eth::parse_timed_send(&v).map_err(|e| format!("--eth-send {v}: {e}"))?;
        c.send(t, &s, dir).map_err(|e| format!("--eth-send {v}: {e}"))?;
    }
    Ok(c)
}

/// `similera-cli eth-frames <out.bin> <time>,<kind>[,<args>]...`: an RX file for `similera_lan8720a` in a student's testbench (report 68
/// section 3.11); the addresses are the defaults unless `--eth-pc` / `--eth-board` are given.
pub fn eth_frames_cli(a: &[String]) -> i32 {
    let usage = "usage: similera-cli eth-frames <out.bin> [--eth-pc <mac>,<ip>] [--eth-board <mac>,<ip>] <time>,<kind>[,<args>]...  (kinds: arp, ping[,n[,every]], udp,<port>,<data>, raw,<hex>, pcap,<file>)";
    let Some(out) = a.first().filter(|x| !x.starts_with("--")) else { eprintln!("{usage}"); return 2 };
    let mut c = eth::EthCfg::default();
    let mut i = 1;
    while i < a.len() {
        let r = match a[i].as_str() {
            "--eth-pc" => a.get(i + 1).ok_or("--eth-pc needs <mac>,<ip>".to_string()).and_then(|v| eth::parse_addr(v)).map(|x| { (c.pc_mac, c.pc_ip) = x; i += 1; }),
            "--eth-board" => a.get(i + 1).ok_or("--eth-board needs <mac>,<ip>".to_string()).and_then(|v| eth::parse_addr(v)).map(|x| { (c.board_mac, c.board_ip) = x; i += 1; }),
            s => eth::parse_timed_send(s).and_then(|(t, x)| c.send(t, &x, &crate::fsx::current_dir().unwrap_or_default()).map(|_| ())),
        };
        if let Err(e) = r { eprintln!("{}: {e}", a[i]); return 2; }
        i += 1;
    }
    if c.frames.is_empty() { eprintln!("{usage}"); return 2; }
    match eth::write_rx(Path::new(out), &c.frames) {
        Ok(()) => { println!("wrote {out}: {} frame(s)", c.frames.len()); for f in &c.frames { println!("  {} ns  {} bytes  {}", f.t_ns, f.bytes.len(), f.what); } 0 }
        Err(e) => { eprintln!("{e}"); 1 }
    }
}

/// The flash settings from the CLI's `--flash-*` options (`vals`: every value of a flag; relative files from `dir`, the project folder).
fn flash_cfg(dir: &Path, vals: &dyn Fn(&str) -> Vec<String>, reset: bool) -> Result<qspi::FlashCfg, String> {
    let mut c = qspi::FlashCfg { reset, ..Default::default() };
    if let Some(v) = vals("--flash-chip").last() { c.chip = qspi::Chip::parse(v).ok_or(format!("--flash-chip {v}: expected fl128s or fl127s"))?; }
    if let Some(v) = vals("--flash-timing").last() { c.timing = qspi::Timing::parse(v).ok_or(format!("--flash-timing {v}: expected scaled or datasheet"))?; }
    if let Some(v) = vals("--flash-sr1").last() { c.sr1 = qspi::parse_reg(v).ok_or(format!("--flash-sr1 {v}: expected a hex byte"))?; }
    if let Some(v) = vals("--flash-cr1").last() { c.cr1 = qspi::parse_reg(v).ok_or(format!("--flash-cr1 {v}: expected a hex byte"))?; }
    let files = vals("--flash-file").iter().map(|s| qspi::parse_file_arg(s, dir).map_err(|e| format!("--flash-file {s}: {e}"))).collect::<Result<Vec<_>, _>>()?;
    c.src = match vals("--flash-source").last().map(|s| s.trim().to_ascii_lowercase()) {
        None if !files.is_empty() => qspi::FlashSrc::Files(files),
        None => qspi::FlashSrc::Blank,
        Some(s) if s == "blank" => qspi::FlashSrc::Blank,
        Some(s) if s == "files" => qspi::FlashSrc::Files(files),
        Some(s) if s == "bitstream" => qspi::FlashSrc::Bitstream,
        Some(s) => return Err(format!("--flash-source {s}: expected blank, files or bitstream")),
    };
    Ok(c)
}

pub fn parse_time(s: &str) -> Result<u64, String> {
    let s = s.trim();
    let (num, mul) = if let Some(n) = s.strip_suffix("ms") { (n, 1_000_000.0) } else if let Some(n) = s.strip_suffix("us") { (n, 1_000.0) } else if let Some(n) = s.strip_suffix("ns") { (n, 1.0) } else if let Some(n) = s.strip_suffix('s') { (n, 1e9) } else { (s, 1.0) };
    let v: f64 = num.trim().replace('_', "").parse().map_err(|_| format!("`{s}` is not a time (examples: 500ns, 20us, 2ms)"))?;
    if v < 0.0 { return Err(format!("`{s}` is negative")); }
    Ok((v * mul).round() as u64)
}

/// `similera-cli board-sim <project-dir> [--board <id>] [--run <time>] [--set <res>=<0|1>@<time>]... [--press <res>@<time>[+<width>]]...
/// [--param NAME=VALUE]... [--speed-up] [--out <file>] [--run-sim ...]`: prints the map and the unmapped bits, writes the generated testbench (stdout or
/// `--out`); with `--run-sim` compiles and runs it with the bundle's Icarus (run folder, VCD cap, estimate). Never touches a board.
pub fn cli(a: &[String]) -> i32 {
    let usage = "usage: similera-cli board-sim <project-dir> [--board <id>] [--run <time>] [--set <res>=<0|1>@<time>]... [--press <res>@<time>[+<width>]]... [--gen <res>=<period>[,<duty>%]@<start>[-<stop>]]... [--param NAME=VALUE]... [--send <text>@<time>]... [--baud <n>] [--key <name>@<time>[+<hold>]]... [--type <text>@<time>]... [--ps2 on|off|fast|mouse|wheel[,...]] [--mouse <dx>,<dy>[,<LRM>][,<dz>]@<time>]... [--sd <folder|image.img|blank:<n>MiB|none>] [--sd-type sdhc|sdsc] [--sd-insert <time>]... [--sd-remove <time>]... [--xadc vaux<n>=<V>|<shape>:<off>,<amp>,<period>@<time>]... [--die-temp <C>|<shape>:<off>,<amp>,<period>@<time>]... [--mic sine|square:<hz>[,<level>] | hold:<hz>@<time> | ramp:<hz>,<dur>[,log]@<time> | wav:<file>]... [--flash-source blank|files|bitstream] [--flash-file <offset>=<file>]... [--flash-chip fl128s|fl127s] [--flash-timing scaled|datasheet] [--flash-sr1 <hex>] [--flash-cr1 <hex>] [--flash-reset] [--flash-save <file>] [--speaker-wav <file>] [--out <file>] [--engine icarus|verilator] [--run-sim [--netlist] [--bundle <dir>] [--vcd-cap-mb <n>] [--timeout-s <n>]]   (--netlist: also run the mapped netlist on the same stimulus and compare the board outputs at each clock edge, G-13)";
    let Some(dir) = a.first().filter(|d| !d.starts_with("--")) else { eprintln!("{usage}"); return 2 };
    let mut proj = match Project::load(Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 1 } };
    // report 74: `--pgo` builds the Verilator harness profile-guided for this run (as the project key board_pgo=1; the file is not changed)
    if a.iter().any(|x| x == "--pgo") { proj.set(PGO_KEY, "1"); }
    let board = match a.iter().position(|x| x == "--board").and_then(|i| a.get(i + 1)) {
        Some(i) => BoardPack::builtin(i).ok_or_else(|| format!("no board `{i}`")),
        None => BoardPack::for_part(&proj.part).ok_or_else(|| format!("no shipped board for part {}", proj.part)),
    };
    let board = match board { Ok(b) => b, Err(e) => { eprintln!("{e}"); return 5 } };
    let m = map(&proj, &board);
    let vals = |flag: &str| -> Vec<String> { a.iter().enumerate().filter(|(_, x)| *x == flag).filter_map(|(i, _)| a.get(i + 1).cloned()).collect() };
    let mut spec = SimSpec { run_ns: 1_000_000, vcd: "board.vcd".into(), ..Default::default() };
    let r: Result<(), String> = (|| {
        if let Some(t) = vals("--run").last() { spec.run_ns = parse_time(t)?; }
        if let Some(e) = vals("--engine").last() { spec.engine = Engine::from_key(e); if e.eq_ignore_ascii_case("celox") { eprintln!("note: Celox is for live runs in the window; this run uses Icarus Verilog"); } }
        for s in vals("--set") {
            let (lhs, t) = s.split_once('@').ok_or(format!("--set {s}: expected <res>=<0|1>@<time>"))?;
            let (res, v) = lhs.split_once('=').ok_or(format!("--set {s}: expected <res>=<0|1>@<time>"))?;
            spec.timeline.set(&m, res.trim(), parse_time(t)?, v.trim() == "1")?;
        }
        for s in vals("--press") {
            let (res, rest) = s.split_once('@').ok_or(format!("--press {s}: expected <res>@<time>[+<width>]"))?;
            let (t, w) = match rest.split_once('+') { Some((t, w)) => (parse_time(t)?, parse_time(w)?), None => (parse_time(rest)?, DEFAULT_PRESS_NS) };
            spec.timeline.press(&m, res.trim(), t, w, idle_level(&m, res.trim()))?;
        }
        // clock generators on Pmod inputs (report 63 section 3.4)
        for s in vals("--gen") {
            let (res, per, duty, start, stop) = parse_gen(&s)?;
            let (g, notes) = spec.timeline.set_gen(&m, &res, per, duty, start, stop).map_err(|e| format!("--gen {s}: {e}"))?;
            for n in notes { eprintln!("  note: --gen {s}: {n}"); }
            eprintln!("  clock generator on {} ({}): {}", g.bit, res, g.text(&res));
        }
        let baud = match vals("--baud").last() { Some(v) => v.trim().parse::<u32>().ok().filter(|b| *b > 0).ok_or(format!("--baud {v}: expected a positive whole number"))?, None => DEFAULT_BAUD };
        for s in vals("--send") {
            let (text, t) = s.rsplit_once('@').ok_or(format!("--send {s}: expected <text>@<time>"))?;
            spec.timeline.serial(&m, &uart_in(&m).ok_or("--send: the board pack declares no serial line (a `uart` part)")?, parse_time(t)?, &unescape(text), baud)?;
        }
        // the PS/2 keyboard (report 62)
        if let Some(v) = vals("--ps2").last() {
            for w in v.split(',').map(str::trim) {
                match w { "off" => spec.timeline.ps2_plug(0, false), "fast" => spec.timeline.ps2_fast(0, true), "on" | "keyboard" => {},
                          "mouse" => spec.timeline.ps2_mouse(0, true), "wheel" => spec.timeline.ps2_wheel(0, true),
                          _ => return Err(format!("--ps2 {v}: expected a comma list of off, on, fast, mouse, wheel")) }
            }
        }
        // the mouse (report 72): --mouse <dx>,<dy>[,<buttons>][,<dz>]@<time>, buttons as letters L, R, M (or none), dY up positive
        for s in vals("--mouse") {
            if !parts::has(&m, "ps2-hid") { return Err("--mouse: the design is not on the board's PS/2 lines (a `ps2-hid` part)".into()); }
            let (mv, t) = s.rsplit_once('@').ok_or(format!("--mouse {s}: expected <dx>,<dy>[,<buttons>][,<dz>]@<time>"))?;
            let (dx, dy, dz, buttons) = parse_mouse_move(mv).map_err(|e| format!("--mouse {s}: {e}"))?;
            spec.timeline.ps2_move(parse_time(t)?, dx, dy, dz, buttons);
        }
        let ps2_ok = |flag: &str| if parts::has(&m, "ps2-hid") { Ok(()) } else { Err(format!("{flag}: the design is not on the board's PS/2 lines (a `ps2-hid` part)")) };
        for s in vals("--key") {
            ps2_ok("--key")?;
            let (name, rest) = s.split_once('@').ok_or(format!("--key {s}: expected <name>@<time>[+<hold>]"))?;
            let (t, h) = match rest.split_once('+') { Some((t, h)) => (parse_time(t)?, parse_time(h)?), None => (parse_time(rest)?, PS2_HOLD_NS) };
            spec.timeline.ps2_key(t, name, h)?;
        }
        for s in vals("--type") {
            ps2_ok("--type")?;
            let (text, t) = s.rsplit_once('@').ok_or(format!("--type {s}: expected <text>@<time>"))?;
            spec.timeline.ps2_type(parse_time(t)?, &String::from_utf8_lossy(&unescape(text)))?;
        }
        // the microSD card (report 65 section 3.5)
        if let Some(f) = ["--sd", "--sd-type", "--sd-insert", "--sd-remove"].iter().find(|f| !vals(f).is_empty()) {
            if !parts::has(&m, "sd-spi") { return Err(format!("{f}: {}", sd_unbound_text(&board))); }
        }
        if let Some(v) = vals("--sd").last() {
            let cwd = crate::fsx::current_dir().unwrap_or_default();
            spec.timeline.sd_card().src = Some(parse_sd(v, &cwd).map_err(|e| format!("--sd {v}: {e}"))?);
        }
        if let Some(v) = vals("--sd-type").last() { spec.timeline.sd_card().hc = parse_sd_type(v).ok_or(format!("--sd-type {v}: expected sdhc or sdsc"))?; }
        for v in vals("--sd-insert") { spec.timeline.sd_insert(parse_time(&v)?, true); }
        for v in vals("--sd-remove") { spec.timeline.sd_insert(parse_time(&v)?, false); }
        // the XADC (report 66 section 3.5)
        for s in vals("--xadc") {
            let (ch, rest) = s.split_once('=').ok_or(format!("--xadc {s}: expected vaux<n>=<wave>@<time>"))?;
            let (c, w, t) = parse_xadc(&m, ch, rest).map_err(|e| format!("--xadc {s}: {e}"))?;
            spec.timeline.set_xadc(t, c, w);
        }
        for s in vals("--die-temp") {
            let (c, w, t) = parse_xadc(&m, "die", &s).map_err(|e| format!("--die-temp {s}: {e}"))?;
            spec.timeline.set_xadc(t, c, w);
        }
        // the microphone (report 71 section 3.5): settings in order; a relative WAV path against the current folder
        let mics = vals("--mic");
        if !mics.is_empty() && !parts::has(&m, "pdm-mic") { return Err("--mic: the design has no microphone (no port on M_CLK/M_DATA)".into()); }
        let cwd = crate::fsx::current_dir().unwrap_or_default();
        for s in mics { parse_mic(&mut spec.timeline, &s, Some(&cwd))?; }
        // the Quad-SPI flash (report 67 section 3.5)
        let flash_flags = ["--flash-source", "--flash-file", "--flash-chip", "--flash-timing", "--flash-sr1", "--flash-cr1", "--flash-save"];
        let any_flash = flash_flags.iter().any(|f| !vals(f).is_empty()) || a.iter().any(|x| x == "--flash-reset");
        if any_flash && !parts::has(&m, "qspi-flash") { eprintln!("warning: the design does not use the Quad-SPI flash; --flash options ignored"); }
        else if any_flash { spec.timeline.qspi = Some(flash_cfg(&proj.dir, &vals, a.iter().any(|x| x == "--flash-reset"))?); }
        // the Ethernet PHY (report 68 section 3.8)
        let eth_flags = ["--eth-send", "--eth-cable", "--eth-partner", "--eth-timing", "--eth-pc", "--eth-board", "--eth-replies", "--eth-save"];
        let any_eth = eth_flags.iter().any(|f| !vals(f).is_empty());
        if any_eth && !parts::has(&m, "eth-rmii") { eprintln!("warning: the design does not use the Ethernet PHY; --eth options ignored"); }
        else if any_eth { spec.timeline.eth = Some(eth_cfg(&proj.dir, &vals)?); }
        for s in vals("--param") { let (n, v) = s.split_once('=').ok_or(format!("--param {s}: expected NAME=VALUE"))?; spec.overrides.push((n.trim().to_string(), v.trim().to_string())); }
        if !spec.overrides.is_empty() {
            let text = proj.docs.iter().find(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|x| *x == proj.top)).map(|d| d.text.clone()).unwrap_or_default();
            check_overrides(&top_params(&text, &proj.top), &spec.overrides)?;
        }
        if a.iter().any(|x| x == "--speed-up") {
            let text = proj.docs.iter().find(|d| d.kind == Kind::Design && module_names(&d.text).iter().any(|x| *x == proj.top)).map(|d| d.text.clone()).unwrap_or_default();
            let v = speed_up(&text, &proj.top);
            if v.is_empty() { return Err("--speed-up: the top module has no parameter that sets the length of a slow counter".into()); }
            for (n, x) in v { if !spec.overrides.iter().any(|o| o.0 == n) { eprintln!("simulation only: {n} = {x}"); spec.overrides.push((n, x)); } }
        }
        Ok(())
    })();
    if let Err(e) = r { eprintln!("{e}"); return 2; }
    eprintln!("board {} ({}), top {}, clock {} at {} MHz, run {} ns = {} cycles", board.id, board.display_name(), m.top, m.clock.as_deref().unwrap_or("-"), m.clock_mhz, spec.run_ns, cycles(&m, spec.run_ns));
    for b in &m.bits { eprintln!("  {:<12} {:<3} {:<6} {:<14} {}", b.bit, if b.input { "in" } else if b.inout { "io" } else { "out" }, b.pin, b.res, b.label); }
    for u in &m.unmapped { eprintln!("  {u:<12} not on a board pin (listed, not drawn)"); }
    for n in &m.notes { eprintln!("  note: {n}"); }
    if a.iter().any(|x| x == "--run-sim") {
        let explicit = vals("--bundle").last().map(std::path::PathBuf::from);
        let Some(bd) = crate::bundle::find(explicit.as_deref()) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
        let mut o = RunOpts::for_project(&proj);
        if let Some(mb) = vals("--vcd-cap-mb").last().and_then(|v| v.parse::<u64>().ok()) { o.vcd_cap = mb * 1024 * 1024; }
        if let Some(t) = vals("--timeout-s").last().and_then(|v| v.parse::<u64>().ok()) { o.timeout = Some(std::time::Duration::from_secs(t)); }
        if vals("--wave").last().map_or(false, |w| w == "coarse") { o.coarse_wave = true; }
        if a.iter().any(|x| x == "--netlist") {
            let r = match run_netlist_compare(&proj, &board, &spec, &crate::bundle::Tools::from_bundle(&bd), &o, None, &mut |l| println!("{l}")) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 2 } };
            for mm in &r.msgs { if mm.sev >= crate::messages::Sev::Warning { println!("{}: [{}] {}", mm.sev.label(), mm.id, mm.text); if let Some(h) = crate::explain::hint_of(mm) { println!("    hint: {h}"); } } }
            println!("RTL run {:.1} s, netlist {:.1} s, netlist run {:.1} s", r.rtl.compile_s + r.rtl.sim_s, r.synth_s, r.net.as_ref().map_or(0.0, |n| n.compile_s + n.sim_s));
            if let Some(c) = &r.compare {
                println!("{} (board outputs, 1 ps before each rising clock edge)", c.summary_line());
                if let Some(n) = c.skipped_note() { println!("{n}"); }
                println!("compared: {}", c.signals.join(", "));
                println!("x/z samples: RTL {}, netlist {}", c.x_rtl, c.x_net);
                if let Some(f) = c.first() { println!("first mismatch: {} at {} ns, netlist {}, RTL {}", f.signal, f.t_ps / 1000, f.net, f.rtl); }
                if let Some(f) = c.first_known.as_ref().filter(|k| Some(*k) != c.first()) { println!("first mismatch with known values: {} at {} ns, netlist {}, RTL {}", f.signal, f.t_ps / 1000, f.net, f.rtl); }
            }
            println!("{}", crate::simnet::NOTE_N1);
            return r.exit;
        }
        let r = match run(&proj, &board, &spec, &crate::bundle::Tools::from_bundle(&bd), &o, None, &mut |l| println!("{l}")) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 2 } };
        for mm in &r.msgs { if mm.sev >= crate::messages::Sev::Warning { println!("{}: [{}] {}", mm.sev.label(), mm.id, mm.text); } }
        println!("compile {:.2} s, simulation {:.2} s, {} cycles planned{}, VCD {} bytes ({})", r.compile_s, r.sim_s, r.cycles,
                 r.rate.map_or(String::new(), |x| format!(" ({:.2} million cycles per second)", x / 1e6)), crate::simnet::grp(r.vcd_bytes), r.vcd.display());
        if let Some(d) = &r.run_dir { println!("run folder {}", d.display()); }
        if let Some(sd) = &r.sd {
            let lines = sd_log_until(&crate::fsx::read_to_string(r.tb.with_file_name(SD_LOG)).unwrap_or_default(), u64::MAX);
            println!("  microSD card: {}; log ({} line(s), time in ps):", sd.text, lines.len());
            for l in &lines { println!("    {l}"); }
        }
        if let Some(q) = &r.qspi {
            let text = crate::fsx::read_to_string(r.tb.with_file_name(parts::QSPI_LOG)).unwrap_or_default();
            println!("  Quad-SPI flash: {}; log ({} line(s), time in ps):", q.text, text.lines().count());
            for l in text.lines() { println!("    {l}"); }
            if let Some(out) = vals("--flash-save").last() {
                match qspi::save(r.tb.parent().unwrap_or(Path::new(".")), None, Path::new(out)) { Ok(n) => println!("  Save flash image: {out} ({n} journal record(s) over the run's base)"), Err(e) => { eprintln!("Save flash image: {e}"); return 1 } }
            }
        }
        if let Some(t) = &r.eth {
            let text = crate::fsx::read_to_string(r.tb.with_file_name(eth::LOG)).unwrap_or_default();
            let fs = eth::records(&crate::fsx::read(r.tb.with_file_name(eth::JNL)).unwrap_or_default());
            println!("  Ethernet PHY: {t}; log ({} line(s), time in ps):", text.lines().count());
            for l in text.lines() { println!("    {l}"); }
            println!("  Ethernet frames: {}", fs.len());
            for (f, c) in fs.iter().zip(eth::checks(&fs)) {
                let (sd, ty, s) = eth::summary(&f.bytes);
                println!("    {:>12} ps  {:<11} {:>4} bytes  {ty}  {sd}  {s}{}{}", f.t0, f.dir_text(), f.bytes.len(), if f.flags != 0 { format!("  [{}]", f.flags_text()) } else { String::new() },
                         if c.is_empty() { String::new() } else { format!("  ({})", c.join("; ")) });
            }
            if let Some(out) = vals("--eth-save").last() {
                match eth::save_pcap(&fs, None, Path::new(out)) { Ok(n) => println!("  Save capture: {out} ({n} frame(s))"), Err(e) => { eprintln!("Save capture: {e}"); return 1 } }
            }
        }
        if r.stopped.is_none() && r.exit == 0 {
            for (n, v) in final_outputs(&r) { println!("  end value {n} = {v}"); }
            let baud = vals("--baud").last().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(DEFAULT_BAUD);
            let out = uart_out(&m).unwrap_or_default();
            if let Some(bytes) = Replay::of_run(&r, spec.run_ns).ok().and_then(|rp| rp.serial(&out, baud)) {
                let bad = bytes.iter().filter(|b| !b.ok).count();
                println!("  serial from the board ({out}, {baud} baud 8N1): {} byte(s) \"{}\"{}", bytes.len(), escape(&bytes.iter().map(|b| b.byte).collect::<Vec<_>>()),
                         if bad > 0 { format!(", {bad} with a framing error") } else { String::new() });
                for b in &bytes { println!("    {:>12} ns  0x{:02x} {}{}", b.t_ns, b.byte, escape(&[b.byte]), if b.ok { "" } else { "  framing error" }); }
            }
            if let Some(bytes) = Replay::of_run(&r, spec.run_ns).ok().and_then(|rp| rp.ps2()) {
                // the mouse when the run ever had it (report 72), else the keyboard
                let mouse = spec.timeline.ps2.iter().any(|e| matches!(e.1, Ps2Ev::Mouse(true)));
                let dev_name = if mouse { "mouse" } else { "keyboard" };
                println!("  PS/2 {dev_name}: {} byte(s)", bytes.len());
                let mw = if mouse { ps2::mouse_words(&bytes) } else { vec![] };
                let (mut dev, mut host): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
                for (i, b) in bytes.iter().enumerate() {
                    let prev = if b.from_host { &mut host } else { &mut dev };
                    let words = if mouse { mw[i].clone() } else { ps2::describe(prev, b.byte, b.from_host) };
                    println!("    {:>12} ns  {} {:02X}{}{}", b.t_ns, if b.from_host { format!("design -> {dev_name}") } else { format!("{dev_name} -> design") }, b.byte,
                             if words.is_empty() { String::new() } else { format!("  {words}") }, if b.ok { "" } else { "  (parity, start, stop or acknowledge error)" });
                    prev.push(b.byte);
                }
            }
            // the speaker as a WAV file (48 000 per second, 16-bit mono), for listening (report 71: the ear check)
            if let Some(out) = vals("--speaker-wav").last() {
                let Some(s) = Replay::of_run(&r, spec.run_ns).ok().and_then(|rp| pwm_audio(&rp, 48_000)) else { eprintln!("--speaker-wav: the design has no audio output (a `pwm-audio` part)"); return 1 };
                let x: Vec<i16> = s.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16).collect();
                if let Err(e) = wav::write16(Path::new(out), 48_000, 1, &x) { eprintln!("--speaker-wav {out}: {e}"); return 1; }
                println!("  speaker: {out} ({} samples, {:.3} s{})", x.len(), x.len() as f64 / 48_000.0, tone_hz(&s, 48_000).map_or(String::new(), |f| format!(", about {f:.0} Hz")));
            }
        }
        return r.exit;
    }
    let tb = match testbench(&m, &spec) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1 } };
    match vals("--out").last() {
        Some(f) => { if let Err(e) = crate::fsx::write(f, &tb) { eprintln!("{f}: {e}"); return 1; } eprintln!("wrote {f}"); }
        None => print!("{tb}"),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> Project { Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).expect("fixture loads") }

    /// U-1: the sources key changes with a design source and with the constraints file, and not with a simulation source.
    #[test]
    fn sources_key_follows_the_design_and_the_xdc() {
        let p = fixture("led4");
        let k0 = sources_key(&p);
        assert_eq!(k0, sources_key(&p), "stable");
        let mut q = fixture("led4");
        q.docs.iter_mut().find(|d| d.kind == Kind::Design).unwrap().text.push_str("\n// edited\n");
        assert_ne!(sources_key(&q), k0, "a design edit");
        let mut q = fixture("led4");
        q.docs.iter_mut().find(|d| d.kind == Kind::Constraint).unwrap().text.push_str("\n# edited\n");
        assert_ne!(sources_key(&q), k0, "an XDC edit");
        let mut q = fixture("led4");
        for d in q.docs.iter_mut().filter(|d| d.kind != Kind::Design && d.kind != Kind::Constraint) { d.text.push_str("\n// edited\n"); }
        assert_eq!(sources_key(&q), k0, "other files");
    }
    fn nexys() -> BoardPack { BoardPack::builtin("nexys_a7_100").unwrap() }
    /// The Nexys A7's USB-UART resources (its pack's `uart` part).
    const UART_IN_RES: &str = "uart_txd_in";
    const UART_OUT_RES: &str = "uart_rxd_out";
    /// The bound parts of a map as (id, role, port bit) of every bound role bit.
    fn roles_of(m: &BoardMap, id: &str) -> Vec<(String, String)> {
        parts::bound(m).into_iter().filter(|b| b.id == id).flat_map(|b| b.bits.iter().flat_map(|(r, v)| v.iter().flatten().map(move |x| (r.to_string(), x.clone()))).collect::<Vec<_>>()).collect()
    }

    /// (absolute time, statement) of every `#d stmt;` line of the generated `initial` block.
    fn timed(tb: &str) -> Vec<(u64, String)> {
        let mut now = 0; let mut v = vec![];
        for l in tb.lines().map(str::trim).filter(|l| l.starts_with('#')) {
            let (d, rest) = l[1..].split_once(' ').unwrap();
            now += d.parse::<u64>().unwrap();
            v.push((now, rest.split("//").next().unwrap().trim().to_string()));
        }
        v
    }

    #[test]
    fn led4_maps_its_leds_and_clock_by_pin() {
        let m = map(&fixture("led4"), &nexys());
        assert_eq!(m.clock.as_deref(), Some("clk"));
        assert!(m.unmapped.is_empty(), "{:?}", m.unmapped);
        for i in 0..4 { let b = m.by_bit(&format!("led[{i}]")).unwrap(); assert_eq!(b.res, format!("led{i}")); assert!(!b.input); }
        assert_eq!(m.by_res("led0").unwrap().pin, "H17");
        let tb = testbench(&m, &SimSpec { run_ns: 2_000_000, ..Default::default() }).unwrap();
        assert!(tb.contains("always #5.000 clk = ~clk;"), "{tb}");
        assert!(tb.contains(&format!("$dumpvars(0, {TB_MODULE}.led);")), "the clock is never dumped:\n{tb}");
        assert!(tb.contains("led4 dut (.clk(clk), .led(led));"), "{tb}");
        assert_eq!(timed(&tb), vec![(2_000_000, "$finish;".to_string())]);
    }

    /// SIMILERA Web (author 2026-12-23): `basic` keeps the LEDs, the RGB LEDs, the serial lines and VGA (all three since 2.0.0, DEC-142), the
    /// seven-segment display, the buttons, the switches and the clock; the sensors, the microphone and the audio go to `left_out` (inputs with their idle level), no part model reaches the testbench,
    /// and the desktop map is unchanged.
    #[test]
    fn basic_keeps_only_leds_display_buttons_and_switches() {
        let p = fixture("board-demo");
        let full = map(&p, &nexys());
        assert!(full.left_out.is_empty() && left_out_text(&full).is_none(), "the desktop map leaves nothing out");
        let m = basic(&full, &nexys());
        for r in ["led0", "led15", "led16_r", "led17_b", "vga_hs", "ca", "an7", "dp", "sw0", "btnc"] { assert!(m.by_res(r).is_some(), "{r} kept"); }
        assert_eq!(m.clock.as_deref(), Some("clk"));
        for r in ["tmp_scl", "acl_miso", "m_data", "aud_pwm"] { assert!(m.by_res(r).is_none(), "{r} left out"); }
        assert!(parts::bound(&m).iter().all(|b| BASIC_PART_MODELS.contains(&b.kind.name)), "no sensor or audio part is bound");
        let lo: Vec<&str> = m.left_out.iter().map(|x| x.0.as_str()).collect();
        assert!(!lo.contains(&"led16_r") && !lo.contains(&"vga_hs") && lo.contains(&"acl_miso"), "{lo:?}");
        let t = left_out_text(&m).unwrap();
        assert!(t.starts_with("Not simulated in the browser: ") && !t.contains("VGA (") && !t.contains("VGA,") && t.contains("accelerometer"), "{t}");
        let tb = testbench(&m, &SimSpec { run_ns: 1_000, ..Default::default() }).unwrap();
        assert!(!tb.contains("module similera_adt7420") && tb.contains("module similera_vga") && !tb.contains("similera_pdm"), "only the monitor's model:\n{tb}");
        assert!(tb.contains("reg  acl_miso = 1'b0;") && tb.contains(&format!("{TB_MODULE}.led")) && tb.contains(&format!("{TB_MODULE}.led16_r")) && !tb.contains(&format!("{TB_MODULE}.vga_hs")), "{tb}");
        // an input the basic map leaves out keeps its part's idle level (the PS/2 clock idles high); the USB-UART is kept, with its text
        let mut q = fixture("led4");
        let i = q.docs.iter().position(|d| d.kind == Kind::Design).unwrap();
        q.docs[i].text = q.docs[i].text.replace("output wire [3:0] led", "output wire [3:0] led, input wire uart_txd_in, input wire ps2_clk");
        let j = q.docs.iter().position(|d| d.kind == Kind::Constraint).unwrap();
        q.docs[j].text.push_str("\nset_property PACKAGE_PIN C4 [get_ports uart_txd_in]\nset_property PACKAGE_PIN F4 [get_ports ps2_clk]\n");
        let mb = basic(&map(&q, &nexys()), &nexys());
        assert_eq!(mb.left_out, vec![("ps2_clk".to_string(), true, "PS/2".to_string())]);
        assert_eq!(uart_in(&mb).as_deref(), Some("uart_txd_in"));
        assert!(Timeline::default().serial(&mb, "uart_txd_in", 0, b"ok", DEFAULT_BAUD).is_ok());
        assert!(testbench(&mb, &SimSpec { run_ns: 10, ..Default::default() }).unwrap().contains("reg  ps2_clk = 1'b1;"));
    }

    /// GS-21 acceptance 3: switches set in the picture appear in the generated testbench as the same values at the same times.
    #[test]
    fn acceptance_3_switch_changes_appear_at_the_same_times() {
        let m = map(&fixture("mini-cpu"), &nexys());
        let mut tl = Timeline::default();
        tl.set(&m, "sw1", 250_000, true).unwrap();
        tl.set(&m, "sw0", 100_000, true).unwrap();
        tl.set(&m, "sw0", 900_000, false).unwrap();
        tl.press(&m, "btnc", 400_000, 20_000, false).unwrap();
        let tb = testbench(&m, &SimSpec { run_ns: 1_000_000, timeline: tl, ..Default::default() }).unwrap();
        assert_eq!(timed(&tb), vec![
            (100_000, "sw[0] = 1'b1;".into()), (250_000, "sw[1] = 1'b1;".into()), (400_000, "btnc = 1'b1;".into()), (420_000, "btnc = 1'b0;".into()),
            (900_000, "sw[0] = 1'b0;".into()), (1_000_000, "$finish;".into())]);
    }

    /// GS-21 acceptance 4: a top-level port with no pin in the XDC is listed and not drawn (not mapped, not dumped).
    #[test]
    fn acceptance_4_a_port_without_a_pin_is_listed_and_not_dumped() {
        let mut p = fixture("led4");
        let i = p.docs.iter().position(|d| d.kind == Kind::Design).unwrap();
        p.docs[i].text = p.docs[i].text.replace("output wire [3:0] led", "output wire [3:0] led, output wire dbg, input wire [1:0] mode");
        let m = map(&p, &nexys());
        assert_eq!(m.unmapped, vec!["dbg", "mode[0]", "mode[1]"]);
        assert!(m.bits.iter().all(|b| b.port != "dbg" && b.port != "mode"));
        let tb = testbench(&m, &SimSpec { run_ns: 10, ..Default::default() }).unwrap();
        assert!(tb.contains("// Not on a board pin (listed, not drawn): dbg, mode[0], mode[1]"), "{tb}");
        assert!(tb.contains("reg  [1:0] mode = 2'b00;") && tb.contains("wire dbg;"), "unmapped ports are still connected:\n{tb}");
        assert!(!tb.contains(&format!("{TB_MODULE}.dbg")) && !tb.contains(&format!("{TB_MODULE}.mode")), "{tb}");
    }

    #[test]
    fn speed_up_shortens_slow_counters_only() {
        let s = |t: &str| speed_up(t, "t").into_iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" ");
        let p = fixture("mini-cpu");
        let text = p.docs.iter().find(|d| d.name == "mini_board_top.sv").unwrap().text.clone();
        assert_eq!(speed_up(&text, "mini_board_top"), vec![("SLOW_BITS".to_string(), "16".to_string()), ("DEBOUNCE_CYCLES".to_string(), "15625".to_string())]);
        // a counter found by its declaration and its `+ 1`, whatever its parameter is called
        assert_eq!(s("module t #(parameter W = 27) (input wire clk, output wire [5:0] led);\n reg [W-1:0] cnt = 0; // [W-1:0]\n always @(posedge clk) cnt <= cnt + 1'b1;\nendmodule"), "W=21");
        assert_eq!(s("module t #(parameter N = 32) (input clk);\n reg [N-1:0] a; always @(posedge clk) a <= b;\nendmodule"), "", "a data register is not a counter");
        // a parameter that sets a port's width stays, or the pins would not fit
        assert_eq!(s("module t #(parameter N = 24) (input clk, output reg [N-1:0] q);\n always @(posedge clk) q <= q + 1;\nendmodule"), "");
        // serial clocks, the display scan and short counters stay
        assert_eq!(s("module t #(parameter SPI_DIV = 50, SCAN_BITS = 20, POLL_CYCLES = 100000, CLK_HZ = 100000000, CLK_DIV = 50_000_000) (input clk);\nendmodule"), "CLK_DIV=781250");
        assert_eq!(s("module t (input clk);\nendmodule"), "");
    }

    #[test]
    fn mini_cpu_overrides_reset_idle_and_parameter_check() {
        let p = fixture("mini-cpu");
        let m = map(&p, &nexys());
        assert_eq!(m.by_res("cpu_resetn").unwrap().bit, "cpu_resetn");
        let text = p.docs.iter().find(|d| d.name == "mini_board_top.sv").unwrap().text.clone();
        let params = top_params(&text, "mini_board_top");
        assert_eq!(params, vec![("SLOW_BITS".to_string(), "22".to_string()), ("DEBOUNCE_CYCLES".to_string(), "1_000_000".to_string())]);
        let ov = vec![("SLOW_BITS".to_string(), "8".to_string()), ("DEBOUNCE_CYCLES".to_string(), "16".to_string())];
        check_overrides(&params, &ov).unwrap();
        assert!(check_overrides(&params, &[("W".into(), "3".into())]).unwrap_err().contains("SLOW_BITS, DEBOUNCE_CYCLES"));
        assert!(check_overrides(&params, &[("SLOW_BITS".into(), "8); $finish; (".into())]).is_err());
        assert!(check_overrides(&[], &[("W".into(), "3".into())]).unwrap_err().contains("no parameters"));
        let tb = testbench(&m, &SimSpec { run_ns: 2_000_000, overrides: ov, ..Default::default() }).unwrap();
        assert!(tb.contains("mini_board_top #(.SLOW_BITS(8), .DEBOUNCE_CYCLES(16)) dut ("), "{tb}");
        assert!(tb.contains("reg  cpu_resetn = 1'b1;"), "reset idles high (board.json `active`: low):\n{tb}");
        // report 61 L3: the same on the Nexys A7-50T (before 2026-12-08 its reset started low: the level came from the drawing, which it had not)
        let m50 = map(&p, &BoardPack::builtin("nexys_a7_50").unwrap());
        assert!(testbench(&m50, &SimSpec { run_ns: 1_000, ..Default::default() }).unwrap().contains("reg  cpu_resetn = 1'b1;"));
        assert!(tb.contains("reg  [1:0] sw = 2'b00;") && tb.contains("reg  btnc = 1'b0;"), "{tb}");
        assert!(tb.contains(&format!("$dumpvars(0, {TB_MODULE}.cpu_resetn, {TB_MODULE}.sw, {TB_MODULE}.btnc, {TB_MODULE}.led);")), "{tb}");
        assert!(tb.contains("Simulation only"), "{tb}");
    }

    #[test]
    fn timeline_refuses_outputs_the_clock_and_unconnected_parts() {
        let m = map(&fixture("mini-cpu"), &nexys());
        let mut tl = Timeline::default();
        assert!(tl.set(&m, "led0", 0, true).unwrap_err().contains("output"));
        assert!(tl.set(&m, "clk100mhz", 0, true).unwrap_err().contains("clock"));
        assert!(tl.set(&m, "sw9", 0, true).unwrap_err().contains("not connected"));
        assert!(tl.changes.is_empty());
    }

    #[test]
    fn times_parse_with_units() {
        assert_eq!(parse_time("2ms").unwrap(), 2_000_000);
        assert_eq!(parse_time("20us").unwrap(), 20_000);
        assert_eq!(parse_time("1_000").unwrap(), 1000);
        assert_eq!(parse_time("0.5s").unwrap(), 500_000_000);
        assert!(parse_time("x").is_err());
    }

    /// The generated testbenches compile and run with the bundle's Icarus (skipped when SIMILERA_BUNDLE is not set). MINI-CPU with the scaled
    /// parameters shows the LED values of report 55 P6 in the VCD.
    #[test]
    fn generated_testbenches_run_in_icarus() {
        let Ok(b) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let b = PathBuf::from(b);
        let (iv, vvp) = (b.join("oss/bin/iverilog.exe"), b.join("oss/bin/vvp.exe"));
        if !iv.fs_is_file() { println!("skipped: no iverilog in {}", b.display()); return; }
        let work = crate::fsx::temp_dir().join(format!("similera-boardsim-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&work); crate::fsx::create_dir_all(&work).unwrap();
        let p = fixture("mini-cpu");
        let m = map(&p, &nexys());
        let ov = vec![("SLOW_BITS".to_string(), "8".to_string()), ("DEBOUNCE_CYCLES".to_string(), "16".to_string())];
        let tb = testbench(&m, &SimSpec { run_ns: 2_000_000, overrides: ov, vcd: "board.vcd".into(), ..Default::default() }).unwrap();
        crate::fsx::write(work.join("tb.v"), &tb).unwrap();
        let mut args: Vec<String> = vec!["-g2012".into(), "-o".into(), "sim.vvp".into(), "-I".into(), p.dir.display().to_string(), "tb.v".into()];
        args.extend(p.docs.iter().filter(|d| d.kind == Kind::Design && d.name.ends_with(".sv")).map(|d| d.path.display().to_string()));
        let o = std::process::Command::new(&iv).args(&args).current_dir(&work).output().unwrap();
        assert!(o.status.success(), "iverilog: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        let o = std::process::Command::new(&vvp).arg("sim.vvp").current_dir(&work).output().unwrap();
        assert!(o.status.success(), "vvp: {}", String::from_utf8_lossy(&o.stderr));
        let vcd = crate::fsx::read_to_string(work.join("board.vcd")).unwrap();
        let v = crate::vcd::parse(&vcd).expect("vcd parses");
        assert!(v.find("clk", None).is_none(), "the clock is not dumped");
        let led = v.find("led", None).expect("led in the VCD");
        let mut seen: Vec<u64> = vec![];
        for (_, val) in &v.ch[led] { if let Some(x) = val.as_u64() { let out = x & 0xff; if seen.last() != Some(&out) { seen.push(out); } } }
        println!("led[7:0] values: {seen:?}");
        for want in [5u64, 9, 12, 14, 15] { assert!(seen.contains(&want), "{want} missing in {seen:?}"); }
        let _ = crate::fsx::remove_dir_all(&work);
    }

    fn board_vcd(name: &str) -> String { crate::fsx::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/board-vcd").join(name)).unwrap() }

    /// B3: the replay of led4's stored run (0.9 s, `tests/fixtures/board-vcd`) gives each LED bit as the VCD has it, X never (the counter starts
    /// at 0), and Step goes from one output change to the next.
    #[test]
    fn replay_of_led4_reads_bits_and_changes_from_the_vcd() {
        use crate::value4::Bit4;
        let m = map(&fixture("led4"), &nexys());
        let r = Replay::from_text(m.clone(), &board_vcd("led4-900ms.vcd"), 900_000_000).unwrap();
        assert_eq!(r.end_ns, 900_000_000);
        // led[3:0] counts up every 2^24 cycles of 10 ns = 167,772,160 ns (the VCD stamps the change 5 ns earlier, on the clock edge)
        assert_eq!(r.output_changes(), vec![0, 167_772_155, 335_544_315, 503_316_475, 671_088_635, 838_860_795]);
        let val = |t: u64| (0..4).fold(0u32, |a, i| a | ((r.bit_at(m.by_bit(&format!("led[{i}]")).unwrap(), t) == Bit4::H) as u32) << i);
        assert_eq!([0, 167_772_154, 167_772_155, 400_000_000, 899_999_999].map(val), [0, 0, 1, 2, 5]);
        assert_eq!(r.res_at("led5", 0), None, "LD5 has no port bit in led4");
    }

    /// The persistence model's fraction: a digit enable and a segment both active for part of a window.
    #[test]
    fn both_fraction_integrates_over_the_window() {
        let dir = crate::fsx::temp_dir().join(format!("similera-bsfrac-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&dir); crate::fsx::create_dir_all(&dir).unwrap();
        crate::fsx::write(dir.join("d.v"), "module d (input wire clk, output wire [6:0] seg, output wire [7:0] an);\nendmodule\n").unwrap();
        crate::fsx::write(dir.join("d.xdc"), "set_property PACKAGE_PIN T10 [get_ports {seg[0]}]\nset_property PACKAGE_PIN J17 [get_ports {an[0]}]\nset_property PACKAGE_PIN E3 [get_ports clk]\n").unwrap();
        crate::fsx::write(dir.join("similera.proj"), "format=1\nname=d\ntop=d\npart=xc7a100tcsg324-1\n").unwrap();
        let m = map(&Project::load(&dir).unwrap(), &nexys());
        // an[0] low (active) from 0 to 4 ms, high to 8 ms, low again; seg[0] low (active) from 2 ms on
        let vcd = "$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 7 ! seg [6:0] $end\n$var wire 8 \" an [7:0] $end\n$upscope $end\n$enddefinitions $end\n#0\nb1111111 !\nb11111110 \"\n#2000000\nb1111110 !\n#4000000\nb11111111 \"\n#8000000\nb11111110 \"\n#10000000\n";
        let r = Replay::from_text(m.clone(), vcd, 10_000_000).unwrap();
        let (a, s) = (m.by_res("an0").unwrap(), m.by_res("ca").unwrap());
        assert!((r.both_fraction(s, false, a, false, 0, 10_000_000) - 0.4).abs() < 1e-9, "2..4 ms and 8..10 ms of 10 ms");
        assert!((r.both_fraction(s, false, a, false, 3_000_000, 5_000_000) - 0.5).abs() < 1e-9);
        assert_eq!(r.both_fraction(s, false, a, false, 3_000_000, 3_000_000), 1.0, "an empty window is the instant value");
        assert_eq!(r.both_fraction(s, false, a, false, 5_000_000, 5_000_000), 0.0);
        let _ = crate::fsx::remove_dir_all(&dir);
    }

    /// Q7 (author 2026-12-09): a pulsing bit gives its duty cycle over two periods; a steady bit, or one that changed once, gives `None`.
    #[test]
    fn pwm_duty_averages_a_pulsing_bit_only() {
        let dir = crate::fsx::temp_dir().join(format!("similera-bspwm-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&dir); crate::fsx::create_dir_all(&dir).unwrap();
        crate::fsx::write(dir.join("d.v"), "module d (input wire clk, output wire r, output wire g, output wire b);\nendmodule\n").unwrap();
        crate::fsx::write(dir.join("d.xdc"), "set_property PACKAGE_PIN N15 [get_ports r]\nset_property PACKAGE_PIN M16 [get_ports g]\nset_property PACKAGE_PIN R12 [get_ports b]\nset_property PACKAGE_PIN E3 [get_ports clk]\n").unwrap();
        crate::fsx::write(dir.join("similera.proj"), "format=1\nname=d\ntop=d\npart=xc7a100tcsg324-1\n").unwrap();
        let m = map(&Project::load(&dir).unwrap(), &nexys());
        // r: high 1 us of every 4 us (25 %); g: high from 0; b: low, then high from 30 us
        let mut vcd = String::from("$timescale 1ns $end\n$scope module similera_board_tb $end\n$var wire 1 ! r $end\n$var wire 1 \" g $end\n$var wire 1 # b $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n1\"\n0#\n");
        for k in 0..10u64 { vcd += &format!("#{}\n1!\n#{}\n0!\n", 4000 * k + 1000, 4000 * k + 2000); }
        vcd += "#30000\n1#\n#40000\n";
        let r = Replay::from_text(m.clone(), &vcd, 40_000).unwrap();
        let (rb, gb, bb) = (m.by_res("led16_r").unwrap(), m.by_res("led16_g").unwrap(), m.by_res("led16_b").unwrap());
        let d = r.pwm_duty(rb, true, 36_500, PERSIST_WINDOW_NS).unwrap();
        assert!((d - 0.25).abs() < 1e-9, "{d}");
        assert_eq!(r.pwm_duty(rb, true, 1_500, PERSIST_WINDOW_NS), None, "one activation so far");
        assert_eq!(r.pwm_duty(gb, true, 36_500, PERSIST_WINDOW_NS), None, "steady");
        assert_eq!(r.pwm_duty(bb, true, 31_000, PERSIST_WINDOW_NS), None, "switched on once");
        assert_eq!(r.pwm_duty(rb, true, 36_500, 3_000), None, "the previous activation is outside the window");
        let _ = crate::fsx::remove_dir_all(&dir);
    }

    #[test]
    fn timeline_level_at_and_remove() {
        let m = map(&fixture("mini-cpu"), &nexys());
        let mut tl = Timeline::default();
        tl.set(&m, "sw0", 100, true).unwrap();
        tl.press(&m, "btnc", 200, 50, false).unwrap();
        assert_eq!([0, 100, 199, 200, 249, 250].map(|t| (tl.level_at("sw[0]", t, false), tl.level_at("btnc", t, false))),
                   [(false, false), (true, false), (true, false), (true, true), (true, true), (true, false)]);
        tl.remove(0);
        assert!(!tl.level_at("sw[0]", 1000, false));
        assert_eq!(tl.changes.len(), 2);
    }

    /// U: the serial stimulus (8N1 frames on `uart_txd_in`) read back by the decoder gives the text; at the wrong baud rate the decoder reports
    /// framing errors or other bytes; a stop bit held low is a framing error.
    #[test]
    fn serial_stimulus_round_trips_through_the_8n1_decoder() {
        use crate::value4::Bit4;
        let m = map(&fixture("uart-hi"), &nexys());
        assert_eq!(m.by_res(UART_IN_RES).map(|b| (b.bit.as_str(), b.input)), Some(("uart_txd_in", true)));
        assert_eq!(m.by_res(UART_OUT_RES).map(|b| (b.bit.as_str(), b.input)), Some(("uart_rxd_out", false)));
        let mut tl = Timeline::default();
        let end = tl.serial(&m, UART_IN_RES, 1_000, b"HI\n", DEFAULT_BAUD).unwrap();
        assert_eq!(end, 1_000 + (30.0 * bit_ns(DEFAULT_BAUD)).round() as u64);
        assert!(tl.changes.iter().all(|c| c.bit == "uart_txd_in"));
        let line = |tl: &Timeline| { let mut v = vec![(0u64, Bit4::H)]; for c in &tl.changes { v.push((c.t_ns, if c.value { Bit4::H } else { Bit4::L })); } v };
        let got = decode_8n1(&line(&tl), end + 1_000, bit_ns(DEFAULT_BAUD));
        assert_eq!(got.iter().map(|b| (b.byte, b.ok)).collect::<Vec<_>>(), vec![(b'H', true), (b'I', true), (b'\n', true)]);
        assert_eq!(got[0].t_ns, 1_000);
        // cut off: a frame whose stop bit is after the end is left out
        assert_eq!(decode_8n1(&line(&tl), end - 1_000, bit_ns(DEFAULT_BAUD)).len(), 3, "the stop bit's middle (half a bit before its end) is in the run");
        assert_eq!(decode_8n1(&line(&tl), end - 5_000, bit_ns(DEFAULT_BAUD)).len(), 2);
        // wrong baud: not the same bytes, or framing errors
        let slow = decode_8n1(&line(&tl), end * 20, bit_ns(9_600));
        assert!(slow.iter().any(|b| !b.ok) || slow.iter().map(|b| b.byte).collect::<Vec<_>>() != b"HI\n".to_vec(), "{slow:?}");
        // a stop bit held low: framing error
        let t = bit_ns(1_000_000);
        let bad = vec![(0, Bit4::H), (1_000, Bit4::L), (1_000 + (9.0 * t) as u64 + 2_000, Bit4::H)];
        assert_eq!(decode_8n1(&bad, 100_000, t).iter().map(|b| (b.byte, b.ok)).collect::<Vec<_>>(), vec![(0, false)]);
        // outputs and unconnected parts are refused as serial inputs
        assert!(tl.serial(&m, UART_OUT_RES, 0, b"x", DEFAULT_BAUD).is_err());
        assert!(tl.serial(&m, "uart_cts", 0, b"x", DEFAULT_BAUD).is_err(), "not connected in uart-hi");
    }

    /// GS-21u acceptance on the stored run (`tests/fixtures/board-vcd/uart-hi-700us.vcd`, from `similera-cli board-sim ... --send ok@300us
    /// --run-sim`): "HI", then the echo "ok"; at 9600 baud the same line does not read "HIok".
    #[test]
    fn stored_uart_hi_run_decodes_as_hi_then_the_echo() {
        let m = map(&fixture("uart-hi"), &nexys());
        let r = Replay::from_text(m, &board_vcd("uart-hi-700us.vcd"), 700_000).unwrap();
        let got = r.serial(UART_OUT_RES, DEFAULT_BAUD).unwrap();
        assert_eq!(got.iter().map(|b| (b.byte, b.ok)).collect::<Vec<_>>(), vec![(b'H', true), (b'I', true), (b'o', true), (b'k', true)]);
        assert_eq!(got.iter().map(|b| b.t_ns).collect::<Vec<_>>(), vec![5, 86_815, 382_515, 469_325]);
        let wrong: Vec<u8> = r.serial(UART_OUT_RES, 9_600).unwrap().iter().map(|b| b.byte).collect();
        assert_ne!(wrong, b"HIok".to_vec());
        assert_eq!(r.serial("uart_cts", DEFAULT_BAUD), None, "no port bit on uart_cts");
    }

    #[test]
    fn the_uart_input_idles_high_in_the_testbench() {
        let m = map(&fixture("uart-hi"), &nexys());
        let tb = testbench(&m, &SimSpec { run_ns: 1_000, ..Default::default() }).unwrap();
        assert!(tb.contains("reg  uart_txd_in = 1'b1;"), "{tb}");
        let dump = tb.lines().find(|l| l.contains("$dumpvars")).unwrap();
        assert!(dump.contains("uart_rxd_out") && dump.contains("uart_txd_in") && !dump.contains(".clk"), "{dump}");
    }

    #[test]
    fn serial_text_escapes() {
        assert_eq!(unescape("ok\\r\\n\\x41\\\\z\\q"), b"ok\r\nA\\z\\q".to_vec());
        assert_eq!(escape(b"HI\r\n\x01\\"), "HI\\r\\n\\x01\\\\");
        assert_eq!(unescape(&escape(b"a\tb\xff")), b"a\tb\xff".to_vec());
    }

    /// GS-21u acceptance (report 55 slice U): the fixture `uart-hi` (own code) prints "HI" and echoes what it receives; a run in the bundle's
    /// Icarus with "ok" sent at 300 us decodes as "HIok", and the LEDs end on the last byte received ("k").
    #[test]
    fn uart_hi_prints_hi_and_echoes_in_icarus() {
        let Some((p, tools, work)) = scratch("uart-hi", "uart") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let m = map(&p, &nexys());
        let mut spec = SimSpec { run_ns: 700_000, ..Default::default() };
        spec.timeline.serial(&m, UART_IN_RES, 300_000, b"ok", DEFAULT_BAUD).unwrap();
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let rp = Replay::of_run(&r, spec.run_ns).unwrap();
        let got = rp.serial(UART_OUT_RES, DEFAULT_BAUD).unwrap();
        println!("{got:?}");
        assert!(got.iter().all(|b| b.ok), "{got:?}");
        assert_eq!(got.iter().map(|b| b.byte).collect::<Vec<_>>(), b"HIok".to_vec());
        assert_eq!(final_outputs(&r).iter().find(|(n, _)| n == "led").map(|(_, v)| v.trim_start_matches('0').to_string()), Some(format!("{:b}", b'k')));
        // what was sent into the design is on the input line in the VCD too
        assert_eq!(rp.serial(UART_IN_RES, DEFAULT_BAUD).unwrap().iter().map(|b| b.byte).collect::<Vec<_>>(), b"ok".to_vec());
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The serial calculator demo (fixture `uart-square`, own code) in Icarus: "Ready", then "12" -> "144", "hi" -> "Hello!", nine digits ->
    /// "Too big"; BTNU makes the 12 shown a 13 and BTNC, pressed while "Too big" is still being sent, sends its square, 169, after it.
    /// Simulation-only parameters make the buttons and the display fast.
    #[test]
    fn uart_square_answers_lines_and_buttons_in_icarus() {
        let Some((p, tools, work)) = scratch("uart-square", "square") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let m = map(&p, &nexys());
        let mut spec = SimSpec { run_ns: 4_600_000, overrides: vec![("SCAN_BITS".into(), "10".into()), ("DEBOUNCE_CYCLES".into(), "1000".into())], ..Default::default() };
        spec.timeline.serial(&m, UART_IN_RES, 700_000, b"12\n", DEFAULT_BAUD).unwrap();
        spec.timeline.serial(&m, UART_IN_RES, 1_400_000, b"hi\n", DEFAULT_BAUD).unwrap();
        spec.timeline.serial(&m, UART_IN_RES, 2_300_000, b"123456789\n", DEFAULT_BAUD).unwrap();
        spec.timeline.press(&m, "btnu", 3_400_000, 100_000, false).unwrap();
        spec.timeline.press(&m, "btnc", 3_600_000, 100_000, false).unwrap();
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let rp = Replay::of_run(&r, spec.run_ns).unwrap();
        let got = rp.serial(UART_OUT_RES, DEFAULT_BAUD).unwrap();
        let text = String::from_utf8_lossy(&got.iter().map(|b| b.byte).collect::<Vec<_>>()).to_string();
        println!("{text:?}");
        assert!(got.iter().all(|b| b.ok), "{got:?}");
        assert_eq!(text, "Ready\r\n144\r\nHello!\r\nToo big\r\n169\r\n");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    #[test]
    fn accel_follows_the_tilt_and_the_timeline_keeps_the_analog_settings() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(accel_g(0.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(near(accel_g(90.0, 0.0), [-1.0, 0.0, 0.0]));   // right edge down
        assert!(near(accel_g(0.0, 90.0), [0.0, -1.0, 0.0]));   // far edge down
        assert!(near(accel_g(180.0, 0.0), [0.0, 0.0, -1.0]));  // upside down
        let mut tl = Timeline::default();
        assert_eq!((tl.temp_at(5), tl.tilt_at(5)), (DEFAULT_TEMP_C, (0.0, 0.0)));
        tl.set_temp(1_000, 30.0); tl.set_temp(1_000, 31.5); tl.set_temp(500, 200.0);
        assert_eq!(tl.temp, vec![(500, TEMP_MAX_C), (1_000, 31.5)]);
        assert_eq!((tl.temp_at(499), tl.temp_at(999), tl.temp_at(5_000)), (DEFAULT_TEMP_C, TEMP_MAX_C, 31.5));
        tl.set_tilt(2_000, -30.0, 400.0);
        assert_eq!((tl.tilt_at(1_999), tl.tilt_at(2_000)), ((0.0, 0.0), (-30.0, 90.0)));
    }

    /// The microphone's generator (report 71 section 3.1): holds and ramps by time (an entry at the same time replaced, 20-20 000 Hz), a ramp
    /// from the frequency before it, linear and logarithmic, and the `--mic` texts.
    #[test]
    fn the_microphone_generator_holds_and_ramps() {
        let mut tl = Timeline::default();
        assert_eq!(tl.mic_hz_at(0), None);
        tl.mic_hold(3_000_000, 2000.0);
        assert_eq!(tl.mic, Mic::Synth { square: false, level: 0.5, freq: vec![(0, Seg::Hold(1000.0)), (3_000_000, Seg::Hold(2000.0))] });
        tl.mic_ramp(5_000_000, 50_000.0, 2_000_000, false);
        tl.mic_hold(3_000_000, 1500.0);
        assert_eq!(tl.mic_hz_at(4_000_000), Some(1500.0));
        assert_eq!(tl.mic_hz_at(6_000_000), Some(1500.0 + (20_000.0 - 1500.0) / 2.0));
        assert_eq!(tl.mic_hz_at(9_000_000), Some(20_000.0));
        // a ramp that starts before the one before it has ended starts where that one is
        tl.mic_ramp(6_000_000, 100.0, 1_000_000, true);
        let s = tl.mic.model_segs();
        assert_eq!(s[3], MicSeg { t_ns: 6_000_000, hz100: 1_075_000, to_hz100: 10_000, dur_us: 1000, log: true });
        let mid = tl.mic_hz_at(6_500_000).unwrap();
        assert!((mid - (10_750.0f64 * 100.0).sqrt()).abs() < 1e-6, "{mid}");
        // --mic
        let mut t2 = Timeline::default();
        for v in ["square:440,0.25", "hold:880@1ms", "ramp:220,2ms,log@2ms"] { parse_mic(&mut t2, v, None).unwrap(); }
        assert_eq!(t2.mic, Mic::Synth { square: true, level: 0.25, freq: vec![(0, Seg::Hold(440.0)), (1_000_000, Seg::Hold(880.0)), (2_000_000, Seg::Ramp { to_hz: 220.0, dur_ns: 2_000_000, log: true })] });
        parse_mic(&mut t2, "tone:1500:0.5", None).unwrap();
        assert_eq!(t2.mic, Mic::tone(1500.0, 0.5));
        parse_mic(&mut t2, "wav:a/b.wav", Some(Path::new("C:/w"))).unwrap();
        assert_eq!(t2.mic, Mic::Wav { path: Path::new("C:/w").join("a/b.wav").display().to_string() });
        parse_mic(&mut t2, "silence", None).unwrap();
        assert_eq!(t2.mic, Mic::Silence);
        for bad in ["sine:x", "hold:2000", "ramp:2000@1ms", "wav:", "noise:1"] {
            assert!(parse_mic(&mut t2, bad, None).unwrap_err().starts_with(&format!("--mic {bad}: expected sine|square")), "{bad}");
        }
    }

    #[test]
    fn tone_hz_reads_the_frequency_of_a_sine_and_nothing_from_silence() {
        let s: Vec<f32> = (0..4800).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin() * 0.3).collect();
        let f = tone_hz(&s, 48_000).unwrap();
        assert!((f - 440.0).abs() < 1.0, "{f}");
        assert_eq!(tone_hz(&vec![0.0; 100], 48_000), None);
    }

    /// The sensor demo's map has all four modelled peripherals; the testbench has the models, the pull-ups and the time tables, and the lines the
    /// models drive are wires; the timeline refuses them.
    #[test]
    fn the_testbench_has_the_sensor_models_of_the_sensor_demo() {
        let m = map(&fixture("sensor-demo"), &nexys());
        let pair = |r: &str, b: &str| (r.to_string(), b.to_string());
        assert_eq!(roles_of(&m, "tmp"), vec![pair("scl", "tmp_scl"), pair("sda", "tmp_sda")]);
        assert_eq!(roles_of(&m, "acl"), vec![pair("csn", "acl_csn"), pair("miso", "acl_miso"), pair("mosi", "acl_mosi"), pair("sclk", "acl_sclk")]);
        assert_eq!(roles_of(&m, "mic"), vec![pair("clk", "m_clk"), pair("data", "m_data"), pair("lrsel", "m_lrsel")]);
        assert_eq!(roles_of(&m, "aud"), vec![pair("pwm", "aud_pwm"), pair("sd", "aud_sd")]);
        let mut spec = SimSpec { run_ns: 10_000_000, ..Default::default() };
        spec.timeline.set_temp(0, 20.0);
        spec.timeline.set_temp(4_000_000, 31.5);
        spec.timeline.set_tilt(4_000_000, -30.0, 0.0);
        spec.timeline.mic = Mic::tone(1500.0, 0.5);
        spec.timeline.mic_ramp(2_000_000, 3000.0, 1_000_000, true);
        let tb = testbench(&m, &spec).unwrap();
        for want in ["  wire acl_miso;", "  wire m_data;", "  wire tmp_sda;", "pullup (tmp_sda);", "pullup (aud_pwm);",
                     "similera_adt7420 #(.T0(2560)) similera_tmp (.scl(tmp_scl), .sda(tmp_sda));", "#4000000 similera_tmp.t16 = 4032;",
                     "similera_adxl362 #(.GX0(0), .GY0(0), .GZ0(1000))", "similera_acl.gx = 500;", "similera_pdm_mic #(.N(0), .RATE(48000), .LOOP(0), .FILE(\"board_mic.hex\"), .SRC0(2), .SHAPE0(0), .LEVEL0(16384), .HZ0(150000), .TOHZ0(150000), .DUR0(0), .LOG0(0), .SEG0(1))",
                     "#2000000 begin similera_mic.hz = 150000; similera_mic.tohz = 300000; similera_mic.dur_us = 1000; similera_mic.lg = 1; similera_mic.seg = 2; end;",
                     ".lrsel(m_lrsel)", "module similera_adt7420", "module similera_adxl362", "module similera_pdm_mic"] {
            assert!(tb.contains(want), "missing {want:?} in\n{tb}");
        }
        assert!(!tb.contains("reg  acl_miso"));
        let mut tl = Timeline::default();
        assert!(tl.set(&m, "acl_miso", 10, true).unwrap_err().contains("sensor model"));
        assert!(tl.set(&m, "sw0", 10, true).is_ok());
    }

    /// The seven-segment digit `k` (0 = right) as a character, from the persistence model at `t`.
    fn digit_char(rp: &Replay, k: usize, t: u64) -> char {
        let m = &rp.map;
        let an = m.by_bit(&format!("an[{k}]")).unwrap();
        let pat = (0..7).fold(0u8, |a, i| a | (rp.segment_lit(m.by_bit(&format!("seg[{i}]")).unwrap(), false, an, false, t, PERSIST_WINDOW_NS, PERSIST_THRESHOLD) as u8) << i);
        match pat { 0x3f => '0', 0x06 => '1', 0x5b => '2', 0x4f => '3', 0x66 => '4', 0x6d => '5', 0x7d => '6', 0x07 => '7', 0x7f => '8', 0x6f => '9', 0x39 => 'C', 0x40 => '-', 0 => ' ', _ => '?' }
    }

    /// The sensor demo (fixture `sensor-demo`, own code) in Icarus with the sensor models: flat, then tilted (roll -30, right edge up) from 4 ms:
    /// LD16 blue then red, the bubble from LD8 to LD11; 20.0 degrees C, then 31.5 from 8 ms: the display "20.0C" then "31.5C" (read when the
    /// persistence window, two scans of about 2.6 ms, no longer holds the value before).
    #[test]
    fn sensor_demo_reads_tilt_and_temperature_in_icarus() { sensors_case(Engine::Icarus) }
    /// The same in Verilator (one program; the temperature and the tilt from the stimulus file).
    #[test]
    fn sensor_demo_reads_tilt_and_temperature_in_verilator() { sensors_case(Engine::Verilator) }
    /// Verilator and g++ are installed (the Verilator tests are skipped otherwise: neither is in the bundle yet).
    fn have_vlt(e: Engine, tools: &crate::bundle::Tools) -> bool {
        e == Engine::Icarus || crate::vlt::find(&tools.root).map_err(|err| println!("skipped: {err}")).is_ok()
    }
    fn sensors_case(e: Engine) {
        let Some((p, tools, work)) = scratch("sensor-demo", &format!("sensors-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let mut spec = SimSpec { run_ns: 16_000_000, engine: e, ..Default::default() };
        spec.timeline.set_temp(0, 20.0);
        spec.timeline.set_temp(8_000_000, 31.5);
        spec.timeline.set_tilt(4_000_000, -30.0, 0.0);
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let rp = Replay::of_run(&r, spec.run_ns).unwrap();
        use crate::value4::Bit4::{H, L};
        let rgb = |t: u64| ["led16_r", "led16_g", "led16_b", "led17_r", "led17_g", "led17_b"].map(|x| rp.res_at(x, t).unwrap());
        assert_eq!(rgb(3_900_000), [L, L, H, L, L, L]);
        assert_eq!(rgb(15_900_000), [H, L, L, L, L, L]);
        let lit = |t: u64| (0..16).filter(|i| rp.res_at(&format!("led{i}"), t) == Some(H)).collect::<Vec<_>>();
        assert_eq!((lit(3_900_000), lit(15_900_000)), (vec![8], vec![11]));
        let shown = |t: u64| (0..6).rev().map(|k| digit_char(&rp, k, t)).collect::<String>();
        assert_eq!(shown(7_900_000).trim(), "200C");
        assert_eq!(shown(15_900_000).trim(), "315C");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The sensor demo's audio in Icarus: SW0 on with a 1.5 kHz tone at the microphone for 6 ms, then BTNC held from 7 to 13 ms (the 1 kHz beep);
    /// the sound decoded from the audio output has those frequencies, and is silent while the amplifier is off.
    #[test]
    fn sensor_demo_passes_the_microphone_to_the_speaker_and_beeps_in_icarus() { audio_case(Engine::Icarus) }
    /// The same in Verilator (the microphone's samples read at run time).
    #[test]
    fn sensor_demo_passes_the_microphone_to_the_speaker_and_beeps_in_verilator() { audio_case(Engine::Verilator) }
    fn audio_case(e: Engine) {
        let Some((p, tools, work)) = scratch("sensor-demo", &format!("audio-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let m = map(&p, &nexys());
        let mut spec = SimSpec { run_ns: 14_000_000, engine: e, ..Default::default() };
        spec.timeline.mic = Mic::tone(1500.0, 0.5);
        spec.timeline.set(&m, "sw0", 0, true).unwrap();
        spec.timeline.set(&m, "sw0", 6_000_000, false).unwrap();
        spec.timeline.press(&m, "btnc", 7_000_000, 6_000_000, false).unwrap();
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let rp = Replay::of_run(&r, spec.run_ns).unwrap();
        let s = pwm_audio(&rp, 48_000).unwrap();
        let ms = |a: f64, b: f64| &s[(a * 48.0) as usize..(b * 48.0) as usize];
        let (mic, beep) = (tone_hz(ms(0.5, 5.5), 48_000).unwrap(), tone_hz(ms(7.5, 12.5), 48_000).unwrap());
        println!("mic {mic:.1} Hz, beep {beep:.1} Hz");
        assert!((mic - 1500.0).abs() < 30.0, "{mic}");
        assert!((beep - 1000.0).abs() < 20.0, "{beep}");
        assert!(ms(6.2, 6.8).iter().all(|x| *x == 0.0));
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// Report 71 section 3.6: the microphone's generator, its samples traced (`SimSpec::mic_trace`) and compared within 1 LSB with a Rust
    /// copy of the model's formula: a sine with a hold, a step at 3 ms, a linear sweep at 6 ms and a logarithmic one at 7.5 ms; then a square
    /// with a step. End to end, the sensor demo's speaker (SW0 on) plays 1 kHz before the step and 2 kHz after it. In Icarus, the Verilator
    /// harness, and the Verilator timing testbench (the design given a delay, so that the harness refuses it).
    #[test]
    fn the_microphone_generator_follows_its_reference_in_icarus() { mic_gen_case(Engine::Icarus, false) }
    #[test]
    fn the_microphone_generator_follows_its_reference_in_the_verilator_harness() { mic_gen_case(Engine::Verilator, false) }
    #[test]
    fn the_microphone_generator_follows_its_reference_in_the_verilator_timing_testbench() { mic_gen_case(Engine::Verilator, true) }
    fn mic_gen_case(e: Engine, timing: bool) {
        let Some((p, tools, work)) = scratch("sensor-demo", &format!("micgen-{}{}", e.key(), if timing { "-t" } else { "" })) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let p = if timing {
            let f = work.join("sensor_demo.v");
            let t = crate::fsx::read_to_string(&f).unwrap();
            let i = t.rfind("endmodule").unwrap();
            crate::fsx::write(&f, format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..])).unwrap();
            Project::load(&work).unwrap()
        } else { p };
        let m = map(&p, &nexys());
        for square in [false, true] {
            let mut spec = SimSpec { run_ns: if square { 4_000_000 } else { 9_000_000 }, engine: e, mic_trace: true, ..Default::default() };
            spec.timeline.mic = Mic::Synth { square, level: 0.5, freq: vec![(0, Seg::Hold(1000.0))] };
            spec.timeline.mic_hold(3_000_000, 2000.0);
            if !square {
                spec.timeline.mic_ramp(6_000_000, 4000.0, 1_000_000, false);
                spec.timeline.mic_ramp(7_500_000, 500.0, 1_000_000, true);
            }
            spec.timeline.set(&m, "sw0", 0, true).unwrap();
            let mut log = String::new();
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| { log.push_str(l); log.push('\n'); }).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log}", r.msgs);
            if e == Engine::Verilator { assert_eq!(vlt_status(&p, &nexys(), &[], &tools).unwrap().kind, if timing { crate::vlt::Kind::Timing } else { crate::vlt::Kind::Harness }); }
            let trace = crate::fsx::read_to_string(work.join("build").join(MIC_TRACE)).unwrap();
            let (worst, n, segs) = mic_reference(&spec.timeline.mic, &trace);
            let want_segs = spec.timeline.mic.model_segs().len();
            println!("{} square={square}: {n} samples, {segs} segments, worst difference {worst} LSB", e.key());
            assert!(n as u64 >= spec.run_ns * 48 / 1_000_000 - 100 && segs == want_segs && worst <= 1, "{n} samples, {segs} of {want_segs} segments, worst {worst}");
            if !square {
                let rp = Replay::of_run(&r, spec.run_ns).unwrap();
                let s = pwm_audio(&rp, 48_000).unwrap();
                let ms = |a: f64, b: f64| &s[(a * 48.0) as usize..(b * 48.0) as usize];
                let (f1, f2) = (tone_hz(ms(0.5, 2.5), 48_000).unwrap(), tone_hz(ms(3.5, 5.5), 48_000).unwrap());
                println!("speaker {f1:.1} Hz, then {f2:.1} Hz");
                assert!((f1 - 1000.0).abs() < 20.0 && (f2 - 2000.0).abs() < 40.0, "{f1} {f2}");
            }
        }
        let _ = crate::fsx::remove_dir_all(&work);
    }
    /// Report 71 section 3.3: a WAV file is cut to the run's length (a live run keeps all of it) and in Verilator to `MIC_MAXN`, with a note;
    /// a missing file stops the run with its error. The two model files share one `step` task.
    #[test]
    fn the_wav_file_is_cut_to_the_run_and_to_the_verilator_limit() {
        let dir = crate::fsx::temp_dir().join(format!("similera-micwav-{}", std::process::id()));
        crate::fsx::create_dir_all(&dir).unwrap();
        let n = MIC_MAXN + 10;
        wav::write16(&dir.join("long.wav"), 48_000, 1, &vec![1i16; n]).unwrap();
        let mut spec = SimSpec { run_ns: 1_000_000, ..Default::default() };
        spec.timeline.mic = Mic::Wav { path: "long.wav".into() };
        let got = |s: &SimSpec| mic_wav(&dir, s).unwrap().map(|(r, x, notes)| (r, x.len(), notes));
        assert_eq!(got(&spec), Some((48_000, 49, vec![])));
        spec.run_ns = 60_000_000_000;
        assert_eq!(got(&spec), Some((48_000, n, vec![])));
        spec.engine = Engine::Verilator;
        assert_eq!(got(&spec), Some((48_000, MIC_MAXN, vec!["the WAV file is cut to its first 2097152 samples (43.7 s), the Verilator program's limit".to_string()])));
        spec.engine = Engine::Icarus;
        spec.run_ns = 1_000_000;
        spec.live = Some(Live { ctl: "x".into(), poll_ns: LIVE_POLL_NS });
        assert_eq!(got(&spec).map(|g| g.1), Some(n));
        spec.timeline.mic = Mic::Wav { path: "none.wav".into() };
        assert_eq!(mic_wav(&dir, &spec).unwrap_err(), format!("the WAV file {} was not found", dir.join("none.wav").display()));
        let _ = crate::fsx::remove_dir_all(&dir);
        let task = |s: &str| s[s.find("  task step;").unwrap()..].to_string();
        assert_eq!(task(MODEL_MIC), task(MODEL_MIC_RT));
    }

    /// Report 71 section 3.6, live: a Hold set at the live end while the run goes changes the generator's frequency from then (the traced
    /// samples follow the reference with the segment time the model took), and a live run loops a WAV file (the harness used to play it once;
    /// now `+similera_mic_loop`).
    #[test]
    fn a_live_run_takes_the_microphone_at_once_and_loops_a_wav_file_in_icarus() { live_mic_case(Engine::Icarus) }
    #[test]
    fn a_live_run_takes_the_microphone_at_once_and_loops_a_wav_file_in_verilator() { live_mic_case(Engine::Verilator) }
    fn live_mic_case(e: Engine) {
        let Some((p, tools, work)) = scratch("sensor-demo", &format!("livemic-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let m = map(&p, &nexys());
        let fields = live_fields(&m);
        let build = work.join("build");
        crate::fsx::create_dir_all(&build).unwrap();
        let (ctl, vcd) = (build.join("board_live.txt"), build.join("board.vcd"));
        let sim_t = || -> u64 { let t = crate::fsx::read_to_string(&vcd).unwrap_or_default(); let cut = t.rfind("\n#").unwrap_or(0); crate::vcd::parse(&t[..cut]).map_or(0, |v| v.end_ns() as u64) };
        let wait = |ns: u64| { let t0 = web_time::Instant::now(); while sim_t() < ns { assert!(t0.elapsed().as_secs() < 120, "live run stalled at {} ns", sim_t()); std::thread::sleep(std::time::Duration::from_millis(100)); } sim_t() };
        // 1 ms of a 1 kHz sine, never 0 (so a sample read past the end without the loop shows)
        let one: Vec<i16> = (0..48).map(|i| (8000.0 * (2.0 * std::f64::consts::PI * i as f64 / 48.0).sin()).round() as i16 + 1).collect();
        wav::write16(&work.join("one_ms.wav"), 48_000, 1, &one).unwrap();
        for wav_run in [false, true] {
            let _ = crate::fsx::remove_file(&vcd);
            let mut tl = Timeline::default();
            tl.set(&m, "sw0", 0, true).unwrap();
            tl.mic = if wav_run { Mic::Wav { path: "one_ms.wav".into() } } else { Mic::tone(1000.0, 0.5) };
            crate::fsx::write(&ctl, live_line(&m, &fields, 1, &tl, 0)).unwrap();
            let spec = SimSpec { timeline: tl.clone(), live: Some(Live { ctl: crate::exec::fwd(&ctl), poll_ns: LIVE_POLL_NS }), engine: e, mic_trace: true, ..Default::default() };
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (c2, p2, t2, s2) = (cancel.clone(), Project::load(&work).unwrap(), tools.clone(), spec.clone());
            let h = std::thread::spawn(move || run(&p2, &nexys(), &s2, &t2, &RunOpts { record: false, ..Default::default() }, Some(&c2), &mut |_| {}));
            let t_change = wait(1_000_000);
            if !wav_run {
                tl.mic_hold(t_change, 3000.0);
                crate::fsx::write(&ctl, live_line(&m, &fields, 2, &tl, t_change)).unwrap();
            }
            // Verilator runs some milliseconds ahead of the file it reads the change from, more so on a busy PC
            let t_end = wait(t_change + if e == Engine::Verilator { 10_000_000 } else { 1_500_000 });
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            let r = h.join().unwrap().unwrap();
            assert_eq!(r.stopped, Some(Stopped::Cancelled), "{:?}", r.msgs);
            let trace = crate::fsx::read_to_string(build.join(MIC_TRACE)).unwrap();
            if wav_run {
                let w: Vec<(usize, i64)> = trace.lines().filter_map(|l| l.strip_prefix("w ")).map(|l| { let (a, b) = l.split_once(' ').unwrap(); (a.parse().unwrap(), b.parse().unwrap()) }).collect();
                println!("{}: WAV samples traced up to index {:?}", e.key(), w.last());
                assert!(w.last().map_or(false, |x| x.0 >= 96), "the run went past two lengths of the file: {:?}", w.last());
                assert!(w.iter().all(|(i, x)| *x == one[i % 48] as i64), "every sample is the file's, looped");
            } else {
                let (worst, n, segs) = mic_reference(&tl.mic, &trace);
                let t0: f64 = trace.lines().find_map(|l| l.strip_prefix("seg 2 ")).map(|x| x.trim().parse().unwrap()).unwrap_or(0.0);
                println!("{}: change written at {t_change} ns, taken at {t0} ns; {n} samples, worst difference {worst} LSB", e.key());
                assert!(segs == 2 && worst <= 1 && t0 >= t_change as f64 && t0 < t_end as f64, "{segs} segments, worst {worst}, taken at {t0}");
            }
        }
        let _ = crate::fsx::remove_dir_all(&work);
    }
    /// The model's generator (report 71 section 3.2) in Rust over the traced sample indices, with the segment times the model took (its `seg`
    /// lines): (largest difference from the traced samples, samples, segments).
    fn mic_reference(mic: &Mic, trace: &str) -> (i64, usize, usize) {
        let Mic::Synth { square, level, .. } = mic else { panic!("not the generator") };
        let lv = (level * 32767.0).round();
        let segs = mic.model_segs();
        let (mut ph, mut last, mut t0, mut cur) = (0.0f64, 0i64, 0.0f64, segs[0]);
        let (mut worst, mut n, mut k) = (0i64, 0usize, 0usize);
        for l in trace.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w[0] == "w" { continue; }
            if w[0] == "seg" { k = w[1].parse().unwrap(); t0 = w[2].parse().unwrap(); cur = segs[k - 1]; continue; }
            let (gi, x): (i64, i64) = (w[0].parse().unwrap(), w[1].parse().unwrap());
            let u = if cur.dur_us <= 0 { 1.0 } else { ((gi as f64 * 1.0e9 / 48000.0 - t0) / (cur.dur_us as f64 * 1000.0)).clamp(0.0, 1.0) };
            let a = cur.hz100 as f64;
            let f = if cur.log { a * (cur.to_hz100 as f64 / a).powf(u) } else { a + (cur.to_hz100 - cur.hz100) as f64 * u };
            ph += f / 100.0 * (gi - last) as f64 / 48000.0;
            ph -= ph.floor();
            let y = if *square { if ph < 0.5 { lv } else { -lv } } else { let v = lv * (6.283185307179586 * ph).sin(); (v + if v >= 0.0 { 0.5 } else { -0.5 }).trunc() };
            last = gi;
            worst = worst.max((y as i64 - x).abs());
            n += 1;
        }
        (worst, n, k)
    }

    /// The live testbench reads the control line every poll and has no end; the sensor buses are not dumped, the heartbeat is.
    #[test]
    fn the_live_testbench_polls_the_control_file_and_has_no_end() {
        let m = map(&fixture("sensor-demo"), &nexys());
        let fields = live_fields(&m);
        let var = |k: usize, t: &str, p: &str, env: parts::Env| LiveField::Var(parts::Var { k, target: t.into(), port: p.into(), env });
        assert_eq!(fields, vec![LiveField::Bit("sw0".into()), LiveField::Bit("btnc".into()), var(0, "similera_tmp.t16", "similera_tmp_t16", parts::Env::TempC128),
                                var(1, "similera_acl.gx", "similera_acl_gx", parts::Env::AccelMg(0)), var(2, "similera_acl.gy", "similera_acl_gy", parts::Env::AccelMg(1)),
                                var(3, "similera_acl.gz", "similera_acl_gz", parts::Env::AccelMg(2))]
                                .into_iter().chain(parts::MicField::ALL.iter().enumerate().map(|(i, (n, f))| var(4 + i, &format!("similera_mic.{n}"), &format!("similera_mic_{n}"), parts::Env::Mic(*f)))).collect::<Vec<_>>());
        let mut tl = Timeline::default();
        tl.set_temp(0, 31.5); tl.set_tilt(5, -30.0, 0.0); tl.set(&m, "sw0", 7, true).unwrap();
        assert_eq!(live_line(&m, &fields, 3, &tl, 4), "3 0 0 4032 0 0 1000 0 0 0 100000 100000 0 0 0 3\n");
        tl.mic_hold(8, 2000.0);
        assert_eq!(live_line(&m, &fields, 4, &tl, 9), "4 1 0 4032 500 0 866 2 0 16384 200000 200000 0 0 2 4\n");
        let spec = SimSpec { live: Some(Live { ctl: "ctl.txt".into(), poll_ns: LIVE_POLL_NS }), timeline: tl, ..Default::default() };
        let tb = testbench(&m, &spec).unwrap();
        for want in ["similera_fd = $fopen(\"ctl.txt\", \"r\");", "$fscanf(similera_fd, \"%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d\"", "similera_n == 16", "sw0 = similera_v0;",
                     "similera_tmp.t16 = similera_v2;", "similera_acl.gz = similera_v5;", "#200000;", "$dumpflush;", "similera_board_tb.similera_live_t", ".LOOP(1)"] {
            assert!(tb.contains(want), "missing {want:?} in\n{tb}");
        }
        assert!(!tb.contains("$finish") && !tb.contains("similera_board_tb.m_clk") && !tb.contains("similera_board_tb.acl_sclk") && !tb.contains("similera_board_tb.aud_pwm"));
        assert!(!tb.contains("#5 sw0") && !tb.contains("#7 sw0"));
    }

    /// Live mode in Icarus: the sensor demo runs without an end; the control file says flat at 20.0 degrees C, then (while it runs) roll -30 and
    /// 31.5 degrees C; LD16 goes from blue to red and the display from "20.0C" to "31.5C"; Stop ends it.
    #[test]
    fn live_run_follows_the_control_file_in_icarus() { live_case(Engine::Icarus) }
    /// The same in Verilator: the program built for Simulate runs live with +similera_live.
    #[test]
    fn live_run_follows_the_control_file_in_verilator() { live_case(Engine::Verilator) }
    fn live_case(e: Engine) {
        let Some((p, tools, work)) = scratch("sensor-demo", &format!("live-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let m = map(&p, &nexys());
        let fields = live_fields(&m);
        let ctl = work.join("build").join("board_live.txt");
        crate::fsx::create_dir_all(work.join("build")).unwrap();
        let mut tl = Timeline::default();
        tl.set_temp(0, 20.0);
        crate::fsx::write(&ctl, live_line(&m, &fields, 1, &tl, 0)).unwrap();
        let ov = [("POLL_CYCLES", "5000"), ("I2C_DIV", "25"), ("SPI_DIV", "5"), ("SCAN_BITS", "10")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec();
        let spec = SimSpec { overrides: ov, timeline: tl.clone(), live: Some(Live { ctl: crate::exec::fwd(&ctl), poll_ns: LIVE_POLL_NS }), engine: e, ..Default::default() };
        let vcd = work.join("build").join("board.vcd");
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (c2, p2, t2, s2) = (cancel.clone(), Project::load(&work).unwrap(), tools.clone(), spec.clone());
        let h = std::thread::spawn(move || run(&p2, &nexys(), &s2, &t2, &RunOpts { record: false, ..Default::default() }, Some(&c2), &mut |_| {}));
        // the simulated time so far, from the heartbeat in the VCD (cut at the last complete time stamp)
        let sim_t = || -> u64 { let t = crate::fsx::read_to_string(&vcd).unwrap_or_default(); let cut = t.rfind("\n#").unwrap_or(0); crate::vcd::parse(&t[..cut]).map_or(0, |v| v.end_ns() as u64) };
        let wait = |ns: u64| { let t0 = web_time::Instant::now(); while sim_t() < ns { assert!(t0.elapsed().as_secs() < 120, "live run stalled at {} ns", sim_t()); std::thread::sleep(std::time::Duration::from_millis(100)); } sim_t() };
        let t_change = wait(1_500_000);
        tl.set_temp(t_change, 31.5);
        tl.set_tilt(t_change, -30.0, 0.0);
        crate::fsx::write(&ctl, live_line(&m, &fields, 2, &tl, t_change)).unwrap();
        let t_end = wait(t_change + 1_500_000);
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = h.join().unwrap().unwrap();
        assert_eq!(r.stopped, Some(Stopped::Cancelled), "{:?}", r.msgs);
        println!("changed at {t_change} ns, stopped after {t_end} ns (wall {:.1} s)", r.sim_s);
        let rp = Replay::of_run(&r, 0).unwrap();
        use crate::value4::Bit4::{H, L};
        let rgb = |t: u64| ["led16_r", "led16_b"].map(|x| rp.res_at(x, t).unwrap());
        assert_eq!(rgb(t_change - 100_000), [L, H]);
        assert_eq!(rgb(t_end - 10_000), [H, L]);
        let shown = |t: u64| (0..6).rev().map(|k| digit_char(&rp, k, t)).collect::<String>();
        assert_eq!(shown(t_change - 100_000).trim(), "200C");
        assert_eq!(shown(t_end - 10_000).trim(), "315C");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The VGA demo's map has the monitor: its testbench instance takes the twelve colour bits (most significant first) and the sync lines, the
    /// mode table is in the model, and the VGA lines are not in the VCD.
    #[test]
    fn the_testbench_has_the_vga_monitor_of_the_vga_demo() {
        let m = map(&fixture("vga-demo"), &nexys());
        let v = parts::vga(&m).expect("the VGA connector is used");
        assert_eq!((v.hs.as_str(), v.vs.as_str(), v.rgb[0].as_deref(), v.rgb[11].as_deref()), ("vga_hs", "vga_vs", Some("vga_r[3]"), Some("vga_b[0]")));
        let tb = testbench(&m, &SimSpec { run_ns: 1_000_000, vga_dir: "C:/x y/board_vga".into(), ..Default::default() }).unwrap();
        for want in ["similera_vga #(.DIR(\"C:/x y/board_vga\")) similera_vga_mon (.rgb({vga_r[3], vga_r[2], vga_r[1], vga_r[0], vga_g[3], vga_g[2], vga_g[1], vga_g[0], vga_b[3], vga_b[2], vga_b[1], vga_b[0]}), .hs(vga_hs), .vs(vga_vs));",
                     "module similera_vga", "pick(0, 640, 480, 800, 144, 525, 35, 31.4688);", "pick(1, 800, 600, 1056, 216, 628, 27, 37.8788);", "(1.0 - 0.03) * f",
                     "$dumpvars(0, similera_board_tb.sw0, similera_board_tb.btnc);"] {
            assert!(tb.contains(want), "missing {want:?} in\n{tb}");
        }
        assert!(!tb.contains("@TOL@") && !tb.contains("// MODES"));
        // one colour bit is enough; without a sync line there is no monitor
        let mut m2 = m.clone();
        m2.bits.retain(|b| !b.res.starts_with("vga_") || b.res == "vga_g3" || b.res == "vga_hs" || b.res == "vga_vs");
        assert_eq!(parts::vga(&m2).map(|v| v.rgb.iter().filter(|x| x.is_some()).count()), Some(1));
        m2.bits.retain(|b| b.res != "vga_vs");
        assert_eq!(parts::vga(&m2), None);
    }

    /// The review design `board-demo` (the sensor demo and the VGA demo together) uses every part the sensor panel shows.
    #[test]
    fn the_board_demo_uses_every_part_of_the_sensor_panel() {
        let ids: Vec<String> = parts::bound(&map(&fixture("board-demo"), &nexys())).into_iter().map(|b| b.id).collect();
        for want in ["tmp", "acl", "mic", "aud", "vga"] { assert!(ids.iter().any(|x| x == want), "{want} in {ids:?}"); }
    }

    /// The Verilator testbench is the same for every run of a design (one Build serves Simulate and Live): the timeline, the run length, the
    /// initial levels, the microphone and live mode do not change it; the overrides do. The stimulus file carries the rest.
    #[test]
    fn the_verilator_testbench_does_not_depend_on_the_run() {
        let p = fixture("board-demo");
        let m = map(&p, &nexys());
        let base = SimSpec { engine: Engine::Verilator, ..Default::default() };
        let tb = testbench(&m, &base).unwrap();
        let mut other = base.clone();
        other.run_ns = 5_000_000;
        other.timeline.set(&m, "sw0", 1_000, true).unwrap();
        other.timeline.set_temp(0, 31.5);
        other.timeline.set_tilt(1_000, -30.0, 0.0);
        other.timeline.mic = Mic::tone(1000.0, 0.5);
        other.initial.insert("btnc".into(), true);
        assert_eq!(testbench(&m, &other).unwrap(), tb);
        other.live = Some(Live { ctl: "x.txt".into(), poll_ns: 7 });
        assert_eq!(testbench(&m, &other).unwrap(), tb);
        for want in ["$test$plusargs(\"similera_live\")", "similera_poll=%d", "similera_pdm_mic_rt", "-2: similera_tmp.t16 = similera_sv;", "-5: similera_acl.gz = similera_sv;", "default: $finish;", "$c(\"Verilated::runFlushCallbacks();\");"] {
            assert!(tb.contains(want), "missing {want:?} in\n{tb}");
        }
        let mut ov = base.clone();
        ov.overrides = vec![("X".into(), "1".into())];
        assert_ne!(testbench(&m, &ov).unwrap(), tb);
        // the stimulus: the initial level that differs from idle and the sensor values at 0, then the changes in time order, then the end
        other.live = None;
        let bits = stim_bits(&m, &periph_tb(&m, &base).3);
        let (i0, i1) = (bits.iter().position(|b| b == "sw0").unwrap(), bits.iter().position(|b| b == "btnc").unwrap());
        let g = accel_g(-30.0, 0.0);
        // the microphone's values at 0, the segment number last (a tone of 1 kHz at level 0.5)
        let want = format!("0 {i1} 1\n0 -2 {}\n0 -6 2\n0 -7 0\n0 -8 16384\n0 -9 100000\n0 -10 100000\n0 -11 0\n0 -12 0\n0 -13 1\n1000 -3 {}\n0 -4 {}\n0 -5 {}\n0 {i0} 1\n4999000 -1 0\n", t16(31.5), mg(g[0]), mg(g[1]), mg(g[2]));
        assert_eq!(stim_text(&m, &other).unwrap(), want);
    }

    /// The index and the frame files the model writes, read back: whole lines only, unknown modes refused, X pixels drawn black and counted.
    #[test]
    fn a_live_run_keeps_only_the_newest_pictures() {
        let d = std::env::temp_dir().join(format!("similera_sweep_{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
        let have = || (0..20).filter(|n| vga_file(&d, *n).exists()).collect::<Vec<u64>>(); let put = |n: u64| std::fs::write(vga_file(&d, n), [b'0'; 100]).unwrap();
        sweep_pictures(&d, 300); assert!(have().is_empty()); std::fs::write(d.join(VGA_INDEX), [b'x'; 1000]).unwrap();
        for n in [0, 1, 4, 5, 9, 10] { put(n); } sweep_pictures(&d, 300); assert_eq!(have(), [5, 9, 10], "numbers with gaps; the index does not count");
        for n in 11..14 { put(n); } sweep_pictures(&d, 300); assert_eq!(have(), [11, 12, 13]); sweep_pictures(&d, 50); assert_eq!(have(), [13], "the newest stays"); assert!(d.join(VGA_INDEX).exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn vga_index_and_frames_read_back() {
        let ev = vga_index("frame 0 32160000 0\nunknown 40000000 449 31469\nframe 1 48 9\nbad line\nframe 2 4");
        assert_eq!(ev, vec![VgaEvent::Frame { n: 0, t_ns: 32_160_000, mode: 0 }, VgaEvent::Unknown { t_ns: 40_000_000, lines: 449, hz: 31_469 }]);
        let (px, bad) = vga_frame("fff0f0\n00fxxx\n", 2, 2);
        assert_eq!(px, vec![255, 255, 255, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
        assert_eq!(bad, 1);
        let m = VGA_MODES[0];
        assert!((m.khz() - 31.469).abs() < 0.001 && (m.hz() - 59.94).abs() < 0.01, "{} {}", m.khz(), m.hz());
        // no two modes' line frequency windows overlap
        for a in &VGA_MODES { for b in &VGA_MODES { if a != b { assert!((a.khz() - b.khz()).abs() > VGA_TOL * (a.khz() + b.khz()), "{} {}", a.name, b.name); } } }
        // the simulation modes: a pixel each 100 MHz clock, 90 000 and 333 200 clocks a frame
        for (i, w, clocks) in [(VGA_SIM_MODE, 320, 90_000), (VGA_SIM_MODE_640, 640, 333_200)] {
            let m = VGA_MODES[i];
            assert_eq!((m.w, m.ht * m.vt, m.mhz), (w, clocks, 100.0), "{}", m.name);
        }
    }

    /// A captured frame of the VGA demo: the border on every edge pixel, the eight bars on every pixel of a row in the top half (so each pixel
    /// was sampled in its own slot), and a 64x64 box of `boxc` centred on three quarters of the height.
    fn check_vga_demo_frame(px: &[u8], w: usize, h: usize, boxc: [u8; 3]) {
        let at = |x: usize, y: usize| [px[(y * w + x) * 3], px[(y * w + x) * 3 + 1], px[(y * w + x) * 3 + 2]];
        let white = [255u8; 3];
        for x in 0..w { assert_eq!((at(x, 0), at(x, h - 1)), (white, white), "border at x {x}"); }
        for y in 0..h { assert_eq!((at(0, y), at(w - 1, y)), (white, white), "border at y {y}"); }
        let bars = [[255, 255, 255], [255, 255, 0], [0, 255, 255], [0, 255, 0], [255, 0, 255], [255, 0, 0], [0, 0, 255], [0, 0, 0]];
        for y in [1, h / 4, h / 2 - 1] { for x in 1..w - 1 { assert_eq!(at(x, y), bars[x / (w / 8)], "bar at ({x}, {y})"); } }
        let yb = h * 3 / 4;
        let xs: Vec<usize> = (1..w - 1).filter(|x| at(*x, yb) == boxc).collect();
        assert_eq!(xs.len(), 64, "box row {xs:?}");
        assert_eq!(xs[63] - xs[0], 63);
        let ys: Vec<usize> = (1..h - 1).filter(|y| at(xs[0], *y) == boxc).collect();
        assert_eq!((ys.len(), ys[0]), (64, yb - 32));
        assert!((h / 2..h - 1).all(|y| at(xs[0] - 1, y) == [0x22; 3]) || xs[0] == 1);
    }

    /// The VGA demo in Icarus at 640x480 (a pixel every 4 clocks) and at 800x600 (a pixel on 2 of 5 clocks, SW0 on: a cyan box): the monitor
    /// model recognises the mode, and the first whole frame (done at about 32 ms) has the border, the bars and the box where the design put them.
    #[test]
    fn vga_demo_frames_are_captured_in_icarus() {
        for (mode, w, h, sw0, boxc) in [(0usize, 640usize, 480usize, false, [0xff, 0x88, 0x00]), (1, 800, 600, true, [0x00, 0xcc, 0xcc])] {
            let Some((p, tools, work)) = scratch("vga-demo", &format!("vga{mode}")) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
            let m = map(&p, &nexys());
            let mut spec = SimSpec { run_ns: 34_000_000, overrides: vec![("MODE".into(), mode.to_string())], ..Default::default() };
            if sw0 { spec.timeline.set(&m, "sw0", 0, true).unwrap(); }
            let mut log = vec![];
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| log.push(l.to_string())).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
            let dir = work.join("build").join(VGA_DIR);
            let ev = vga_index(&crate::fsx::read_to_string(dir.join(VGA_INDEX)).unwrap());
            println!("mode {mode}: {ev:?}, {:.1} s, VCD {} bytes; {}", r.sim_s, r.vcd_bytes, log.last().unwrap());
            let VgaEvent::Frame { n, t_ns, mode: got } = ev[0].clone() else { panic!("{ev:?}") };
            assert_eq!((n, got, VGA_MODES[got].w as usize, VGA_MODES[got].h as usize), (0, mode, w, h));
            assert!(t_ns > 30_000_000 && t_ns < 34_000_000, "{t_ns}");
            let (px, bad) = vga_frame(&crate::fsx::read_to_string(vga_file(&dir, 0)).unwrap(), w as u32, h as u32);
            assert_eq!(bad, 0);
            check_vga_demo_frame(&px, w, h, boxc);
            assert!(r.vcd_bytes < 10_000, "the VGA lines are not dumped: {} bytes", r.vcd_bytes);
            let _ = crate::fsx::remove_dir_all(&work);
        }
    }

    /// The VGA picture clocked by an MMCM (vga-mmcm) in Icarus with SIMILERA's primitive models: 640x480 from 25.172 MHz (M 9.125, O 36.25)
    /// and 800x600 from 40 MHz (M 10, O 25); the monitor recognises the mode and the bars are where the design put them; LD0 (LOCKED) is on.
    #[test]
    fn vga_mmcm_runs_on_the_mmcm_model_in_icarus() { mmcm_case(Engine::Icarus) }
    /// The same in Verilator's fast path (report 61 L5: the clock core without delays, its edges made by the harness's loop); the same
    /// frames and pixels as Icarus [M 2026-12-08: f0 of mode 0 equal row for row].
    #[test]
    fn vga_mmcm_runs_on_the_mmcm_model_in_verilators_fast_path() { mmcm_case(Engine::Verilator) }
    fn mmcm_case(e: Engine) {
        for (mode, w, h, run_ns) in [(0usize, 640usize, 480usize, 34_000_000u64), (1, 800, 600, 34_000_000)] {
            let Some((p, tools, work)) = scratch("vga-mmcm", &format!("mmcm{mode}-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
            if !have_vlt(e, &tools) { return; }
            let spec = SimSpec { run_ns, engine: e, overrides: vec![("MODE".into(), mode.to_string())], ..Default::default() };
            if e == Engine::Verilator {
                let mut log = String::new();
                vlt_build(&p, &nexys(), &spec.overrides, &tools, None, &mut |l| { log.push_str(l); log.push('\n'); }).unwrap();
                assert!(log.contains("fast path"), "{log}");
            }
            let mut log = vec![];
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| log.push(l.to_string())).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log:?}", r.msgs);
            assert!(log.iter().any(|l| l.starts_with("simulation models added for MMCME2_BASE, BUFG")), "{log:?}");
            let f0 = if mode == 0 { "CLKOUT0 25.1724 MHz" } else { "CLKOUT0 40.0000 MHz" };
            assert!(log.iter().any(|l| l.starts_with("SIMILERA MMCME2_BASE") && l.contains(f0)) && !log.iter().any(|l| l.contains("SIMILERA warning")), "{log:?}");
            let tb = crate::fsx::read_to_string(&r.tb).unwrap();
            assert!(tb.contains("module MMCME2_BASE") && tb.contains("module BUFG") && !tb.contains("module PLLE2_BASE"));
            let dir = work.join("build").join(VGA_DIR);
            let ev = vga_index(&crate::fsx::read_to_string(dir.join(VGA_INDEX)).unwrap());
            println!("mode {mode}: {ev:?}, {:.1} s; msgs {:?}", r.sim_s, r.msgs.iter().map(|m| m.text.clone()).collect::<Vec<_>>());
            let VgaEvent::Frame { n, mode: got, .. } = ev[0].clone() else { panic!("{ev:?}") };
            assert_eq!((n, got), (0, mode));
            let (px, bad) = vga_frame(&crate::fsx::read_to_string(vga_file(&dir, 0)).unwrap(), w as u32, h as u32);
            assert_eq!(bad, 0);
            let at = |x: usize, y: usize| { let i = (y * w + x) * 3; [px[i], px[i + 1], px[i + 2]] };
            let bar = w / 8;
            for (x, y, c) in [(0, h / 2, [0xff, 0xff, 0xff]), (bar / 2, h / 3, [0xff, 0xff, 0xff]), (bar * 2 + bar / 2, h / 2, [0x00, 0xff, 0xff]),
                              (bar * 5 + bar / 2, h / 2, [0xff, 0x00, 0x00]), (bar * 7 + bar / 2, h / 2, [0x00, 0x00, 0x00]), (w - 1, h / 2, [0xff, 0xff, 0xff])] {
                assert_eq!(at(x, y), c, "pixel ({x}, {y}) of mode {mode}");
            }
            let led = Replay::from_text(map(&p, &nexys()), &crate::fsx::read_to_string(&r.vcd).unwrap(), run_ns).unwrap();
            assert_eq!(led.res_at("led0", run_ns - 1), Some(crate::value4::Bit4::H), "LD0 shows LOCKED");
            let _ = crate::fsx::remove_dir_all(&work);
        }
    }

    /// Report 63 acceptance 1: the five Pmod parts bind (JXADC by its own pins) and name their pins; the map knows the inouts and notes the
    /// one with no PULLUP; a PULLUP Pmod input starts high.
    #[test]
    fn pmod_pins_are_board_data() {
        let m = map(&fixture("pmod-demo"), &nexys());
        assert_eq!(parts::bound(&m).iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), vec!["ja", "jb", "jc"]);
        assert_eq!(parts::pmod_pin(&m, "ja1").unwrap().0, "JA1");
        assert_eq!(parts::pmod_pin(&m, "xa_p1").unwrap().0, "JXADC1");
        assert_eq!(parts::pmod_pin(&m, "xa_n4").unwrap().0, "JXADC10");
        assert!(parts::pmod_pin(&m, "led0").is_none());
        assert!(parts::pmod_pin(&m, "jb1").unwrap().1 < parts::pmod_pin(&m, "jc1").unwrap().1);
        assert!(m.by_res("jc1").unwrap().inout && m.by_res("jc2").unwrap().inout && !m.by_res("jc1").unwrap().input);
        assert!(m.notes.iter().any(|n| n == "JC2 (jc2) is an inout with no PULLUP: when released it reads Z in Icarus and 0 in Verilator (on the board it floats)"), "{:?}", m.notes);
        assert!(!m.notes.iter().any(|n| n.contains("JC1")), "{:?}", m.notes);
        assert_eq!(gen_bits(&m).iter().map(|b| b.bit.as_str()).collect::<Vec<_>>(), vec!["jb1", "jb2"]);
        assert!(!idle_level(&m, "jb1"));
        let mut p = fixture("pmod-demo");
        let i = p.docs.iter().position(|d| d.kind == Kind::Constraint).unwrap();
        p.docs[i].text.push_str("\nset_property PULLUP true [get_ports jb1]\n");
        assert!(idle_level(&map(&p, &nexys()), "jb1"));
    }

    /// Report 63 section 3.4: the generator's settings are rounded to whole cycles and checked; `--gen` text both ways; its level as the model.
    #[test]
    fn a_clock_generator_is_rounded_to_whole_cycles() {
        let m = map(&fixture("pmod-demo"), &nexys());
        let mut tl = Timeline::default();
        let (r, p, d, s, e) = parse_gen("jb2=33ns").unwrap();
        let (g, notes) = tl.set_gen(&m, &r, p, d, s, e).unwrap();
        assert_eq!((g.period_ns, g.high_ns, g.start_ns, g.stop_ns), (30, 20, 10, None));
        assert!(notes.iter().any(|n| n == "the period 33ns is rounded to 30ns (whole cycles of 10 ns)"), "{notes:?}");
        let (r, p, d, s, e) = parse_gen("jb2=1us,50%@10us-110us").unwrap();
        let (g, notes) = tl.set_gen(&m, &r, p, d, s, e).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(tl.gens.len(), 1, "one generator per pin");
        assert_eq!(g.text("jb2"), "jb2=1us,50%@10us-110us");
        assert_eq!(parse_gen("jb2=25MHz").unwrap().1, 40.0);
        assert_eq!((g.level_at(9_999, 10.0), g.level_at(10_000, 10.0), g.level_at(10_499, 10.0), g.level_at(10_500, 10.0), g.level_at(110_000, 10.0)), (None, Some(true), Some(true), Some(false), None));
        assert!(tl.set_gen(&m, "jb2", 10.0, 50.0, 0, None).unwrap_err().contains("shorter than two board-clock cycles"));
        assert!(tl.set_gen(&m, "ja1", 1000.0, 50.0, 0, None).unwrap_err().contains("an output of the design"));
        assert!(tl.set_gen(&m, "jc1", 1000.0, 50.0, 0, None).unwrap_err().contains("an inout of the design"));
        assert!(tl.set_gen(&m, "jd1", 1000.0, 50.0, 0, None).unwrap_err().contains("no port of pmod_demo"));
        assert!(tl.set_gen(&m, "led0", 1000.0, 50.0, 0, None).unwrap_err().contains("not a Pmod pin"));
        // the Verilator stimulus sets the four values at time 0; the Icarus testbench has them as parameters
        let spec = SimSpec { run_ns: 200_000, timeline: tl.clone(), ..Default::default() };
        let st = stim_text(&m, &spec).unwrap();
        assert!(st.starts_with("0 -6 100\n0 -7 50\n0 -8 1000\n0 -9 11000\n"), "{st}");
        assert!(testbench(&m, &spec).unwrap().contains("similera_gen #(.PERIOD0(100), .HIGH0(50), .START0(1000), .STOP0(11000)) similera_jb_2 (.clk(clk)"));
        tl.remove_gen("jb2");
        assert!(tl.gens.is_empty());
    }

    /// Report 63 acceptance 2, 5 and 6 on the pmod-demo fixture in Icarus, Verilator's fast path and its timing testbench (a delay added to a
    /// copy of the design moves it there).
    #[test]
    fn pmod_demo_in_icarus() { pmod_case(Engine::Icarus, false) }
    #[test]
    fn pmod_demo_in_verilator() { pmod_case(Engine::Verilator, false) }
    #[test]
    fn pmod_demo_in_verilator_timing() { pmod_case(Engine::Verilator, true) }
    fn pmod_case(e: Engine, timing: bool) {
        use crate::value4::Bit4;
        let Some((_, tools, work)) = scratch("pmod-demo", &format!("pmod-{}-{timing}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        if timing {
            let f = work.join("pmod_demo.v");
            let t = crate::fsx::read_to_string(&f).unwrap();
            let i = t.rfind("endmodule").unwrap();
            crate::fsx::write(&f, format!("{}    reg similera_dly = 1'b0;\n    always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..])).unwrap();
        }
        let p = Project::load(&work).unwrap();
        let m = map(&p, &nexys());
        let go = |tl: Timeline| -> Replay {
            let spec = SimSpec { run_ns: 200_000, engine: e, timeline: tl, ..Default::default() };
            let mut log = vec![];
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| log.push(l.to_string())).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log:?}", r.msgs);
            let text = crate::fsx::read_to_string(&r.vcd).unwrap();
            if e == Engine::Verilator { assert_eq!(text.contains("(Verilator, fast path)"), !timing, "{log:?}"); }
            Replay::from_text(r.map.clone(), &text, 200_000).unwrap()
        };
        let nib = |rp: &Replay, first: usize, t: u64| -> u8 {
            let res = if first == 1 { ["ja1", "ja2", "ja3", "ja4"] } else { ["ja7", "ja8", "ja9", "ja10"] };
            res.iter().enumerate().map(|(i, r)| ((rp.res_at(r, t) == Some(Bit4::H)) as u8) << i).sum()
        };
        // 2: jb1 high from 0: ja_cnt steps every 1 us
        let mut tl = Timeline::default();
        tl.set(&m, "jb1", 0, true).unwrap();
        let rp = go(tl);
        for (t, want) in [(5_500u64, 5u8), (20_500, 20), (50_500, 50), (100_500, 100), (150_500, 150)] {
            let got = nib(&rp, 1, t);
            assert!(matches!((got as i32 - (want % 16) as i32).rem_euclid(16), 0 | 1 | 15), "{}: ja_cnt at {t} ns = {got}, want {want} mod 16 (+-1)", e.name());
        }
        // 6: jc1 is pulled up when released, low from 20 to 30 us; led0 follows; jc2 has no pull-up
        for (t, l) in [(10_000u64, Bit4::H), (25_000, Bit4::L), (35_000, Bit4::H)] {
            assert_eq!((rp.res_at("jc1", t), rp.res_at("led0", t)), (Some(l), Some(l)), "{} at {t} ns", e.name());
        }
        // Verilator has no Z on a released line without a pull-up: it reads 0 there [M 2026-12-08] (report 63 "Built")
        assert_eq!(rp.res_at("jc2", 10_000), Some(if e == Engine::Icarus { Bit4::Z } else { Bit4::L }), "{}", e.name());
        // 2: jb1 low from 50 to 100 us: ja_cnt holds
        let mut tl = Timeline::default();
        tl.set(&m, "jb1", 0, true).unwrap();
        tl.set(&m, "jb1", 50_000, false).unwrap();
        tl.set(&m, "jb1", 100_000, true).unwrap();
        let rp = go(tl);
        assert_eq!(nib(&rp, 1, 50_500), nib(&rp, 1, 99_500), "{}", e.name());
        // 5: a 1 MHz generator on jb2 from 10 to 110 us: 100 rising edges, counted on ja_ext (100 mod 16 = 4)
        let mut tl = Timeline::default();
        tl.set_gen(&m, "jb2", 1000.0, 50.0, 10_000, Some(110_000)).unwrap();
        let rp = go(tl);
        let ch = rp.res_changes_of("jb2").unwrap();
        let rises = ch.windows(2).filter(|w| w[0].1 == Bit4::L && w[1].1 == Bit4::H).count();
        assert_eq!((rises, ch.iter().find(|c| c.1 == Bit4::H).map(|c| c.0), nib(&rp, 7, 150_000)), (100, Some(10_000), 4), "{}: {:?}", e.name(), &ch[..4.min(ch.len())]);
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The PS/2 keyboard on the ps2-keys fixture (report 62 acceptance 1 to 5) in Icarus.
    #[test]
    fn ps2_keyboard_talks_to_the_fixture_in_icarus() { ps2_case(Engine::Icarus) }
    /// The same in Verilator's fast path: the same bytes at the same times (within one clock phase).
    #[test]
    fn ps2_keyboard_talks_to_the_fixture_in_verilator() { ps2_case(Engine::Verilator) }
    fn ps2_case(e: Engine) {
        let Some((p, tools, work)) = scratch("ps2-keys", &format!("ps2-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let m = map(&p, &nexys());
        assert!(m.notes.iter().all(|n| !n.contains("PULLUP")), "{:?}", m.notes);
        let go = |run_ns: u64, tl: Timeline| -> (Vec<(bool, u8, u64)>, Replay) {
            let spec = SimSpec { run_ns, engine: e, timeline: tl, ..Default::default() };
            let mut log = vec![];
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| log.push(l.to_string())).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log:?}", r.msgs);
            assert!(!log.iter().any(|l| l.contains("SIMILERA ps2")), "{log:?}");
            let rp = Replay::from_text(map(&p, &nexys()), &crate::fsx::read_to_string(&r.vcd).unwrap(), run_ns).unwrap();
            let b = rp.ps2().unwrap();
            assert!(b.iter().all(|x| x.ok), "{b:?}");
            (b.iter().map(|x| (x.from_host, x.byte, x.t_ns)).collect(), rp)
        };
        // the bytes and their times (Icarus, M 2026-12-08); Verilator must agree within one clock phase (40 us)
        let check = |got: &[(bool, u8, u64)], want: &[(bool, u8, u64)], what: &str| {
            assert_eq!(got.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), want.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), "{what}: {got:x?}");
            for (g, w) in got.iter().zip(want) { assert!(g.2.abs_diff(w.2) <= 40_000, "{what}: {got:?}"); }
        };
        let (k, h) = (false, true);
        // 1: two keys, pressed 1 ms each; the display shows the last two bytes, F0 32; LD0 off (the last code was a break)
        let mut tl = Timeline::default();
        tl.ps2_key(2_000_000, "a", 1_000_000).unwrap();
        tl.ps2_key(6_000_000, "b", 1_000_000).unwrap();
        let (b, rp) = go(12_000_000, tl);
        check(&b, &[(k, 0xAA, 1_840_005), (k, 0x1C, 2_840_005), (k, 0xF0, 3_840_005), (k, 0x1C, 4_820_005), (k, 0x32, 6_840_005), (k, 0xF0, 7_840_005), (k, 0x32, 8_820_005)], "two keys");
        assert_eq!(rp.res_at("led0", 7_000_000), Some(crate::value4::Bit4::H));
        assert_eq!(rp.res_at("led0", 11_999_999), Some(crate::value4::Bit4::L));
        let digit = |d: usize| -> u8 {
            // the last time digit d was on, a microsecond later: the low-active segments a..g
            let on = rp.res_changes_of(&format!("an{d}")).unwrap().iter().rev().find(|c| c.1 == crate::value4::Bit4::L).unwrap().0 + 1_000;
            let g: u8 = ["ca", "cb", "cc", "cd", "ce", "cf", "cg"].iter().enumerate().map(|(i, s)| ((rp.res_at(s, on) == Some(crate::value4::Bit4::L)) as u8) << i).sum();
            [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f, 0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71].iter().position(|x| *x == g).unwrap() as u8
        };
        assert_eq!([digit(3), digit(2), digit(1), digit(0)], [0xF, 0x0, 0x3, 0x2]);
        // 2: BTNC at 12 ms: ED and 04 from the design, each answered FA; the lock LEDs: Caps
        let mut tl = Timeline::default();
        tl.press(&m, "btnc", 12_000_000, 1_000_000, false).unwrap();
        let (b, _) = go(20_000_000, tl);
        check(&b, &[(k, 0xAA, 1_840_005), (h, 0xED, 12_980_035), (k, 0xFA, 13_960_035), (h, 0x04, 14_940_085), (k, 0xFA, 15_920_085)], "lock LEDs");
        let bytes: Vec<ps2::Ps2Byte> = b.iter().map(|x| ps2::Ps2Byte { t_ns: x.2, from_host: x.0, byte: x.1, ok: true }).collect();
        assert_eq!(ps2::leds(&bytes, 20_000_000), Some(0b100));
        // 3: the inhibit hits 1C while it is sent: the byte is sent again whole after the design's bytes, once
        let mut tl = Timeline::default();
        tl.ps2_key(2_000_000, "a", 1_000_000).unwrap();
        tl.press(&m, "btnc", 2_300_000, 1_000_000, false).unwrap();
        let (b, _) = go(10_000_000, tl);
        check(&b, &[(k, 0xAA, 1_840_005), (h, 0xED, 3_280_035), (k, 0xFA, 4_260_035), (h, 0x04, 5_240_085), (k, 0xFA, 6_220_085), (k, 0x1C, 7_200_085), (k, 0xF0, 8_180_085), (k, 0x1C, 9_160_085)], "inhibit");
        // 4: unplugged: no byte and the lines never move
        let mut tl = Timeline::default();
        tl.ps2_plug(0, false);
        tl.ps2_key(2_000_000, "a", 1_000_000).unwrap();
        let (b, rp) = go(5_000_000, tl);
        assert!(b.is_empty(), "{b:?}");
        assert_eq!((rp.res_changes("ps2_clk"), rp.res_changes("ps2_data")), (0, 0));
        // 5: the fast clock: the same bytes, each ten times shorter (F0 to 1C of one key: 98 us instead of 980 us); AA still 1 ms after plug-in
        let mut tl = Timeline::default();
        tl.ps2_fast(0, true);
        tl.ps2_key(1_200_000, "a", 400_000).unwrap();
        tl.ps2_key(2_000_000, "b", 400_000).unwrap();
        let (b, _) = go(2_600_000, tl);
        assert_eq!(b.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0xAA, 0x1C, 0xF0, 0x1C, 0x32, 0xF0, 0x32], "{b:x?}");
        assert_eq!((b[3].2 - b[2].2, b[6].2 - b[5].2), (98_000, 98_000), "{b:?}");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The PS/2 mouse on the ps2-mouse fixture (report 72 acceptance 1 to 4) in Icarus.
    #[test]
    fn ps2_mouse_talks_to_the_fixture_in_icarus() { mouse_case(Engine::Icarus) }
    /// The same in Verilator's fast path.
    #[test]
    fn ps2_mouse_talks_to_the_fixture_in_verilator() { mouse_case(Engine::Verilator) }
    fn mouse_case(e: Engine) {
        use crate::value4::Bit4;
        let Some((p, tools, work)) = scratch("ps2-mouse", &format!("mouse-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let go = |run_ns: u64, tl: Timeline| -> (Vec<ps2::Ps2Byte>, Replay) {
            let spec = SimSpec { run_ns, engine: e, timeline: tl, ..Default::default() };
            let mut log = vec![];
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |l| log.push(l.to_string())).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log:?}", r.msgs);
            assert!(!log.iter().any(|l| l.contains("SIMILERA ps2")), "{log:?}");
            let rp = Replay::from_text(map(&p, &nexys()), &crate::fsx::read_to_string(&r.vcd).unwrap(), run_ns).unwrap();
            let b = rp.ps2().unwrap();
            assert!(b.iter().all(|x| x.ok), "{b:?}");
            (b, rp)
        };
        let leds = |rp: &Replay, t: u64| -> u16 { (0..16).map(|i| ((rp.res_at(&format!("led{i}"), t) == Some(Bit4::H)) as u16) << i).sum() };
        let digits = |rp: &Replay| -> [u8; 4] {
            let d = |d: usize| -> u8 {
                let on = rp.res_changes_of(&format!("an{d}")).unwrap().iter().rev().find(|c| c.1 == Bit4::L).unwrap().0 + 1_000;
                let g: u8 = ["ca", "cb", "cc", "cd", "ce", "cf", "cg"].iter().enumerate().map(|(i, s)| ((rp.res_at(s, on) == Some(Bit4::L)) as u8) << i).sum();
                [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f, 0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71].iter().position(|x| *x == g).unwrap() as u8
            };
            [d(3), d(2), d(1), d(0)]
        };
        let (k, h) = (false, true);
        let init = |id: u8| -> Vec<(bool, u8)> {
            let mut v = vec![(k, 0xAA), (k, 0x00), (h, 0xFF), (k, 0xFA), (k, 0xAA), (k, 0x00)];
            for r in [0xC8, 0x64, 0x50] { v.extend([(h, 0xF3), (k, 0xFA), (h, r), (k, 0xFA)]); }
            v.extend([(h, 0xF2), (k, 0xFA), (k, id), (h, 0xE8), (k, 0xFA), (h, 0x03), (k, 0xFA), (h, 0xF3), (k, 0xFA), (h, 0x28), (k, 0xFA), (h, 0xF4), (k, 0xFA)]);
            v
        };
        let pairs = |b: &[ps2::Ps2Byte]| b.iter().map(|x| (x.from_host, x.byte)).collect::<Vec<_>>();
        // 1: the wheel option and the fast clock: the fixture's set-up gets ID 03; a move of +10, -5 with the left button and the wheel +1
        // is one four-byte packet; the display shows X 0A, Y FB; the LEDs: ID 03, wheel 1, reporting, left
        let mut tl = Timeline::default();
        tl.ps2_mouse(0, true);
        tl.ps2_wheel(0, true);
        tl.ps2_fast(0, true);
        tl.ps2_move(8_000_000, 10, -5, 1, 1);
        let (b, rp) = go(9_000_000, tl);
        let mut want = init(0x03);
        want.extend([(k, 0x29), (k, 0x0A), (k, 0xFB), (k, 0x01)]);
        assert_eq!(pairs(&b), want, "{}: {b:x?}", e.name());
        assert!(b[want.len() - 5].t_ns < 8_000_000, "{}: the set-up ends before the move: {b:?}", e.name());
        assert_eq!(ps2::mouse_words(&b).last().unwrap(), "packet: dx +10, dy -5, buttons left, wheel +1");
        assert_eq!((leds(&rp, 8_999_000), digits(&rp)), (0x0319, [0x0, 0xA, 0xF, 0xB]), "{}", e.name());
        // 2: no wheel option: ID 00 and three-byte packets; a move of +300 is two packets (255 and 45, the second a sample period later,
        // 2.5 ms at 40 per second with the fast clock); buttons released: LD2..0 off
        let mut tl = Timeline::default();
        tl.ps2_mouse(0, true);
        tl.ps2_fast(0, true);
        tl.ps2_move(8_000_000, 300, 0, 0, 0);
        let (b, rp) = go(11_500_000, tl);
        let mut want = init(0x00);
        want.extend([(k, 0x08), (k, 0xFF), (k, 0x00), (k, 0x08), (k, 0x2D), (k, 0x00)]);
        assert_eq!(pairs(&b), want, "{}: {b:x?}", e.name());
        let n = b.len();
        assert!((b[n - 3].t_ns - b[n - 6].t_ns).abs_diff(2_500_000) <= 20_000, "{}: {:?}", e.name(), &b[n - 6..]);
        assert_eq!((leds(&rp, 11_499_000), digits(&rp)), (0x0008, [0x2, 0xC, 0x0, 0x0]), "{}", e.name());
        // 3: a move before F4 makes no packet (F4 clears the counters); the keyboard values of `mode` are unchanged with the mouse off
        let mut tl = Timeline::default();
        tl.ps2_mouse(0, true);
        tl.ps2_fast(0, true);
        tl.ps2_move(1_500_000, 5, 5, 0, 0);
        let (b, _) = go(9_000_000, tl.clone());
        let n = init(0).len();
        assert_eq!(pairs(&b)[..n], init(0x00)[..], "{}: {b:x?}", e.name());
        assert_eq!(b.len(), n, "{}: {b:x?}", e.name());
        let mut kb = Timeline::default();
        kb.ps2_fast(0, true);
        assert_eq!((kb.ps2_mode_at(0), tl.ps2_mode_at(0)), (2, 6));
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The mouse in the timeline: the text of a move, the split of a large move, the packet the model reads, keys and moves sharing the
    /// sequence numbers, and the live merge.
    #[test]
    fn mouse_moves_in_the_timeline() {
        assert_eq!(parse_mouse_move("10,-5,L,1"), Ok((10, -5, 1, 1)));
        assert_eq!(parse_mouse_move(" 3 , 4 , rm "), Ok((3, 4, 0, 6)));
        assert_eq!(parse_mouse_move("3,4,none,-2"), Ok((3, 4, -2, 0)));
        assert!(parse_mouse_move("3").is_err() && parse_mouse_move("3,4,X").is_err() && parse_mouse_move("a,4").is_err());
        let mut tl = Timeline::default();
        let end = tl.ps2_move(2_000_000, 600, -10, 9, 1);
        let mv: Vec<(u64, Ps2Ev)> = tl.ps2.clone();
        assert_eq!(mv.iter().map(|e| e.0).collect::<Vec<_>>(), vec![2_000_000, 2_000_000 + PS2_GAP_NS, 2_000_000 + 2 * PS2_GAP_NS]);
        assert_eq!(end, mv[2].0);
        assert_eq!(mv.iter().map(|e| e.1.clone()).collect::<Vec<_>>(), vec![Ps2Ev::Move { dx: 255, dy: -10, dz: 7, buttons: 1 }, Ps2Ev::Move { dx: 255, dy: 0, dz: 2, buttons: 1 }, Ps2Ev::Move { dx: 90, dy: 0, dz: 0, buttons: 1 }]);
        // seq 1, left, dZ 7, dY -10 (9-bit 1F6h), dX 255
        assert_eq!(tl.ps2_packet_at(2_000_000), 1 << 26 | 1 << 23 | 7 << 19 | 0x1F6 << 10 | 255 << 1);
        assert_eq!(tl.ps2_buttons_at(2_000_000), 1);
        // a key after the moves takes the next sequence number
        tl.ps2_bytes(9_000_000, &[0x1C]);
        assert_eq!(tl.ps2_packet_at(9_000_000) >> 26, 4);
        // live: merged into a move still ahead of the live end with the same buttons; a new one otherwise
        let mut tl = Timeline::default();
        let t = tl.ps2_move_live(5_000_000, 3, 1, 0, 0);
        assert_eq!(tl.ps2_move_live(4_900_000, 2, 2, 0, 0), t);
        assert_eq!(tl.ps2.len(), 1);
        assert_eq!(tl.ps2[0].1, Ps2Ev::Move { dx: 5, dy: 3, dz: 0, buttons: 0 });
        // other buttons: a new move, a gap after the first (5.4 ms); at 5.5 ms that one was sent, so a new one again
        assert_eq!(tl.ps2_move_live(4_950_000, 0, 0, 0, 1), 5_000_000 + PS2_GAP_NS);
        tl.ps2_move_live(5_500_000, 1, 0, 0, 1);
        assert_eq!(tl.ps2.len(), 3, "{:?}", tl.ps2);
        // a move at the live end itself has been sent: the next one is a new move, not lost (found 2027-01-01)
        let mut tl = Timeline::default(); let t = tl.ps2_move_live(5_000_000, 4, 3, 0, 0);
        for _ in 0..2 { assert_eq!(tl.ps2_move_live(t, 4, 3, 0, 0), t + PS2_GAP_NS); }
        assert_eq!(tl.ps2.iter().map(|e| e.1.clone()).collect::<Vec<_>>(), vec![Ps2Ev::Move { dx: 4, dy: 3, dz: 0, buttons: 0 }, Ps2Ev::Move { dx: 8, dy: 6, dz: 0, buttons: 0 }]);
    }

    /// The missing PULLUP of a PS/2 line is a warning of the map (report 62 acceptance 6), and the part binds on both Nexys A7 packs.
    #[test]
    fn ps2_lines_without_pullup_are_warned() {
        let dir = crate::fsx::temp_dir().join(format!("similera-ps2pu-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&dir);
        copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ps2-keys"), &dir);
        for id in ["nexys_a7_100", "nexys_a7_50"] {
            let m = map(&Project::load(&dir).unwrap(), &BoardPack::builtin(id).unwrap());
            let b = parts::first(&m, "ps2-hid").expect("the part binds");
            assert_eq!((b.bit("clk"), b.bit("data")), (Some("ps2_clk"), Some("ps2_data")), "{id}");
            assert!(m.notes.is_empty(), "{:?}", m.notes);
        }
        let x = dir.join("ps2_keys.xdc");
        let t = crate::fsx::read_to_string(&x).unwrap();
        crate::fsx::write(&x, t.lines().filter(|l| !l.contains("PULLUP") || !l.contains("ps2_data")).collect::<Vec<_>>().join("\n")).unwrap();
        let m = map(&Project::load(&dir).unwrap(), &nexys());
        assert_eq!(m.notes.iter().filter(|n| n.contains("PULLUP")).count(), 1, "{:?}", m.notes);
        assert!(m.notes[0].contains("`ps2_data`"), "{:?}", m.notes);
        let _ = crate::fsx::remove_dir_all(&dir);
    }

    /// The paddle-and-ball demo in Icarus, 52 ms: two frames; the ball (white 8x8) one move apart between them (10 right, 6 down: the design
    /// moves it once per frame, after the visible part), the paddles (cyan on the left, orange on the right, 8x64) and the grey walls.
    #[test]
    fn vga_paddle_moves_the_ball_once_per_frame_in_icarus() { paddle_case(Engine::Icarus) }
    /// The same in Verilator's fast path (the harness): the same two frames, pixel for pixel.
    #[test]
    fn vga_paddle_moves_the_ball_once_per_frame_in_verilator() { paddle_case(Engine::Verilator) }
    fn paddle_case(e: Engine) {
        let Some((p, tools, work)) = scratch("vga-paddle", &format!("paddle-{}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let spec = SimSpec { run_ns: 52_000_000, engine: e, ..Default::default() };
        if e == Engine::Verilator {
            let mut log = String::new();
            vlt_build(&p, &nexys(), &[], &tools, None, &mut |l| { log.push_str(l); log.push('\n'); }).unwrap();
            assert!(log.contains("fast path"), "{log}");
        }
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let dir = work.join("build").join(VGA_DIR);
        let ev = vga_index(&crate::fsx::read_to_string(dir.join(VGA_INDEX)).unwrap());
        println!("{ev:?}, {:.1} s", r.sim_s);
        assert_eq!(ev.len(), 2, "{ev:?}");
        let frame = |n: u64| vga_frame(&crate::fsx::read_to_string(vga_file(&dir, n)).unwrap(), 640, 480).0;
        let find = |px: &[u8], c: [u8; 3]| -> (usize, usize, usize) {
            let hits: Vec<(usize, usize)> = (0..480).flat_map(|y| (0..640).map(move |x| (x, y))).filter(|(x, y)| px[(y * 640 + x) * 3..(y * 640 + x) * 3 + 3] == c).collect();
            (hits.iter().map(|h| h.0).min().unwrap_or(0), hits.iter().map(|h| h.1).min().unwrap_or(0), hits.len())
        };
        let (f0, f1) = (frame(0), frame(1));
        assert_eq!(find(&f0, [255; 3]), (326, 242, 64), "the ball in frame 0");
        assert_eq!(find(&f1, [255; 3]), (336, 248, 64), "the ball in frame 1");
        assert_eq!((find(&f0, [0, 255, 255]).0, find(&f0, [0, 255, 255]).2, find(&f0, [255, 136, 0]).0, find(&f0, [255, 136, 0]).2), (24, 512, 608, 512));
        assert_eq!(find(&f0, [0x88; 3]), (0, 0, 2 * 8 * 640));
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// Verilator's fast path takes designs without delays (with clock models too since 2026-12-08, report 61 L5); a design with a delay is
    /// found by the first build, marked, and built (then and from then on) as the timing testbench.
    #[test]
    fn a_design_with_delays_falls_back_to_the_timing_testbench() {
        let m = map(&fixture("vga-paddle"), &nexys());
        assert!(harness::eligible(&m, &["BUFG"]).is_ok());
        assert!(harness::eligible(&m, &["MMCME2_BASE", "BUFG"]).is_ok());
        let Some((_, tools, work)) = scratch("vga-paddle", "delays") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(Engine::Verilator, &tools) { return; }
        let f = work.join("vga_paddle.v");
        let t = crate::fsx::read_to_string(&f).unwrap();
        let i = t.rfind("endmodule").unwrap();
        crate::fsx::write(&f, format!("{}  reg similera_dly = 1'b0;\n  always #7 similera_dly = ~similera_dly;\n{}", &t[..i], &t[i..])).unwrap();
        let p = Project::load(&work).unwrap();
        assert_eq!(vlt_status(&p, &nexys(), &[], &tools).unwrap().kind, crate::vlt::Kind::Harness);
        let mut log = String::new();
        vlt_build(&p, &nexys(), &[], &tools, None, &mut |l| { log.push_str(l); log.push('\n'); }).unwrap();
        assert!(log.contains(crate::vlt::NEEDS_TIMING) && log.contains("timing testbench (the design has delays"), "{log}");
        let st = vlt_status(&p, &nexys(), &[], &tools).unwrap();
        assert_eq!((st.kind, st.built), (crate::vlt::Kind::Timing, true));
        let spec = SimSpec { run_ns: 1_000_000, engine: Engine::Verilator, ..Default::default() };
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// The 320x240 game in the board simulator: in the simulation mode by default (the simulator defines SIMILERA_BOARD_SIM), 3 ms simulated
    /// give whole frames of 320x240 in which the ball (4x4, white) moves 5 right and 3 down a frame; with SIM = 0 the board's 640x480 at 60 Hz,
    /// each game pixel 2x2. The walls, paddles and colours are the same in both.
    #[test]
    fn vga_paddle320_uses_the_simulation_mode_in_icarus() { paddle320_case(Engine::Icarus, false) }
    #[test]
    fn vga_paddle320_uses_the_simulation_mode_in_verilator() { paddle320_case(Engine::Verilator, false) }
    #[test]
    fn vga_paddle320_shows_the_board_timing_with_sim_0() { paddle320_case(Engine::Verilator, true) }
    fn paddle320_case(e: Engine, board: bool) {
        let Some((p, tools, work)) = scratch("vga-paddle320", &format!("p320-{}-{board}", e.key())) else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        if !have_vlt(e, &tools) { return; }
        let ov: Vec<(String, String)> = if board { vec![("SIM".into(), "0".into())] } else { vec![] };
        let spec = SimSpec { run_ns: if board { 52_000_000 } else { 3_000_000 }, engine: e, overrides: ov.clone(), ..Default::default() };
        if e == Engine::Verilator { vlt_build(&p, &nexys(), &ov, &tools, None, &mut |_| {}).unwrap(); }
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
        let dir = work.join("build").join(VGA_DIR);
        let ev = vga_index(&crate::fsx::read_to_string(dir.join(VGA_INDEX)).unwrap());
        println!("{ev:?}, {:.2} s", r.sim_s);
        let mode = if board { 0 } else { VGA_SIM_MODE };
        assert!(ev.len() >= 2 && ev.iter().all(|x| matches!(x, VgaEvent::Frame { mode: m, .. } if *m == mode)), "{ev:?}");
        let (w, h, s) = if board { (640usize, 480usize, 2usize) } else { (320, 240, 1) };
        let frame = |n: u64| vga_frame(&crate::fsx::read_to_string(vga_file(&dir, n)).unwrap(), w as u32, h as u32);
        let find = |px: &[u8], c: [u8; 3]| -> (usize, usize, usize) {
            let hits: Vec<(usize, usize)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|(x, y)| px[(y * w + x) * 3..(y * w + x) * 3 + 3] == c).collect();
            (hits.iter().map(|h| h.0).min().unwrap_or(0), hits.iter().map(|h| h.1).min().unwrap_or(0), hits.len())
        };
        let ((f0, bad0), (f1, bad1)) = (frame(0), frame(1));
        assert_eq!((bad0, bad1), (0, 0));
        let (b0, b1) = (find(&f0, [255; 3]), find(&f1, [255; 3]));
        assert_eq!((b0.2, b1.2), (16 * s * s, 16 * s * s), "the ball is 4x4 game pixels");
        assert_eq!((b1.0 - b0.0, b1.1 - b0.1), (5 * s, 3 * s), "one move a frame: {b0:?} {b1:?}");
        assert_eq!((b0.0, b0.1), (163 * s, 121 * s), "the first frame shows the ball one move from the middle");
        assert_eq!(find(&f0, [0x88; 3]), (0, 0, 2 * 4 * 320 * s * s), "the walls");
        let (l, rt) = (find(&f0, [0, 255, 255]), find(&f0, [255, 136, 0]));
        assert_eq!((l.0, l.2, rt.0, rt.2), (12 * s, 4 * 32 * s * s, 304 * s, 4 * 32 * s * s), "the paddles");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// Live, the 320x240 game in Verilator's fast path: at most 15 frames a second (the harness paces live runs, harness::LIVE_MAX_FPS).
    #[test]
    fn vga_paddle320_runs_live_at_most_15_frames_a_second() {
        if let Some(fps) = paddle320_live_fps("p320-live") { assert!(fps > 0.0 && fps <= harness::LIVE_MAX_FPS as f64 + 1.0, "{fps}"); }
    }
    /// A speed check, run alone (other tests share the CPU): the pace of 15 frames a second is held on this PC [M 2026-12-07, at 60: 53.9 to
    /// 60.0]. `cargo test --release -p similera-core --lib vga_paddle320_live_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn vga_paddle320_live_speed_holds_15_frames_a_second() {
        if let Some(fps) = paddle320_live_fps("p320-speed") { assert!(fps >= 14.0, "{fps}"); }
    }
    /// Frames a second of a live run of `vga-paddle320` in Verilator over 3 s (None: the tools are missing).
    fn paddle320_live_fps(tag: &str) -> Option<f64> {
        let Some((p, tools, work)) = scratch("vga-paddle320", tag) else { println!("skipped: SIMILERA_BUNDLE not set"); return None };
        if !have_vlt(Engine::Verilator, &tools) { return None; }
        vlt_build(&p, &nexys(), &[], &tools, None, &mut |_| {}).unwrap();
        let m = map(&p, &nexys());
        let ctl = work.join("build").join("board_live.txt");
        crate::fsx::write(&ctl, live_line(&m, &live_fields(&m), 1, &Timeline::default(), 0)).unwrap();
        let spec = SimSpec { live: Some(Live { ctl: crate::exec::fwd(&ctl), poll_ns: LIVE_POLL_NS }), engine: Engine::Verilator, ..Default::default() };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (c2, p2, t2) = (cancel.clone(), Project::load(&work).unwrap(), tools.clone());
        let h = std::thread::spawn(move || run(&p2, &nexys(), &spec, &t2, &RunOpts { record: false, ..Default::default() }, Some(&c2), &mut |_| {}));
        let idx = work.join("build").join(VGA_DIR).join(VGA_INDEX);
        let frames = || crate::fsx::read_to_string(&idx).map_or(0, |t| t.lines().filter(|l| l.starts_with("frame ")).count());
        let t0 = web_time::Instant::now();
        while frames() < 5 { assert!(t0.elapsed().as_secs() < 60, "no frames"); std::thread::sleep(std::time::Duration::from_millis(20)); }
        let (n0, t1) = (frames(), web_time::Instant::now());
        std::thread::sleep(std::time::Duration::from_secs(3));
        let (n1, secs) = (frames(), t1.elapsed().as_secs_f64());
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = h.join().unwrap();
        let fps = (n1 - n0) as f64 / secs;
        println!("{fps:.1} frames a second");
        let _ = crate::fsx::remove_dir_all(&work);
        Some(fps)
    }

    fn copy_dir(from: &Path, to: &Path) {
        crate::fsx::create_dir_all(to).unwrap();
        for e in crate::fsx::read_dir(from).unwrap().flatten() {
            let (s, d) = (e.path(), to.join(e.file_name()));
            if s.fs_is_dir() { if e.file_name() != "build" && e.file_name() != "runs" { copy_dir(&s, &d); } } else { crate::fsx::copy(&s, &d).unwrap(); }
        }
    }
    /// A fresh copy of a fixture in the temp folder (runs write into the project's build and run folders), and the bundle's tools.
    /// Ports declared `[4:1]` and `[1:1]` (the Pmod's own numbering) reach the board pins the constraints name, in Icarus and in Verilator's
    /// fast path: JA4 follows JD4, JA3..JA1 show 101, LD1 follows JD1; PIN-006 is a note of the map, and nothing is unmapped.
    #[test]
    fn ports_declared_from_1_reach_their_pins() {
        let Ok(bd) = std::env::var("SIMILERA_BUNDLE") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let tools = crate::bundle::Tools::from_bundle(&PathBuf::from(bd));
        for e in [Engine::Icarus, Engine::Verilator] {
            if e == Engine::Verilator && crate::vlt::find(&tools.root).is_err() { println!("skipped: no Verilator"); continue; }
            let work = crate::fsx::temp_dir().join(format!("similera-bsrange-{}-{}", e.key(), std::process::id()));
            let _ = crate::fsx::remove_dir_all(&work); crate::fsx::create_dir_all(&work).unwrap();
            crate::fsx::write(work.join("similera.proj"), "format=1\nname=rng\ntop=rng\npart=xc7a100tcsg324-1\nconstraints=rng.xdc\n").unwrap();
            crate::fsx::write(work.join("rng.v"), "module rng (input wire CLK100MHZ, input wire [4:1] JD, output wire [4:1] JA, output wire [1:1] LED);\n  assign JA = {JD[4], 3'b101};\n  assign LED[1] = JD[1];\nendmodule\n").unwrap();
            let pins = [("CLK100MHZ", "E3"), ("JA[1]", "C17"), ("JA[2]", "D18"), ("JA[3]", "E18"), ("JA[4]", "G17"), ("JD[1]", "H4"), ("JD[4]", "G3"), ("LED[1]", "K15"),
                        ("JD[2]", "H1"), ("JD[3]", "G1")];
            crate::fsx::write(work.join("rng.xdc"), pins.iter().map(|(p, pin)| format!("set_property PACKAGE_PIN {pin} [get_ports {{{p}}}]\nset_property IOSTANDARD LVCMOS33 [get_ports {{{p}}}]\n")).collect::<String>()).unwrap();
            let p = Project::load(&work).unwrap();
            let m = map(&p, &nexys());
            assert!(m.unmapped.is_empty(), "{:?}", m.unmapped);
            assert_eq!(m.notes.iter().filter(|n| n.starts_with("PIN-006")).count(), 3, "{:?}", m.notes);
            assert!(!m.notes.iter().any(|n| n.starts_with("PIN-005")), "{:?}", m.notes);
            let mut spec = SimSpec { run_ns: 3_000, engine: e, ..Default::default() };
            spec.timeline.set(&m, "jd4", 1_000, true).unwrap();
            spec.timeline.set(&m, "jd1", 1_000, true).unwrap();
            let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
            assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}", r.msgs);
            let rp = Replay::of_run(&r, spec.run_ns).unwrap();
            use crate::value4::Bit4::{H, L};
            let at = |res: &str, t: u64| rp.res_at(res, t);
            assert_eq!([at("ja4", 500), at("ja3", 500), at("ja2", 500), at("ja1", 500), at("led1", 500)], [Some(L), Some(H), Some(L), Some(H), Some(L)], "{e:?}");
            assert_eq!([at("ja4", 2_500), at("led1", 2_500)], [Some(H), Some(H)], "{e:?}");
            let _ = crate::fsx::remove_dir_all(&work);
        }
    }

    fn scratch(name: &str, tag: &str) -> Option<(Project, crate::bundle::Tools, PathBuf)> {
        let b = PathBuf::from(std::env::var("SIMILERA_BUNDLE").ok()?);
        if !b.join("oss/bin/iverilog.exe").fs_is_file() { return None; }
        let work = crate::fsx::temp_dir().join(format!("similera-bsrun-{tag}-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&work);
        copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name), &work);
        Some((Project::load(&work).unwrap(), crate::bundle::Tools::from_bundle(&b), work))
    }

    #[test]
    fn g13_samples_one_ps_before_each_rising_edge_of_the_board_clock() {
        let m = map(&fixture("board-netlist"), &nexys());
        assert_eq!(edge_times_ps(&m, 30), vec![4_999, 14_999, 24_999]);
        assert_eq!(compared_outputs(&m), vec!["led".to_string()]);
    }

    /// G-13: the mapped netlist on the same stimulus; an incomplete sensitivity list (the fixture) shows as SIM-002, led4 compares clean.
    #[test]
    fn g13_netlist_compare_finds_a_sensitivity_list_bug_and_passes_led4() {
        let Some((p, tools, work)) = scratch("board-netlist", "g13a") else { eprintln!("skipped: no bundle (SIMILERA_BUNDLE)"); return };
        let m = map(&p, &nexys());
        let mut spec = SimSpec { run_ns: 300_000, ..Default::default() };
        spec.timeline.set(&m, "sw0", 50_000, true).unwrap();
        spec.timeline.set(&m, "sw1", 100_000, true).unwrap();
        spec.timeline.set(&m, "sw0", 200_000, false).unwrap();
        let r = run_netlist_compare(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        let c = r.compare.as_ref().expect("compared");
        let k = c.first_known.as_ref().expect("a mismatch with known values");
        assert_eq!((k.signal.as_str(), k.net.as_str(), k.rtl.as_str(), k.t_ps), ("led", "11", "1", 100_004_999), "{k:?}");
        assert!(r.exit == 1 && r.msgs.iter().any(|m| m.id == "SIM-002" && m.key == "netlist-mismatch" && m.text.contains("led is 11 instead of 1 at 100004 ns")), "{:?}", r.msgs);
        let _ = crate::fsx::remove_dir_all(&work);
        let Some((p, tools, work)) = scratch("led4", "g13b") else { return };
        let r = run_netlist_compare(&p, &nexys(), &SimSpec { run_ns: 200_000, ..Default::default() }, &tools, &RunOpts { record: false, ..Default::default() }, None, &mut |_| {}).unwrap();
        let c = r.compare.as_ref().expect("compared");
        assert!(r.exit == 0 && c.n_mismatches == 0 && c.samples == 19_999, "{:?} {:?}", c, r.msgs);
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// G-12: force names, values and the control line; the live testbench forces and releases below `dut`; only live Icarus runs force.
    #[test]
    fn force_values_paths_and_the_testbench() {
        for (s, v) in [("12", 12u64), ("0x1F", 31), ("'hff", 255), ("8'hFF", 255), ("4'b0101", 5), ("0b1_0000", 16), ("'o17", 15), ("16'sd40", 40)] { assert_eq!(parse_force_value(s), Ok(v), "{s}"); }
        for s in ["", "x", "8'h", "0xZZ", "99999999999999999999"] { assert!(parse_force_value(s).is_err(), "{s}"); }
        assert!(force_path_ok("cnt").is_ok() && force_path_ok("u_core.state").is_ok());
        for s in ["", "cnt[3]", "a..b", "1x", "u.", "\\esc "] { assert!(force_path_ok(s).is_err(), "{s}"); }
        assert_eq!(force_line(3, &[(true, 0x5000000), (false, 0)]), "3 1 5000000 0 0 3\n");
        let m = map(&fixture("led4"), &nexys());
        let spec = SimSpec { live: Some(Live { ctl: "ctl.txt".into(), poll_ns: LIVE_POLL_NS }), forces: vec!["cnt".into(), "u_s.n".into()], force_file: "f.txt".into(), ..Default::default() };
        let tb = testbench(&m, &spec).unwrap();
        for want in ["$fopen(\"f.txt\", \"r\")", "\"%d %d %h %d %h %d\"", "similera_fn == 6", "force dut.cnt = similera_fv0;", "release dut.u_s.n;", "similera_fv1 = similera_ft1;"] {
            assert!(tb.contains(want), "missing {want:?} in\n{tb}");
        }
        assert!(!testbench(&m, &SimSpec { live: spec.live.clone(), ..Default::default() }).unwrap().contains("similera_ffd"));
        let Some((p, tools, work)) = scratch("led4", "g12r") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let o = RunOpts { record: false, ..Default::default() };
        let e = run(&p, &nexys(), &SimSpec { run_ns: 1000, forces: vec!["cnt".into()], ..Default::default() }, &tools, &o, None, &mut |_| {}).unwrap_err();
        assert!(e.contains("only in a live run"), "{e}");
        let e = run(&p, &nexys(), &SimSpec { forces: vec!["cnt".into()], engine: Engine::Verilator, live: spec.live.clone(), ..Default::default() }, &tools, &o, None, &mut |_| {}).unwrap_err();
        assert!(e.contains("Icarus"), "{e}");
        let e = run(&p, &nexys(), &SimSpec { forces: vec!["cnt[3]".into()], live: spec.live.clone(), ..Default::default() }, &tools, &o, None, &mut |_| {}).unwrap_err();
        assert!(e.contains("bit selects"), "{e}");
        // a name the design does not have: the compile fails with a Force message (the run stops at the compile, before any live loop)
        let r = run(&p, &nexys(), &SimSpec { forces: vec!["nope".into()], live: spec.live.clone(), ..Default::default() }, &tools, &o, None, &mut |_| {}).unwrap();
        assert!(r.exit == 1 && r.msgs.iter().any(|m| m.id == "BSIM-001" && m.text.contains("Force: `nope` is not a signal of `led4`")), "{:?}", r.msgs);
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// G-12 in a live Icarus run of led4: forcing the counter to 0x5000000 shows 5 on LD3..LD0, a new value while forced (0x7000000) shows 7,
    /// and after the release the counter counts on from the forced value (a register keeps it until the design assigns it again).
    #[test]
    fn a_live_run_forces_and_releases_an_internal_register() {
        let Some((p, tools, work)) = scratch("led4", "g12live") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let m = map(&p, &nexys());
        let build = work.join("build");
        crate::fsx::create_dir_all(&build).unwrap();
        let ctl = build.join("board_live.txt");
        let ff = build.join(FORCE_FILE);
        let tl = Timeline::default();
        crate::fsx::write(&ctl, live_line(&m, &live_fields(&m), 1, &tl, 0)).unwrap();
        crate::fsx::write(&ff, force_line(1, &[(false, 0)])).unwrap();
        let spec = SimSpec { timeline: tl, live: Some(Live { ctl: crate::exec::fwd(&ctl), poll_ns: LIVE_POLL_NS }), forces: vec!["cnt".into()], ..Default::default() };
        let vcd = build.join("board.vcd");
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (c2, p2, t2, s2) = (cancel.clone(), Project::load(&work).unwrap(), tools.clone(), spec.clone());
        let _ = p;
        let h = std::thread::spawn(move || run(&p2, &nexys(), &s2, &t2, &RunOpts { record: false, ..Default::default() }, Some(&c2), &mut |_| {}));
        let sim_t = || -> u64 { let t = crate::fsx::read_to_string(&vcd).unwrap_or_default(); let cut = t.rfind("\n#").unwrap_or(0); crate::vcd::parse(&t[..cut]).map_or(0, |v| v.end_ns() as u64) };
        let wait = |ns: u64| { let t0 = web_time::Instant::now(); while sim_t() < ns { assert!(t0.elapsed().as_secs() < 120, "live run stalled at {} ns", sim_t()); std::thread::sleep(std::time::Duration::from_millis(50)); } sim_t() };
        let t1 = wait(1_000_000);
        crate::fsx::write(&ff, force_line(2, &[(true, 0x500_0000)])).unwrap();
        let t2 = wait(t1 + 1_000_000);
        crate::fsx::write(&ff, force_line(3, &[(true, 0x700_0000)])).unwrap();
        let t3 = wait(t2 + 1_000_000);
        crate::fsx::write(&ff, force_line(4, &[(false, 0x700_0000)])).unwrap();
        let t4 = wait(t3 + 1_000_000);
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = h.join().unwrap().unwrap();
        assert_eq!(r.stopped, Some(Stopped::Cancelled), "{:?}", r.msgs);
        let rp = Replay::of_run(&r, 0).unwrap();
        let led = |t: u64| -> u8 { (0..4).map(|i| ((rp.res_at(&format!("led{i}"), t) == Some(crate::value4::Bit4::H)) as u8) << i).sum() };
        println!("changes at {t1}, {t2}, {t3} ns; stopped after {t4} ns");
        assert_eq!(led(t1 - 1), 0, "the counter starts at 0 and needs 2^24 cycles (168 ms) to reach LD0");
        assert_eq!(led(t2 - 1), 5);
        assert_eq!(led(t3 - 1), 7);
        assert_eq!(led(t4 - 1), 7, "released: counts on from 0x7000000");
        let _ = crate::fsx::remove_dir_all(&work);
    }

    #[test]
    fn estimate_uses_the_stored_rate_else_the_fallback() {
        let d = crate::fsx::temp_dir().join(format!("similera-bsest-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap();
        let (s, src) = estimate(&d, 400_000);
        assert!((s - 1.0).abs() < 1e-9 && src.contains("no run yet"), "{s} {src}");
        crate::fsx::write(d.join(RATE_FILE), "cycles_per_s=2000000\n").unwrap();
        let (s, src) = estimate(&d, 500_000_000);
        assert!((s - 250.0).abs() < 1e-9 && src.contains("2.00 million"), "{s} {src}");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    /// B2: a run from the program writes the testbench and VCD to the build folder, records a run folder and stores the rate.
    #[test]
    fn run_led4_records_a_run_and_stores_the_rate() {
        let Some((p, tools, work)) = scratch("led4", "ok") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        let spec = SimSpec { run_ns: 2_000_000, ..Default::default() };
        let mut log = vec![];
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts::default(), None, &mut |l| log.push(l.to_string())).unwrap();
        assert_eq!((r.exit, r.stopped.clone()), (0, None), "{:?}\n{log:?}", r.msgs);
        assert!(r.tb.fs_is_file() && r.vcd_bytes > 0 && r.run_dir.as_ref().map_or(false, |d| d.fs_is_dir()));
        let v = crate::vcd::parse(&crate::fsx::read_to_string(&r.vcd).unwrap()).unwrap();
        assert!(v.find("clk", None).is_none() && v.find("led", None).is_some());
        assert_eq!(r.cycles, 200_000);
        assert!(log[0].contains("estimated") && log[0].contains("no run yet"), "{log:?}");
        assert_eq!(work.join("build").join(RATE_FILE).fs_is_file(), r.sim_s >= MIN_RATE_SECS, "only runs of 2 s or more set the estimate");
        assert_eq!(final_outputs(&r).len(), 1);
        let _ = crate::fsx::remove_dir_all(&work);
    }

    /// GS-21 acceptance 7 (mechanism): a VCD over the cap stops the simulation with SIM-004; Stop (the cancel flag) ends it as cancelled.
    #[test]
    fn cap_and_stop_end_the_run_with_a_message() {
        let Some((_, tools, work)) = scratch("led4", "cap") else { println!("skipped: SIMILERA_BUNDLE not set"); return };
        // led4 with the low counter bits on the LEDs: the VCD grows every clock cycle
        let f = work.join("led4.v");
        crate::fsx::write(&f, crate::fsx::read_to_string(&f).unwrap().replace("cnt[27:24]", "cnt[3:0]")).unwrap();
        let p = Project::load(&work).unwrap();
        let spec = SimSpec { run_ns: 5_000_000_000, ..Default::default() };
        let t0 = web_time::Instant::now();
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { vcd_cap: 64 * 1024, record: true, timeout: Some(std::time::Duration::from_secs(120)), low_priority: false, netlist: None, coarse_wave: false, basic: false, celox: false }, None, &mut |_| {}).unwrap();
        assert_eq!(r.stopped, Some(Stopped::Cap), "{:?}", r.msgs);
        assert!(r.msgs.iter().any(|m| m.id == "SIM-004" && m.text.contains("board_vcd_cap_mb")), "{:?}", r.msgs);
        assert!(t0.elapsed().as_secs() < 60, "stopped soon after the cap: {:?}", t0.elapsed());
        let stop = std::sync::atomic::AtomicBool::new(true);
        let r = run(&p, &nexys(), &spec, &tools, &RunOpts { record: false, ..Default::default() }, Some(&stop), &mut |_| {}).unwrap();
        assert_eq!(r.stopped, Some(Stopped::Cancelled), "{:?}", r.msgs);
        assert!(r.run_dir.is_none());
        let _ = crate::fsx::remove_dir_all(&work);
    }
}
