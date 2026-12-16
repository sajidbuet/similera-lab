// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Board parts (report 61, 2026-12-08): the board pack declares which of its resources play which role of which model kind (`board.json`
// `parts`); this module knows the kinds, binds the declared parts to a design (`bound`), and gives each kind's pieces of the generated
// testbench, of the fast Verilator harness and of the run-time values (`vars`). No resource name of a particular board is written here: a
// second board with the same chips on other pins needs a `parts` list in its pack, not code.
//
// The environment (temperature, tilt, sound) stays in the timeline as physical values; a part is the chip that reads it, so another
// temperature chip on another board reads the same timeline.
use super::*;
use crate::board::PartDecl;

/// Who drives a role's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// the design drives it; the part reads it
    Design,
    /// the part's model drives a design input
    Part,
    /// both sides: open drain (I2C SDA) or push-pull in turn (the flash's DQ lines)
    Both,
    /// SIMILERA drives a design input from the PC (serial text, keys)
    Host,
    /// the part only looks at the line (not modelled, or an observer)
    Watch,
}
impl Drive {
    /// Whether a claim with this drive owns the line (report 61 A4: observers may overlap, a driving part owns its lines).
    pub fn drives(self) -> bool { matches!(self, Drive::Part | Drive::Both | Drive::Host) }
}

/// Whether a role must have a port bit for the part to be bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need { Required, Optional, /** at least one bit of the kind's `Any` roles */ Any }

/// Whether the VCD gets the ports on a role's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dump { Always, /** not in live runs (sensor buses: too many changes for a run without an end) */ NotLive, /** never (the VGA lines go to the monitor model) */ Never,
    /** a clock the design gives a part (ETH_REFCLK): not in live runs, and in other runs only when the project asks (`BoardMap::vcd_clocks`) */ Clock }

/// One role of a model kind.
#[derive(Clone, Copy, Debug)]
pub struct RoleSpec { pub name: &'static str, pub width: usize, pub need: Need, pub drive: Drive, pub pull_up: bool, pub idle_high: bool, pub dump: Dump }

const fn role(name: &'static str, need: Need, drive: Drive, dump: Dump) -> RoleSpec { RoleSpec { name, width: 1, need, drive, pull_up: false, idle_high: false, dump } }
const fn pulled(r: RoleSpec) -> RoleSpec { RoleSpec { pull_up: true, ..r } }
const fn wide(r: RoleSpec, width: usize) -> RoleSpec { RoleSpec { width, ..r } }

use Drive::*;
use Need::*;

/// A model kind: its roles and its model.
pub struct KindSpec {
    pub name: &'static str,
    /// the part in words ("the temperature sensor")
    pub what: &'static str,
    /// the bus, for the words shown to the user ("I2C"; empty: none)
    pub bus: &'static str,
    pub roles: &'static [RoleSpec],
    pub model: &'static dyn PartModel,
    /// a primitive the design must instantiate for the part to bind (`PrimNeed`)
    pub prim: Option<PrimNeed>,
}
/// How a kind depends on a primitive of the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimNeed {
    /// the part binds when the design uses the primitive, whatever its ports (report 66: `XADC`)
    Alone(&'static str),
    /// the part binds when its required roles have port bits and the design uses the primitive (report 67: the flash's SCK is CCLK, reached
    /// only through `STARTUPE2`)
    WithRoles(&'static str),
}
impl std::fmt::Debug for KindSpec { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "KindSpec({})", self.name) } }
impl KindSpec { pub fn role(&self, name: &str) -> Option<&'static RoleSpec> { self.roles.iter().find(|r| r.name == name) } }

/// The kinds this SIMILERA knows (report 61 section 3.3).
pub static KINDS: [KindSpec; 13] = [
    KindSpec { prim: None, name: "adt7420", what: "the temperature sensor", bus: "I2C", model: &Adt7420, roles: &[
        pulled(role("scl", Required, Design, Dump::NotLive)), pulled(role("sda", Required, Both, Dump::NotLive)),
        role("int", Optional, Watch, Dump::NotLive), role("ct", Optional, Watch, Dump::NotLive)] },
    KindSpec { prim: None, name: "adxl362", what: "the accelerometer", bus: "SPI", model: &Adxl362, roles: &[
        role("sclk", Required, Design, Dump::NotLive), role("mosi", Required, Design, Dump::NotLive), role("miso", Required, Part, Dump::NotLive),
        role("csn", Required, Design, Dump::NotLive), role("int1", Optional, Watch, Dump::NotLive), role("int2", Optional, Watch, Dump::NotLive)] },
    KindSpec { prim: None, name: "pdm-mic", what: "the microphone", bus: "PDM", model: &PdmMic, roles: &[
        role("clk", Required, Design, Dump::NotLive), role("data", Required, Part, Dump::NotLive), role("lrsel", Optional, Design, Dump::NotLive)] },
    KindSpec { prim: None, name: "pwm-audio", what: "the audio output", bus: "", model: &PwmAudio, roles: &[
        pulled(role("pwm", Required, Design, Dump::NotLive)), role("sd", Optional, Design, Dump::NotLive)] },
    KindSpec { prim: None, name: "vga", what: "the VGA connector", bus: "", model: &VgaMonitor, roles: &[
        wide(role("r", Any, Design, Dump::Never), 4), wide(role("g", Any, Design, Dump::Never), 4), wide(role("b", Any, Design, Dump::Never), 4),
        role("hs", Required, Design, Dump::Never), role("vs", Required, Design, Dump::Never)] },
    KindSpec { prim: None, name: "uart", what: "the USB-UART", bus: "", model: &NoModel, roles: &[
        RoleSpec { idle_high: true, ..role("to_fpga", Any, Host, Dump::Always) }, role("from_fpga", Any, Design, Dump::Always)] },
    KindSpec { prim: None, name: "arrow-keys", what: "the buttons the PC's arrow keys press", bus: "", model: &NoModel, roles: &[
        role("up", Optional, Host, Dump::Always), role("down", Optional, Host, Dump::Always), role("left", Optional, Host, Dump::Always),
        role("right", Optional, Host, Dump::Always), role("centre", Optional, Host, Dump::Always)] },
    // report 62: the board's USB HID host as a PS/2 keyboard; open drain, no pull-up on the board (the FPGA's own must be set)
    KindSpec { prim: None, name: "ps2-hid", what: "the USB keyboard (PS/2)", bus: "PS/2", model: &Ps2Hid, roles: &[
        role("clk", Required, Both, Dump::Always), role("data", Required, Both, Dump::Always)] },
    // report 63: a Pmod connector, data only: its eight signal pins by their Pmod numbers (the part's label and the role name the pin: JA1)
    KindSpec { prim: None, name: "pmod", what: "a Pmod connector", bus: "Pmod", model: &PmodPins, roles: &[
        role("1", Optional, Watch, Dump::Always), role("2", Optional, Watch, Dump::Always), role("3", Optional, Watch, Dump::Always),
        role("4", Optional, Watch, Dump::Always), role("7", Optional, Watch, Dump::Always), role("8", Optional, Watch, Dump::Always),
        role("9", Optional, Watch, Dump::Always), role("10", Optional, Watch, Dump::Always)] },
    // report 65: the microSD slot in SPI mode (DAT1 and DAT2 are not used in SPI mode); the board pulls the card lines up
    KindSpec { prim: None, name: "sd-spi", what: "the microSD card", bus: "SPI", model: &SdSpi, roles: &[
        role("sck", Required, Design, Dump::NotLive), pulled(role("cmd", Required, Design, Dump::NotLive)), pulled(role("cs", Required, Design, Dump::NotLive)),
        pulled(role("dat0", Required, Part, Dump::NotLive)), role("cd", Optional, Part, Dump::NotLive), role("reset", Optional, Design, Dump::NotLive)] },
    // report 66: the XADC primitive inside the design and the analog pins of its VAUX channels (the role names the channel)
    KindSpec { prim: Some(PrimNeed::Alone("XADC")), name: "xadc", what: "the XADC (analog inputs)", bus: "", model: &Xadc, roles: &XADC_ROLES },
    // report 67: the Quad-SPI flash; SCK is CCLK, which the design reaches only through STARTUPE2; DQ0-DQ3 are push-pull, driven by either side
    // in turn (`Both`); every line has a pull-up in the model (DQ2/DQ3: the flash's own; CS#, DQ0, DQ1: one fixed choice for all paths)
    KindSpec { prim: Some(PrimNeed::WithRoles("STARTUPE2")), name: "qspi-flash", what: "the Quad-SPI flash", bus: "SPI", model: &QspiFlash, roles: &[
        pulled(role("csn", Required, Design, Dump::NotLive)), pulled(role("dq0", Required, Both, Dump::NotLive)), pulled(role("dq1", Required, Both, Dump::NotLive)),
        pulled(role("dq2", Optional, Both, Dump::NotLive)), pulled(role("dq3", Optional, Both, Dump::NotLive))] },
    // report 68: the Ethernet PHY over RMII; the FPGA gives the PHY its clock (ETH_REFCLK), so that line is required; a design may use only the
    // transmit, the receive or the management lines; CRS_DV, RXD and RXER are the MODE/PHYAD straps (pulled up), nINT is open drain
    KindSpec { prim: None, name: "eth-rmii", what: "the Ethernet PHY", bus: "RMII", model: &EthPhy, roles: &[
        role("refclk", Required, Design, Dump::Clock), role("txen", Any, Design, Dump::NotLive), role("txd0", Any, Design, Dump::NotLive),
        role("txd1", Any, Design, Dump::NotLive), pulled(role("crsdv", Any, Part, Dump::NotLive)), pulled(role("rxd0", Any, Part, Dump::NotLive)),
        pulled(role("rxd1", Any, Part, Dump::NotLive)), pulled(role("rxer", Optional, Part, Dump::NotLive)), role("rstn", Optional, Design, Dump::NotLive),
        role("mdc", Any, Design, Dump::NotLive), pulled(role("mdio", Optional, Both, Dump::NotLive)), pulled(role("intn", Optional, Part, Dump::NotLive))] },
];

/// The roles of the `xadc` kind: `vaux<n>p` and `vaux<n>n` for n = 0..15, watched only.
static XADC_ROLES: [RoleSpec; 32] = {
    const N: [&str; 32] = ["vaux0p", "vaux0n", "vaux1p", "vaux1n", "vaux2p", "vaux2n", "vaux3p", "vaux3n", "vaux4p", "vaux4n", "vaux5p", "vaux5n",
        "vaux6p", "vaux6n", "vaux7p", "vaux7n", "vaux8p", "vaux8n", "vaux9p", "vaux9n", "vaux10p", "vaux10n", "vaux11p", "vaux11n", "vaux12p", "vaux12n",
        "vaux13p", "vaux13n", "vaux14p", "vaux14n", "vaux15p", "vaux15n"];
    let mut r = [role("", Optional, Watch, Dump::Always); 32];
    let mut i = 0;
    while i < 32 { r[i] = role(N[i], Optional, Watch, Dump::Always); i += 1; }
    r
};

/// The VAUX channel a role of the `xadc` kind names (`vaux10p` -> 10).
pub fn vaux_of(role: &str) -> Option<u8> { role.strip_prefix("vaux")?.trim_end_matches(['p', 'n']).parse::<u8>().ok().filter(|c| *c < 16) }

/// The VAUX channels with a pair on the board (both pins in the pack's `xadc` part), with the pins' names (`JXADC1/7` from the Pmod pins, else
/// the vendor names), in channel order of the pack.
pub fn xadc_pairs(m: &BoardMap) -> Vec<(u8, String)> {
    let Some(d) = m.parts.iter().find(|d| d.model == "xadc") else { return vec![] };
    let mut v: Vec<(u8, String)> = vec![];
    for (role, res) in &d.roles {
        let Some(c) = vaux_of(role).filter(|_| role.ends_with('p')) else { continue };
        let Some(p) = res.list().first().map(|s| s.to_string()) else { continue };
        let n = d.roles.get(&format!("vaux{c}n")).and_then(|r| r.list().first().map(|s| s.to_string()));
        let name = |r: &str| pmod_pin(m, r).map(|x| x.0).unwrap_or_else(|| m.part_names.get(r).cloned().unwrap_or_else(|| r.to_uppercase()));
        let label = match n { Some(n) => { let (a, b) = (name(&p), name(&n)); match (a.find(|ch: char| ch.is_ascii_digit()), b.find(|ch: char| ch.is_ascii_digit())) { (Some(i), Some(j)) if a[..i] == b[..j] => format!("{a}/{}", &b[j..]), _ => format!("{a}/{b}") } } None => name(&p) };
        v.push((c, label));
    }
    // the board's order: by the first pin's place on its connector
    v.sort_by_key(|(c, _)| d.roles.get(&format!("vaux{c}p")).and_then(|r| r.list().first().and_then(|x| pmod_pin(m, x).map(|p| p.1))).unwrap_or(usize::MAX - 16 + *c as usize));
    v
}

/// Whether a resource is an analog input of the XADC in this design (a pin of the bound `xadc` part): no clicks or clock generators on it.
pub fn analog(m: &BoardMap, res: &str) -> bool { has(m, "xadc") && claims(m, res).any(|(_, k, _)| k.name == "xadc") }

/// The Pmod pin a resource is (report 63): its name (the `pmod` part's label and the pin number, "JA1") and its order on the board (the
/// pack's order of the `pmod` parts, then the pin number); `None` for a resource on no `pmod` part.
pub fn pmod_pin(m: &BoardMap, res: &str) -> Option<(String, usize)> {
    m.parts.iter().filter(|d| d.model == "pmod").enumerate().find_map(|(i, d)| {
        d.roles.iter().find(|(_, r)| r.list().iter().any(|x| *x == res)).map(|(role, _)| (format!("{}{role}", d.label), i * 16 + role.parse::<usize>().unwrap_or(15)))
    })
}
/// The part that drives a resource (a claim with `Drive::drives` of a bound part), by its label: such a pin is drawn and set by that part.
pub fn driver_of(m: &BoardMap, res: &str) -> Option<String> {
    let b = bound(m);
    claims(m, res).find(|(d, _, r)| r.drive.drives() && b.iter().any(|x| x.id == d.id)).map(|(d, _, _)| d.label.clone())
}

pub fn kind(name: &str) -> Option<&'static KindSpec> { KINDS.iter().find(|k| k.name == name) }

/// A part of the pack bound to the design: the port bit on each bit of each role (`None`: no port on it).
#[derive(Clone, Debug)]
pub struct Bound {
    pub id: String,
    pub label: String,
    pub kind: &'static KindSpec,
    pub bits: BTreeMap<&'static str, Vec<Option<String>>>,
}
impl Bound {
    /// The port bit on a one-bit role (or on the first bit of a list role).
    pub fn bit(&self, role: &str) -> Option<&str> { self.bits.get(role).and_then(|v| v.first()).and_then(|b| b.as_deref()) }
    /// The port bits on a role, most significant first.
    pub fn bits(&self, role: &str) -> &[Option<String>] { self.bits.get(role).map_or(&[], |v| v.as_slice()) }
    /// The model's instance name in the testbench.
    pub fn inst(&self) -> String { format!("similera_{}", self.id) }
}

/// The parts of the pack the design is on, in the pack's order: every required role has a port bit, at least one bit of the `Any` roles
/// (if the kind has some), and at least one bit in all. Parts of a kind this SIMILERA does not know are skipped (`unknown`).
pub fn bound(m: &BoardMap) -> Vec<Bound> {
    m.parts.iter().filter_map(|d| {
        let k = kind(&d.model)?;
        let bits: BTreeMap<&'static str, Vec<Option<String>>> = k.roles.iter().map(|r| {
            let res = d.roles.get(r.name).map(|x| x.list()).unwrap_or_default();
            let mut v: Vec<Option<String>> = res.iter().map(|id| m.by_res(id).map(|b| b.bit.clone())).collect();
            v.resize(r.width.max(v.len()), None);
            (r.name, v)
        }).collect();
        // report 66: a kind that is a primitive binds when the design uses it
        if let Some(PrimNeed::Alone(p)) = k.prim { return m.prims.contains(&p).then(|| Bound { id: d.id.clone(), label: d.label.clone(), kind: k, bits }); }
        let has = |r: &RoleSpec| bits[r.name].iter().any(|b| b.is_some());
        let req = k.roles.iter().filter(|r| r.need == Required).all(|r| has(r));
        let any = !k.roles.iter().any(|r| r.need == Any) || k.roles.iter().filter(|r| r.need == Any).any(|r| has(r));
        // report 67: and the primitive the lines need
        let prim = match k.prim { Some(PrimNeed::WithRoles(p)) => m.prims.contains(&p), _ => true };
        (req && any && prim && k.roles.iter().any(|r| has(r))).then(|| Bound { id: d.id.clone(), label: d.label.clone(), kind: k, bits })
    }).collect()
}

