// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The Quad-SPI flash's contents across runs (report 67 section 3.4): the project's flash state in `<project>/board-state/` (`qspi.bin`, the
// 16 MiB contents; `qspi-regs.txt`, the chip and the non-volatile register bits), made from a source on the first run and on Reset flash,
// copied to the build folder before each run (the model only reads that copy) and merged with the run's journal after it. The journal's
// records (written by `models/qspi_flash.v`, little-endian): 'P' t page(4) data(256); 'E' t addr(4) len(4); 'R' t sr1 cr1 sr2 bar; t is
// 8 bytes of ps.
use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

/// The flash's size: 128 Mbit.
pub const SIZE: usize = 16 * 1024 * 1024;
/// The project's folder of board state, and the flash's files in it.
pub const STATE_DIR: &str = "board-state";
pub const STATE_BIN: &str = "qspi.bin";
pub const STATE_REGS: &str = "qspi-regs.txt";
/// The non-volatile (and OTP) bits the state keeps: SR1 SRWD and BP2-0; CR1 LC1-0, TBPROT, BPNV, TBPARM, QUAD; the S25FL127S's SR2 options.
pub const NV_SR1: u8 = 0x9C;
pub const NV_CR1: u8 = 0xEE;
pub const NV_SR2: u8 = 0xE0;
/// The configuration bitstream's size when no bitstream is the source (UG470 table 1-1): XC7A100T, XC7A50T (bytes).
pub const BITSTREAM_7A100T: u64 = 3_825_788;
pub const BITSTREAM_7A50T: u64 = 2_192_012;

/// The chip (report 67 section 2.2; author Q2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chip { #[default] Fl128s, Fl127s }
impl Chip {
    pub fn name(self) -> &'static str { match self { Chip::Fl128s => "fl128s", Chip::Fl127s => "fl127s" } }
    /// The part's name as Infineon writes it.
    pub fn part(self) -> &'static str { match self { Chip::Fl128s => "S25FL128S", Chip::Fl127s => "S25FL127S" } }
    pub fn code(self) -> u8 { match self { Chip::Fl128s => 0, Chip::Fl127s => 1 } }
    pub fn parse(s: &str) -> Option<Chip> {
        match s.trim().to_ascii_lowercase().as_str() { "fl128s" | "s25fl128s" | "128s" => Some(Chip::Fl128s), "fl127s" | "s25fl127s" | "127s" => Some(Chip::Fl127s), _ => None }
    }
}
/// Program and erase times: the datasheet's typical values / 100, or as they are (author Q3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timing { #[default] Scaled, Datasheet }
impl Timing {
    pub fn name(self) -> &'static str { match self { Timing::Scaled => "scaled", Timing::Datasheet => "datasheet" } }
    pub fn parse(s: &str) -> Option<Timing> { match s.trim().to_ascii_lowercase().as_str() { "scaled" => Some(Timing::Scaled), "datasheet" => Some(Timing::Datasheet), _ => None } }
}
/// Where the flash state comes from on the first run and on Reset flash.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum FlashSrc {
    /// all FFh
    #[default]
    Blank,
    /// files at offsets (bytes)
    Files(Vec<(u64, PathBuf)>),
    /// the configuration data of the project's bitstream (`build/<top>.bit` after its header) at 0
    Bitstream,
}
impl FlashSrc {
    pub fn name(&self) -> &'static str { match self { FlashSrc::Blank => "blank", FlashSrc::Files(_) => "files", FlashSrc::Bitstream => "bitstream" } }
}
/// The flash settings of a run: the source and the registers apply when the state is made (first run, Reset flash); the chip must match the
/// state's unless it is reset; the timing applies to every run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlashCfg { pub src: FlashSrc, pub chip: Chip, pub timing: Timing, pub sr1: u8, pub cr1: u8, /** make the state again before the run */ pub reset: bool }

