// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-17 "Additional device data: import and a shipped hash index" (spec 43, section 5.6, DEC-43 to DEC-48).
//
// A data pack is a folder or a `.zip` that holds `datapack.json` and plain data files: one fabric's X-Ray directory, the package directories of
// its parts and its chip database. Packs of others are IMPORTED from a local file or folder (there is no download code in version 1, DEC-46).
// What the module does, in the order of the spec:
//   * the shipped, read-only index of known packs (`datapacks.index.json`): a pack whose archive hash (zip file) or tree hash (folder) equals
//     the index entry is VERIFIED; any other pack is UNVERIFIED and installs only after an explicit trust decision (5.4, 5.6);
//   * the structural check: closed allowlist per kind, path containment, caps, byte budget while decoding (5.5);
//   * our own minimal zip reader (stored and deflate, no Zip64, no encryption, no multi-disk), raw DEFLATE decoded by `flate2`;
//   * the atomic install (temporary folder, verify every file, rename, record), rollback, remove, the trust log, the lock for builds.
// The module never runs anything it reads and never follows a link; it opens no network connection.
use crate::fsx::PathExt as _;
use crate::messages::{Msg, Sev};
use crate::pack::{sha256_hex, Sha256};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use crate::fsx::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The shipped index (embedded; `Index::load` reads another file, for tests and for a newer index next to the program).
pub const BUILTIN_INDEX: &str = include_str!("../../packs/datapacks.index.json");

pub const DAT_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("DAT-001", "index-invalid", Sev::Error, "the index of known data packs is missing, newer than this program, or malformed"),
    ("DAT-002", "archive-unreadable", Sev::Error, "not a zip, truncated, encrypted, Zip64, multi-disk, an unsupported method, or inconsistent headers"),
    ("DAT-003", "file-hash-mismatch", Sev::Error, "a file's SHA-256 or size differs from datapack.json: nothing was installed"),
    ("DAT-004", "path-rejected", Sev::Error, "a path is absolute, has .., a drive letter, a stream suffix, a reserved Windows name, a duplicate, or is a link"),
    ("DAT-005", "part-data-missing", Sev::Error, "the part's X-Ray data or chip database is not installed: Settings > Device data"),
    ("DAT-006", "size-exceeded", Sev::Error, "an entry or the total, the entry count or a compression ratio is over the caps, or an entry has more data than declared"),
    ("DAT-007", "cancelled", Sev::Info, "the import was cancelled or declined: the temporary folder was removed"),
    ("DAT-008", "write-failed", Sev::Error, "the data folder cannot be written, or the target already exists with other content"),
    ("DAT-009", "unverified-pack", Sev::Warning, "the pack is not in the list of known packs: unverified third-party data; confirm it to install"),
    ("DAT-010", "already-installed", Sev::Info, "the pack is installed with the same content: nothing to do"),
    ("DAT-011", "pack-in-use", Sev::Error, "a build uses the data: the pack is not changed"),
    ("DAT-012", "file-not-allowed", Sev::Error, "a file is not on the allowlist of the pack's kind"),
    ("DAT-013", "pack-manifest-invalid", Sev::Error, "datapack.json is missing, newer than this program, malformed, lists an absent file, or the pack holds a file that is not listed"),
];

// caps of spec 5.5 (3): chosen from the measured 200T pack (43.3 MiB of data in about 100 entries; one 58.0 MiB chip database)
pub const MAX_ENTRY: u64 = 256 << 20;
pub const MAX_TOTAL: u64 = 512 << 20;
pub const MAX_ENTRIES: usize = 2000;
pub const MAX_RATIO: u64 = 200;
/// Entries smaller than this are exempt from the ratio cap (a small, very regular file may compress far beyond 200 : 1 without being a bomb).
pub const RATIO_FLOOR: u64 = 64 << 10;
const MAX_MANIFEST: u64 = 1 << 20;
const MAX_CD: u64 = 4 << 20;

// ----------------------------------------------------------------------------------------------------------------------------- errors

/// A problem with a data pack: a `DAT-nnn` id, the key or file it concerns and the words for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct DatError { pub id: &'static str, pub key: String, pub text: String }

impl DatError {
    pub fn new(id: &'static str, key: impl Into<String>, text: impl Into<String>) -> DatError { DatError { id, key: key.into(), text: text.into() } }
    pub fn sev(&self) -> Sev { DAT_ROWS.iter().find(|r| r.0 == self.id).map_or(Sev::Error, |r| r.2) }
    pub fn slug(&self) -> &'static str { DAT_ROWS.iter().find(|r| r.0 == self.id).map_or("data", |r| r.1) }
    /// Command-line exit code (spec 5.6.9): 0 nothing to do, 1 failed or cancelled, 5 refused by a check or by the missing confirmation.
    pub fn exit_code(&self) -> i32 {
        match self.id { "DAT-010" => 0, "DAT-007" | "DAT-008" | "DAT-011" | "DAT-005" => 1, _ => 5 }
    }
    pub fn to_msg(&self, t: &str) -> Msg {
        Msg { id: self.id.into(), key: self.slug().into(), sev: self.sev(), tool: "data".into(), text: if self.key.is_empty() { self.text.clone() } else { format!("{}: {}", self.key, self.text) }, t: t.into(), loc: None, col: None, log_ref: None }
    }
}

impl std::fmt::Display for DatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.key.is_empty() { write!(f, "[{}] {}", self.id, self.text) } else { write!(f, "[{}] {}: {}", self.id, self.key, self.text) }
    }
}

fn e002(t: impl Into<String>) -> DatError { DatError::new("DAT-002", "", t) }
fn e003(k: impl Into<String>, t: impl Into<String>) -> DatError { DatError::new("DAT-003", k, t) }
fn e004(k: impl Into<String>, t: impl Into<String>) -> DatError { DatError::new("DAT-004", k, t) }
fn e006(k: impl Into<String>, t: impl Into<String>) -> DatError { DatError::new("DAT-006", k, t) }
fn e007() -> DatError { DatError::new("DAT-007", "", "the import was cancelled; nothing was installed") }
fn e008(k: impl Into<String>, t: impl Into<String>) -> DatError { DatError::new("DAT-008", k, t) }
fn e012(k: impl Into<String>) -> DatError { DatError::new("DAT-012", k, "this file is not on the allowlist of a data pack (only X-Ray data, the chip database and notices are allowed)") }
fn e013(k: impl Into<String>, t: impl Into<String>) -> DatError { DatError::new("DAT-013", k, t) }

// ----------------------------------------------------------------------------------------------------------------------------- paths

const RESERVED: [&str; 22] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];

/// Path containment (5.5 (2)): relative, `/` only, no empty, `.` or `..` component, no drive letter or `:` (alternate data stream), no trailing dot or
/// space, no control or wildcard character, no reserved Windows name. `Err` carries the reason in words.
pub fn check_rel_path(p: &str) -> Result<(), String> {
    if p.is_empty() { return Err("empty path".into()); }
    if p.len() > 240 { return Err("path longer than 240 characters".into()); }
    if p.contains('\\') { return Err("backslash: use / as the separator".into()); }
    if p.contains(':') { return Err("a drive letter or a stream suffix (:) is not allowed".into()); }
    if p.starts_with('/') { return Err("absolute path".into()); }
    for c in p.split('/') {
        if c.is_empty() { return Err("empty path component".into()); }
        if c == "." || c == ".." { return Err("`.` or `..` in the path".into()); }
        if c.ends_with('.') || c.ends_with(' ') { return Err("a component ends with a dot or a space".into()); }
        if c.chars().any(|ch| (ch as u32) < 0x20 || "<>\"|?*".contains(ch)) { return Err("a control or wildcard character".into()); }
        let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
        if RESERVED.contains(&stem.as_str()) { return Err(format!("reserved Windows name `{stem}`")); }
    }
    Ok(())
}

/// Part names come from the database (`xc7a200tfbg484-2L` has an upper-case L): letters, digits and `-`.
fn valid_part(s: &str) -> bool { !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }
fn valid_ident(s: &str, extra: &str) -> bool { !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || extra.contains(c)) }

// ----------------------------------------------------------------------------------------------------------------------------- manifest and index

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct FileEntry { #[serde(default)] pub path: String, #[serde(default)] pub bytes: u64, #[serde(default)] pub sha256: String }

/// `datapack.json` (format 1, spec 5.6.4).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Manifest {
    #[serde(default)] pub format: u32,
    #[serde(default)] pub kind: String,
    #[serde(default)] pub id: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub family: String,
    #[serde(default)] pub fabric: String,
    #[serde(default)] pub parts: Vec<String>,
    #[serde(default)] pub licence: String,
    #[serde(default)] pub files: Vec<FileEntry>,
}

impl Manifest {
    /// Parses and validates (DAT-013 for every problem; a path in `files` that fails containment is DAT-004).
    pub fn parse(text: &str) -> Result<Manifest, DatError> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| e13("datapack.json", format!("not valid JSON for a data pack: {e}")))?;
        if m.format == 0 { return Err(e13("format", "key `format` is missing")); }
        if m.format > 1 { return Err(e13("format", format!("format {} is newer than this program understands (1): update SIMILERA", m.format))); }
        if m.kind != "xray-fabric" { return Err(e13("kind", format!("unknown kind `{}` (version 1 knows `xray-fabric`)", m.kind))); }
        if !valid_ident(&m.id, "-._") { return Err(e13("id", "missing or not made of a-z, 0-9, - . _ (at most 64 characters)")); }
        if !valid_ident(&m.fabric, "") { return Err(e13("fabric", "missing or not made of a-z and 0-9")); }
        if m.parts.is_empty() || m.parts.iter().any(|p| !valid_part(p)) { return Err(e13("parts", "missing, empty, or a part name that is not made of letters, digits and -")); }
        if m.files.is_empty() { return Err(e13("files", "the file list is empty")); }
        let mut seen = BTreeSet::new();
        for f in &m.files {
            check_rel_path(&f.path).map_err(|r| e004(f.path.clone(), r))?;
            if !seen.insert(f.path.to_ascii_lowercase()) { return Err(e13(f.path.clone(), "listed twice")); }
            if f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) { return Err(e13(f.path.clone(), "`sha256` is not 64 hexadecimal digits")); }
        }
        Ok(m)
    }
}

fn e13(k: impl Into<String>, t: impl Into<String>) -> DatError { e013(k, t) }

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct IndexEntry {
    pub id: String,
    #[serde(default)] pub title: String,
    #[serde(default)] pub family: String,
    #[serde(default)] pub parts: Vec<String>,
    #[serde(default)] pub zip_bytes: serde_json::Value,
    #[serde(default)] pub zip_sha256: serde_json::Value,
    #[serde(default)] pub tree_sha256: serde_json::Value,
    #[serde(default)] pub licence: String,
    /// text shown to the user; the program never opens a URL taken from the index
    #[serde(default)] pub hint: String,
}

fn hash_of(v: &serde_json::Value) -> Option<String> {
    let s = v.as_str()?.trim().to_ascii_lowercase();
    if s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()) { Some(s) } else { None }
}