/// The first bound part of a kind.
pub fn first(m: &BoardMap, kind: &str) -> Option<Bound> { bound(m).into_iter().find(|b| b.kind.name == kind) }
/// Whether a part of a kind is bound.
pub fn has(m: &BoardMap, kind: &str) -> bool { first(m, kind).is_some() }

/// The declared parts whose model kind this SIMILERA does not know (`PCK-025`).
pub fn unknown(m: &BoardMap) -> Vec<&PartDecl> { m.parts.iter().filter(|d| kind(&d.model).is_none()).collect() }

/// The pack's claims on a resource: (part, kind, role), bound to the design or not.
pub fn claims<'a>(m: &'a BoardMap, res: &'a str) -> impl Iterator<Item = (&'a PartDecl, &'static KindSpec, &'static RoleSpec)> + 'a {
    m.parts.iter().filter_map(|d| kind(&d.model).map(|k| (d, k))).flat_map(move |(d, k)| {
        d.roles.iter().filter(move |(_, r)| r.list().contains(&res)).filter_map(move |(n, _)| k.role(n).map(|r| (d, k, r)))
    })
}

/// The first resource of a role of the first declared part of a kind (`uart`, `to_fpga` -> `uart_txd_in`), bound or not.
pub fn role_res(m: &BoardMap, kind: &str, role: &str) -> Option<String> {
    m.parts.iter().find(|d| d.model == kind).and_then(|d| d.roles.get(role)).and_then(|r| r.list().first().map(|s| s.to_string()))
}

/// The lines a part needs, in words (vendor names from the pack): "I2C: TMP_SCL and TMP_SDA"; "VGA_HS, VGA_VS and at least one bit of
/// VGA_R, VGA_G or VGA_B"; optional roles follow ("; M_LRSEL optional"). Watch-only roles are left out.
pub fn needs_text(m: &BoardMap, d: &PartDecl) -> String {
    let Some(k) = kind(&d.model) else { return String::new() };
    if let Some(PrimNeed::Alone(p)) = k.prim { return format!("an {p} instance in the design"); }
    let base = |id: &str| m.part_names.get(id).cloned().unwrap_or_else(|| id.to_uppercase());
    // a vendor name two roles share (the flash's QSPI_DQ[0..3]): the resource's id instead (QSPI_DQ0)
    let shared = |id: &str| d.roles.iter().filter(|(_, x)| x.list().first().map_or(false, |o| base(o) == base(id))).count() > 1;
    let name = |r: &RoleSpec| d.roles.get(r.name).and_then(|x| x.list().first().map(|id| if shared(id) { id.to_uppercase() } else { base(id) })).unwrap_or_else(|| r.name.to_uppercase());
    let and = |v: Vec<String>, last: &str| match v.len() { 0 => String::new(), 1 => v[0].clone(), n => format!("{} {last} {}", v[..n - 1].join(", "), v[n - 1]) };
    let pick = |n: Need| k.roles.iter().filter(|r| r.need == n && r.drive != Watch).map(|r| name(r)).collect::<Vec<_>>();
    let (req, any, opt) = (pick(Required), pick(Any), pick(Optional));
    let any_txt = if any.is_empty() { String::new() } else if any.len() == 1 { any[0].clone() } else if k.roles.iter().any(|r| r.need == Any && r.width > 1) { format!("at least one bit of {}", and(any, "or")) } else if any.len() == 2 { format!("{} (or both)", and(any, "or")) } else { format!("any of {}", and(any, "and")) };
    let mut need: Vec<String> = req;
    // report 68: "ETH_REFCLK, and any of ..."
    if any_txt.starts_with("any of ") && !need.is_empty() { let r = and(need, "and"); need = vec![format!("{r}, and {any_txt}")]; } else if !any_txt.is_empty() { need.push(any_txt); }
    // report 67: the flash's clock comes through the primitive
    if let Some(PrimNeed::WithRoles(p)) = k.prim { need.push(format!("a {p} (for SCK)")); }
    let mut s = and(need, "and");
    if !opt.is_empty() { s = if s.is_empty() { format!("any of {}", and(opt, "or")) } else { format!("{s}; {} optional", and(opt, "and")) }; }
    if k.bus.is_empty() { s } else { format!("{}: {s}", k.bus) }
}

