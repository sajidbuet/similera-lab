// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// A folder as a microSD card image (report 65 section 3.2): an MBR with one FAT16 partition (type 0x0E, LBA) from sector 2048, two FATs, 512
// root entries, long names (VFAT) with 8.3 aliases and subfolders. Every time stamp is 2026-01-01 00:00 and the entries are in name order, so a
// folder gives the same image every time. SIMILERA's own code, no dependency; checked with 7-Zip (report 65 acceptance 4).
use crate::fsx::PathExt as _;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Largest folder (bytes of its files) that becomes an image.
pub const MAX_FOLDER: u64 = 1536 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;
const PART_START: u64 = 2048;
const ROOT_ENTRIES: u64 = 512;
/// 2026-01-01 00:00 in FAT's date format (year - 1980, month, day).
const DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

/// One entry of the folder, files and subfolders, sorted by name.
#[derive(Debug)]
enum Node { File { name: String, path: PathBuf, size: u64 }, Dir { name: String, kids: Vec<Node> } }
impl Node { fn name(&self) -> &str { match self { Node::File { name, .. } | Node::Dir { name, .. } => name } } }

/// What the image of a folder is: its file, size in bytes and the notes (links skipped).
#[derive(Clone, Debug, PartialEq)]
pub struct FatImage { pub path: PathBuf, pub bytes: u64, pub notes: Vec<String>, pub rebuilt: bool }

/// The folder's listing: (path relative to the folder, size, modification time), sorted, and the notes (links skipped).
fn scan(dir: &Path, rel: &str, out: &mut Vec<(String, u64, u128)>, notes: &mut Vec<String>) -> Result<Vec<Node>, String> {
    let mut v: Vec<Node> = vec![];
    let rd = crate::fsx::read_dir(dir).map_err(|e| format!("cannot read the folder {}: {e}", dir.display()))?;
    let mut ents: Vec<crate::fsx::DirEntry> = rd.filter_map(|e| e.ok()).collect();
    ents.sort_by_key(|e| (e.file_name().to_string_lossy().to_lowercase(), e.file_name().to_string_lossy().to_string()));
    for e in ents {
        let name = e.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let md = crate::fsx::symlink_metadata(e.path()).map_err(|x| format!("{}: {x}", e.path().display()))?;
        if md.file_type().is_symlink() || is_reparse(&md) { notes.push(format!("{r} is a link and is left out of the card")); continue; }
        let mt = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        if md.is_dir() {
            out.push((format!("{r}/"), 0, mt));
            let kids = scan(&e.path(), &r, out, notes)?;
            v.push(Node::Dir { name, kids });
        } else if md.is_file() {
            out.push((r, md.len(), mt));
            v.push(Node::File { name, path: e.path(), size: md.len() });
        }
    }
    Ok(v)
}
#[cfg(windows)]
fn is_reparse(md: &crate::fsx::Metadata) -> bool { use std::os::windows::fs::MetadataExt; md.file_attributes() & 0x400 != 0 }
#[cfg(not(windows))]
fn is_reparse(_: &crate::fsx::Metadata) -> bool { false }

/// The image's size for files of `files` bytes: the smallest multiple of 16 MiB that is at least the larger of 32 MiB and 1.25 x the files + 4 MiB.
pub fn image_size(files: u64) -> u64 {
    let want = (32 * MIB).max(files + files / 4 + 4 * MIB);
    want.div_ceil(16 * MIB) * 16 * MIB
}

/// The FAT16 layout of a partition of `sectors` sectors: (sectors per cluster, sectors per FAT, clusters).
fn layout(sectors: u64) -> Result<(u64, u64, u64), String> {
    for spc in [1u64, 2, 4, 8, 16, 32, 64] {
        let mut fat = 1u64;
        loop {
            let data = sectors.saturating_sub(1 + 2 * fat + ROOT_ENTRIES * 32 / 512);
            let n = data / spc;
            let need = ((n + 2) * 2).div_ceil(512);
            if need <= fat { if (4085..=65524).contains(&n) { return Ok((spc, fat, n)); } break; }
            fat = need;
        }
    }
    Err(format!("no FAT16 layout for {sectors} sectors"))
}