impl IndexEntry {
    /// The zip hash when recorded (the sentinel `to be recorded` gives `None`).
    pub fn zip_hash(&self) -> Option<String> { hash_of(&self.zip_sha256) }
    pub fn tree_hash(&self) -> Option<String> { hash_of(&self.tree_sha256) }
    pub fn zip_size(&self) -> Option<u64> { self.zip_bytes.as_u64() }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Index { #[serde(default)] pub format: u32, #[serde(default)] pub packs: Vec<IndexEntry> }

impl Index {
    pub fn parse(text: &str) -> Result<Index, DatError> {
        let i: Index = serde_json::from_str(text).map_err(|e| DatError::new("DAT-001", "datapacks.index.json", format!("malformed: {e}")))?;
        if i.format == 0 { return Err(DatError::new("DAT-001", "datapacks.index.json", "key `format` is missing")); }
        if i.format > 1 { return Err(DatError::new("DAT-001", "datapacks.index.json", format!("format {} is newer than this program understands (1): update SIMILERA", i.format))); }
        Ok(i)
    }
    pub fn builtin() -> Index { Index::parse(BUILTIN_INDEX).expect("the shipped datapacks.index.json parses (unit test builtin_index_parses)") }
    pub fn load(p: &Path) -> Result<Index, DatError> {
        let t = crate::fsx::read_to_string(p).map_err(|e| DatError::new("DAT-001", p.display().to_string(), format!("cannot read: {e}")))?;
        Index::parse(&t)
    }
    pub fn find(&self, id: &str) -> Option<&IndexEntry> { self.packs.iter().find(|p| p.id == id) }
}

// ----------------------------------------------------------------------------------------------------------------------------- sources

#[derive(Clone, Debug)]
enum Loc { File(PathBuf), Zip { method: u16, crc: u32, data_off: u64 } }

/// One file of a pack: its path inside the pack, its declared (uncompressed) size, its compressed size.
#[derive(Clone, Debug)]
pub struct Entry { pub path: String, pub size: u64, pub csize: u64, loc: Loc }

/// A folder or a `.zip` opened and listed (nothing is read yet except the zip's directory).
#[derive(Clone, Debug)]
pub struct Source { pub root: PathBuf, pub is_zip: bool, pub entries: Vec<Entry>, pub name: String }

fn u16le(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn u32le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

#[cfg(windows)]
fn is_reparse(md: &crate::fsx::Metadata) -> bool { use std::os::windows::fs::MetadataExt; md.file_attributes() & 0x400 != 0 }
#[cfg(not(windows))]
fn is_reparse(_md: &crate::fsx::Metadata) -> bool { false }
/// A link or junction (Windows reparse point): not followed by the pack reader or the project archive (archive.rs).
pub fn is_reparse_point(md: &crate::fsx::Metadata) -> bool { is_reparse(md) }

fn cancelled(c: Option<&AtomicBool>) -> bool { c.map_or(false, |f| f.load(Ordering::Relaxed)) }

impl Source {
    /// Opens a folder or a zip file and lists its files. Folder: a link or reparse point is DAT-004. Zip: the directory is read and every local header is
    /// compared with it (DAT-002); sizes and ratios are checked later by `inspect`.
    pub fn open(path: &Path) -> Result<Source, DatError> {
        let md = crate::fsx::symlink_metadata(path).map_err(|e| e008(path.display().to_string(), format!("cannot open: {e}")))?;
        if md.file_type().is_symlink() || is_reparse(&md) { return Err(e004(path.display().to_string(), "the pack itself is a link or reparse point")); }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
        if md.is_dir() {
            let mut entries = Vec::new();
            walk(path, "", &mut entries)?;
            Ok(Source { root: path.to_path_buf(), is_zip: false, entries, name })
        } else {
            let entries = parse_zip(path)?;
            Ok(Source { root: path.to_path_buf(), is_zip: true, entries, name })
        }
    }

    /// Streams the decoded bytes of one entry to `out`. At most `size` bytes are read (DAT-006 when there is more: the byte budget), fewer is DAT-002,
    /// a CRC that differs from the zip's is DAT-003.
    pub fn read(&self, e: &Entry, cancel: Option<&AtomicBool>, out: &mut dyn FnMut(&[u8]) -> Result<(), DatError>) -> Result<(), DatError> {
        let mut buf = vec![0u8; 64 << 10];
        let mut total = 0u64;
        match &e.loc {
            Loc::File(p) => {
                let mut f = File::open(p).map_err(|er| e008(e.path.clone(), format!("cannot read: {er}")))?;
                loop {
                    if cancelled(cancel) { return Err(e007()); }
                    let n = f.read(&mut buf).map_err(|er| e008(e.path.clone(), format!("read error: {er}")))?;
                    if n == 0 { break; }
                    total += n as u64;
                    if total > e.size { return Err(e006(e.path.clone(), "the file has more data than it had when the folder was listed")); }
                    out(&buf[..n])?;
                }
                if total != e.size { return Err(e003(e.path.clone(), "the file changed while it was read")); }
                Ok(())
            }
            Loc::Zip { method, crc, data_off } => {
                let mut f = File::open(&self.root).map_err(|er| e008(self.name.clone(), format!("cannot read the archive: {er}")))?;
                f.seek(SeekFrom::Start(*data_off)).map_err(|er| e002(format!("seek failed: {er}")))?;
                let src = f.take(e.csize);
                let mut reader: Box<dyn Read> = if *method == 0 { Box::new(src) } else { Box::new(flate2::read::DeflateDecoder::new(src)) };
                let mut c = flate2::Crc::new();
                loop {
                    if cancelled(cancel) { return Err(e007()); }
                    let n = reader.read(&mut buf).map_err(|er| e002(format!("{}: corrupt or truncated data ({er})", e.path)))?;
                    if n == 0 { break; }
                    total += n as u64;
                    if total > e.size { return Err(e006(e.path.clone(), "the entry holds more data than its header declares (stopped while reading)")); }
                    c.update(&buf[..n]);
                    out(&buf[..n])?;
                }
                if total < e.size { return Err(e002(format!("{}: truncated: {} of {} bytes", e.path, total, e.size))); }
                if c.sum() != *crc { return Err(e003(e.path.clone(), "the CRC-32 of the data differs from the archive's record")); }
                Ok(())
            }
        }
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<Entry>) -> Result<(), DatError> {
    let rd = crate::fsx::read_dir(dir).map_err(|e| e008(dir.display().to_string(), format!("cannot list: {e}")))?;
    for ent in rd {
        let ent = ent.map_err(|e| e008(dir.display().to_string(), format!("cannot list: {e}")))?;
        let name = ent.file_name();
        let Some(n) = name.to_str() else { return Err(e004(name.to_string_lossy().to_string(), "the name is not valid text")) };
        let rel = if prefix.is_empty() { n.to_string() } else { format!("{prefix}/{n}") };
        let md = crate::fsx::symlink_metadata(ent.path()).map_err(|e| e008(rel.clone(), format!("cannot stat: {e}")))?;
        if md.file_type().is_symlink() || is_reparse(&md) { return Err(e004(rel, "a symbolic link, junction or reparse point")); }
        if md.is_dir() { walk(&ent.path(), &rel, out)?; }
        else if md.is_file() {
            if out.len() >= MAX_ENTRIES { return Err(e006(rel, format!("more than {MAX_ENTRIES} files"))); }
            out.push(Entry { path: rel, size: md.len(), csize: md.len(), loc: Loc::File(ent.path()) });
        } else { return Err(e004(rel, "not a regular file")); }
    }
    Ok(())
}

fn parse_zip(path: &Path) -> Result<Vec<Entry>, DatError> {
    let mut f = File::open(path).map_err(|e| e008(path.display().to_string(), format!("cannot open: {e}")))?;
    let len = f.metadata().map_err(|e| e008(path.display().to_string(), format!("cannot stat: {e}")))?.len();
    if len < 22 { return Err(e002("not a zip file (too short)")); }
    let tail_len = len.min(65_557) as usize;
    f.seek(SeekFrom::Start(len - tail_len as u64)).map_err(|e| e002(format!("seek failed: {e}")))?;
    let mut tail = vec![0u8; tail_len];
    f.read_exact(&mut tail).map_err(|e| e002(format!("read failed: {e}")))?;
    let mut at = None;
    for i in (0..=tail_len - 22).rev() {
        if tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] && i + 22 + u16le(&tail, i + 20) as usize == tail_len { at = Some(i); break; }
    }
    let Some(i) = at else { return Err(e002("not a zip file (no end-of-directory record)")) };
    let eocd_abs = len - tail_len as u64 + i as u64;
    if eocd_abs >= 20 {
        f.seek(SeekFrom::Start(eocd_abs - 20)).map_err(|e| e002(format!("seek failed: {e}")))?;
        let mut sig = [0u8; 4];
        if f.read_exact(&mut sig).is_ok() && sig == [0x50, 0x4b, 0x06, 0x07] { return Err(e002("a Zip64 archive: not supported")); }
    }
    let (disk, cd_disk, n_disk, n_total) = (u16le(&tail, i + 4), u16le(&tail, i + 6), u16le(&tail, i + 8), u16le(&tail, i + 10));
    let (cd_size, cd_off) = (u32le(&tail, i + 12) as u64, u32le(&tail, i + 16) as u64);
    if disk != 0 || cd_disk != 0 || n_disk != n_total { return Err(e002("a multi-disk archive: not supported")); }
    if n_total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_off == 0xFFFF_FFFF { return Err(e002("a Zip64 archive: not supported")); }
    if n_total as usize > 2 * MAX_ENTRIES { return Err(e006("archive", format!("{n_total} entries (more than {})", 2 * MAX_ENTRIES))); }
    if cd_size > MAX_CD { return Err(e006("archive", "the directory of the archive is larger than 4 MiB")); }
    if cd_off + cd_size > eocd_abs { return Err(e002("the directory of the archive lies outside the file")); }
    f.seek(SeekFrom::Start(cd_off)).map_err(|e| e002(format!("seek failed: {e}")))?;
    let mut cd = vec![0u8; cd_size as usize];
    f.read_exact(&mut cd).map_err(|e| e002(format!("directory unreadable: {e}")))?;
    let mut out = Vec::new();
    let mut o = 0usize;
    for _ in 0..n_total {
        if o + 46 > cd.len() || cd[o..o + 4] != [0x50, 0x4b, 0x01, 0x02] { return Err(e002("a damaged entry in the directory of the archive")); }
        let made_by = u16le(&cd, o + 4);
        let flags = u16le(&cd, o + 8);
        let method = u16le(&cd, o + 10);
        let crc = u32le(&cd, o + 16);
        let (csize, usize_) = (u32le(&cd, o + 20) as u64, u32le(&cd, o + 24) as u64);
        let (nlen, elen, clen) = (u16le(&cd, o + 28) as usize, u16le(&cd, o + 30) as usize, u16le(&cd, o + 32) as usize);
        let ext_attr = u32le(&cd, o + 38);
        let local_off = u32le(&cd, o + 42) as u64;
        if o + 46 + nlen + elen + clen > cd.len() { return Err(e002("a damaged entry in the directory of the archive")); }
        let name_b = &cd[o + 46..o + 46 + nlen];
        o += 46 + nlen + elen + clen;
        let name = match std::str::from_utf8(name_b) { Ok(s) => s.to_string(), Err(_) => return Err(e004(String::from_utf8_lossy(name_b).to_string(), "the name is not valid text")) };
        if csize == 0xFFFF_FFFF || usize_ == 0xFFFF_FFFF || local_off == 0xFFFF_FFFF { return Err(e002(format!("{name}: a Zip64 entry: not supported"))); }
        if flags & 0x0001 != 0 || flags & 0x0040 != 0 || flags & 0x2000 != 0 { return Err(e002(format!("{name}: encrypted entries are not supported"))); }
        if method != 0 && method != 8 { return Err(e002(format!("{name}: compression method {method} is not supported (only stored and deflate)"))); }
        let is_dir = name.ends_with('/');
        // a symbolic link (Unix modes in the high half of the attributes) or a Windows reparse point is refused before anything is read
        if (made_by >> 8) == 3 && ((ext_attr >> 16) & 0o170000) == 0o120000 { return Err(e004(name, "a symbolic link in the archive")); }
        if ext_attr & 0x400 != 0 { return Err(e004(name, "a reparse point in the archive")); }
        if is_dir {
            check_rel_path(name.trim_end_matches('/')).map_err(|r| e004(name.clone(), r))?;
            if usize_ != 0 || csize != 0 { return Err(e002(format!("{name}: a directory entry with data"))); }
            continue;
        }
        // the local header must agree with the directory
        f.seek(SeekFrom::Start(local_off)).map_err(|e| e002(format!("seek failed: {e}")))?;
        let mut lh = [0u8; 30];
        f.read_exact(&mut lh).map_err(|_| e002(format!("{name}: the local header is missing or truncated")))?;
        if lh[0..4] != [0x50, 0x4b, 0x03, 0x04] { return Err(e002(format!("{name}: no local header at the recorded position"))); }
        let (lflags, lmethod) = (u16le(&lh, 6), u16le(&lh, 8));
        let (lcrc, lcsize, lusize) = (u32le(&lh, 14), u32le(&lh, 18) as u64, u32le(&lh, 22) as u64);
        let (lnlen, lelen) = (u16le(&lh, 26) as usize, u16le(&lh, 28) as usize);
        let mut lname = vec![0u8; lnlen];
        f.read_exact(&mut lname).map_err(|_| e002(format!("{name}: the local header is truncated")))?;
        if lname != name_b || lmethod != method || (lflags & 1) != (flags & 1) { return Err(e002(format!("{name}: the local header disagrees with the directory of the archive"))); }
        if lflags & 8 == 0 && (lcrc != crc || lcsize != csize || lusize != usize_) { return Err(e002(format!("{name}: the sizes or CRC of the local header disagree with the directory"))); }
        let data_off = local_off + 30 + lnlen as u64 + lelen as u64;
        if data_off + csize > cd_off { return Err(e002(format!("{name}: its data lies outside the area before the directory"))); }
        if method == 0 && csize != usize_ { return Err(e002(format!("{name}: a stored entry whose compressed and real sizes differ"))); }
        out.push(Entry { path: name, size: usize_, csize, loc: Loc::Zip { method, crc, data_off } });
    }
    Ok(out)
}

// ----------------------------------------------------------------------------------------------------------------------------- inspect

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict { Verified, Unverified }

/// Progress of a long operation, for the window and for the command line.
#[derive(Clone, Debug, Default)]
pub struct Progress { pub phase: &'static str, pub file: String, pub files_done: usize, pub files_total: usize, pub bytes_done: u64, pub bytes_total: u64 }

/// The result of the structural check and the hashing: what would be installed, and whether the index vouches for it.
#[derive(Clone, Debug)]
pub struct Plan {
    pub source: Source,
    pub manifest: Manifest,
    pub verdict: Verdict,
    /// SHA-256 of the `.zip` file, or the tree hash for a folder: the value the index is compared with
    pub archive_sha256: String,
    pub tree_sha256: String,
    pub total_bytes: u64,
    /// (path, bytes, sha256) of every file, `datapack.json` included, sorted by path
    pub files: Vec<(String, u64, String)>,
    pub known_id_other_hash: bool,
}

/// The allowlist of kind `xray-fabric` (5.5 (1)).
pub fn allowed(m: &Manifest, path: &str) -> bool {
    if matches!(path, "datapack.json" | "NOTICES.md" | "LICENSE.txt") { return true; }
    let c: Vec<&str> = path.split('/').collect();
    match c.as_slice() {
        ["prjxray-db", "artix7", dir, file] => {
            (*dir == m.fabric && matches!(*file, "tilegrid.json" | "tileconn.json" | "node_wires.json"))
                || (m.parts.iter().any(|p| p == dir) && matches!(*file, "package_pins.csv" | "part.json" | "part.yaml"))
        }
        ["chipdb", f] => *f == format!("chipdb-{}.bin", m.fabric),
        _ => false,
    }
}

/// SHA-256 of the sorted `<path>\t<sha256>\n` lines (the tree hash of 5.6.4).
pub fn tree_hash(files: &[(String, String)]) -> String {
    let mut v: Vec<&(String, String)> = files.iter().collect();
    v.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut s = Sha256::new();
    for (p, h) in v { s.update(format!("{p}\t{h}\n").as_bytes()); }
    crate::pack::hex(&s.finish())
}

fn file_sha256(path: &Path) -> Result<String, DatError> {
    crate::pack::sha256_file(path).map(|x| x.0).map_err(|e| e008(path.display().to_string(), format!("cannot read: {e}")))
}

/// The structural check of 5.5 and the hashing of every file. Nothing is written. `Err` is the first problem found (DAT-002, 003, 004, 006, 007, 012, 013).
pub fn inspect(path: &Path, index: &Index, cancel: Option<&AtomicBool>, progress: &dyn Fn(Progress)) -> Result<Plan, DatError> {
    let source = Source::open(path)?;
    // listing: counts, sizes, ratio, containment, duplicates
    if source.entries.len() > MAX_ENTRIES { return Err(e006("archive", format!("{} files (the cap is {MAX_ENTRIES})", source.entries.len()))); }
    let mut total = 0u64;
    let mut seen = BTreeSet::new();
    for e in &source.entries {
        check_rel_path(&e.path).map_err(|r| e004(e.path.clone(), r))?;
        if !seen.insert(e.path.to_ascii_lowercase()) { return Err(e004(e.path.clone(), "two entries with the same name (compared without case)")); }
        if e.size > MAX_ENTRY { return Err(e006(e.path.clone(), format!("{} bytes (the cap per file is {} MiB)", e.size, MAX_ENTRY >> 20))); }
        if source.is_zip {
            if e.size >= RATIO_FLOOR && e.csize == 0 { return Err(e002(format!("{}: data without compressed bytes", e.path))); }
            if e.size >= RATIO_FLOOR && e.csize > 0 && e.size / e.csize > MAX_RATIO { return Err(e006(e.path.clone(), format!("compression ratio over {MAX_RATIO} : 1 (a zip bomb guard)"))); }
        }
        total += e.size;
        if total > MAX_TOTAL { return Err(e006("archive", format!("the total is over {} MiB", MAX_TOTAL >> 20))); }
    }
    // manifest
    let Some(me) = source.entries.iter().find(|e| e.path == "datapack.json") else { return Err(e013("datapack.json", "the pack has no datapack.json at its root")) };
    if me.size > MAX_MANIFEST { return Err(e013("datapack.json", "larger than 1 MiB")); }
    let mut mt = Vec::new();
    source.read(me, cancel, &mut |b| { mt.extend_from_slice(b); Ok(()) })?;
    let manifest = Manifest::parse(&String::from_utf8(mt).map_err(|_| e013("datapack.json", "not valid UTF-8 text"))?)?;
    // allowlist, then the list of files against the entries
    for e in &source.entries { if !allowed(&manifest, &e.path) { return Err(e012(e.path.clone())); } }
    let by_path: BTreeMap<&str, &Entry> = source.entries.iter().map(|e| (e.path.as_str(), e)).collect();
    for f in &manifest.files {
        if f.path == "datapack.json" { return Err(e013("datapack.json", "must not list itself")); }
        let Some(e) = by_path.get(f.path.as_str()) else { return Err(e013(f.path.clone(), "listed in datapack.json but absent from the pack")) };
        if e.size != f.bytes { return Err(e003(f.path.clone(), format!("{} bytes in the pack, {} in datapack.json", e.size, f.bytes))); }
    }
    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    for e in &source.entries { if e.path != "datapack.json" && !listed.contains(e.path.as_str()) { return Err(e013(e.path.clone(), "in the pack but not listed in datapack.json")); } }
    // hash every file
    let total_files = source.entries.len();
    let bytes_total = total;
    let mut bytes_done = 0u64;
    let mut files = Vec::new();
    let mut ordered: Vec<&Entry> = source.entries.iter().collect();
    ordered.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    for (i, e) in ordered.iter().enumerate() {
        progress(Progress { phase: "checking", file: e.path.clone(), files_done: i, files_total: total_files, bytes_done, bytes_total });
        let mut h = Sha256::new();
        source.read(e, cancel, &mut |b| { h.update(b); Ok(()) })?;
        let sha = crate::pack::hex(&h.finish());
        if let Some(f) = manifest.files.iter().find(|f| f.path == e.path) {
            if !f.sha256.eq_ignore_ascii_case(&sha) { return Err(e003(e.path.clone(), "the SHA-256 of the file differs from datapack.json: the pack is damaged or has been changed")); }
        }
        bytes_done += e.size;
        files.push((e.path.clone(), e.size, sha));
    }
    progress(Progress { phase: "checked", file: String::new(), files_done: total_files, files_total: total_files, bytes_done, bytes_total });
    let tree = tree_hash(&files.iter().map(|f| (f.0.clone(), f.2.clone())).collect::<Vec<_>>());
    let archive = if source.is_zip { file_sha256(path)? } else { tree.clone() };
    let entry = index.find(&manifest.id);
    let want = entry.and_then(|ie| if source.is_zip { ie.zip_hash() } else { ie.tree_hash() });
    let verdict = if want.as_deref() == Some(archive.as_str()) { Verdict::Verified } else { Verdict::Unverified };
    let known_id_other_hash = entry.is_some() && verdict == Verdict::Unverified;
    Ok(Plan { source, manifest, verdict, archive_sha256: archive, tree_sha256: tree, total_bytes: total, files, known_id_other_hash })
}

// ----------------------------------------------------------------------------------------------------------------------------- the data folder

#[derive(Clone, Debug, Default)]
pub struct InstallOpts {
    pub cancel: Option<std::sync::Arc<AtomicBool>>,
    /// test hook: stop after this many files were written, leave the temporary folder as it is (what a killed process leaves)
    pub stop_after_files: Option<usize>,
}

/// The record of an installed pack: `<data>/installed/<id>.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Installed {
    pub format: u32,
    pub id: String,
    pub title: String,
    pub archive_sha256: String,
    pub tree_sha256: String,
    /// `verified` or `trusted-by-user`
    pub verdict: String,
    pub date: String,
    /// directories and files moved into the data folder, relative to it
    pub units: Vec<String>,
    pub files: Vec<FileEntry>,
}

fn tmp_root(data: &Path) -> PathBuf { data.join(".tmp") }
fn installed_dir(data: &Path) -> PathBuf { data.join("installed") }
fn record_path(data: &Path, id: &str) -> PathBuf { installed_dir(data).join(format!("{id}.json")) }

pub fn read_installed(data: &Path, id: &str) -> Option<Installed> {
    serde_json::from_str(&crate::fsx::read_to_string(record_path(data, id)).ok()?).ok()
}

pub fn installed_all(data: &Path) -> Vec<Installed> {
    let mut v = Vec::new();
    if let Ok(rd) = crate::fsx::read_dir(installed_dir(data)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x == "json") {
                if let Some(i) = crate::fsx::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Installed>(&t).ok()) { v.push(i); }
            }
        }
    }
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// Removes `<data>/.tmp` (what a failed, cancelled or killed import leaves). Called at program start. Only that folder is touched.
pub fn cleanup_tmp(data: &Path) -> bool { let t = tmp_root(data); t.fs_exists() && crate::fsx::remove_dir_all(&t).is_ok() }

fn unit_of(path: &str) -> Option<String> {
    let c: Vec<&str> = path.split('/').collect();
    match c.as_slice() {
        ["prjxray-db", "artix7", dir, _] => Some(format!("prjxray-db/artix7/{dir}")),
        ["chipdb", f] => Some(format!("chipdb/{f}")),
        _ => None,
    }
}

fn unique_tmp(data: &Path, id: &str) -> PathBuf {
    let n = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    tmp_root(data).join(format!("{id}-{n:x}-{}", crate::plat::pid()))
}

/// Atomic install (5.5 (5)): stage in `<data>/.tmp/<id>-<n>`, verify every file again while writing, rename the units into the data folder, write the record.
/// A failure or a cancel removes the staging folder and moves back what was moved; the test hook `stop_after_files` leaves it, like a killed process.
pub fn install(data: &Path, plan: &Plan, trusted_by_user: bool, opts: &InstallOpts, progress: &dyn Fn(Progress)) -> Result<Installed, DatError> {
    if plan.verdict == Verdict::Unverified && !trusted_by_user {
        return Err(DatError::new("DAT-009", plan.manifest.id.clone(), "the pack is not in the list of known packs: confirm that you trust it to install it"));
    }
    let id = &plan.manifest.id;
    if let Some(old) = read_installed(data, id) {
        if old.archive_sha256 == plan.archive_sha256 { return Err(DatError::new("DAT-010", id.clone(), "installed with the same content already; nothing to do")); }
        return Err(e008(id.clone(), "a pack with this id is installed with other content: remove it first (Settings > Device data > Remove)"));
    }
    let cancel = opts.cancel.as_deref();
    let stage = unique_tmp(data, id);
    let result = (|| -> Result<Installed, DatError> {
        crate::fsx::create_dir_all(&stage).map_err(|e| e008(stage.display().to_string(), format!("cannot create the staging folder: {e}")))?;
        let manifest_files: BTreeMap<&str, &FileEntry> = plan.manifest.files.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut ordered: Vec<&Entry> = plan.source.entries.iter().collect();
        ordered.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        let total_files = ordered.len();
        let mut bytes_done = 0u64;
        for (i, e) in ordered.iter().enumerate() {
            if cancelled(cancel) { return Err(e007()); }
            progress(Progress { phase: "installing", file: e.path.clone(), files_done: i, files_total: total_files, bytes_done, bytes_total: plan.total_bytes });
            let dst = stage.join(e.path.replace('/', "\\"));
            if let Some(p) = dst.parent() { crate::fsx::create_dir_all(p).map_err(|er| e008(e.path.clone(), format!("cannot create a folder: {er}")))?; }
            let mut f = File::create(&dst).map_err(|er| e008(e.path.clone(), format!("cannot write: {er}")))?;
            let mut h = Sha256::new();
            plan.source.read(e, cancel, &mut |b| { h.update(b); f.write_all(b).map_err(|er| e008(e.path.clone(), format!("write failed: {er}"))) })?;
            f.flush().map_err(|er| e008(e.path.clone(), format!("write failed: {er}")))?;
            drop(f);
            let sha = crate::pack::hex(&h.finish());
            let want = manifest_files.get(e.path.as_str()).map(|f| f.sha256.to_ascii_lowercase());
            let planned = plan.files.iter().find(|x| x.0 == e.path).map(|x| x.2.clone());
            if let Some(w) = want { if w != sha { return Err(e003(e.path.clone(), "the SHA-256 changed between the check and the installation")); } }
            else if planned.as_deref() != Some(sha.as_str()) { return Err(e003(e.path.clone(), "the file changed between the check and the installation")); }
            bytes_done += e.size;
            if opts.stop_after_files == Some(i + 1) { return Err(DatError::new("DAT-007", "killed", "test hook: stopped as a killed process would")); }
        }
        // units: where each directory or file goes
        let mut units: BTreeSet<String> = BTreeSet::new();
        for e in &ordered { if let Some(u) = unit_of(&e.path) { units.insert(u); } }
        for u in &units {
            if data.join(u.replace('/', "\\")).fs_exists() { return Err(e008(u.clone(), "already exists in the data folder with other content (default data or another pack): nothing was changed")); }
        }
        for dir in ["prjxray-db\\artix7", "chipdb", "installed"] { crate::fsx::create_dir_all(data.join(dir)).map_err(|er| e008(dir.to_string(), format!("cannot create: {er}")))?; }
        let mut moved: Vec<String> = Vec::new();
        for u in &units {
            let to = data.join(u.replace('/', "\\"));
            if let Err(er) = crate::fsx::rename(stage.join(u.replace('/', "\\")), &to) {
                for m in moved.iter().rev() { let _ = crate::fsx::rename(data.join(m.replace('/', "\\")), stage.join(m.replace('/', "\\"))); }
                return Err(e008(u.clone(), format!("cannot move into the data folder: {er}")));
            }
            moved.push(u.clone());
        }
        // notices and the manifest stay with the record
        let keep = installed_dir(data).join(id);
        let _ = crate::fsx::create_dir_all(&keep);
        for n in ["datapack.json", "NOTICES.md", "LICENSE.txt"] { let s = stage.join(n); if s.fs_is_file() { let _ = crate::fsx::copy(&s, keep.join(n)); } }
        let rec = Installed {
            format: 1, id: id.clone(), title: plan.manifest.title.clone(), archive_sha256: plan.archive_sha256.clone(), tree_sha256: plan.tree_sha256.clone(),
            verdict: if plan.verdict == Verdict::Verified { "verified".into() } else { "trusted-by-user".into() }, date: crate::timeutil::now().iso(),
            units: units.iter().cloned().collect(), files: plan.manifest.files.clone(),
        };
        let text = serde_json::to_string_pretty(&rec).map_err(|er| e008("record", format!("cannot encode: {er}")))?;
        let tmp_rec = installed_dir(data).join(format!("{id}.json.tmp"));
        let wrote = crate::fsx::write(&tmp_rec, text).and_then(|_| crate::fsx::rename(&tmp_rec, record_path(data, id)));
        if let Err(er) = wrote {
            for m in moved.iter().rev() { let _ = crate::fsx::rename(data.join(m.replace('/', "\\")), stage.join(m.replace('/', "\\"))); }
            let _ = crate::fsx::remove_file(&tmp_rec);
            return Err(e008("record", format!("cannot write the record of the installation: {er}")));
        }
        progress(Progress { phase: "installed", file: String::new(), files_done: total_files, files_total: total_files, bytes_done, bytes_total: plan.total_bytes });
        Ok(rec)
    })();
    match &result {
        Err(e) if e.id == "DAT-007" && e.key == "killed" => {} // leave the staging folder: this is what a killed process leaves
        _ => { let _ = crate::fsx::remove_dir_all(&stage); let t = tmp_root(data); if crate::fsx::read_dir(&t).map_or(false, |mut d| d.next().is_none()) { let _ = crate::fsx::remove_dir(&t); } }
    }
    result
}

/// Removes an installed pack: only the units its record lists (each checked again), then the record. Refused while a build runs (DAT-011).
pub fn remove(data: &Path, id: &str) -> Result<Installed, DatError> {
    if in_use(data) { return Err(DatError::new("DAT-011", id, "a build is running: wait for it to finish, then remove the pack")); }
    let Some(rec) = read_installed(data, id) else { return Err(e013(id, "no installed data pack with this id")) };
    for u in &rec.units {
        if check_rel_path(u).is_err() || !(u.starts_with("prjxray-db/artix7/") || u.starts_with("chipdb/")) { return Err(e004(u.clone(), "the record lists a path outside the data of a pack: nothing was removed")); }
    }
    for u in &rec.units {
        let p = data.join(u.replace('/', "\\"));
        let md = crate::fsx::symlink_metadata(&p);
        match md {
            Ok(m) if m.file_type().is_symlink() || is_reparse(&m) => return Err(e004(u.clone(), "is a link now: not followed, not removed")),
            Ok(m) if m.is_dir() => { crate::fsx::remove_dir_all(&p).map_err(|e| e008(u.clone(), format!("cannot remove: {e}")))?; }
            Ok(_) => { crate::fsx::remove_file(&p).map_err(|e| e008(u.clone(), format!("cannot remove: {e}")))?; }
            Err(_) => {}
        }
    }
    let _ = crate::fsx::remove_dir_all(installed_dir(data).join(id));
    crate::fsx::remove_file(record_path(data, id)).map_err(|e| e008(id, format!("cannot remove the record: {e}")))?;
    Ok(rec)
}

// ----------------------------------------------------------------------------------------------------------------------------- locks, part gate

fn lock_dir(data: &Path) -> PathBuf { data.join(".locks") }

/// Held by a build (the flow owner takes it around a run): while a lock exists, `remove` and an import of the same data are refused (DAT-011).
pub struct BuildGuard { path: PathBuf }

impl BuildGuard {
    pub fn acquire(data: &Path, label: &str) -> std::io::Result<BuildGuard> {
        crate::fsx::create_dir_all(lock_dir(data))?;
        let n = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = lock_dir(data).join(format!("{label}-{}-{n:x}.lock", crate::plat::pid()));
        crate::fsx::write(&path, crate::plat::pid().to_string())?;
        Ok(BuildGuard { path })
    }
}

impl Drop for BuildGuard { fn drop(&mut self) { let _ = crate::fsx::remove_file(&self.path); } }

/// A lock younger than 24 hours means a build is running (an older one is left over from a crash and is ignored).
pub fn in_use(data: &Path) -> bool {
    let Ok(rd) = crate::fsx::read_dir(lock_dir(data)) else { return false };
    rd.flatten().any(|e| {
        e.path().extension().map_or(false, |x| x == "lock")
            && e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(true, |age| age.as_secs() < 24 * 3600)
    })
}

/// The fabric whose directory and chip database a part uses: `xc7a35t` shares the `xc7a50t` fabric (spec 5.6.8, measured).
pub fn fabric_of(part: &str) -> String {
    let base = crate::hw::base_part(part);
    if base == "xc7a35t" { "xc7a50t".into() } else { base }
}

/// DAT-005: the part's X-Ray data (fabric directory, package directory) and chip database are installed. Called before any tool starts.
pub fn part_gate(tools: &crate::bundle::Tools, part: &str) -> Result<(), DatError> {
    if let Some(f) = crate::pack::installed(|r| r.chipdb_without_xray(part)).flatten() { return chipdb_gate(&f, part); }
    // the pack of such a family is there but was refused (a file with the wrong checksum, say): the flow gives the pack's own reason
    if crate::pack::builtin_of(part).map_or(false, |p| p.xray_db.is_none()) { return Ok(()); }
    part_gate_with(&tools.prjxray, &tools.chipdb(&fabric_of(part)), part)
}

/// DAT-005 for a family that needs no X-Ray data (its pack names none): only the chip database.
pub fn chipdb_gate(chipdb: &Path, part: &str) -> Result<(), DatError> {
    if chipdb.fs_is_file() { return Ok(()); }
    let what = crate::board::BoardPack::for_part(part).map_or(part.to_string(), |b| b.title);
    Err(DatError::new("DAT-005", part, format!("the tools for the {what} are not part of this installation (chip database {} not found); simulation works without them", chipdb.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())))
}

/// `part_gate` with the X-Ray folder and the chip database file given as the flow resolved them (the pack resolver of GS-13 may place the chip
/// database in the pack's own folder, so the flow checks the path it is going to use, not a bundle default).
pub fn part_gate_with(prjxray: &Path, chipdb: &Path, part: &str) -> Result<(), DatError> {
    let fabric = fabric_of(part);
    let mut missing = Vec::new();
    if !prjxray.join(&fabric).join("tilegrid.json").fs_is_file() { missing.push(format!("X-Ray data of the fabric {fabric}")); }
    let pkg = part.trim().to_ascii_lowercase();
    if !prjxray.join(&pkg).fs_is_dir() { missing.push(format!("X-Ray package data of {pkg}")); }
    if !chipdb.fs_is_file() { missing.push(format!("chip database {}", chipdb.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| format!("chipdb-{fabric}.bin")))); }
    if missing.is_empty() { Ok(()) } else { Err(DatError::new("DAT-005", part, format!("not installed: {}. Settings > Device data > Import (or similera-cli data import)", missing.join("; ")))) }
}