// ------------------------------------------------------------------------------------------------------------------------- values at run time
/// A value of the environment, in a model's unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Env {
    /** ambient temperature, 1/128 degree C (16-bit two's complement) */ TempC128,
    /** acceleration along axis 0..2, mg */ AccelMg(usize),
    /** the PS/2 device: 0 unplugged, 1 plugged, 2 plugged with the fast clock (report 62), + 4 the mouse, + 8 its wheel option (report 72) */ Ps2Mode,
    /** the PS/2 device's last packet, a key or a move (`Timeline::ps2_packet_at`) */ Ps2Packet,
    /** a setting of the clock generator on port bit `bit` (report 63), in cycles of `cyc_ps` */ Gen { bit: String, f: GenField, cyc_ps: u64 },
    /** the microSD card: 1 in the slot, 0 not (report 65) */ SdInserted,
    /** an XADC input (report 66): `ch` 0..15 a VAUX channel (microvolts), 16 the die temperature (millidegrees C) */ Xadc { ch: u8, f: XadcField },
    /** the Ethernet cable: 1 in, 0 out (report 68) */ EthCable,
    /** the frames of the Ethernet RX file that are due (report 68 section 3.7) */ EthRxCount,
    /** a value of the microphone's source (report 71 section 3.2) */ Mic(MicField),
}
/// The microphone's values: the source (0 silence, 1 the WAV file's samples, 2 the generator), the generator's shape (0 sine, 1 square)
/// and level (x 32767), and its current segment: start and end frequency (0.01 Hz), ramp length (microseconds), 1 for a logarithmic ramp,
/// and the segment's number (sent last among the values at one time: the model takes a new segment when it changes, and times its ramp from
/// then, so no absolute time is sent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MicField { Src, Shape, Level, Hz, ToHz, DurUs, Log, Seg }
impl MicField {
    /// The fields with the model's variable names, in the order they are sent.
    pub const ALL: [(&'static str, MicField); 8] = [("src", MicField::Src), ("shape", MicField::Shape), ("level", MicField::Level), ("hz", MicField::Hz),
        ("tohz", MicField::ToHz), ("dur_us", MicField::DurUs), ("lg", MicField::Log), ("seg", MicField::Seg)];
    fn at(self, mic: &Mic, t_ns: u64) -> i64 {
        let segs = mic.model_segs();
        let cur = segs.iter().rposition(|s| s.t_ns <= t_ns);
        let s = cur.map_or(MicSeg { t_ns: 0, hz100: (MIC_DEFAULT_HZ * 100.0) as i64, to_hz100: (MIC_DEFAULT_HZ * 100.0) as i64, dur_us: 0, log: false }, |i| segs[i]);
        match self {
            MicField::Src => match mic { Mic::Silence => 0, Mic::Wav { .. } => 1, Mic::Synth { .. } => 2 },
            MicField::Shape => matches!(mic, Mic::Synth { square: true, .. }) as i64,
            MicField::Level => if let Mic::Synth { level, .. } = mic { (level.clamp(0.0, 1.0) * 32767.0).round() as i64 } else { 0 },
            MicField::Hz => s.hz100,
            MicField::ToHz => s.to_hz100,
            MicField::DurUs => s.dur_us,
            MicField::Log => s.log as i64,
            MicField::Seg => cur.map_or(0, |i| i as i64 + 1),
        }
    }
}
/// The four values of an XADC input: the wave's shape (0 DC, 1 sine, 2 triangle, 3 square), offset, amplitude (microvolts or millidegrees)
/// and period (ns).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum XadcField { Shape, Off, Amp, Per }
impl XadcField {
    pub const ALL: [(&'static str, XadcField); 4] = [("shape", XadcField::Shape), ("off", XadcField::Off), ("amp", XadcField::Amp), ("per", XadcField::Per)];
    fn of(self, w: &Wave) -> i64 {
        let u = |x: f64| (x * 1e6).round().clamp(i32::MIN as f64, i32::MAX as f64) as i64;
        match self { XadcField::Shape => w.shape.code(), XadcField::Off => u(w.off), XadcField::Amp => u(w.amp), XadcField::Per => w.period_ns.min(i32::MAX as u64) as i64 }
    }
}
/// An XADC wave in the model's units (the die temperature: degrees C -> millidegrees, so its offset and amplitude are scaled by 1/1000).
fn xadc_units(ch: u8, w: Wave) -> Wave { if ch == crate::xprims::XADC_DIE { Wave { off: w.off / 1000.0, amp: w.amp / 1000.0, ..w } } else { w } }
/// The settings of a clock generator the model reads: period and high time in cycles, start and stop as falling-edge numbers (0: none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GenField { Period, High, Start, Stop }
impl Env {
    /// The value at `t_ns` of a timeline.
    pub fn at(&self, tl: &Timeline, t_ns: u64) -> i64 {
        match *self {
            Env::TempC128 => t16(tl.temp_at(t_ns)),
            Env::AccelMg(k) => { let (r, p) = tl.tilt_at(t_ns); mg(accel_g(r, p)[k]) }
            Env::Gen { ref bit, f, cyc_ps } => tl.gen_of(bit).map_or(0, |g| {
                let c = |ns: u64| ((ns as f64 * 1000.0 / cyc_ps.max(1) as f64).round() as i64).min(i32::MAX as i64);
                match f { GenField::Period => c(g.period_ns), GenField::High => c(g.high_ns), GenField::Start => c(g.start_ns).max(1), GenField::Stop => g.stop_ns.map_or(0, c) }
            }),
            Env::Ps2Mode => tl.ps2_mode_at(t_ns),
            Env::Ps2Packet => tl.ps2_packet_at(t_ns),
            Env::SdInserted => tl.sd_inserted_at(t_ns) as i64,
            Env::Xadc { ch, f } => f.of(&xadc_units(ch, tl.xadc_at(ch, t_ns))),
            Env::EthCable => tl.eth.as_ref().map_or(true, |e| e.cable_at(t_ns)) as i64,
            Env::EthRxCount => tl.eth.as_ref().map_or(0, |e| e.count_at(t_ns)) as i64,
            Env::Mic(f) => f.at(&tl.mic, t_ns),
        }
    }
    /// The value before the first setting.
    pub fn initial(&self) -> i64 { self.at(&Timeline::default(), 0) }
    /// The settings of a timeline: (time, value).
    pub fn events(&self, tl: &Timeline) -> Vec<(u64, i64)> {
        match *self {
            Env::TempC128 => tl.temp.iter().map(|e| (e.0, t16(e.1))).collect(),
            Env::AccelMg(k) => tl.tilt.iter().map(|e| (e.0, mg(accel_g(e.1, e.2)[k]))).collect(),
            Env::Ps2Mode => tl.ps2.iter().filter(|e| !e.1.is_packet()).map(|e| (e.0, tl.ps2_mode_at(e.0))).collect(),
            Env::Ps2Packet => tl.ps2.iter().filter(|e| e.1.is_packet()).map(|e| (e.0, tl.ps2_packet_at(e.0))).collect(),
            // a generator is set once, at time 0 (a live run takes it from its control line)
            Env::Gen { ref bit, .. } => if tl.gen_of(bit).is_some() { vec![(0, self.at(tl, 0))] } else { vec![] },
            // the state at time 0 (the source "none" is a card never in) and each later change
            Env::SdInserted => match &tl.sd {
                None => vec![],
                Some(c) => std::iter::once(0).chain(c.inserted.iter().map(|e| e.0).filter(|t| *t > 0)).map(|t| (t, self.at(tl, t))).collect(),
            },
            Env::Xadc { ch, .. } => tl.xadc.iter().filter(|e| e.1 == ch).map(|e| (e.0, self.at(tl, e.0))).collect(),
            // the state at time 0 always (a harness input starts at 0, which would be "out"), then each change
            Env::EthCable => std::iter::once(0).chain(tl.eth.iter().flat_map(|e| e.cable.iter().map(|c| c.0)).filter(|t| *t > 0)).map(|t| (t, self.at(tl, t))).collect(),
            Env::EthRxCount => {
                let mut ts: Vec<u64> = tl.eth.iter().flat_map(|e| e.frames.iter().map(|f| f.t_ns)).collect();
                ts.dedup();
                ts.into_iter().map(|t| (t, self.at(tl, t))).collect()
            }
            // the source, shape and level at time 0 (they are not timed); the segment's values at each segment's time
            Env::Mic(MicField::Src | MicField::Shape | MicField::Level) => if tl.mic == Mic::Silence { vec![] } else { vec![(0, self.at(tl, 0))] },
            Env::Mic(_) => tl.mic.model_segs().iter().map(|s| (s.t_ns, self.at(tl, s.t_ns))).collect(),
        }
    }
}

/// A value a model reads at run time: the testbench variable it is set through (`similera_tmp.t16`), the harness's input port
/// (`similera_tmp_t16`), and what it is. `k`: its place among the map's variables (stimulus index `stim_var(k)`).
#[derive(Clone, Debug, PartialEq)]
pub struct Var { pub k: usize, pub target: String, pub port: String, pub env: Env }

/// Stimulus-file index of variable `k` (the input bits count from 0, -1 ends the run).
pub fn stim_var(k: usize) -> i64 { -2 - k as i64 }

/// The run-time values of the bound parts, in order.
pub fn vars(m: &BoardMap) -> Vec<Var> {
    let mut v: Vec<Var> = vec![];
    for b in bound(m) {
        for (name, env) in b.kind.model.vars(&b, m) {
            // a name that starts with `_` belongs to an instance of its own (`_2.period`: `similera_jb_2.period`)
            let target = match name.strip_prefix('_') { Some(s) => format!("{}_{s}", b.inst()), None => format!("{}.{name}", b.inst()) };
            v.push(Var { k: v.len(), port: target.replace('.', "_"), target, env });
        }
    }
    v
}

// ------------------------------------------------------------------------------------------------------------------------- the models
/// What a run needs to generate the testbench pieces.
pub struct TbCx<'a> { pub m: &'a BoardMap, pub spec: &'a SimSpec, /** the timeline (empty for Verilator: its values come at run time) */ pub tl: &'a Timeline, pub vlt: bool }

/// The pieces of the generated testbench (or harness wrapper): instances and declarations after the design's instance, model modules (each
/// once), notes, and the design ports the models drive (declared as wires).
#[derive(Default)]
pub struct TbOut { pub inst: String, pub mods: String, pub notes: Vec<String>, pub wires: Vec<String>, done: Vec<&'static str> }
impl TbOut {
    fn model(&mut self, key: &'static str, src: &str) { if !self.done.contains(&key) { self.done.push(key); self.mods.push_str(src); } }
}

/// A kind's model: its pieces of the testbench and of the harness, and the values it reads at run time.
pub trait PartModel: Sync {
    /// The testbench piece (Icarus, or the Verilator timing testbench when `cx.vlt`).
    fn tb(&self, _b: &Bound, _cx: &TbCx, _o: &mut TbOut) {}
    /// The harness wrapper's piece (the values come in through the ports of `vars`; the models' files are in the build folder `build`, with
    /// forward slashes; empty: next to the program).
    fn harness(&self, _b: &Bound, _m: &BoardMap, _build: &str, _vars: &[Var], _o: &mut TbOut) {}
    /// The values the model reads at run time: (variable name in the model, what it is). Empty when the model is not in the testbench.
    fn vars(&self, _b: &Bound, _m: &BoardMap) -> Vec<(String, Env)> { vec![] }
}

fn scalar(m: &BoardMap, bit: &str) -> bool { m.by_bit(bit).map_or(false, |b| b.index.is_none()) }

/// Timed statements in an `initial` block (not in live runs, only up to the run's end).
fn table(o: &mut String, items: Vec<(u64, String)>, spec: &SimSpec) {
    let items: Vec<_> = items.into_iter().filter(|x| x.0 > 0 && x.0 <= spec.run_ns && spec.live.is_none()).collect();
    if items.is_empty() { return; }
    o.push_str("  initial begin\n");
    let mut now = 0;
    for (t, a) in items { o.push_str(&format!("    #{} {a};  // t = {t} ns\n", t - now)); now = t; }
    o.push_str("  end\n");
}

/// Kinds without a Verilog model (the GUI drives or reads their lines).
struct NoModel;
impl PartModel for NoModel {}

struct Adt7420;
impl PartModel for Adt7420 {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let (Some(scl), Some(sda)) = (b.bit("scl"), b.bit("sda")) else { return };
        if !(scalar(cx.m, sda) && scalar(cx.m, scl)) { o.notes.push(format!("the temperature sensor is not modelled: `{scl}` and `{sda}` must be single-bit ports")); return; }
        let inst = b.inst();
        let c0 = cx.tl.temp.iter().filter(|e| e.0 == 0).last().map_or(DEFAULT_TEMP_C, |e| e.1);
        o.inst.push_str(&format!("  // temperature sensor model on {scl}/{sda} (the pull-ups of the I2C lines are on the board)\n  pullup ({scl});\n  pullup ({sda});\n"));
        o.inst.push_str(&format!("  similera_adt7420 #(.T0({})) {inst} (.scl({scl}), .sda({sda}));  // {c0} degrees C\n", t16(c0)));
        table(&mut o.inst, cx.tl.temp.iter().map(|e| (e.0, format!("{inst}.t16 = {}", t16(e.1)))).collect(), cx.spec);
        o.model("adt7420", MODEL_TMP);
        o.wires.push(sda.to_string());
    }
    fn harness(&self, b: &Bound, _m: &BoardMap, _mic: &str, vars: &[Var], o: &mut TbOut) {
        let (Some(scl), Some(sda)) = (b.bit("scl"), b.bit("sda")) else { return };
        let Some(t) = vars.iter().find(|v| v.target == format!("{}.t16", b.inst())) else { return };
        o.inst.push_str(&format!("  pullup ({scl});\n  pullup ({sda});\n  similera_adt7420_h {} (.scl({scl}), .sda({sda}), .t16({}));\n", b.inst(), t.port));
        o.model("adt7420_h", &MODEL_TMP.replacen("module similera_adt7420 #(parameter [6:0] ADDR = 7'h4B, parameter integer T0 = 3200) (input wire scl, inout wire sda);\n  integer t16 = T0;",
            "module similera_adt7420_h #(parameter [6:0] ADDR = 7'h4B) (input wire scl, inout wire sda, input wire signed [31:0] t16);", 1));
    }
    fn vars(&self, b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        match (b.bit("scl"), b.bit("sda")) { (Some(c), Some(d)) if scalar(m, c) && scalar(m, d) => vec![("t16".into(), Env::TempC128)], _ => vec![] }
    }
}

struct Adxl362;
impl PartModel for Adxl362 {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let (Some(sclk), Some(mosi), Some(miso), Some(csn)) = (b.bit("sclk"), b.bit("mosi"), b.bit("miso"), b.bit("csn")) else { return };
        if !scalar(cx.m, miso) { o.notes.push(format!("the accelerometer is not modelled: `{miso}` must be a single-bit port")); return; }
        let inst = b.inst();
        let (r0, p0) = cx.tl.tilt.iter().filter(|e| e.0 == 0).last().map_or((0.0, 0.0), |e| (e.1, e.2));
        let g = accel_g(r0, p0);
        o.inst.push_str(&format!("  // accelerometer model on {sclk}/{mosi}/{miso}/{csn}\n"));
        o.inst.push_str(&format!("  similera_adxl362 #(.GX0({}), .GY0({}), .GZ0({})) {inst} (.sclk({sclk}), .mosi({mosi}), .csn({csn}), .miso({miso}));  // roll {r0}, pitch {p0} degrees\n", mg(g[0]), mg(g[1]), mg(g[2])));
        table(&mut o.inst, cx.tl.tilt.iter().map(|e| { let g = accel_g(e.1, e.2); (e.0, format!("begin {inst}.gx = {}; {inst}.gy = {}; {inst}.gz = {}; end", mg(g[0]), mg(g[1]), mg(g[2]))) }).collect(), cx.spec);
        o.model("adxl362", MODEL_ACL);
        o.wires.push(miso.to_string());
    }
    fn harness(&self, b: &Bound, _m: &BoardMap, _mic: &str, vars: &[Var], o: &mut TbOut) {
        let (Some(sclk), Some(mosi), Some(miso), Some(csn)) = (b.bit("sclk"), b.bit("mosi"), b.bit("miso"), b.bit("csn")) else { return };
        let port = |a: &str| vars.iter().find(|v| v.target == format!("{}.{a}", b.inst())).map(|v| v.port.clone());
        let (Some(gx), Some(gy), Some(gz)) = (port("gx"), port("gy"), port("gz")) else { return };
        o.inst.push_str(&format!("  similera_adxl362_h {} (.sclk({sclk}), .mosi({mosi}), .csn({csn}), .miso({miso}), .gx({gx}), .gy({gy}), .gz({gz}));\n", b.inst()));
        o.model("adxl362_h", &MODEL_ACL.replacen("module similera_adxl362 #(parameter integer GX0 = 0, parameter integer GY0 = 0, parameter integer GZ0 = 1000) (input wire sclk, input wire mosi, input wire csn, output wire miso);\n  integer gx = GX0, gy = GY0, gz = GZ0;",
            "module similera_adxl362_h (input wire sclk, input wire mosi, input wire csn, output wire miso, input wire signed [31:0] gx, input wire signed [31:0] gy, input wire signed [31:0] gz);", 1));
    }
    fn vars(&self, b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        match b.bit("miso") { Some(x) if scalar(m, x) => vec![("gx".into(), Env::AccelMg(0)), ("gy".into(), Env::AccelMg(1)), ("gz".into(), Env::AccelMg(2))], _ => vec![] }
    }
}

struct PdmMic;
impl PartModel for PdmMic {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let (Some(clk), Some(data)) = (b.bit("clk"), b.bit("data")) else { return };
        if !scalar(cx.m, data) { o.notes.push(format!("the microphone is not modelled: `{data}` must be a single-bit port")); return; }
        let (inst, lrsel) = (b.inst(), b.bit("lrsel").unwrap_or("1'b0"));
        let file = if cx.spec.mic_file.is_empty() { "board_mic.hex".to_string() } else { cx.spec.mic_file.clone() };
        if cx.vlt {
            o.inst.push_str(&format!("  // microphone model on {clk}/{data}: the source and the generator's settings come at run time; a WAV file's samples from {file} (+similera_mic_n, +similera_mic_rate)\n"));
            o.inst.push_str(&format!("  similera_pdm_mic_rt #(.MAXN({MIC_MAXN}), .FILE(\"{file}\")) {inst} (.clk({clk}), .lrsel({lrsel}), .data({data}));\n"));
            o.model("pdm_mic_rt", MODEL_MIC_RT);
        } else {
            let (n, rate) = (cx.spec.mic_n, if cx.spec.mic_rate > 0 { cx.spec.mic_rate } else { MIC_RATE });
            let v: Vec<i64> = MicField::ALL.iter().map(|(_, f)| f.at(&cx.tl.mic, 0)).collect();
            let what = match &cx.tl.mic {
                Mic::Silence => "silence".to_string(),
                Mic::Wav { path } => format!("{n} samples at {rate} per second from {path}"),
                Mic::Synth { square, freq, .. } => format!("the generator, a {} with {} frequency setting(s)", if *square { "square" } else { "sine" }, freq.len()),
            };
            o.inst.push_str(&format!("  // microphone model on {clk}/{data}: {what}\n"));
            o.inst.push_str(&format!("  similera_pdm_mic #(.N({n}), .RATE({rate}), .LOOP({}), .FILE(\"{file}\"), .SRC0({}), .SHAPE0({}), .LEVEL0({}), .HZ0({}), .TOHZ0({}), .DUR0({}), .LOG0({}), .SEG0({})) {inst} (.clk({clk}), .lrsel({lrsel}), .data({data}));\n",
                cx.spec.live.is_some() as u8, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]));
            // the later segments, each in one statement with the segment number last
            let segs = cx.tl.mic.model_segs();
            table(&mut o.inst, segs.iter().enumerate().map(|(i, s)| (s.t_ns, format!("begin {inst}.hz = {}; {inst}.tohz = {}; {inst}.dur_us = {}; {inst}.lg = {}; {inst}.seg = {}; end", s.hz100, s.to_hz100, s.dur_us, s.log as u8, i + 1))).collect(), cx.spec);
            o.model("pdm_mic", MODEL_MIC);
        }
        o.wires.push(data.to_string());
    }
    fn harness(&self, b: &Bound, m: &BoardMap, build: &str, vars: &[Var], o: &mut TbOut) {
        let (Some(clk), Some(data)) = (b.bit("clk"), b.bit("data")) else { return };
        if !scalar(m, data) { return; }
        let port = |a: &str| vars.iter().find(|v| v.target == format!("{}.{a}", b.inst())).map(|v| v.port.clone());
        let Some(ports) = MicField::ALL.iter().map(|(n, _)| port(n).map(|p| format!(", .{n}({p})"))).collect::<Option<String>>() else { return };
        let mic_file = in_build(build, "board_mic.hex");
        o.inst.push_str(&format!("  similera_pdm_mic_rt_h #(.MAXN({MIC_MAXN}), .FILE(\"{mic_file}\")) {} (.clk({clk}), .lrsel({}), .data({data}){ports});\n", b.inst(), b.bit("lrsel").unwrap_or("1'b0")));
        o.model("pdm_mic_rt_h", &MODEL_MIC_RT.replacen(MIC_HEAD, MIC_HEAD_H, 1));
    }
    fn vars(&self, b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        match (b.bit("clk"), b.bit("data")) { (Some(_), Some(d)) if scalar(m, d) => MicField::ALL.iter().map(|(n, f)| (n.to_string(), Env::Mic(*f))).collect(), _ => vec![] }
    }
}
/// The run-time model's header and its values, and the harness's version of it (the values are input ports).
const MIC_HEAD: &str = "module similera_pdm_mic_rt #(parameter integer MAXN = 2097152, parameter FILE = \"\") (input wire clk, input wire lrsel, output reg data);\n  integer src = 0, shape = 0, level = 0, hz = 100000, tohz = 100000, dur_us = 0, lg = 0, seg = 0;";
const MIC_HEAD_H: &str = "module similera_pdm_mic_rt_h #(parameter integer MAXN = 2097152, parameter FILE = \"\") (input wire clk, input wire lrsel, output reg data, input wire signed [31:0] src, input wire signed [31:0] shape, input wire signed [31:0] level, input wire signed [31:0] hz, input wire signed [31:0] tohz, input wire signed [31:0] dur_us, input wire signed [31:0] lg, input wire signed [31:0] seg);";