/// The 8.3 alias of `name` among `used` (upper case, 6 characters + `~n` when the name is not already a valid 8.3 name), and whether the name
/// needs long-name entries.
fn short_name(name: &str, used: &[[u8; 11]]) -> ([u8; 11], bool) {
    let ok = |c: char| c.is_ascii_alphanumeric() || "!#$%&'()-@^_`{}~".contains(c);
    let (base, ext) = match name.rfind('.') { Some(i) if i > 0 => (&name[..i], &name[i + 1..]), _ => (name, "") };
    let exact = !base.is_empty() && base.len() <= 8 && ext.len() <= 3 && base.chars().all(ok) && ext.chars().all(ok) && name == name.to_uppercase();
    let fill = |s: &str, n: usize| -> Vec<u8> { s.chars().filter(|c| *c != ' ' && *c != '.').map(|c| if ok(c) { c.to_ascii_uppercase() as u8 } else { b'_' }).take(n).collect() };
    let mut sn = [b' '; 11];
    if exact {
        for (i, b) in fill(base, 8).iter().enumerate() { sn[i] = *b; }
        for (i, b) in fill(ext, 3).iter().enumerate() { sn[8 + i] = *b; }
        return (sn, false);
    }
    let b6 = { let b = fill(base, 6); if b.is_empty() { b"_".to_vec() } else { b } };
    let e3 = fill(ext, 3);
    for n in 1..1_000_000u32 {
        let tail = format!("~{n}");
        let keep = (8 - tail.len()).min(b6.len());
        let mut s = [b' '; 11];
        for (i, b) in b6[..keep].iter().chain(tail.as_bytes()).enumerate() { s[i] = *b; }
        for (i, b) in e3.iter().enumerate() { s[8 + i] = *b; }
        if !used.contains(&s) { return (s, true); }
    }
    (sn, true)
}

fn lfn_sum(s: &[u8; 11]) -> u8 { s.iter().fold(0u8, |a, b| (if a & 1 != 0 { 0x80u8 } else { 0 }).wrapping_add(a >> 1).wrapping_add(*b)) }

/// The directory entries (32 bytes each) of one entry: its long-name entries (if any), then the short entry.
fn entries(name: &str, sn: &[u8; 11], long: bool, attr: u8, cluster: u16, size: u32) -> Vec<[u8; 32]> {
    let mut out = vec![];
    if long {
        let u: Vec<u16> = name.encode_utf16().collect();
        let n = u.len().div_ceil(13);
        let sum = lfn_sum(sn);
        for k in (0..n).rev() {
            let mut e = [0u8; 32];
            e[0] = (k as u8 + 1) | if k == n - 1 { 0x40 } else { 0 };
            e[11] = 0x0F; e[13] = sum;
            let ch = |i: usize| -> u16 { let j = k * 13 + i; if j < u.len() { u[j] } else if j == u.len() { 0 } else { 0xFFFF } };
            for (i, off) in [1usize, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].iter().enumerate() { e[*off..*off + 2].copy_from_slice(&ch(i).to_le_bytes()); }
            out.push(e);
        }
    }
    out.push(short_entry(sn, attr, cluster, size));
    out
}
fn short_entry(sn: &[u8; 11], attr: u8, cluster: u16, size: u32) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(sn);
    e[11] = attr;
    for off in [16usize, 18, 24] { e[off..off + 2].copy_from_slice(&DATE.to_le_bytes()); } // created, accessed, written
    e[26..28].copy_from_slice(&cluster.to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    e
}