/// An offset: hex with `0x`, or decimal.
pub fn parse_offset(s: &str) -> Result<u64, String> {
    let t = s.trim();
    let v = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) { Some(h) => u64::from_str_radix(&h.replace('_', ""), 16).ok(), None => t.replace('_', "").parse::<u64>().ok() };
    v.ok_or(format!("bad offset '{t}'"))
}
/// `<offset>=<path>` (`--flash-file`, the hook `flashfile=`); a relative path is taken from `base` (the project folder).
pub fn parse_file_arg(s: &str, base: &Path) -> Result<(u64, PathBuf), String> {
    let (o, p) = s.split_once('=').ok_or(format!("bad flash file '{s}': expected <offset>=<file>"))?;
    let p = PathBuf::from(p.trim());
    Ok((parse_offset(o)?, if p.is_absolute() { p } else { base.join(p) }))
}
/// A register value for the next Reset (`--flash-sr1`): hex, with or without `0x` or a trailing `h`.
pub fn parse_reg(s: &str) -> Option<u8> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X").trim_end_matches(['h', 'H']);
    u8::from_str_radix(t, 16).ok()
}

/// The configuration data of a `.bit` file: what follows the header's `e` field (its 4-byte big-endian length). None: not a `.bit` header.
pub fn bit_data(bytes: &[u8]) -> Option<&[u8]> {
    // the first field: a 2-byte length and that many bytes, then 00 01; then the keys a..e, a..d with a 2-byte length
    let n = u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]) as usize;
    let mut i = 2 + n + 2;
    loop {
        let key = *bytes.get(i)?;
        i += 1;
        if key == b'e' {
            let len = u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize;
            return bytes.get(i + 4..i + 4 + len);
        }
        if !(b'a'..=b'd').contains(&key) { return None; }
        let l = u16::from_be_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]) as usize;
        i += 2 + l;
    }
}

/// The contents a source makes (16 MiB). `bit`: the project's bitstream file. Errors are the texts of report 67 section 3.4.
pub fn source_image(src: &FlashSrc, bit: &Path) -> Result<Vec<u8>, String> {
    let mut img = vec![0xFFu8; SIZE];
    match src {
        FlashSrc::Blank => {}
        FlashSrc::Bitstream => {
            let b = crate::fsx::read(bit).map_err(|_| "the project has no bitstream yet (run Build first)".to_string())?;
            let d = bit_data(&b).ok_or(format!("{} is not a bitstream file (.bit)", bit.display()))?;
            if d.len() > SIZE { return Err(format!("{} at 0 runs past the end of the flash (16 MiB)", bit.display())); }
            img[..d.len()].copy_from_slice(d);
        }
        FlashSrc::Files(v) => {
            let mut placed: Vec<(u64, u64, &Path)> = vec![];
            for (off, p) in v {
                let data = crate::fsx::read(p).map_err(|_| format!("file not found: {}", p.display()))?;
                let end = off + data.len() as u64;
                if end > SIZE as u64 { return Err(format!("{} at {} runs past the end of the flash (16 MiB)", p.display(), hex_addr(*off))); }
                if let Some((a, _, q)) = placed.iter().find(|(a, e, _)| *off < *e && *a < end) {
                    return Err(format!("{} overlaps {} at {}", p.display(), q.display(), hex_addr((*off).max(*a))));
                }
                img[*off as usize..end as usize].copy_from_slice(&data);
                placed.push((*off, end, p));
            }
        }
    }
    Ok(img)
}
fn hex_addr(a: u64) -> String { format!("{a:06X}h") }

/// The state's registers: the chip and the non-volatile bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Regs { pub chip: Chip, pub sr1: u8, pub cr1: u8, pub sr2: u8 }
impl Regs {
    pub fn text(&self) -> String { format!("chip={}\nsr1={:02X}\ncr1={:02X}\nsr2={:02X}\n", self.chip.name(), self.sr1, self.cr1, self.sr2) }
    pub fn parse(t: &str) -> Option<Regs> {
        let get = |k: &str| t.lines().find_map(|l| l.trim().strip_prefix(&format!("{k}=")).map(|v| v.trim().to_string()));
        Some(Regs { chip: Chip::parse(&get("chip")?)?, sr1: parse_reg(&get("sr1")?)?, cr1: parse_reg(&get("cr1")?)?, sr2: parse_reg(&get("sr2")?)? })
    }
    fn masked(self) -> Regs { Regs { sr1: self.sr1 & NV_SR1, cr1: self.cr1 & NV_CR1, sr2: if self.chip == Chip::Fl127s { self.sr2 & NV_SR2 } else { 0 }, ..self } }
}

/// The state's files in project `dir`.
pub fn state_paths(dir: &Path) -> (PathBuf, PathBuf) { let d = dir.join(STATE_DIR); (d.join(STATE_BIN), d.join(STATE_REGS)) }
/// The project's flash state, if it has one.
pub fn state_regs(dir: &Path) -> Option<Regs> {
    let (bin, regs) = state_paths(dir);
    if !bin.fs_is_file() { return None; }
    Regs::parse(&crate::fsx::read_to_string(regs).ok()?)
}