struct PwmAudio;
impl PartModel for PwmAudio {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        if let Some(pwm) = b.bit("pwm").filter(|x| scalar(cx.m, x)) { o.inst.push_str(&format!("  pullup ({pwm});  // the audio output: a released line reads high, as through the board's filter\n")); }
    }
    fn harness(&self, b: &Bound, m: &BoardMap, _mic: &str, _vars: &[Var], o: &mut TbOut) {
        if let Some(pwm) = b.bit("pwm").filter(|x| scalar(m, x)) { o.inst.push_str(&format!("  pullup ({pwm});\n")); }
    }
}

struct VgaMonitor;
impl PartModel for VgaMonitor {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let Some(v) = vga_of(b) else { return };
        let dir = if cx.spec.vga_dir.is_empty() { VGA_DIR.to_string() } else { cx.spec.vga_dir.clone() };
        let rgb: Vec<String> = v.rgb.iter().map(|b| b.clone().unwrap_or_else(|| "1'b0".into())).collect();
        o.inst.push_str(&format!("  // VGA monitor on {}/{}: the frames go to {dir}\n", v.hs, v.vs));
        o.inst.push_str(&format!("  similera_vga #(.DIR(\"{dir}\")) {}_mon (.rgb({{{}}}), .hs({}), .vs({}));\n", b.inst(), rgb.join(", "), v.hs, v.vs));
        let picks: String = VGA_MODES.iter().enumerate().map(|(i, m)| format!("    pick({i}, {}, {}, {}, {}, {}, {}, {:.4});  // {}\n", m.w, m.h, m.ht, m.hsb, m.vt, m.vsb, m.khz(), m.name)).collect();
        o.model("vga", &MODEL_VGA.replace("    // MODES\n", &picks).replace("@TOL@", &format!("{VGA_TOL}")));
    }
    // the harness captures the picture in C++ (`harness::main_cpp`)
}