struct Builder { f: crate::fsx::File, fat: Vec<u16>, next: u32, spc: u64, data0: u64 }
impl Builder {
    /// Byte offset of cluster `c` in the image.
    fn at(&self, c: u32) -> u64 { (PART_START + self.data0 + (c as u64 - 2) * self.spc) * 512 }
    /// A chain of clusters for `bytes` (none for 0 bytes); returns its first cluster.
    fn alloc(&mut self, bytes: u64) -> Result<u32, String> {
        let n = bytes.div_ceil(self.spc * 512) as u32;
        if n == 0 { return Ok(0); }
        if (self.next + n) as usize > self.fat.len() { return Err("the folder does not fit the image".into()); }
        let first = self.next;
        for i in 0..n { self.fat[(first + i) as usize] = if i + 1 == n { 0xFFFF } else { (first + i + 1) as u16 }; }
        self.next += n;
        Ok(first)
    }
    fn write(&mut self, off: u64, b: &[u8]) -> Result<(), String> {
        self.f.seek(SeekFrom::Start(off)).and_then(|_| self.f.write_all(b)).map_err(|e| format!("cannot write the card image: {e}"))
    }
    /// The entries of `kids` (sorted), each file's data written and each subfolder done in turn; `this`/`parent`: the folder's own cluster and
    /// its parent's (0: the root) for `.` and `..`, `None` for the root itself.
    fn dir(&mut self, kids: &[Node], dots: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
        let mut used: Vec<[u8; 11]> = vec![];
        let mut out: Vec<u8> = vec![];
        if let Some((me, parent)) = dots {
            out.extend(short_entry(b".          ", 0x10, me as u16, 0));
            out.extend(short_entry(b"..         ", 0x10, parent as u16, 0));
        } else {
            out.extend(short_entry(b"SIMILERA   ", 0x08, 0, 0)); // the volume label
        }
        for k in kids {
            let (sn, long) = short_name(k.name(), &used);
            used.push(sn);
            match k {
                Node::File { name, path, size } => {
                    let c = self.alloc(*size)?;
                    if c != 0 {
                        let data = crate::fsx::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                        if data.len() as u64 != *size { return Err(format!("{} changed while the card image was made", path.display())); }
                        let off = self.at(c);
                        self.write(off, &data)?;
                    }
                    for e in entries(name, &sn, long, 0x20, c as u16, *size as u32) { out.extend(e); }
                }
                Node::Dir { name, kids } => {
                    let n_ent = 2 + kids.iter().map(|x| 1 + x.name().encode_utf16().count().div_ceil(13)).sum::<usize>();
                    let c = self.alloc((n_ent as u64 * 32).max(1))?;
                    let me = dots.map_or(0, |d| d.0);
                    let body = self.dir(kids, Some((c, me)))?;
                    let off = self.at(c);
                    self.write(off, &body)?;
                    for e in entries(name, &sn, long, 0x10, c as u16, 0) { out.extend(e); }
                }
            }
        }
        Ok(out)
    }
}