/// Reset flash: make the project's state from the source and the chosen registers. `bit`: the project's bitstream file.
pub fn reset(dir: &Path, cfg: &FlashCfg, bit: &Path) -> Result<(), String> {
    let img = source_image(&cfg.src, bit)?;
    let (bin, regs) = state_paths(dir);
    let d = dir.join(STATE_DIR);
    crate::fsx::create_dir_all(&d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    crate::fsx::write(&bin, img).map_err(|e| format!("cannot write {}: {e}", bin.display()))?;
    let r = Regs { chip: cfg.chip, sr1: cfg.sr1, cr1: cfg.cr1, sr2: 0 }.masked();
    crate::fsx::write(&regs, r.text()).map_err(|e| format!("cannot write {}: {e}", regs.display()))
}

/// The flash of a run, resolved: the base image the model reads (a copy of the state), the settings, the end of the bitstream area, and the
/// flash in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved { pub base: PathBuf, pub regs: Regs, pub timing: Timing, pub bitend: u64, pub text: String }
impl Resolved {
    /// The model's run-time values (`models/qspi_flash.v`).
    pub fn plusargs(&self) -> Vec<String> {
        vec![format!("+similera_qspi_base={}", crate::exec::fwd(&self.base)), format!("+similera_qspi_chip={}", self.regs.chip.code()),
             format!("+similera_qspi_timing={}", (self.timing == Timing::Datasheet) as u8), format!("+similera_qspi_sr1={:02x}", self.regs.sr1),
             format!("+similera_qspi_cr1={:02x}", self.regs.cr1), format!("+similera_qspi_sr2={:02x}", self.regs.sr2), format!("+similera_qspi_bitend={}", self.bitend)]
    }
}

/// The flash of a run in project `dir`: makes the state if there is none (or `cfg.reset`), checks the chip, copies the state to the build
/// folder. `bit`: the project's bitstream file; `device_bitend`: the bitstream size of the board's device (when the source is not the
/// bitstream).
pub fn resolve(dir: &Path, build: &Path, cfg: &FlashCfg, bit: &Path, device_bitend: u64) -> Result<Resolved, String> {
    let made = cfg.reset || state_regs(dir).is_none();
    if made { reset(dir, cfg, bit)?; }
    let regs = state_regs(dir).ok_or(format!("the flash state in {} is damaged; use Reset flash", dir.join(STATE_DIR).display()))?;
    if regs.chip != cfg.chip {
        return Err(format!("the project's flash state belongs to the {}; reset the flash (Reset flash, --flash-reset) to use the {}", regs.chip.part(), cfg.chip.part()));
    }
    crate::fsx::create_dir_all(build).map_err(|e| format!("cannot create {}: {e}", build.display()))?;
    let base = build.join(super::parts::QSPI_BASE);
    crate::fsx::copy(state_paths(dir).0, &base).map_err(|e| format!("cannot copy the flash state to {}: {e}", base.display()))?;
    let bitend = match &cfg.src { FlashSrc::Bitstream => crate::fsx::read(bit).ok().and_then(|b| bit_data(&b).map(|d| d.len() as u64)).unwrap_or(device_bitend), _ => device_bitend };
    let text = format!("{}, {} timing, {} ({}): SR1 {:02X}h, CR1 {:02X}h", regs.chip.part(), cfg.timing.name(), if made { "state made from the source" } else { "the project's flash state" },
                       match &cfg.src { FlashSrc::Blank => "blank".to_string(), FlashSrc::Bitstream => "the project's bitstream".into(), FlashSrc::Files(v) => format!("{} file(s)", v.len()) }, regs.sr1, regs.cr1);
    Ok(Resolved { base, regs, timing: cfg.timing, bitend, text })
}

/// The bitstream area of a board's device (by its part name: `xc7a50t...` or else the 7A100T).
pub fn device_bitend(part: &str) -> u64 { if part.to_ascii_lowercase().contains("7a50t") { BITSTREAM_7A50T } else { BITSTREAM_7A100T } }

/// A record of the journal.
#[derive(Clone, Debug, PartialEq)]
pub enum Rec { Page { t: u64, page: u32, at: usize }, Erase { t: u64, addr: u32, len: u32 }, Regs { t: u64, sr1: u8, cr1: u8, sr2: u8, bar: u8 } }
impl Rec { pub fn t(&self) -> u64 { match *self { Rec::Page { t, .. } | Rec::Erase { t, .. } | Rec::Regs { t, .. } => t } } }

/// The records of a journal (`at`: the page data's offset in `j`); a record cut short at the end (a run stopped while writing) is left out.
pub fn records(j: &[u8]) -> Vec<Rec> {
    let u64le = |b: &[u8]| u64::from_le_bytes(b[..8].try_into().unwrap());
    let u32le = |b: &[u8]| u32::from_le_bytes(b[..4].try_into().unwrap());
    let mut v = vec![];
    let mut i = 0;
    while i < j.len() {
        let need = match j[i] { b'P' => 269, b'E' => 17, b'R' => 13, _ => break };
        if i + need > j.len() { break; }
        let t = u64le(&j[i + 1..]);
        v.push(match j[i] {
            b'P' => Rec::Page { t, page: u32le(&j[i + 9..]), at: i + 13 },
            b'E' => Rec::Erase { t, addr: u32le(&j[i + 9..]), len: u32le(&j[i + 13..]) },
            _ => Rec::Regs { t, sr1: j[i + 9], cr1: j[i + 10], sr2: j[i + 11], bar: j[i + 12] },
        });
        i += need;
    }
    v
}

/// The contents and registers as at `t_ps` (None: the end): the base with the journal's records up to that time, in file order.
pub fn replay(base: &[u8], j: &[u8], t_ps: Option<u64>) -> (Vec<u8>, Option<(u8, u8, u8, u8)>) {
    let mut img = base.to_vec();
    img.resize(SIZE, 0xFF);
    let mut regs = None;
    for r in records(j) {
        if t_ps.map_or(false, |t| r.t() > t) { break; }
        match r {
            Rec::Page { page, at, .. } => { let a = (page as usize % (SIZE / 256)) * 256; img[a..a + 256].copy_from_slice(&j[at..at + 256]); }
            Rec::Erase { addr, len, .. } => { let a = addr as usize % SIZE; let e = (a + len as usize).min(SIZE); img[a..e].fill(0xFF); }
            Rec::Regs { sr1, cr1, sr2, bar, .. } => regs = Some((sr1, cr1, sr2, bar)),
        }
    }
    (img, regs)
}

/// The registers (SR1, CR1, SR2, BAR) as a journal's last register record up to a time gives them.
pub type RegsAt = Option<(u8, u8, u8, u8)>;

/// The GUI's view at the cursor: the `n` bytes from `addr` and the registers as at `t_ps`, from the last run's base (read at `addr` only) and
/// the records of its journal `j` up to that time.
pub fn view(build: &Path, j: &[u8], t_ps: u64, addr: u32, n: usize) -> Result<(Vec<u8>, RegsAt), String> {
    use std::io::{Read, Seek, SeekFrom};
    let a = addr as usize % SIZE;
    let n = n.min(SIZE - a);
    let mut f = crate::fsx::File::open(build.join(super::parts::QSPI_BASE)).map_err(|_| "no simulation run has used the Quad-SPI flash yet".to_string())?;
    let mut v = vec![0xFFu8; n];
    f.seek(SeekFrom::Start(a as u64)).map_err(|e| e.to_string())?;
    let mut got = 0;
    while got < n { match f.read(&mut v[got..]) { Ok(0) | Err(_) => break, Ok(k) => got += k } }
    let mut regs = None;
    let span = |s: usize, len: usize| { let (lo, hi) = (s.max(a), (s + len).min(a + n)); (lo < hi).then_some((lo, hi)) };
    for r in records(j) {
        if r.t() > t_ps { break; }
        match r {
            Rec::Page { page, at, .. } => { let s = (page as usize % (SIZE / 256)) * 256; if let Some((lo, hi)) = span(s, 256) { v[lo - a..hi - a].copy_from_slice(&j[at + lo - s..at + hi - s]); } }
            Rec::Erase { addr, len, .. } => { if let Some((lo, hi)) = span(addr as usize % SIZE, len as usize) { v[lo - a..hi - a].fill(0xFF); } }
            Rec::Regs { sr1, cr1, sr2, bar, .. } => regs = Some((sr1, cr1, sr2, bar)),
        }
    }
    Ok((v, regs))
}

/// After a board run (finished or stopped): the run's base with its journal becomes the project's state; the registers' non-volatile bits
/// from the journal's last register record. Returns the number of records merged.
pub fn merge(dir: &Path, build: &Path) -> Result<usize, String> {
    let base = crate::fsx::read(build.join(super::parts::QSPI_BASE)).map_err(|e| format!("cannot read the run's flash base: {e}"))?;
    let j = crate::fsx::read(build.join(super::parts::QSPI_JNL)).unwrap_or_default();
    let n = records(&j).len();
    let (img, regs) = replay(&base, &j, None);
    let (bin, rf) = state_paths(dir);
    crate::fsx::write(&bin, img).map_err(|e| format!("cannot write {}: {e}", bin.display()))?;
    if let (Some((sr1, cr1, sr2, _)), Some(r)) = (regs, state_regs(dir)) {
        crate::fsx::write(&rf, Regs { sr1, cr1, sr2, ..r }.masked().text()).map_err(|e| format!("cannot write {}: {e}", rf.display()))?;
    }
    Ok(n)
}

/// Save flash image: the 16 MiB contents as at `t_ps` (None: the end of the last run) into `out`.
pub fn save(build: &Path, t_ps: Option<u64>, out: &Path) -> Result<usize, String> {
    let base = crate::fsx::read(build.join(super::parts::QSPI_BASE)).map_err(|_| "no simulation run has used the Quad-SPI flash yet".to_string())?;
    let j = crate::fsx::read(build.join(super::parts::QSPI_JNL)).unwrap_or_default();
    let n = records(&j).iter().filter(|r| t_ps.map_or(true, |t| r.t() <= t)).count();
    crate::fsx::write(out, replay(&base, &j, t_ps).0).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offsets_and_registers() {
        assert_eq!(parse_offset("0x400000"), Ok(0x400000));
        assert_eq!(parse_offset("4194304"), Ok(0x400000));
        assert_eq!(parse_offset("4M"), Err("bad offset '4M'".into()));
        assert_eq!(parse_reg("02h"), Some(2));
        assert_eq!(parse_reg("0x9c"), Some(0x9C));
        let r = Regs { chip: Chip::Fl127s, sr1: 0x9C, cr1: 0x02, sr2: 0x80 };
        assert_eq!(Regs::parse(&r.text()), Some(r));
    }
    #[test]
    fn bit_header() {
        // a header as written by the bitstream tools: 00 09, 9 bytes, 00 01, a..d fields, e and the length
        let mut b = vec![0x00, 0x09, 0x0f, 0xf0, 0x0f, 0xf0, 0x0f, 0xf0, 0x0f, 0xf0, 0x00, 0x00, 0x01];
        for (k, s) in [(b'a', "top;UserID=0XFFFFFFFF\0"), (b'b', "7a100tcsg324\0"), (b'c', "2026/12/08\0"), (b'd', "12:00:00\0")] { b.push(k); b.extend((s.len() as u16).to_be_bytes()); b.extend(s.bytes()); }
        b.push(b'e'); b.extend(8u32.to_be_bytes()); b.extend([0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0x99, 0x55, 0x66]);
        assert_eq!(bit_data(&b), Some(&[0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0x99, 0x55, 0x66][..]));
        assert_eq!(bit_data(b"not a bitstream"), None);
    }
    #[test]
    fn journal_replay() {
        let mut j = vec![b'R']; j.extend(0u64.to_le_bytes()); j.extend([0, 2, 0, 0]);
        j.push(b'P'); j.extend(100u64.to_le_bytes()); j.extend(0x4001u32.to_le_bytes()); j.extend([0xA5u8; 256]);
        j.push(b'E'); j.extend(200u64.to_le_bytes()); j.extend(0x400000u32.to_le_bytes()); j.extend(4096u32.to_le_bytes());
        j.extend([b'P', 1, 2]); // cut short
        let base = vec![0u8; SIZE];
        assert_eq!(records(&j).len(), 3);
        let (a, r) = replay(&base, &j, Some(150));
        assert_eq!((a[0x400100], a[0x400000], r), (0xA5, 0x00, Some((0, 2, 0, 0))));
        let (b, _) = replay(&base, &j, None);
        assert_eq!((b[0x400100], b[0x400FFF], b[0x401000]), (0xFF, 0xFF, 0x00));
    }
}