/// The PS/2 keyboard (report 62): the model on the two open-drain lines, counting the board clock; its values are the plug state and the key
/// packets.
struct Ps2Hid;
const PS2_HEAD: &str = "module similera_ps2_hid #(parameter integer CLK_HZ = 100000000, parameter integer MODE0 = 1) (input wire clk, inout wire ps2c, inout wire ps2d);\n  integer mode = MODE0, pkt = 0;";
const PS2_HEAD_H: &str = "module similera_ps2_hid_h #(parameter integer CLK_HZ = 100000000) (input wire clk, inout wire ps2c, inout wire ps2d, input wire signed [31:0] mode, input wire signed [31:0] pkt);";
impl Ps2Hid {
    /// The two lines and the board clock, when the model can run.
    fn lines<'a>(b: &'a Bound, m: &'a BoardMap) -> Result<(&'a str, &'a str, &'a str), String> {
        let (Some(c), Some(d)) = (b.bit("clk"), b.bit("data")) else { return Err(String::new()) };
        if !(scalar(m, c) && scalar(m, d)) { return Err(format!("the USB keyboard is not modelled: `{c}` and `{d}` must be single-bit ports")); }
        let clk = m.clock.as_deref().ok_or("the USB keyboard is not modelled: the design has no port on the board's clock (the model counts it)")?;
        Ok((c, d, clk))
    }
    fn hz(m: &BoardMap) -> u64 { (if m.clock_mhz > 0.0 { m.clock_mhz } else { 100.0 } * 1e6).round() as u64 }
}
impl PartModel for Ps2Hid {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let (c, d, clk) = match Ps2Hid::lines(b, cx.m) { Ok(x) => x, Err(e) => { if !e.is_empty() { o.notes.push(e); } return; } };
        let inst = b.inst();
        o.inst.push_str(&format!("  // USB keyboard (PS/2) model on {c}/{d}, counting {clk}; the lines are pulled up as by the FPGA's PULLUP\n  pullup ({c});\n  pullup ({d});\n"));
        o.inst.push_str(&format!("  similera_ps2_hid #(.CLK_HZ({}), .MODE0({})) {inst} (.clk({clk}), .ps2c({c}), .ps2d({d}));\n", Ps2Hid::hz(cx.m), Env::Ps2Mode.at(cx.tl, 0)));
        let mut items: Vec<(u64, String)> = Env::Ps2Mode.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{inst}.mode = {v}"))).collect();
        items.extend(Env::Ps2Packet.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{inst}.pkt = {v}"))));
        items.sort_by_key(|x| x.0);
        table(&mut o.inst, items, cx.spec);
        o.model("ps2_hid", MODEL_PS2);
        o.wires.push(c.to_string());
        o.wires.push(d.to_string());
    }
    fn harness(&self, b: &Bound, m: &BoardMap, _mic: &str, vars: &[Var], o: &mut TbOut) {
        let Ok((c, d, clk)) = Ps2Hid::lines(b, m) else { return };
        let port = |a: &str| vars.iter().find(|v| v.target == format!("{}.{a}", b.inst())).map(|v| v.port.clone());
        let (Some(mode), Some(pkt)) = (port("mode"), port("pkt")) else { return };
        o.inst.push_str(&format!("  pullup ({c});\n  pullup ({d});\n  similera_ps2_hid_h #(.CLK_HZ({})) {} (.clk({clk}), .ps2c({c}), .ps2d({d}), .mode({mode}), .pkt({pkt}));\n", Ps2Hid::hz(m), b.inst()));
        o.model("ps2_hid_h", &MODEL_PS2.replacen(PS2_HEAD, PS2_HEAD_H, 1));
    }
    fn vars(&self, b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        if Ps2Hid::lines(b, m).is_ok() { vec![("mode".into(), Env::Ps2Mode), ("pkt".into(), Env::Ps2Packet)] } else { vec![] }
    }
}