/// The data folder (`<bundle>/data`) of a resolved X-Ray folder `<bundle>/data/prjxray-db/<family>`, where the build lock lives.
pub fn data_dir_of_prjxray(prjxray: &Path) -> Option<PathBuf> { prjxray.ancestors().nth(2).map(|p| p.to_path_buf()).filter(|p| p.fs_is_dir()) }

// ----------------------------------------------------------------------------------------------------------------------------- list, verify

#[derive(Clone, Debug, PartialEq)]
pub enum Status { Default, InstalledVerified, InstalledTrusted, NotInstalled }

impl Status {
    pub fn label(&self) -> &'static str { match self { Status::Default => "Installed (default set)", Status::InstalledVerified => "Installed, verified", Status::InstalledTrusted => "Installed, unverified (trusted by you)", Status::NotInstalled => "Not installed" } }
    pub fn installed(&self) -> bool { *self != Status::NotInstalled }
}

#[derive(Clone, Debug)]
pub struct Row { pub id: String, pub title: String, pub status: Status, pub bytes: Option<u64>, pub hint: String, pub parts: Vec<String>, pub removable: bool }

pub const DEFAULT_ID: &str = "artix7-xc7a100t";

/// The default set, every pack of the index and every installed pack that the index does not know.
pub fn list(data: &Path, index: &Index) -> Vec<Row> {
    let mut rows = Vec::new();
    let have_default = data.join("prjxray-db").join("artix7").join("xc7a100t").join("tilegrid.json").fs_is_file() && data.join("chipdb").join("chipdb-xc7a100t.bin").fs_is_file();
    rows.push(Row { id: DEFAULT_ID.into(), title: "Artix-7 XC7A100T (default set: Nexys A7-100T)".into(), status: if have_default { Status::Default } else { Status::NotInstalled }, bytes: None, hint: "Part of the program's data folder".into(), parts: vec!["xc7a100tcsg324-1".into()], removable: false });
    let inst = installed_all(data);
    let mut seen = BTreeSet::new();
    for p in &index.packs {
        let rec = inst.iter().find(|i| i.id == p.id);
        seen.insert(p.id.clone());
        rows.push(Row {
            id: p.id.clone(), title: p.title.clone(),
            status: match rec { None => Status::NotInstalled, Some(r) if r.verdict == "verified" => Status::InstalledVerified, Some(_) => Status::InstalledTrusted },
            bytes: rec.map(|r| r.files.iter().map(|f| f.bytes).sum()).or_else(|| p.zip_size()), hint: p.hint.clone(), parts: p.parts.clone(), removable: rec.is_some(),
        });
    }
    for r in inst.iter().filter(|r| !seen.contains(&r.id)) {
        rows.push(Row { id: r.id.clone(), title: r.title.clone(), status: if r.verdict == "verified" { Status::InstalledVerified } else { Status::InstalledTrusted }, bytes: Some(r.files.iter().map(|f| f.bytes).sum()), hint: "Imported pack (not in the list of known packs)".into(), parts: vec![], removable: true });
    }
    rows
}