/// The card image of `folder` in `out` (rebuilt only when the folder's listing changed: names, sizes, modification times, kept in `out` with
/// the extension `.key`).
pub fn folder_image(folder: &Path, out: &Path) -> Result<FatImage, String> {
    if !folder.fs_is_dir() { return Err(format!("{} is not a folder", folder.display())); }
    let (mut list, mut notes) = (vec![], vec![]);
    let tree = scan(folder, "", &mut list, &mut notes)?;
    let files: u64 = list.iter().map(|x| x.1).sum();
    if files > MAX_FOLDER { return Err(format!("the folder {} holds {} MiB; a card image is made of folders up to 1.5 GiB", folder.display(), files / MIB)); }
    let bytes = image_size(files);
    let key: String = format!("fat16 v1\n{}", list.iter().map(|(p, s, t)| format!("{p}\t{s}\t{t}\n")).collect::<String>());
    let key_file = out.with_extension("key");
    if out.fs_is_file() && crate::fsx::read_to_string(&key_file).ok().as_deref() == Some(key.as_str()) && crate::fsx::metadata(out).map(|m| m.len()).ok() == Some(bytes) {
        return Ok(FatImage { path: out.to_path_buf(), bytes, notes, rebuilt: false });
    }
    let _ = crate::fsx::remove_file(&key_file);
    let f = crate::fsx::File::create(out).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    f.set_len(bytes).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    let sectors = bytes / 512 - PART_START;
    let (spc, fat_s, n) = layout(sectors)?;
    let root_s = ROOT_ENTRIES * 32 / 512;
    let mut b = Builder { f, fat: vec![0u16; n as usize + 2], next: 2, spc, data0: 1 + 2 * fat_s + root_s };
    b.fat[0] = 0xFFF8; b.fat[1] = 0xFFFF;
    let root = b.dir(&tree, None)?;
    if root.len() as u64 > ROOT_ENTRIES * 32 { return Err(format!("the folder {} has too many entries for the card's root folder (512, long names count more than one)", folder.display())); }
    // MBR: one partition, type 0x0E (FAT16, LBA), CHS fields at their LBA-only values
    let mut mbr = [0u8; 512];
    mbr[440..444].copy_from_slice(&0x534D_4C52u32.to_le_bytes());
    let pe = &mut mbr[446..462];
    pe[0] = 0x00; pe[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]); pe[4] = 0x0E; pe[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
    pe[8..12].copy_from_slice(&(PART_START as u32).to_le_bytes()); pe[12..16].copy_from_slice(&(sectors as u32).to_le_bytes());
    mbr[510] = 0x55; mbr[511] = 0xAA;
    b.write(0, &mbr)?;
    // boot sector with the BPB
    let mut bs = [0u8; 512];
    bs[0..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    bs[3..11].copy_from_slice(b"SIMILERA");
    bs[11..13].copy_from_slice(&512u16.to_le_bytes());
    bs[13] = spc as u8;
    bs[14..16].copy_from_slice(&1u16.to_le_bytes());
    bs[16] = 2;
    bs[17..19].copy_from_slice(&(ROOT_ENTRIES as u16).to_le_bytes());
    if sectors < 65536 { bs[19..21].copy_from_slice(&(sectors as u16).to_le_bytes()); } else { bs[32..36].copy_from_slice(&(sectors as u32).to_le_bytes()); }
    bs[21] = 0xF8;
    bs[22..24].copy_from_slice(&(fat_s as u16).to_le_bytes());
    bs[24..26].copy_from_slice(&63u16.to_le_bytes());
    bs[26..28].copy_from_slice(&255u16.to_le_bytes());
    bs[28..32].copy_from_slice(&(PART_START as u32).to_le_bytes());
    bs[36] = 0x80; bs[38] = 0x29;
    bs[39..43].copy_from_slice(&0x2026_0101u32.to_le_bytes());
    bs[43..54].copy_from_slice(b"SIMILERA   ");
    bs[54..62].copy_from_slice(b"FAT16   ");
    bs[510] = 0x55; bs[511] = 0xAA;
    b.write(PART_START * 512, &bs)?;
    let fat_bytes: Vec<u8> = b.fat.iter().flat_map(|x| x.to_le_bytes()).collect();
    for k in 0..2 { b.write((PART_START + 1 + k * fat_s) * 512, &fat_bytes)?; }
    b.write((PART_START + 1 + 2 * fat_s) * 512, &root)?;
    b.f.flush().map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    drop(b);
    crate::fsx::write(&key_file, key).map_err(|e| format!("cannot write {}: {e}", key_file.display()))?;
    Ok(FatImage { path: out.to_path_buf(), bytes, notes, rebuilt: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_layouts() {
        assert_eq!(image_size(0), 32 * MIB);
        assert_eq!(image_size(30 * MIB), 48 * MIB); // 37.5 + 4 = 41.5 MiB -> 48
        for mb in [32u64, 48, 256, 1024, 1936] {
            let (spc, fat, n) = layout(mb * MIB / 512 - PART_START).unwrap();
            assert!((4085..=65524).contains(&n) && (n + 2) * 2 <= fat * 512, "{mb} MiB: {spc} {fat} {n}");
        }
    }

    #[test]
    fn short_names_and_long_name_checksum() {
        let (s, long) = short_name("HELLO.TXT", &[]);
        assert_eq!((&s, long), (b"HELLO   TXT", false));
        let (s, long) = short_name("A long file name.txt", &[]);
        assert_eq!((&s, long), (b"ALONGF~1TXT", true));
        let (s2, _) = short_name("A long file name 2.txt", &[s]);
        assert_eq!(&s2, b"ALONGF~2TXT");
        assert!(short_name("hello.txt", &[]).1, "lower case needs a long name");
        // the checksum of the short name (rotate right, add): a known value
        assert_eq!(lfn_sum(b"ALONGF~1TXT"), { let mut a = 0u8; for c in b"ALONGF~1TXT" { a = a.rotate_right(1).wrapping_add(*c); } a });
    }
}