/// A Pmod connector (report 63): a clock generator on each design input on its pins (`similera_gen`, one per bit; its settings are values
/// read at run time, so the Verilator program does not depend on the timeline) and the pull-ups the constraints file sets on its inout pins.
struct PmodPins;
const GEN_HEAD: &str = "module similera_gen #(parameter integer PERIOD0 = 0, parameter integer HIGH0 = 0, parameter integer START0 = 0, parameter integer STOP0 = 0) (input wire clk, output reg on, output reg out);\n  integer period = PERIOD0, high = HIGH0, start = START0, stop = STOP0;";
const GEN_HEAD_H: &str = "module similera_gen_h (input wire clk, output reg on, output reg out, input wire signed [31:0] period, input wire signed [31:0] high, input wire signed [31:0] start, input wire signed [31:0] stop);";
const GEN_FIELDS: [(&str, GenField); 4] = [("period", GenField::Period), ("high", GenField::High), ("start", GenField::Start), ("stop", GenField::Stop)];
impl PmodPins {
    /// (role, port bit, instance) of each bit of the part a generator can drive.
    fn gens(b: &Bound, m: &BoardMap) -> Vec<(&'static str, String, String)> {
        let g = gen_bits(m);
        b.bits.iter().filter_map(|(role, v)| v.first().cloned().flatten().filter(|bit| g.iter().any(|x| &x.bit == bit)).map(|bit| (*role, bit, format!("{}_{role}", b.inst())))).collect()
    }
    /// The inout bits of the part whose port the constraints file pulls up.
    fn pullups(b: &Bound, m: &BoardMap) -> Vec<String> {
        b.bits.values().filter_map(|v| v.first().cloned().flatten()).filter(|bit| m.by_bit(bit).map_or(false, |x| x.inout) && pulled_up(m, bit)).collect()
    }
    fn cyc_ps(m: &BoardMap) -> u64 { (cycle_ns(m) * 1000.0).round() as u64 }
}
impl PartModel for PmodPins {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        for x in PmodPins::pullups(b, cx.m) { o.inst.push_str(&format!("  pullup ({x});  // PULLUP in the constraints file ({} Pmod pin)\n", b.label)); }
        let Some(clk) = cx.m.clock.as_deref() else { return };
        let gens = PmodPins::gens(b, cx.m);
        for (_, bit, inst) in &gens {
            let v: Vec<i64> = GEN_FIELDS.iter().map(|(_, f)| Env::Gen { bit: bit.clone(), f: *f, cyc_ps: PmodPins::cyc_ps(cx.m) }.at(cx.tl, 0)).collect();
            o.inst.push_str(&format!("  // clock generator on {bit} ({} Pmod pin; off unless the timeline has one)\n  wire {inst}_on, {inst}_out;\n", b.label));
            o.inst.push_str(&format!("  similera_gen #(.PERIOD0({}), .HIGH0({}), .START0({}), .STOP0({})) {inst} (.clk({clk}), .on({inst}_on), .out({inst}_out));\n", v[0], v[1], v[2], v[3]));
        }
        if !gens.is_empty() { o.model("gen", MODEL_GEN); }
    }
    fn harness(&self, b: &Bound, m: &BoardMap, _mic: &str, vars: &[Var], o: &mut TbOut) {
        for x in PmodPins::pullups(b, m) { o.inst.push_str(&format!("  pullup ({x});\n")); }
        let Some(clk) = m.clock.as_deref() else { return };
        let gens = PmodPins::gens(b, m);
        for (_, _, inst) in &gens {
            let port = |a: &str| vars.iter().find(|v| v.target == format!("{inst}.{a}")).map_or("0".to_string(), |v| v.port.clone());
            o.inst.push_str(&format!("  wire {inst}_on, {inst}_out;\n  similera_gen_h {inst} (.clk({clk}), .on({inst}_on), .out({inst}_out), .period({}), .high({}), .start({}), .stop({}));\n", port("period"), port("high"), port("start"), port("stop")));
        }
        if !gens.is_empty() { o.model("gen_h", &MODEL_GEN.replacen(GEN_HEAD, GEN_HEAD_H, 1)); }
    }
    fn vars(&self, b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        PmodPins::gens(b, m).into_iter().flat_map(|(role, bit, _)| GEN_FIELDS.iter().map(move |(n, f)| (format!("_{role}.{n}"), Env::Gen { bit: bit.clone(), f: *f, cyc_ps: PmodPins::cyc_ps(m) })).collect::<Vec<_>>()).collect()
    }
}
/// The instance of the clock generator on a Pmod pin's resource (`jb2` -> `similera_jb_2`), whether or not a generator is on it.
pub fn gen_inst(m: &BoardMap, res: &str) -> Option<String> {
    m.parts.iter().filter(|d| d.model == "pmod").find_map(|d| d.roles.iter().find(|(_, r)| r.list().iter().any(|x| *x == res)).map(|(role, _)| format!("similera_{}_{role}", d.id)))
}

/// A file of a model in the build folder (`build` empty: the bare name, next to the program).
pub fn in_build(build: &str, name: &str) -> String { if build.is_empty() { name.to_string() } else { format!("{}/{name}", build.trim_end_matches('/')) } }

/// The microSD card in SPI mode (report 65): the model on SCK, CMD and CS drives DAT0 through a continuous assignment to that bit (single
/// bits and bits of vector ports alike); what the card holds comes in plusargs at run time, inserted is a value of `vars`.
struct SdSpi;
const SD_HEAD: &str = "module similera_sd_spi #(parameter integer INS0 = 1, parameter JNL = \"board_sd.jnl\", parameter LOG = \"board_sd.log\") (input wire sck, input wire cmd, input wire cs, input wire rst, output wire drv, output wire q, output wire cd);\n  integer ins = INS0;";
const SD_HEAD_H: &str = "module similera_sd_spi_h #(parameter JNL = \"board_sd.jnl\", parameter LOG = \"board_sd.log\") (input wire sck, input wire cmd, input wire cs, input wire rst, output wire drv, output wire q, output wire cd, input wire signed [31:0] ins);";
impl SdSpi {
    fn lines(b: &Bound) -> Option<(&str, &str, &str, &str)> { Some((b.bit("sck")?, b.bit("cmd")?, b.bit("cs")?, b.bit("dat0")?)) }
    /// The pull-ups, the instance (`module`, its parameters) and the drive of DAT0.
    fn inst(b: &Bound, module: &str, params: &str, ins: Option<&str>) -> String {
        let Some((sck, cmd, cs, dat0)) = SdSpi::lines(b) else { return String::new() };
        let i = b.inst();
        let ins = ins.map_or(String::new(), |p| format!(", .ins({p})"));
        format!("  pullup ({cmd});\n  pullup ({cs});\n  pullup ({dat0});\n  wire {i}_drv, {i}_q;\n  {module} #({params}) {i} (.sck({sck}), .cmd({cmd}), .cs({cs}), .rst({}), .drv({i}_drv), .q({i}_q), .cd({}){ins});\n  assign {dat0} = {i}_drv ? {i}_q : 1'bz;\n",
                b.bit("reset").unwrap_or("1'b1"), b.bit("cd").unwrap_or(""))
    }
    fn files(build: &str) -> String { format!(".JNL(\"{}\"), .LOG(\"{}\")", in_build(build, SD_JNL), in_build(build, SD_LOG)) }
}
impl PartModel for SdSpi {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let Some((sck, cmd, cs, dat0)) = SdSpi::lines(b) else { return };
        let i = b.inst();
        o.inst.push_str(&format!("  // microSD card model (SPI mode) on {sck}/{cmd}/{cs}/{dat0}: the card's blocks come in plusargs at run time; written blocks go to {}, the log to {}\n",
                                 in_build(&cx.spec.build, SD_JNL), in_build(&cx.spec.build, SD_LOG)));
        o.inst.push_str(&SdSpi::inst(b, "similera_sd_spi", &format!(".INS0({}), {}", Env::SdInserted.at(cx.tl, 0), SdSpi::files(&cx.spec.build)), None));
        table(&mut o.inst, Env::SdInserted.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{i}.ins = {v}"))).collect(), cx.spec);
        o.model("sd_spi", MODEL_SD);
        o.wires.push(dat0.to_string());
        if let Some(cd) = b.bit("cd") { o.wires.push(cd.to_string()); }
    }
    fn harness(&self, b: &Bound, _m: &BoardMap, build: &str, vars: &[Var], o: &mut TbOut) {
        let Some(ins) = vars.iter().find(|v| v.target == format!("{}.ins", b.inst())) else { return };
        o.inst.push_str(&SdSpi::inst(b, "similera_sd_spi_h", &SdSpi::files(build), Some(&ins.port)));
        o.model("sd_spi_h", &MODEL_SD.replacen(SD_HEAD, SD_HEAD_H, 1));
    }
    fn vars(&self, b: &Bound, _m: &BoardMap) -> Vec<(String, Env)> {
        if SdSpi::lines(b).is_some() { vec![("ins".into(), Env::SdInserted)] } else { vec![] }
    }
}

/// The XADC (report 66): the primitive's model is in the design (`xprims`, its inputs read by absolute name); this part gives it the values of
/// the board's controls: in the testbench a module of integers (`similera_xadc.shape3`, set by the timeline's table or the stimulus file), in
/// the harness the wrapper's input ports (`similera_xadc_shape3`).
struct Xadc;
impl Xadc {
    /// The inputs with values: the VAUX channels with a pair, then the die temperature.
    fn chans(m: &BoardMap) -> Vec<u8> { xadc_pairs(m).into_iter().map(|x| x.0).chain(std::iter::once(crate::xprims::XADC_DIE)).collect() }
}
impl PartModel for Xadc {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let inst = b.inst();
        let vals: Vec<String> = Xadc::chans(cx.m).iter().flat_map(|c| XadcField::ALL.iter().map(move |(n, f)| (*c, *n, *f)))
            .map(|(c, n, f)| format!("{n}{c} = {}", Env::Xadc { ch: c, f }.at(cx.tl, 0))).collect();
        o.inst.push_str(&format!("  // the XADC's inputs (VAUX channels with a JXADC pair, die temperature): read by the XADC model in the design\n  similera_xadc_env {inst} ();\n"));
        let mut items = vec![];
        for c in Xadc::chans(cx.m) {
            for (n, f) in XadcField::ALL { items.extend(Env::Xadc { ch: c, f }.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{inst}.{n}{c} = {v}")))); }
        }
        items.sort_by_key(|x| x.0);
        table(&mut o.inst, items, cx.spec);
        o.model("xadc_env", &format!("\nmodule similera_xadc_env;\n  integer {};\nendmodule\n", vals.join(", ")));
    }
    fn vars(&self, _b: &Bound, m: &BoardMap) -> Vec<(String, Env)> {
        Xadc::chans(m).into_iter().flat_map(|c| XadcField::ALL.iter().map(move |(n, f)| (format!("{n}{c}"), Env::Xadc { ch: c, f: *f }))).collect()
    }
}

/// The XADC model's settings for a board run: the board's controls when the `xadc` part is bound (`harness`: read from the wrapper's ports),
/// else fixed values; the log in `build` (forward slashes; empty: next to the program).
pub fn xadc_cfg(m: &BoardMap, build: &str, harness: bool) -> crate::xprims::XadcCfg {
    use crate::xprims::{XadcCfg, XadcSrc, XADC_LOG_BOARD};
    let log = in_build(build, XADC_LOG_BOARD);
    match first(m, "xadc") {
        Some(b) => {
            let root = if harness { format!("{}.{}_", super::harness::TOP, b.inst()) } else { format!("{TB_MODULE}.{}.", b.inst()) };
            XadcCfg { src: XadcSrc::Board { root, chans: xadc_pairs(m).into_iter().map(|x| x.0).collect() }, log, ..Default::default() }
        }
        None => XadcCfg { src: XadcSrc::Defaults, log, ..Default::default() },
    }
}

/// The Quad-SPI flash (report 67): the model's clock is CCLK as the STARTUPE2 model writes it into the testbench (`xprims::QSPI_CCLK`), its
/// warning flags `xprims::QSPI_WFL`; it drives each DQ line through a continuous assignment while its output is on. The contents, the chip,
/// the timing and the start registers come in plusargs at run time (`+similera_qspi_*`), so the same text serves every path.
struct QspiFlash;
/// The flash's journal and log in the build folder.
pub const QSPI_JNL: &str = "board_qspi.jnl";
pub const QSPI_LOG: &str = "board_qspi.log";
/// The base image the run reads (the project's flash state, copied before each run).
pub const QSPI_BASE: &str = "board_qspi_base.bin";
impl QspiFlash {
    fn piece(b: &Bound, build: &str, o: &mut TbOut) {
        let (Some(csn), Some(dq0), Some(dq1)) = (b.bit("csn"), b.bit("dq0"), b.bit("dq1")) else { return };
        let dq: Vec<Option<&str>> = vec![Some(dq0), Some(dq1), b.bit("dq2"), b.bit("dq3")];
        let i = b.inst();
        let (cclk, wfl) = (crate::xprims::QSPI_CCLK, crate::xprims::QSPI_WFL);
        o.inst.push_str(&format!("  // Quad-SPI flash model on CCLK (from STARTUPE2), {csn} and {}: its contents come in plusargs at run time; writes go to {}, the log to {}\n",
                                 dq.iter().flatten().cloned().collect::<Vec<_>>().join("/"), in_build(build, QSPI_JNL), in_build(build, QSPI_LOG)));
        o.inst.push_str(&format!("  pullup ({csn});\n"));
        for x in dq.iter().flatten() { o.inst.push_str(&format!("  pullup ({x});\n")); }
        let din: Vec<String> = dq.iter().rev().map(|x| x.map_or("1'b1".to_string(), |s| s.to_string())).collect();
        o.inst.push_str(&format!("  wire [3:0] {i}_q, {i}_oe;\n  similera_qspi_flash_core #(.JNL(\"{}\"), .LOG(\"{}\")) {i} (.sck({cclk}), .csn({csn}), .din({{{}}}), .wfl({wfl}), .dout({i}_q), .doe({i}_oe));\n",
                                 in_build(build, QSPI_JNL), in_build(build, QSPI_LOG), din.join(", ")));
        for (n, x) in dq.iter().enumerate() { if let Some(x) = x { o.inst.push_str(&format!("  assign {x} = {i}_oe[{n}] ? {i}_q[{n}] : 1'bz;\n")); o.wires.push(x.to_string()); } }
        o.model("qspi_flash", &crate::xprims::qspi_flash_text());
    }
}
impl PartModel for QspiFlash {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) { QspiFlash::piece(b, &cx.spec.build, o) }
    fn harness(&self, b: &Bound, _m: &BoardMap, build: &str, _vars: &[Var], o: &mut TbOut) { QspiFlash::piece(b, build, o) }
}