#[derive(Clone, Debug)]
pub struct VerifyRow { pub id: String, pub ok: bool, pub detail: String }

/// Re-hashes everything installed and the chip database of the default set (the X-Ray files of the default set have no recorded hashes: their count and
/// size are reported, not checked).
pub fn verify(data: &Path) -> Vec<VerifyRow> {
    let mut out = Vec::new();
    for rec in installed_all(data) {
        let mut bad = Vec::new();
        for f in &rec.files {
            let p = if unit_of(&f.path).is_some() { data.join(f.path.replace('/', "\\")) } else { installed_dir(data).join(&rec.id).join(&f.path) };
            match file_sha256(&p) { Ok(h) if h.eq_ignore_ascii_case(&f.sha256) => {}, Ok(_) => bad.push(format!("{}: SHA-256 differs", f.path)), Err(_) => bad.push(format!("{}: missing", f.path)) }
        }
        out.push(VerifyRow { id: rec.id.clone(), ok: bad.is_empty(), detail: if bad.is_empty() { format!("{} files match their recorded hashes", rec.files.len()) } else { bad.join("; ") } });
    }
    if let Ok(dp) = crate::pack::DevicePack::parse(crate::pack::ARTIX7_PACK_JSON) {
        for c in dp.chipdbs.iter().filter(|c| c.id == "chipdb-xc7a100t") {
            let p = data.join("chipdb").join(Path::new(&c.file).file_name().unwrap_or_default());
            match file_sha256(&p) {
                Ok(h) if h.eq_ignore_ascii_case(&c.sha256) => out.push(VerifyRow { id: DEFAULT_ID.into(), ok: true, detail: format!("{} matches the recorded SHA-256", c.file) }),
                Ok(_) => out.push(VerifyRow { id: DEFAULT_ID.into(), ok: false, detail: format!("{}: SHA-256 differs from the recorded value", c.file) }),
                Err(_) => out.push(VerifyRow { id: DEFAULT_ID.into(), ok: false, detail: format!("{}: missing", c.file) }),
            }
        }
    }
    let xr = data.join("prjxray-db").join("artix7");
    if xr.fs_is_dir() {
        let (mut n, mut b) = (0usize, 0u64);
        fn count(d: &Path, n: &mut usize, b: &mut u64) { if let Ok(rd) = crate::fsx::read_dir(d) { for e in rd.flatten() { if let Ok(m) = e.metadata() { if m.is_dir() { count(&e.path(), n, b); } else { *n += 1; *b += m.len(); } } } } }
        count(&xr, &mut n, &mut b);
        out.push(VerifyRow { id: "xray-default".into(), ok: true, detail: format!("{n} files, {} bytes in prjxray-db/artix7 (no recorded hashes for the default X-Ray files: counted, not checked)", b) });
    }
    out
}