/// The Ethernet PHY (report 68): the model runs on ETH_REFCLK and MDC; it drives CRS_DV, RXD, RXER, MDIO and nINT through continuous
/// assignments (released lines read the board's pull-ups, the straps); its settings come in plusargs (`eth::EthCfg::plusargs`), the cable and
/// the number of due frames are values of `vars`.
struct EthPhy;
const ETH_V: &str = include_str!("models/eth_phy.v");
const ETH_TAIL: &str = "output reg intl);\n  integer cable = CABLE0, rxn = RXN0;";
const ETH_TAIL_H: &str = "output reg intl, input wire signed [31:0] cable, input wire signed [31:0] rxn);";
/// The PHY's core module (`harness`: the variant whose cable and frame count are input ports), without the file's copyright line.
fn eth_core(harness: bool) -> String {
    let body = ETH_V.split_once('\n').map_or(ETH_V, |x| x.1);
    let core = body.split_once("\nendmodule\n").map_or(body.to_string(), |x| format!("{}\nendmodule\n", x.0));
    if harness { format!("\n{}", core.replacen("module similera_eth_phy_core #(", "module similera_eth_phy_core_h #(", 1).replacen(ETH_TAIL, ETH_TAIL_H, 1)) } else { format!("\n{core}") }
}
/// The PHY with the plain-run wrapper `similera_lan8720a` (report 68 section 3.11), for students' testbenches.
pub fn eth_plain_text() -> String { let body = ETH_V.split_once('\n').map_or(ETH_V, |x| x.1); format!("\n{body}") }
impl EthPhy {
    /// The pull-ups, the instance (`head`: module and parameters; `extra`: more ports) and the drives of the part's lines.
    fn piece(b: &Bound, build: &str, head: &str, extra: &str, o: &mut TbOut) {
        let Some(refclk) = b.bit("refclk") else { return };
        let i = b.inst();
        let or = |r: &str, d: &str| b.bit(r).unwrap_or(d).to_string();
        o.inst.push_str(&format!("  // Ethernet PHY model (LAN8720A, RMII) on {refclk}: its settings come in plusargs at run time; frames go to {}, the log to {}\n", in_build(build, eth::JNL), in_build(build, eth::LOG)));
        for r in ["crsdv", "rxd0", "rxd1", "rxer", "mdio", "intn"] { if let Some(x) = b.bit(r) { o.inst.push_str(&format!("  pullup ({x});\n")); } }
        o.inst.push_str(&format!("  wire {i}_drv, {i}_crs, {i}_rxer, {i}_mdo, {i}_mdoe, {i}_il;\n  wire [1:0] {i}_rxd;\n"));
        o.inst.push_str(&format!("  {head} {i} (.refclk({refclk}), .txen({}), .txd({{{}, {}}}), .rstn({}), .mdc({}), .mdio_i({}), .straps({{{}, {}, {}, {}}}), .drv({i}_drv), .crsdv({i}_crs), .rxd({i}_rxd), .rxer({i}_rxer), .mdo({i}_mdo), .mdoe({i}_mdoe), .intl({i}_il){extra});\n",
            or("txen", "1'b0"), or("txd1", "1'b0"), or("txd0", "1'b0"), or("rstn", "1'b1"), or("mdc", "1'b0"), or("mdio", "1'b1"), or("rxer", "1'b1"), or("crsdv", "1'b1"), or("rxd1", "1'b1"), or("rxd0", "1'b1")));
        for (r, v) in [("crsdv", format!("{i}_drv ? {i}_crs : 1'bz")), ("rxd0", format!("{i}_drv ? {i}_rxd[0] : 1'bz")), ("rxd1", format!("{i}_drv ? {i}_rxd[1] : 1'bz")),
                       ("rxer", format!("{i}_drv ? {i}_rxer : 1'bz")), ("mdio", format!("{i}_mdoe ? {i}_mdo : 1'bz")), ("intn", format!("{i}_il ? 1'b0 : 1'bz"))] {
            if let Some(x) = b.bit(r) { o.inst.push_str(&format!("  assign {x} = {v};\n")); o.wires.push(x.to_string()); }
        }
    }
    fn files(build: &str, b: &Bound) -> String {
        format!(".RX(\"{}\"), .JNL(\"{}\"), .LOG(\"{}\"), .RSTB({})", in_build(build, eth::RX_FILE), in_build(build, eth::JNL), in_build(build, eth::LOG), b.bit("rstn").is_some() as u8)
    }
}
impl PartModel for EthPhy {
    fn tb(&self, b: &Bound, cx: &TbCx, o: &mut TbOut) {
        let head = format!("similera_eth_phy_core #({}, .CABLE0({}), .RXN0({}))", EthPhy::files(&cx.spec.build, b), Env::EthCable.at(cx.tl, 0), Env::EthRxCount.at(cx.tl, 0));
        if b.bit("refclk").is_none() { return; }
        EthPhy::piece(b, &cx.spec.build, &head, "", o);
        let i = b.inst();
        let mut items: Vec<(u64, String)> = Env::EthCable.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{i}.cable = {v}"))).collect();
        items.extend(Env::EthRxCount.events(cx.tl).into_iter().map(|(t, v)| (t, format!("{i}.rxn = {v}"))));
        items.sort_by_key(|x| x.0);
        table(&mut o.inst, items, cx.spec);
        o.model("eth_phy", &eth_core(false));
    }
    fn harness(&self, b: &Bound, _m: &BoardMap, build: &str, vars: &[Var], o: &mut TbOut) {
        let port = |a: &str| vars.iter().find(|v| v.target == format!("{}.{a}", b.inst())).map(|v| v.port.clone());
        let (Some(cable), Some(rxn)) = (port("cable"), port("rxn")) else { return };
        let head = format!("similera_eth_phy_core_h #({})", EthPhy::files(build, b));
        EthPhy::piece(b, build, &head, &format!(", .cable({cable}), .rxn({rxn})"), o);
        o.model("eth_phy_h", &eth_core(true));
    }
    fn vars(&self, b: &Bound, _m: &BoardMap) -> Vec<(String, Env)> {
        if b.bit("refclk").is_some() { vec![("cable".into(), Env::EthCable), ("rxn".into(), Env::EthRxCount)] } else { vec![] }
    }
}

/// The primitive models' settings for a board run (report 67 section 3.2: one value for every path). The XADC: the board's controls when the
/// `xadc` part is bound (`harness`: read from the wrapper's ports), else fixed values; its log in `build` (forward slashes; empty: next to the
/// program). STARTUPE2: writes CCLK into the testbench's root (`harness`: the wrapper) and reads the flash's CS# when the `qspi-flash` part is
/// bound; CFGMCLK made when `sources` connect it.
pub fn prim_cfg(m: &BoardMap, build: &str, harness: bool, sources: &[&str]) -> crate::xprims::PrimCfg {
    let mut c = xadc_cfg(m, build, harness);
    if m.prims.contains(&"STARTUPE2") {
        let root = if harness { format!("{}.", super::harness::TOP) } else { format!("{TB_MODULE}.") };
        let csn = first(m, "qspi-flash").and_then(|b| b.bit("csn").map(|x| format!("{root}{x}"))).unwrap_or_else(|| "1'b1".into());
        c.startup = crate::xprims::StartupCfg { root: Some(root), csn, mclk: crate::xprims::cfgmclk_used(sources) };
    }
    c
}

/// The VGA lines of a bound `vga` part.
fn vga_of(b: &Bound) -> Option<Vga> {
    let (hs, vs) = (b.bit("hs")?.to_string(), b.bit("vs")?.to_string());
    let mut rgb: [Option<String>; 12] = Default::default();
    for (c, r) in ["r", "g", "b"].iter().enumerate() { for (i, x) in b.bits(r).iter().take(4).enumerate() { rgb[c * 4 + i] = x.clone(); } }
    Some(Vga { hs, vs, rgb })
}

/// The VGA lines of the first bound `vga` part.
pub fn vga(m: &BoardMap) -> Option<Vga> { first(m, "vga").and_then(|b| vga_of(&b)) }