/// Packs found in `<data>/packs-import` (a `.zip` or a folder holding `datapack.json`), for the "Found in packs-import" list.
pub fn scan_import_dir(data: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = crate::fsx::read_dir(data.join("packs-import")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("zip")) || p.join("datapack.json").fs_is_file() { v.push(p); }
        }
    }
    v.sort();
    v
}

// ----------------------------------------------------------------------------------------------------------------------------- trust log

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrustRec { pub ts: String, pub id: String, pub sha256: String, pub bytes: u64, pub verdict: String, pub source: String }

/// A pre-release (a version with `-`, e.g. 2.0.0-alpha.1) keeps its settings, templates and caches apart from the released program, so that both
/// can be used on one PC (docs/release/2.0.0-alpha-phases.md, phase 0).
pub const PRERELEASE: bool = has_dash(env!("CARGO_PKG_VERSION"));

const fn has_dash(v: &str) -> bool {
    let b = v.as_bytes(); let mut i = 0;
    while i < b.len() { if b[i] == b'-' { return true; } i += 1; }
    false
}

/// The name of a per-user folder: `base` for a release, `base-alpha` for a pre-release.
fn user_folder(base: &str, prerelease: bool) -> String { if prerelease { format!("{base}-alpha") } else { base.to_string() } }

/// The per-user cache folder (compiled simulator parts): `%LOCALAPPDATA%\SIMILERA`, for a pre-release `SIMILERA-alpha`; else under the temp folder.
pub fn cache_dir() -> PathBuf {
    std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| crate::fsx::temp_dir()).join(user_folder("SIMILERA", PRERELEASE))
}

/// The settings folder (the same one the GUI uses: `SIMILERA_CONFIG_DIR`, else `%APPDATA%\similera`, for a pre-release `similera-alpha`; DEC-96).
pub fn settings_dir() -> PathBuf {
    // SIMILERA Web: no environment in a browser; the settings live in the virtual file system's persistent home folder (fsx::mem::SETTINGS)
    if cfg!(target_arch = "wasm32") { return PathBuf::from(crate::fsx::mem::SETTINGS); }
    if let Ok(d) = std::env::var("SIMILERA_CONFIG_DIR") { if !d.is_empty() { return PathBuf::from(d); } }
    match std::env::var("APPDATA") { Ok(a) => PathBuf::from(a).join(user_folder("similera", PRERELEASE)), Err(_) => crate::fsx::temp_dir().join(user_folder("similera-settings", PRERELEASE)) }
}

/// One-time migration (DEC-96): copy the files of the old settings folder `<new>\gui-polish` into `<new>`, never
/// overwriting a file that exists; the old folder is left in place and a marker file stops a second run.
/// Returns the number of files copied (0 when nothing to do or already migrated).
pub fn migrate_legacy_settings(new_dir: &Path) -> usize {
    let old = new_dir.join("gui-polish");
    let marker = new_dir.join(".migrated-from-gui-polish");
    if !old.fs_is_dir() || marker.fs_exists() { return 0; }
    if crate::fsx::create_dir_all(new_dir).is_err() { return 0; }
    fn copy_tree(from: &Path, to: &Path, n: &mut usize) {
        let Ok(rd) = crate::fsx::read_dir(from) else { return };
        for e in rd.flatten() {
            let p = e.path(); let t = to.join(e.file_name());
            if p.fs_is_dir() { let _ = crate::fsx::create_dir_all(&t); copy_tree(&p, &t, n); }
            else if !t.fs_exists() && crate::fsx::copy(&p, &t).is_ok() { *n += 1; }
        }
    }
    let mut n = 0; copy_tree(&old, new_dir, &mut n);
    let _ = crate::fsx::write(&marker, format!("copied {} file(s) from gui-polish\n", n));
    n
}

#[cfg(test)]
mod migrate_tests {
    use super::*;
    #[test]
    fn legacy_settings_are_copied_once_without_overwriting() {
        let d = crate::fsx::temp_dir().join(format!("similera-mig-{}", crate::plat::pid()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(d.join("gui-polish").join("sub")).unwrap();
        crate::fsx::write(d.join("gui-polish").join("gui.cfg"), "dark=0\n").unwrap();
        crate::fsx::write(d.join("gui-polish").join("sub").join("a.txt"), "a").unwrap();
        crate::fsx::write(d.join("keep.txt"), "new").unwrap();
        crate::fsx::write(d.join("gui-polish").join("keep.txt"), "old").unwrap();
        assert_eq!(migrate_legacy_settings(&d), 2);
        assert_eq!(crate::fsx::read_to_string(d.join("gui.cfg")).unwrap(), "dark=0\n");
        assert_eq!(crate::fsx::read_to_string(d.join("keep.txt")).unwrap(), "new");
        assert!(d.join("gui-polish").join("gui.cfg").fs_exists());
        crate::fsx::write(d.join("gui-polish").join("late.txt"), "x").unwrap();
        assert_eq!(migrate_legacy_settings(&d), 0);
        assert!(!d.join("late.txt").fs_exists());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
#[cfg(test)]
mod folder_tests {
    use super::*;
    #[test]
    fn a_prerelease_has_its_own_folders() {
        assert!(has_dash("2.0.0-alpha.1") && !has_dash("1.0.4"));
        assert_eq!((user_folder("similera", false).as_str(), user_folder("similera", true).as_str()), ("similera", "similera-alpha"));
        let tail = |p: PathBuf| p.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(tail(cache_dir()), user_folder("SIMILERA", env!("CARGO_PKG_VERSION").contains('-')));
    }
}
fn trust_path(dir: &Path) -> PathBuf { dir.join("datapack-trust.jsonl") }

/// Appends one decision (a record, not remembered trust: every import of an unverified pack asks again).
pub fn trust_append(dir: &Path, rec: &TrustRec) -> std::io::Result<()> {
    crate::fsx::create_dir_all(dir)?;
    let mut f = crate::fsx::OpenOptions::new().create(true).append(true).open(trust_path(dir))?;
    writeln!(f, "{}", serde_json::to_string(rec).unwrap_or_default())
}

pub fn trust_read(dir: &Path) -> Vec<TrustRec> {
    crate::fsx::read_to_string(trust_path(dir)).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

pub fn trust_clear(dir: &Path) -> std::io::Result<()> { match crate::fsx::remove_file(trust_path(dir)) { Ok(()) => Ok(()), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), Err(e) => Err(e) } }

/// A record for the log from a plan and a decision (`source` is the file or folder name only: no full path, no user name).
pub fn trust_rec(plan: &Plan, verdict: &str) -> TrustRec {
    TrustRec { ts: crate::timeutil::now().iso(), id: plan.manifest.id.clone(), sha256: plan.archive_sha256.clone(), bytes: plan.total_bytes, verdict: verdict.into(), source: plan.source.name.clone() }
}

// ----------------------------------------------------------------------------------------------------------------------------- building packs (instructor recipe, and the tests)

/// Building packs: used by `similera-cli data build` (the instructor recipe, packs/BUILDING-DATA.md) and by the tests.
pub mod build {
    use super::*;

    /// One entry of a zip to write. The fields after `data` let the tests build archives that the reader must refuse.
    #[derive(Clone, Debug)]
    pub struct ZipEntry { pub name: String, pub data: Vec<u8>, pub method: u16, pub flags: u16, pub made_by: u16, pub ext_attr: u32, pub declared_size: Option<u32>, pub crc_override: Option<u32> }

    impl ZipEntry {
        pub fn stored(name: &str, data: &[u8]) -> ZipEntry { ZipEntry { name: name.into(), data: data.to_vec(), method: 0, flags: 0, made_by: 20, ext_attr: 0, declared_size: None, crc_override: None } }
        pub fn deflated(name: &str, data: &[u8]) -> ZipEntry { ZipEntry { method: 8, ..ZipEntry::stored(name, data) } }
    }

    fn crc32(b: &[u8]) -> u32 { let mut c = flate2::Crc::new(); c.update(b); c.sum() }

    /// Writes a zip (no Zip64, one disk). `comment` goes into the end record (a place the hashes of the files do not cover).
    pub fn zip_bytes(entries: &[ZipEntry], comment: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut cd: Vec<u8> = Vec::new();
        for e in entries {
            let crc = e.crc_override.unwrap_or_else(|| crc32(&e.data));
            let body: Vec<u8> = if e.method == 8 {
                let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                let _ = enc.write_all(&e.data);
                enc.finish().unwrap_or_default()
            } else { e.data.clone() };
            let usize_ = e.declared_size.unwrap_or(e.data.len() as u32);
            let off = out.len() as u32;
            let nb = e.name.as_bytes();
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&e.flags.to_le_bytes());
            out.extend_from_slice(&e.method.to_le_bytes());
            out.extend_from_slice(&[0, 0, 0x21, 0]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&usize_.to_le_bytes());
            out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(nb);
            out.extend_from_slice(&body);
            cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            cd.extend_from_slice(&e.made_by.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&e.flags.to_le_bytes());
            cd.extend_from_slice(&e.method.to_le_bytes());
            cd.extend_from_slice(&[0, 0, 0x21, 0]);
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
            cd.extend_from_slice(&usize_.to_le_bytes());
            cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&e.ext_attr.to_le_bytes());
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(nb);
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    /// The files of a pack: `datapack.json` (with the right hashes) followed by `files`.
    pub fn pack_files(id: &str, title: &str, fabric: &str, parts: &[&str], files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
        let list: Vec<FileEntry> = files.iter().map(|(p, d)| FileEntry { path: p.clone(), bytes: d.len() as u64, sha256: sha256_hex(d) }).collect();
        let m = Manifest { format: 1, kind: "xray-fabric".into(), id: id.into(), title: title.into(), family: "artix7".into(), fabric: fabric.into(), parts: parts.iter().map(|s| s.to_string()).collect(), licence: "test data".into(), files: list };
        let mut v = vec![("datapack.json".to_string(), serde_json::to_vec_pretty(&m).unwrap_or_default())];
        v.extend(files.iter().cloned());
        v
    }

    /// The tree hash of a list of files (as `inspect` computes it).
    pub fn tree_of(files: &[(String, Vec<u8>)]) -> String { tree_hash(&files.iter().map(|(p, d)| (p.clone(), sha256_hex(d))).collect::<Vec<_>>()) }

    pub fn write_folder(dir: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
        for (p, d) in files {
            let f = dir.join(p.replace('/', "\\"));
            if let Some(par) = f.parent() { crate::fsx::create_dir_all(par)?; }
            crate::fsx::write(f, d)?;
        }
        Ok(())
    }

    pub fn zip_of(files: &[(String, Vec<u8>)], deflate: bool, comment: &[u8]) -> Vec<u8> {
        let es: Vec<ZipEntry> = files.iter().map(|(p, d)| if deflate { ZipEntry::deflated(p, d) } else { ZipEntry::stored(p, d) }).collect();
        zip_bytes(&es, comment)
    }

    /// Reads the X-Ray data of one fabric from a database folder (`<db>` is `prjxray-db/artix7`) and a chip database into the files of a pack.
    pub fn files_from_database(db: &Path, fabric: &str, parts: &[String], chipdb: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut v = Vec::new();
        for f in ["tilegrid.json", "tileconn.json", "node_wires.json"] {
            let p = db.join(fabric).join(f);
            v.push((format!("prjxray-db/artix7/{fabric}/{f}"), crate::fsx::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
        }
        for part in parts {
            for f in ["package_pins.csv", "part.json", "part.yaml"] {
                let p = db.join(part).join(f);
                if let Ok(d) = crate::fsx::read(&p) { v.push((format!("prjxray-db/artix7/{part}/{f}"), d)); }
                else if f != "part.yaml" { return Err(format!("{}: missing", p.display())); }
            }
        }
        v.push((format!("chipdb/chipdb-{fabric}.bin"), crate::fsx::read(chipdb).map_err(|e| format!("{}: {e}", chipdb.display()))?));
        Ok(v)
    }
}

// ----------------------------------------------------------------------------------------------------------------------------- command line

fn opt(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned() }

fn say(e: &DatError) { eprintln!("{}: [{}] {}", e.sev().label(), e.id, if e.key.is_empty() { e.text.clone() } else { format!("{}: {}", e.key, e.text) }); }

fn human(b: u64) -> String { if b >= 1 << 20 { format!("{:.1} MiB", b as f64 / (1u64 << 20) as f64) } else if b >= 1 << 10 { format!("{:.1} KiB", b as f64 / 1024.0) } else { format!("{b} B") } }

pub const USAGE: &str = "usage:\n  similera-cli data list [--bundle <dir> | --data-dir <dir>] [--index <file>]\n  similera-cli data import <file.zip|folder> [--trust <first 12 or more hex digits of its SHA-256>] [--bundle <dir> | --data-dir <dir>] [--index <file>]\n  similera-cli data remove <id> [--bundle <dir> | --data-dir <dir>]\n  similera-cli data verify [--bundle <dir> | --data-dir <dir>]\n  similera-cli data build --db <prjxray-db/artix7 folder> --fabric <name> --parts <csv of part names> --chipdb <file.bin> --id <id> --title <text> --out <file.zip> [--no-compress]\nexit: 0 ok, 1 failed or cancelled, 2 usage, 3 no data folder, 5 refused by a check or by the missing confirmation (DAT-009)";

/// `similera-cli data ...` (spec 5.6.9).
pub fn cli(args: &[String]) -> i32 {
    let Some(sub) = args.first().map(|s| s.as_str()) else { eprintln!("{USAGE}"); return 2 };
    let rest = &args[1..];
    if sub == "build" { return cli_build(rest); }
    let data: PathBuf = match (opt(rest, "--data-dir"), opt(rest, "--bundle")) {
        (Some(d), _) => PathBuf::from(d),
        (None, b) => match crate::bundle::find(b.as_deref().map(Path::new)) { Some(b) => b.join("data"), None => { eprintln!("no data folder: pass --bundle <dir> or --data-dir <dir>, or set SIMILERA_BUNDLE"); return 3 } },
    };
    let (index, index_err) = match opt(rest, "--index") { Some(p) => match Index::load(Path::new(&p)) { Ok(i) => (i, None), Err(e) => (Index::default(), Some(e)) }, None => (Index::builtin(), None) };
    if let Some(e) = &index_err { say(e); }
    let cfg = settings_dir_for(rest);
    match sub {
        "list" => {
            println!("{:<18} {:<40} {:<38} {}", "id", "title", "status", "size");
            for r in list(&data, &index) {
                let t: String = r.title.chars().take(40).collect();
                println!("{:<18} {:<40} {:<38} {}", r.id, t, r.status.label(), r.bytes.map_or("-".to_string(), human));
            }
            if index_err.is_some() { 1 } else { 0 }
        }
        "import" => {
            let Some(src) = rest.first().filter(|a| !a.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
            cleanup_tmp(&data);
            let plan = match inspect(Path::new(src), &index, None, &|_| {}) { Ok(p) => p, Err(e) => { say(&e); return e.exit_code() } };
            println!("pack {} ({}): {} files, {}; SHA-256 {}", plan.manifest.id, plan.manifest.title, plan.files.len(), human(plan.total_bytes), plan.archive_sha256);
            let mut trusted = false;
            if plan.verdict == Verdict::Unverified {
                let ok = opt(rest, "--trust").map_or(false, |t| t.len() >= 12 && t.chars().all(|c| c.is_ascii_hexdigit()) && plan.archive_sha256.starts_with(&t.to_ascii_lowercase()));
                if !ok {
                    let e = DatError::new("DAT-009", plan.manifest.id.clone(), format!("this pack is not in the list of known packs: unverified third-party data. To install it, run again with --trust {}", &plan.archive_sha256[..12]));
                    say(&e); return 5;
                }
                trusted = true;
            }
            match install(&data, &plan, trusted, &InstallOpts::default(), &|_| {}) {
                Ok(rec) => {
                    let _ = trust_append(&cfg, &trust_rec(&plan, if trusted { "trusted-by-user" } else { "verified" }));
                    println!("installed {} ({})", rec.id, rec.verdict);
                    0
                }
                Err(e) => { say(&e); e.exit_code() }
            }
        }
        "remove" => {
            let Some(id) = rest.first().filter(|a| !a.starts_with("--")) else { eprintln!("{USAGE}"); return 2 };
            match remove(&data, id) { Ok(r) => { println!("removed {}", r.id); 0 } Err(e) => { say(&e); if e.id == "DAT-013" { 1 } else { e.exit_code() } } }
        }
        "verify" => {
            let mut bad = 0;
            for r in verify(&data) { println!("{} {:<18} {}", if r.ok { "ok  " } else { "FAIL" }, r.id, r.detail); if !r.ok { bad += 1; } }
            if bad == 0 { 0 } else { 1 }
        }
        _ => { eprintln!("unknown data command `{sub}`\n{USAGE}"); 2 }
    }
}

fn settings_dir_for(args: &[String]) -> PathBuf { opt(args, "--config-dir").map(PathBuf::from).unwrap_or_else(settings_dir) }

fn cli_build(a: &[String]) -> i32 {
    let (Some(db), Some(fabric), Some(parts), Some(chipdb), Some(id), Some(out)) = (opt(a, "--db"), opt(a, "--fabric"), opt(a, "--parts"), opt(a, "--chipdb"), opt(a, "--id"), opt(a, "--out")) else { eprintln!("{USAGE}"); return 2 };
    let title = opt(a, "--title").unwrap_or_else(|| id.clone());
    let parts: Vec<String> = parts.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let files = match build::files_from_database(Path::new(&db), &fabric, &parts, Path::new(&chipdb)) { Ok(f) => f, Err(e) => { eprintln!("{e}"); return 1 } };
    let part_refs: Vec<&str> = parts.iter().map(|s| s.as_str()).collect();
    let all = build::pack_files(&id, &title, &fabric, &part_refs, &files);
    let zip = build::zip_of(&all, !a.iter().any(|x| x == "--no-compress"), b"");
    if let Err(e) = crate::fsx::write(&out, &zip) { eprintln!("cannot write {out}: {e}"); return 1 }
    println!("wrote {out}: {} files, {} bytes", all.len(), zip.len());
    println!("zip_sha256  {}", sha256_hex(&zip));
    println!("tree_sha256 {}", build::tree_of(&all));
    println!("(add both to datapacks.index.json to make the pack verified; check the pack with: similera-cli data import {out} --data-dir <scratch folder>)");
    0
}

// ----------------------------------------------------------------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use super::build::*;

    fn tmp(name: &str) -> PathBuf {
        let n = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap().as_nanos();
        let d = crate::fsx::temp_dir().join(format!("similera-dp-{name}-{n:x}-{}", crate::plat::pid()));
        crate::fsx::create_dir_all(&d).unwrap();
        d
    }

    fn test_files() -> Vec<(String, Vec<u8>)> {
        let big: Vec<u8> = (0..200_000u32).flat_map(|i| (i.wrapping_mul(2654435761)).to_le_bytes()).collect();
        pack_files("artix7-xc7a200t", "Test 200T pack", "xc7a200t", &["xc7a200tfbg484-1"], &[
            ("prjxray-db/artix7/xc7a200t/tilegrid.json".into(), b"{\"tiles\":1}".to_vec()),
            ("prjxray-db/artix7/xc7a200t/tileconn.json".into(), b"[]".to_vec()),
            ("prjxray-db/artix7/xc7a200t/node_wires.json".into(), b"{}".to_vec()),
            ("prjxray-db/artix7/xc7a200tfbg484-1/package_pins.csv".into(), b"pin,site\nA1,IOB\n".to_vec()),
            ("prjxray-db/artix7/xc7a200tfbg484-1/part.json".into(), b"{\"idcode\":\"0x3636093\"}".to_vec()),
            ("chipdb/chipdb-xc7a200t.bin".into(), big),
            ("NOTICES.md".into(), b"test notice".to_vec()),
        ])
    }

    fn index_for(files: &[(String, Vec<u8>)], zip: &[u8]) -> Index {
        Index { format: 1, packs: vec![IndexEntry { id: "artix7-xc7a200t".into(), title: "t".into(), zip_sha256: serde_json::json!(sha256_hex(zip)), tree_sha256: serde_json::json!(tree_of(files)), ..Default::default() }] }
    }

    fn put_zip(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf { let p = dir.join(name); crate::fsx::write(&p, bytes).unwrap(); p }

    #[test]
    fn builtin_index_parses() {
        let i = Index::builtin();
        assert_eq!(i.format, 1);
        assert!(i.find("artix7-xc7a200t").is_some() && i.find("artix7-xc7a50t").is_some());
        // OQ-42: the hashes and sizes of the packs the author built are recorded (the placeholder 'to be recorded' text is gone)
        assert!(i.packs.iter().all(|p| p.zip_hash().is_some() && p.tree_hash().is_some() && p.zip_size().map_or(false, |n| n > 1_000_000)), "{:?}", i.packs.iter().map(|p| (&p.id, p.zip_hash(), p.zip_size())).collect::<Vec<_>>());
        assert!(!BUILTIN_INDEX.contains("to be recorded"));
        assert!(!BUILTIN_INDEX.contains("http"), "the index has no URL field in version 1");
    }

    #[test]
    fn index_newer_or_malformed_is_dat001() {
        assert_eq!(Index::parse("{\"format\":2,\"packs\":[]}").unwrap_err().id, "DAT-001");
        assert_eq!(Index::parse("not json").unwrap_err().id, "DAT-001");
        assert_eq!(Index::parse("{\"packs\":[]}").unwrap_err().id, "DAT-001");
        assert_eq!(Index::load(Path::new("Z:\\no\\such\\index.json")).unwrap_err().id, "DAT-001");
    }

    #[test]
    fn dat_rows_are_complete() {
        assert_eq!(DAT_ROWS.len(), 13);
        for (i, r) in DAT_ROWS.iter().enumerate() { assert_eq!(r.0, format!("DAT-{:03}", i + 1)); }
        assert_eq!(DatError::new("DAT-009", "", "x").sev(), Sev::Warning);
        assert_eq!(DatError::new("DAT-007", "", "x").sev(), Sev::Info);
        assert_eq!(DatError::new("DAT-010", "", "x").exit_code(), 0);
        assert_eq!(DatError::new("DAT-009", "", "x").exit_code(), 5);
        assert_eq!(DatError::new("DAT-008", "", "x").exit_code(), 1);
    }

    #[test]
    fn path_rules() {
        for ok in ["datapack.json", "prjxray-db/artix7/xc7a200t/tilegrid.json", "chipdb/chipdb-xc7a200t.bin"] { assert!(check_rel_path(ok).is_ok(), "{ok}"); }
        for bad in ["", "/abs/file", "C:/x", "a/../b", "../x", "a//b", "./a", "a/./b", "a\\b", "a:b", "x.txt:stream", "con", "CON.txt", "a/nul.json", "LPT1", "dir./f", "dir /f", "a/b?", "a/<b>"] { assert!(check_rel_path(bad).is_err(), "{bad:?} must be refused"); }
        assert!(check_rel_path(&"a/".repeat(130)).is_err());
    }

    #[test]
    fn manifest_validation() {
        let good = String::from_utf8(test_files()[0].1.clone()).unwrap();
        assert!(Manifest::parse(&good).is_ok());
        let m = |f: &dyn Fn(&mut serde_json::Value)| { let mut v: serde_json::Value = serde_json::from_str(&good).unwrap(); f(&mut v); Manifest::parse(&v.to_string()) };
        assert_eq!(m(&|v| v["format"] = 2.into()).unwrap_err().id, "DAT-013");
        assert_eq!(m(&|v| { v.as_object_mut().unwrap().remove("format"); }).unwrap_err().id, "DAT-013");
        assert_eq!(m(&|v| v["kind"] = "exe".into()).unwrap_err().id, "DAT-013");
        assert_eq!(m(&|v| v["id"] = "Bad Id".into()).unwrap_err().id, "DAT-013");
        assert_eq!(m(&|v| v["files"][0]["sha256"] = "12".into()).unwrap_err().id, "DAT-013");
        assert_eq!(m(&|v| v["files"][0]["path"] = "../x".into()).unwrap_err().id, "DAT-004");
        assert_eq!(Manifest::parse("{").unwrap_err().id, "DAT-013");
    }

    #[test]
    fn part_names_may_have_an_upper_case_l() {
        // real names from the X-Ray database: xc7a200tfbg484-2L
        let f = pack_files("x", "t", "xc7a200t", &["xc7a200tfbg484-2L"], &[("chipdb/chipdb-xc7a200t.bin".into(), b"x".to_vec())]);
        let m = Manifest::parse(&String::from_utf8(f[0].1.clone()).unwrap()).unwrap();
        assert!(allowed(&m, "prjxray-db/artix7/xc7a200tfbg484-2L/part.json"));
        assert!(!allowed(&m, "prjxray-db/artix7/xc7a200tfbg484-2l/part.json"), "the directory name is compared exactly");
    }

    #[test]
    fn allowlist_is_closed() {
        let m = Manifest::parse(&String::from_utf8(test_files()[0].1.clone()).unwrap()).unwrap();
        for ok in ["datapack.json", "NOTICES.md", "LICENSE.txt", "prjxray-db/artix7/xc7a200t/tilegrid.json", "prjxray-db/artix7/xc7a200tfbg484-1/part.yaml", "chipdb/chipdb-xc7a200t.bin"] { assert!(allowed(&m, ok), "{ok}"); }
        for bad in ["evil.exe", "run.bat", "prjxray-db/artix7/xc7a200t/tilegrid.json.exe", "prjxray-db/artix7/xc7a100t/tilegrid.json", "prjxray-db/artix7/other/part.json", "chipdb/chipdb-xc7a100t.bin", "chipdb/x/y.bin", "prjxray-db/artix7/xc7a200t/sub/tilegrid.json", "lib.dll", "a.lnk"] { assert!(!allowed(&m, bad), "{bad}"); }
    }

    #[test]
    fn tree_hash_is_order_independent_and_sensitive() {
        let a = vec![("b".to_string(), "11".to_string()), ("a".to_string(), "22".to_string())];
        let b = vec![("a".to_string(), "22".to_string()), ("b".to_string(), "11".to_string())];
        assert_eq!(tree_hash(&a), tree_hash(&b));
        assert_ne!(tree_hash(&a), tree_hash(&[("a".to_string(), "22".to_string()), ("b".to_string(), "12".to_string())]));
        // the exact text is `<path>\t<sha>\n` per file, sorted by byte order
        assert_eq!(tree_hash(&a), sha256_hex(b"a\t22\nb\t11\n"));
    }

    #[test]
    fn zip_roundtrip_stored_and_deflate_and_hash_pass() {
        let d = tmp("zip"); let files = test_files();
        for (deflate, n) in [(false, "s.zip"), (true, "d.zip")] {
            let z = zip_of(&files, deflate, b"");
            let p = put_zip(&d, n, &z);
            let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
            assert_eq!(plan.verdict, Verdict::Verified, "{n}");
            assert_eq!(plan.files.len(), files.len());
            assert_eq!(plan.archive_sha256, sha256_hex(&z));
            assert_eq!(plan.tree_sha256, tree_of(&files));
        }
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn folder_is_verified_by_tree_hash() {
        let d = tmp("folder"); let files = test_files(); let z = zip_of(&files, false, b"");
        write_folder(&d.join("pack"), &files).unwrap();
        let plan = inspect(&d.join("pack"), &index_for(&files, &z), None, &|_| {}).unwrap();
        assert_eq!(plan.verdict, Verdict::Verified);
        assert_eq!(plan.archive_sha256, tree_of(&files));
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn comment_change_makes_it_unverified_data_change_is_refused() {
        let d = tmp("mod"); let files = test_files(); let z = zip_of(&files, false, b"");
        let idx = index_for(&files, &z);
        let z2 = zip_of(&files, false, b"edited");
        let plan = inspect(&put_zip(&d, "c.zip", &z2), &idx, None, &|_| {}).unwrap();
        assert_eq!(plan.verdict, Verdict::Unverified);
        assert!(plan.known_id_other_hash);
        // a flipped data byte of a stored entry: CRC and SHA no longer match
        let mut z3 = z.clone();
        let at = z3.windows(11).position(|w| w == b"{\"tiles\":1}").unwrap();
        z3[at + 3] ^= 1;
        assert_eq!(inspect(&put_zip(&d, "m.zip", &z3), &idx, None, &|_| {}).unwrap_err().id, "DAT-003");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn refused_archives_have_the_right_ids() {
        let d = tmp("bad"); let files = test_files(); let idx = Index::default();
        let id_of = |z: Vec<u8>, n: &str| inspect(&put_zip(&d, n, &z), &idx, None, &|_| {}).unwrap_err().id;
        let with = |extra: ZipEntry| { let mut es: Vec<ZipEntry> = files.iter().map(|(p, b)| ZipEntry::stored(p, b)).collect(); es.push(extra); zip_bytes(&es, b"") };
        assert_eq!(id_of(with(ZipEntry::stored("../evil.txt", b"x")), "t1.zip"), "DAT-004");
        assert_eq!(id_of(with(ZipEntry::stored("C:/evil.txt", b"x")), "t2.zip"), "DAT-004");
        assert_eq!(id_of(with(ZipEntry::stored("/abs.txt", b"x")), "t3.zip"), "DAT-004");
        assert_eq!(id_of(with(ZipEntry { made_by: (3 << 8) | 20, ext_attr: 0o120777 << 16, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/link", b"target") }), "t4.zip"), "DAT-004");
        assert_eq!(id_of(with(ZipEntry { ext_attr: 0x400, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/rp", b"x") }), "t5.zip"), "DAT-004");
        assert_eq!(id_of(with(ZipEntry::stored("evil.exe", b"MZ")), "t6.zip"), "DAT-012");
        assert_eq!(id_of(with(ZipEntry { flags: 1, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/enc", b"x") }), "t7.zip"), "DAT-002");
        assert_eq!(id_of(with(ZipEntry { method: 9, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/m9", b"x") }), "t8.zip"), "DAT-002");
        // a bomb: 10 MiB of zeros deflates to about 10 KiB (ratio over 200 : 1)
        let bomb = vec![0u8; 10 << 20];
        assert_eq!(id_of(with(ZipEntry::deflated("prjxray-db/artix7/xc7a200t/bomb", &bomb)), "t9.zip"), "DAT-006");
        // more data than declared: the header says 100 bytes, the stream holds 50 KiB
        {
            // the pack lists tileconn.json with 100 bytes and the zip header declares 100, but the deflate stream holds 50 KiB: stopped while reading
            let mut f = test_files();
            f[2].1 = vec![7u8; 50_000];
            let mut m: serde_json::Value = serde_json::from_slice(&f[0].1).unwrap();
            m["files"][1]["bytes"] = 100.into();
            f[0].1 = serde_json::to_vec(&m).unwrap();
            let es: Vec<ZipEntry> = f.iter().map(|(p, b)| if p.ends_with("tileconn.json") { ZipEntry { declared_size: Some(100), ..ZipEntry::deflated(p, b) } } else { ZipEntry::stored(p, b) }).collect();
            assert_eq!(id_of(zip_bytes(&es, b""), "t10.zip"), "DAT-006");
        }
        // not a zip, a truncated zip
        assert_eq!(id_of(b"this is not a zip file at all, just text".to_vec(), "t11.zip"), "DAT-002");
        let z = zip_of(&files, false, b""); assert_eq!(id_of(z[..z.len() / 2].to_vec(), "t12.zip"), "DAT-002");
        // no manifest
        assert_eq!(id_of(zip_bytes(&[ZipEntry::stored("NOTICES.md", b"x")], b""), "t13.zip"), "DAT-013");
        // a file that is not listed in the manifest, a listed file that is absent
        assert_eq!(id_of(with(ZipEntry::stored("prjxray-db/artix7/xc7a200t/tileconn.json.bak", b"x")), "t14.zip"), "DAT-012");
        let mut miss = files.clone(); miss.retain(|(p, _)| p != "NOTICES.md");
        let mut es: Vec<ZipEntry> = miss.iter().map(|(p, b)| ZipEntry::stored(p, b)).collect(); es.push(ZipEntry::stored("LICENSE.txt", b"unlisted"));
        assert_eq!(id_of(zip_bytes(&es, b""), "t15.zip"), "DAT-013");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn declared_size_and_hash_mismatch_with_manifest() {
        let d = tmp("hash"); let mut files = test_files();
        // the data file differs from the hash in datapack.json (the manifest was written for other content)
        files[1].1 = b"{\"tiles\":2}".to_vec();
        let z = zip_of(&files, false, b"");
        assert_eq!(inspect(&put_zip(&d, "h.zip", &z), &Index::default(), None, &|_| {}).unwrap_err().id, "DAT-003");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn install_verified_then_same_again_remove_and_verify() {
        let d = tmp("inst"); let data = d.join("data"); crate::fsx::create_dir_all(data.join("prjxray-db").join("artix7").join("xc7a100t")).unwrap();
        crate::fsx::write(data.join("prjxray-db").join("artix7").join("xc7a100t").join("tilegrid.json"), b"{}").unwrap();
        let before = snapshot(&data);
        let files = test_files(); let z = zip_of(&files, true, b""); let p = put_zip(&d, "p.zip", &z);
        let idx = index_for(&files, &z);
        let plan = inspect(&p, &idx, None, &|_| {}).unwrap();
        let rec = install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap();
        assert_eq!(rec.verdict, "verified");
        assert!(data.join("prjxray-db").join("artix7").join("xc7a200t").join("tilegrid.json").fs_is_file());
        assert!(data.join("chipdb").join("chipdb-xc7a200t.bin").fs_is_file());
        assert!(!data.join(".tmp").fs_exists(), "the staging folder is gone");
        assert!(installed_dir(&data).join("artix7-xc7a200t").join("NOTICES.md").fs_is_file());
        // the same pack again: DAT-010, exit 0
        let e = install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap_err();
        assert_eq!((e.id, e.exit_code()), ("DAT-010", 0));
        assert!(verify(&data).iter().filter(|r| r.id == "artix7-xc7a200t").all(|r| r.ok));
        let rows = list(&data, &idx);
        assert_eq!(rows.iter().find(|r| r.id == "artix7-xc7a200t").unwrap().status, Status::InstalledVerified);
        // remove: only the pack's files go; the default data stays
        remove(&data, "artix7-xc7a200t").unwrap();
        assert!(!data.join("chipdb").join("chipdb-xc7a200t.bin").fs_exists());
        assert!(!record_path(&data, "artix7-xc7a200t").fs_exists());
        let after = snapshot(&data);
        assert!(after.iter().filter(|(k, _)| k.contains("xc7a100t")).eq(before.iter().filter(|(k, _)| k.contains("xc7a100t"))), "default data untouched");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    fn snapshot(root: &Path) -> BTreeMap<String, u64> {
        fn go(d: &Path, root: &Path, m: &mut BTreeMap<String, u64>) { if let Ok(rd) = crate::fsx::read_dir(d) { for e in rd.flatten() { let p = e.path(); let rel = p.strip_prefix(root).unwrap().display().to_string(); if p.fs_is_dir() { m.insert(format!("{rel}/"), 0); go(&p, root, m); } else { m.insert(rel, crate::fsx::metadata(&p).map(|x| x.len()).unwrap_or(0)); } } } }
        let mut m = BTreeMap::new(); go(root, root, &mut m); m
    }

    #[test]
    fn unverified_needs_trust_and_refusals_leave_nothing() {
        let d = tmp("unv"); let data = d.join("data"); crate::fsx::create_dir_all(&data).unwrap();
        let files = test_files(); let z = zip_of(&files, false, b"c"); let p = put_zip(&d, "u.zip", &z);
        let plan = inspect(&p, &Index::default(), None, &|_| {}).unwrap();
        assert_eq!(plan.verdict, Verdict::Unverified);
        let before = snapshot(&data);
        assert_eq!(install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap_err().id, "DAT-009");
        assert_eq!(snapshot(&data), before, "nothing written without the confirmation");
        let rec = install(&data, &plan, true, &InstallOpts::default(), &|_| {}).unwrap();
        assert_eq!(rec.verdict, "trusted-by-user");
        assert_eq!(list(&data, &Index::default()).iter().find(|r| r.id == "artix7-xc7a200t").unwrap().status, Status::InstalledTrusted);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn conflict_with_existing_data_is_dat008_and_changes_nothing() {
        let d = tmp("conf"); let data = d.join("data");
        crate::fsx::create_dir_all(data.join("chipdb")).unwrap();
        crate::fsx::write(data.join("chipdb").join("chipdb-xc7a200t.bin"), b"someone else's file").unwrap();
        let files = test_files(); let z = zip_of(&files, false, b""); let p = put_zip(&d, "c.zip", &z);
        let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
        let before = snapshot(&data);
        let e = install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap_err();
        assert_eq!(e.id, "DAT-008");
        assert_eq!(snapshot(&data), before);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn killed_import_leaves_only_tmp_and_a_retry_works() {
        let d = tmp("kill"); let data = d.join("data"); crate::fsx::create_dir_all(&data).unwrap();
        let files = test_files(); let z = zip_of(&files, true, b""); let p = put_zip(&d, "k.zip", &z);
        let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
        let e = install(&data, &plan, false, &InstallOpts { stop_after_files: Some(3), ..Default::default() }, &|_| {}).unwrap_err();
        assert_eq!((e.id, e.key.as_str()), ("DAT-007", "killed"));
        assert!(data.join(".tmp").fs_is_dir(), "a killed process leaves the staging folder");
        assert!(!data.join("chipdb").fs_exists() && !data.join("prjxray-db").fs_exists() && read_installed(&data, "artix7-xc7a200t").is_none(), "no partial pack");
        assert!(cleanup_tmp(&data));
        assert!(!data.join(".tmp").fs_exists());
        install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap();
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn cancel_removes_the_staging_folder() {
        let d = tmp("cancel"); let data = d.join("data"); crate::fsx::create_dir_all(&data).unwrap();
        let files = test_files(); let z = zip_of(&files, false, b""); let p = put_zip(&d, "x.zip", &z);
        let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
        let flag = std::sync::Arc::new(AtomicBool::new(true));
        let e = install(&data, &plan, false, &InstallOpts { cancel: Some(flag), ..Default::default() }, &|_| {}).unwrap_err();
        assert_eq!(e.id, "DAT-007");
        assert!(!data.join(".tmp").fs_exists());
        let flag2 = AtomicBool::new(true);
        assert_eq!(inspect(&p, &Index::default(), Some(&flag2), &|_| {}).unwrap_err().id, "DAT-007");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn remove_is_refused_while_a_build_holds_a_lock() {
        let d = tmp("lock"); let data = d.join("data"); crate::fsx::create_dir_all(&data).unwrap();
        let files = test_files(); let z = zip_of(&files, false, b""); let p = put_zip(&d, "l.zip", &z);
        let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
        install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap();
        {
            let _g = BuildGuard::acquire(&data, "build").unwrap();
            assert!(in_use(&data));
            assert_eq!(remove(&data, "artix7-xc7a200t").unwrap_err().id, "DAT-011");
            assert!(read_installed(&data, "artix7-xc7a200t").is_some());
        }
        assert!(!in_use(&data));
        remove(&data, "artix7-xc7a200t").unwrap();
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn remove_refuses_a_record_that_points_outside() {
        let d = tmp("evilrec"); let data = d.join("data"); crate::fsx::create_dir_all(installed_dir(&data)).unwrap();
        let victim = d.join("victim.txt"); crate::fsx::write(&victim, b"keep me").unwrap();
        let rec = Installed { format: 1, id: "evil".into(), title: "x".into(), archive_sha256: "0".repeat(64), tree_sha256: "0".repeat(64), verdict: "verified".into(), date: "d".into(), units: vec!["../victim.txt".into()], files: vec![] };
        crate::fsx::write(record_path(&data, "evil"), serde_json::to_string(&rec).unwrap()).unwrap();
        assert_eq!(remove(&data, "evil").unwrap_err().id, "DAT-004");
        assert!(victim.fs_is_file());
        assert_eq!(remove(&data, "nope").unwrap_err().id, "DAT-013");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn trust_log_round_trip() {
        let d = tmp("trust");
        assert!(trust_read(&d).is_empty());
        let files = test_files(); let z = zip_of(&files, false, b""); let p = put_zip(&d, "t.zip", &z);
        let plan = inspect(&p, &Index::default(), None, &|_| {}).unwrap();
        for v in ["verified", "trusted-by-user", "declined"] { trust_append(&d, &trust_rec(&plan, v)).unwrap(); }
        let r = trust_read(&d);
        assert_eq!(r.iter().map(|x| x.verdict.as_str()).collect::<Vec<_>>(), ["verified", "trusted-by-user", "declined"]);
        assert_eq!(r[0].source, "t.zip", "the file name only, never a full path");
        assert!(!crate::fsx::read_to_string(trust_path(&d)).unwrap().contains(&d.display().to_string()));
        trust_clear(&d).unwrap();
        assert!(trust_read(&d).is_empty());
        trust_clear(&d).unwrap();
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn unicode_spaces_and_ampersand_in_the_pack_path() {
        let d = tmp("odd"); let data = d.join("data"); crate::fsx::create_dir_all(&data).unwrap();
        let odd = d.join("Lab & Übung ä"); crate::fsx::create_dir_all(&odd).unwrap();
        let files = test_files(); let z = zip_of(&files, true, b""); let p = put_zip(&odd, "pack 1 & 2 ä.zip", &z);
        let plan = inspect(&p, &index_for(&files, &z), None, &|_| {}).unwrap();
        assert_eq!(plan.verdict, Verdict::Verified);
        install(&data, &plan, false, &InstallOpts::default(), &|_| {}).unwrap();
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn folder_with_a_junction_or_link_is_refused() {
        // only meaningful where links can be made: a directory symlink needs privilege on Windows, so the test tries and skips quietly
        let d = tmp("junc"); let files = test_files(); write_folder(&d.join("pack"), &files).unwrap();
        let target = d.join("elsewhere"); crate::fsx::create_dir_all(&target).unwrap();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(&target, d.join("pack").join("chipdb-link")).is_ok();
        #[cfg(not(windows))]
        let made = std::os::unix::fs::symlink(&target, d.join("pack").join("chipdb-link")).is_ok();
        if made { assert_eq!(inspect(&d.join("pack"), &Index::default(), None, &|_| {}).unwrap_err().id, "DAT-004"); } else { eprintln!("skipped: cannot create a symbolic link here"); }
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn scan_import_dir_lists_zips_and_folders() {
        let d = tmp("scan"); let data = d.join("data"); let imp = data.join("packs-import"); crate::fsx::create_dir_all(&imp).unwrap();
        crate::fsx::write(imp.join("a.zip"), b"x").unwrap(); crate::fsx::write(imp.join("note.txt"), b"x").unwrap();
        crate::fsx::create_dir_all(imp.join("folderpack")).unwrap(); crate::fsx::write(imp.join("folderpack").join("datapack.json"), b"{}").unwrap();
        crate::fsx::create_dir_all(imp.join("empty")).unwrap();
        let v = scan_import_dir(&data);
        assert_eq!(v.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>(), ["a.zip", "folderpack"]);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn fabric_mapping_and_part_gate() {
        assert_eq!(fabric_of("xc7a100tcsg324-1"), "xc7a100t");
        assert_eq!(fabric_of("xc7a35tcpg236-1"), "xc7a50t");
        assert_eq!(fabric_of("xc7a200tfbg484-1"), "xc7a200t");
        let d = tmp("gate"); let tools = crate::bundle::Tools::from_bundle(&d);
        assert_eq!(part_gate(&tools, "xc7a200tfbg484-1").unwrap_err().id, "DAT-005");
        crate::fsx::create_dir_all(tools.prjxray.join("xc7a200t")).unwrap(); crate::fsx::write(tools.prjxray.join("xc7a200t").join("tilegrid.json"), b"{}").unwrap();
        crate::fsx::create_dir_all(tools.prjxray.join("xc7a200tfbg484-1")).unwrap(); crate::fsx::create_dir_all(&tools.chipdb_dir).unwrap(); crate::fsx::write(tools.chipdb("xc7a200t"), b"x").unwrap();
        assert!(part_gate(&tools, "xc7a200tfbg484-1").is_ok());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