// ------------------------------------------------------------------------------------------------------------------------- pack check
/// The checks of a pack's `parts` list (report 61 section 3.6): (`PCK-024` or `PCK-025`, key, words). `has_res`: whether the pack has a
/// resource of that id.
pub fn check(parts: &[PartDecl], has_res: &dyn Fn(&str) -> bool) -> Vec<(&'static str, String, String)> {
    let mut out = vec![];
    let mut err = |k: String, t: String| out.push(("PCK-024", k, t));
    let mut claims: BTreeMap<String, Vec<(String, Drive)>> = BTreeMap::new();
    let mut unknown = vec![];
    for (i, d) in parts.iter().enumerate() {
        let key = format!("parts[{i}]");
        if d.id.is_empty() { err(key.clone(), "has no id".into()); }
        if parts[..i].iter().any(|x| x.id == d.id) { err(key.clone(), format!("the id `{}` is used twice", d.id)); }
        if d.params.is_some() { err(format!("{key}.params"), "parameters are not used by any model kind yet".into()); }
        let Some(k) = kind(&d.model) else { unknown.push((key, d.model.clone())); continue };
        for (name, res) in &d.roles {
            let Some(r) = k.role(name) else { err(format!("{key}.roles.{name}"), format!("`{name}` is not a role of the model `{}`", k.name)); continue };
            let list = res.list();
            if (r.width == 1 && !matches!(res, crate::board::RoleRes::One(_))) || (r.width > 1 && list.len() != r.width) {
                err(format!("{key}.roles.{name}"), if r.width == 1 { "must name one resource".to_string() } else { format!("must list {} resources, most significant first", r.width) });
            }
            for id in list {
                if !has_res(id) { err(format!("{key}.roles.{name}"), format!("`{id}` is not a resource of the board")); }
                claims.entry(id.to_string()).or_default().push((d.id.clone(), r.drive));
            }
        }
        for r in k.roles.iter().filter(|r| r.need == Required && !d.roles.contains_key(r.name)) { err(format!("{key}.roles"), format!("the required role `{}` of `{}` is missing", r.name, k.name)); }
    }
    for (res, c) in &claims {
        let parts_on: Vec<&(String, Drive)> = c.iter().filter(|(_, d)| *d != Drive::Watch).collect();
        let mut ids: Vec<&str> = parts_on.iter().map(|x| x.0.as_str()).collect();
        ids.dedup();
        if ids.len() > 1 && parts_on.iter().any(|x| x.1.drives()) {
            err("parts".into(), format!("`{res}` is claimed by {} and one of them drives it; only parts that watch a line may share it", ids.join(" and ")));
        }
    }
    for (key, m) in unknown { out.push(("PCK-025", format!("{key}.model"), format!("`{m}` is not a model kind of this SIMILERA; the part is not simulated"))); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::RoleRes;

    fn part(id: &str, model: &str, roles: &[(&str, &str)]) -> PartDecl {
        PartDecl { id: id.into(), model: model.into(), roles: roles.iter().map(|(r, x)| (r.to_string(), RoleRes::One(x.to_string()))).collect(), ..Default::default() }
    }

    fn fixture(name: &str) -> crate::project::Project {
        crate::project::Project::load(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).expect("fixture loads")
    }

    /// A test board: the Nexys A7-100T's pins under other resource names (`x_` + id), with only the parts `keep` (renamed the same way), or
    /// without a `parts` list.
    fn other_board(keep: Option<&[&str]>) -> crate::board::BoardPack {
        let mut v: serde_json::Value = serde_json::from_str(crate::board::NEXYS_A7_100).unwrap();
        v["id"] = "test_board".into();
        for r in v["resources"].as_array_mut().unwrap() { let id = format!("x_{}", r["id"].as_str().unwrap()); r["id"] = id.into(); }
        let c = format!("x_{}", v["clock"]["resource"].as_str().unwrap());
        v["clock"]["resource"] = c.into();
        let parts: Vec<serde_json::Value> = v["parts"].as_array().unwrap().iter().filter(|p| keep.map_or(false, |k| k.contains(&p["id"].as_str().unwrap()))).cloned().map(|mut p| {
            for (_, r) in p["roles"].as_object_mut().unwrap().iter_mut() {
                *r = match r.take() { serde_json::Value::String(s) => format!("x_{s}").into(), serde_json::Value::Array(a) => a.iter().map(|s| serde_json::Value::from(format!("x_{}", s.as_str().unwrap()))).collect(), x => x };
            }
            p
        }).collect();
        if keep.is_some() { v["parts"] = parts.into(); } else { v.as_object_mut().unwrap().remove("parts"); }
        crate::board::BoardPack::parse(&v.to_string()).unwrap()
    }

    /// Report 61 acceptance 2: the binding is data. On a board whose resources have other names, the parts its pack declares give the same
    /// testbench as on the Nexys A7 (the board's id aside); a part the pack leaves out is not modelled; a pack without parts binds none.
    #[test]
    fn parts_bind_through_the_pack_not_through_resource_names() {
        let nexys = crate::board::BoardPack::builtin("nexys_a7_100").unwrap();
        let other = other_board(Some(&["vga", "tmp"]));
        assert_eq!(check(&other.parts, &|r| other.by_id(r).is_some()), vec![]);
        let spec = SimSpec { run_ns: 1_000_000, ..Default::default() };
        // the VGA paddle: the same testbench, for Icarus and for Verilator, and the same harness
        let (a, b) = (map(&fixture("vga-paddle"), &nexys), map(&fixture("vga-paddle"), &other));
        assert_eq!(b.by_bit("vga_hs").map(|x| x.res.as_str()), Some("x_vga_hs"));
        for e in [Engine::Icarus, Engine::Verilator] {
            let s = SimSpec { engine: e, ..spec.clone() };
            assert_eq!(testbench(&b, &s).unwrap(), testbench(&a, &s).unwrap().replace("nexys_a7_100", "test_board"), "{e:?}");
        }
        assert_eq!(harness::main_cpp(&b, false), harness::main_cpp(&a, false));
        // the sensor demo: the temperature sensor is modelled as on the Nexys A7; the accelerometer, microphone and audio output are not parts
        let (a, b) = (map(&fixture("sensor-demo"), &nexys), map(&fixture("sensor-demo"), &other));
        let mut tl = Timeline::default();
        tl.set_temp(0, 20.0); tl.set_temp(400_000, 31.5);
        let s = SimSpec { timeline: tl, ..spec.clone() };
        let (ta, tb) = (testbench(&a, &s).unwrap(), testbench(&b, &s).unwrap());
        let tmp_lines = |t: &str| t.lines().filter(|l| l.contains("similera_tmp") || l.contains("pullup (tmp_")).map(String::from).collect::<Vec<_>>();
        assert!(!tmp_lines(&ta).is_empty());
        assert_eq!(tmp_lines(&tb), tmp_lines(&ta));
        assert!(ta.contains("similera_adxl362 ") && !tb.contains("similera_adxl362 ") && !tb.contains("similera_mic") && !tb.contains("pullup (aud_pwm)"), "{tb}");
        assert_eq!(bound(&b).into_iter().map(|x| x.id).collect::<Vec<_>>(), vec!["tmp"]);
        assert!(model_driven(&b, "x_tmp_sda") && !model_driven(&b, "x_acl_miso"));
        // no parts list: switches and LEDs as before, no part bound, no model, no serial line
        let none = other_board(None);
        let m = map(&fixture("sensor-demo"), &none);
        assert!(none.parts.is_empty() && bound(&m).is_empty() && vars(&m).is_empty() && uart_in(&m).is_none());
        let t = testbench(&m, &s).unwrap();
        assert!(!t.contains("similera_adt7420") && !t.contains("pullup"), "{t}");
        let led = |b: &crate::board::BoardPack| testbench(&map(&fixture("led4"), b), &spec).unwrap().replace("nexys_a7_100", "test_board");
        assert_eq!(led(&none), led(&nexys));
    }

    #[test]
    fn the_shipped_packs_pass_the_parts_check() {
        for id in ["nexys_a7_100", "nexys_a7_50"] {
            let b = crate::board::BoardPack::builtin(id).unwrap();
            assert_eq!(b.parts.len(), 17, "{id}");
            assert_eq!(check(&b.parts, &|r| b.by_id(r).is_some()), vec![], "{id}");
        }
    }

    #[test]
    fn a_driving_part_owns_its_lines_and_observers_may_share_them() {
        let has = |_: &str| true;
        // two parts that drive one line: a clash (A4)
        let clash = check(&[part("a", "uart", &[("to_fpga", "x")]), part("b", "arrow-keys", &[("up", "x")])], &has);
        assert!(clash.iter().any(|e| e.0 == "PCK-024" && e.2.contains("`x` is claimed by a and b")), "{clash:?}");
        // a watch-only role on a line a part drives: allowed
        assert_eq!(check(&[part("a", "uart", &[("to_fpga", "x")]), part("t", "adt7420", &[("scl", "c"), ("sda", "d"), ("int", "x")])], &has), vec![]);
        // two parts reading one design output: allowed
        assert_eq!(check(&[part("a", "uart", &[("from_fpga", "x")]), part("p", "pwm-audio", &[("pwm", "x")])], &has), vec![]);
    }

    #[test]
    fn the_parts_check_reports_bad_declarations() {
        let has = |r: &str| r != "nope";
        let ids = |v: Vec<(&'static str, String, String)>| v.into_iter().map(|e| (e.0, e.2)).collect::<Vec<_>>();
        let e = ids(check(&[part("t", "adt7420", &[("scl", "c")])], &has));
        assert!(e.iter().any(|x| x.0 == "PCK-024" && x.1.contains("required role `sda`")), "{e:?}");
        let e = ids(check(&[part("t", "adt7420", &[("scl", "nope"), ("sda", "d"), ("clock", "e")])], &has));
        assert!(e.iter().any(|x| x.1.contains("`nope` is not a resource")) && e.iter().any(|x| x.1.contains("`clock` is not a role")), "{e:?}");
        let e = ids(check(&[part("u", "uart", &[("to_fpga", "a")]), part("u", "uart", &[("from_fpga", "b")])], &has));
        assert!(e.iter().any(|x| x.1.contains("`u` is used twice")), "{e:?}");
        let mut v = part("v", "vga", &[("hs", "h"), ("vs", "s")]);
        v.roles.insert("r".into(), RoleRes::Many(vec!["r1".into(), "r0".into()]));
        assert!(ids(check(&[v], &has)).iter().any(|x| x.1.contains("must list 4 resources")));
        let e = check(&[part("x", "no-such-kind", &[])], &has);
        assert_eq!(e.iter().map(|x| x.0).collect::<Vec<_>>(), vec!["PCK-025"]);
    }
}
