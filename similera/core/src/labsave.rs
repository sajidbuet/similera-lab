// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// Save for later, open a saved project, the soft lock and the provenance record (author 2026-12-13; report 76 section 11). Lab PCs are
// shared by several students under one Windows account; students carry unfinished work in their own OneDrive as one file.
// - **Save for later** writes the project (Archive Project's selection) and `lab-owner.txt` (who saved it, when) into one file,
//   `<owners>-<project>.simlock`, soft-locked: ChaCha20 (RFC 8439) with HMAC-SHA256 (RFC 2104) over the in-house SHA-256, keyed from the
//   owners' ids. **The soft lock is not security**: the key is derived from the ids and a constant in this open-source code, so anyone who
//   reads the code can open the file. It keeps a classmate from opening it by double-click (Windows does not know the format) and makes
//   SIMILERA refuse it when none of the owners is at the PC. Submission zips for Teams are never locked (the TA must read them).
// - **Open** unpacks a `.simlock` or a project `.zip` (paths checked) into a new folder and appends a line to `lab-history.txt` when the
//   people opening it are not its owners; Make Submission copies that history into SUBMISSION.txt (information only, it can be removed).
use crate::fsx::PathExt as _;
use crate::lab;
use std::path::{Path, PathBuf};

pub const OWNER_FILE: &str = "lab-owner.txt";
pub const HISTORY_FILE: &str = "lab-history.txt";
pub const EXT: &str = "simlock";
const MAGIC: &[u8; 8] = b"SIMLOCK1";

// ---- ChaCha20 (RFC 8439 section 2.3/2.4) and HMAC-SHA256 ----

fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(7);
}
/// One ChaCha20 block (64 bytes) for a key, a block counter and a 96-bit nonce.
pub fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]);
    for i in 0..8 { s[4 + i] = u32::from_le_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]); }
    s[12] = counter;
    for i in 0..3 { s[13 + i] = u32::from_le_bytes([nonce[4 * i], nonce[4 * i + 1], nonce[4 * i + 2], nonce[4 * i + 3]]); }
    let mut w = s;
    for _ in 0..10 {
        qr(&mut w, 0, 4, 8, 12); qr(&mut w, 1, 5, 9, 13); qr(&mut w, 2, 6, 10, 14); qr(&mut w, 3, 7, 11, 15);
        qr(&mut w, 0, 5, 10, 15); qr(&mut w, 1, 6, 11, 12); qr(&mut w, 2, 7, 8, 13); qr(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 { out[4 * i..4 * i + 4].copy_from_slice(&w[i].wrapping_add(s[i]).to_le_bytes()); }
    out
}
/// ChaCha20 encryption (the same call decrypts), first block counter `counter`.
pub fn chacha20(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    data.chunks(64).enumerate().flat_map(|(i, c)| { let ks = chacha20_block(key, counter.wrapping_add(i as u32), nonce); c.iter().zip(ks).map(|(a, b)| a ^ b).collect::<Vec<u8>>() }).collect()
}
fn sha(parts: &[&[u8]]) -> [u8; 32] { let mut h = crate::pack::Sha256::new(); for p in parts { h.update(p); } h.finish() }
/// HMAC-SHA256.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha(&[key])); } else { k[..key.len()].copy_from_slice(key); }
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    sha(&[&opad, &sha(&[&ipad, msg])])
}

// ---- the soft lock ----

fn keys(owners: &str) -> ([u8; 32], [u8; 32]) {
    let base = sha(&[b"similera-softlock-1\0", owners.as_bytes()]);
    (sha(&[&base, b"enc"]), sha(&[&base, b"mac"]))
}
/// A nonce that differs per lock (time, process and a counter, hashed); it need not be secret, only not repeated for the same owners.
fn nonce() -> [u8; 12] {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let h = sha(&[&t.to_le_bytes(), &crate::plat::pid().to_le_bytes(), &N.fetch_add(1, Ordering::Relaxed).to_le_bytes()]);
    let mut n = [0u8; 12]; n.copy_from_slice(&h[..12]); n
}
/// Locks `data` for `owners` (a normalised id key, `A` or `A+B`): MAGIC, owner length (u16 LE), owners, nonce, ciphertext, HMAC-SHA256 of
/// everything before it.
pub fn lock(owners: &str, data: &[u8]) -> Vec<u8> {
    let (ke, km) = keys(owners);
    let n = nonce();
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(owners.len() as u16).to_le_bytes());
    out.extend_from_slice(owners.as_bytes());
    out.extend_from_slice(&n);
    out.extend_from_slice(&chacha20(&ke, 1, &n, data));
    let tag = hmac_sha256(&km, &out);
    out.extend_from_slice(&tag);
    out
}
/// The owners named in a locked file's header (readable without the key), or None for a file that is not a soft-locked one.
pub fn owners_of(b: &[u8]) -> Option<String> {
    if b.len() < 10 || &b[..8] != MAGIC { return None; }
    let n = u16::from_le_bytes([b[8], b[9]]) as usize;
    b.get(10..10 + n).map(|o| String::from_utf8_lossy(o).to_string())
}
/// Unlocks a file: the owners and the data; an error when it is not a soft-locked file or it was changed or damaged.
pub fn unlock(b: &[u8]) -> Result<(String, Vec<u8>), String> {
    let owners = owners_of(b).ok_or("not a SIMILERA saved project (.simlock)")?;
    let start = 10 + owners.len();
    if b.len() < start + 12 + 32 { return Err("the saved project is cut short".into()); }
    let (body, tag) = b.split_at(b.len() - 32);
    let (ke, km) = keys(&owners);
    if hmac_sha256(&km, body) != tag { return Err("the saved project was changed or is damaged".into()); }
    let mut n = [0u8; 12]; n.copy_from_slice(&body[start..start + 12]);
    Ok((owners, chacha20(&ke, 1, &n, &body[start + 12..])))
}

// ---- save for later, open ----

/// Whether two id keys share a member (`A+B` and `B+C` do).
pub fn shares_member(a: &str, b: &str) -> bool { a.split('+').any(|x| !x.is_empty() && b.split('+').any(|y| y == x)) }

/// Save for later: the project as one soft-locked file `<owners>-<project>.simlock` in `out_dir`, with `lab-owner.txt` (the owners and the
/// time, UTC). Returns the file.
pub fn save_for_later(dir: &Path, owners: &str, out_dir: &Path) -> Result<PathBuf, String> {
    let owners = lab::student_norm(owners).ok_or("the student ids are not valid")?;
    let (mut entries, _) = crate::archive::read_selected(dir, crate::archive::Opts { with_runs: false }, None)?;
    entries.retain(|(r, _)| !r.eq_ignore_ascii_case(OWNER_FILE));
    entries.push((OWNER_FILE.to_string(), format!("saved by: {owners}\nsaved (UTC): {}\n", utc_now()).into_bytes()));
    let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    let files: Vec<(String, Vec<u8>)> = entries.into_iter().map(|(r, d)| (format!("{base}/{r}"), d)).collect();
    let zip = crate::datapack::build::zip_of(&files, true, b"SIMILERA saved project");
    let out = out_dir.join(format!("{owners}-{base}.{EXT}"));
    crate::fsx::write(&out, lock(&owners, &zip)).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(out)
}

pub fn utc_now() -> String { crate::timeutil::from_epoch(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).iso() + "Z" }

/// What opening a saved project found: the new project folder, its owners (empty when unknown) and whether the people opening it are not
/// among them.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened { pub dir: PathBuf, pub owners: String, pub foreign: bool }

/// Opens a `.simlock` or a project `.zip` for the people at the PC (`session`, an id key): a `.simlock` is refused unless one of its owners
/// is in the session; the project is unpacked into a new folder under `dest_parent` (`<name>`, else `<name>-2`, …), paths checked. When the
/// session is not among the owners (a `.zip` from someone else), a line goes into `lab-history.txt`.
pub fn open_saved(file: &Path, session: &str, dest_parent: &Path) -> Result<Opened, String> {
    let raw = crate::fsx::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let (owners, zip) = match owners_of(&raw) {
        Some(_) => {
            let (o, z) = unlock(&raw)?;
            if !shares_member(&o, session) { return Err(format!("this saved project belongs to {}: it opens only when one of them is at this PC", o.replace('+', ", "))); }
            (o, z)
        }
        None => (String::new(), raw),
    };
    // unpack through the zip reader (a temporary file: the reader works on files)
    let tmp = crate::fsx::temp_dir().join(format!("similera-open-{}-{}.zip", crate::plat::pid(), crate::timeutil::now().id()));
    crate::fsx::write(&tmp, &zip).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    let res = (|| -> Result<PathBuf, String> {
        let src = crate::datapack::Source::open(&tmp).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut files: Vec<(String, Vec<u8>)> = vec![];
        let mut base = String::new();
        for e in &src.entries {
            let Some((b, rel)) = e.path.split_once('/') else { continue };
            if rel.is_empty() || rel.ends_with('/') { continue; }
            crate::datapack::check_rel_path(rel).map_err(|x| format!("entry {rel}: {x}"))?;
            if base.is_empty() { base = b.to_string(); } else if base != b { return Err("the file holds more than one project folder".into()); }
            let mut d = vec![];
            src.read(e, None, &mut |x| { d.extend_from_slice(x); Ok(()) }).map_err(|x| format!("{rel}: {x}"))?;
            files.push((rel.to_string(), d));
        }
        if !files.iter().any(|(r, _)| r == "similera.proj") { return Err("not a SIMILERA project (no similera.proj)".into()); }
        let safe: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let mut dir = dest_parent.join(&safe);
        let mut k = 2;
        while dir.fs_exists() { dir = dest_parent.join(format!("{safe}-{k}")); k += 1; }
        for (r, d) in &files {
            let p = dir.join(r);
            if let Some(par) = p.parent() { crate::fsx::create_dir_all(par).map_err(|e| format!("cannot create {}: {e}", par.display()))?; }
            crate::fsx::write(&p, d).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
        }
        Ok(dir)
    })();
    let _ = crate::fsx::remove_file(&tmp);
    let dir = res?;
    let owners = if owners.is_empty() {
        crate::fsx::read_to_string(dir.join(OWNER_FILE)).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("saved by: ").map(|s| s.trim().to_string()))).unwrap_or_default()
    } else { owners };
    let foreign = !owners.is_empty() && !shares_member(&owners, session);
    if foreign || owners.is_empty() {
        let line = format!("{}: opened by {} from {} {}\n", utc_now(), if session.is_empty() { "-" } else { session },
            file.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()), if owners.is_empty() { "(owner unknown)".to_string() } else { format!("saved by {owners}") });
        let h = dir.join(HISTORY_FILE);
        let old = crate::fsx::read_to_string(&h).unwrap_or_default();
        let _ = crate::fsx::write(&h, old + &line);
    }
    Ok(Opened { dir, owners, foreign })
}

/// The history lines of a project (for SUBMISSION.txt).
pub fn history(dir: &Path) -> Vec<String> { crate::fsx::read_to_string(dir.join(HISTORY_FILE)).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(String::from).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    fn hexb(s: &str) -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() }
    fn tmp(name: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-save-{name}-{}", crate::plat::pid())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }

    /// ChaCha20 against RFC 8439 section 2.3.2 (block) and 2.4.2 (encryption); HMAC-SHA256 against RFC 4231 test case 2.
    #[test]
    fn rfc_vectors() {
        let key: [u8; 32] = core::array::from_fn(|i| i as u8);
        let n1: [u8; 12] = [0, 0, 0, 9, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        assert_eq!(crate::pack::hex(&chacha20_block(&key, 1, &n1)), "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
        let n2: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let ct = chacha20(&key, 1, &n2, pt);
        assert_eq!(crate::pack::hex(&ct[..16]), "6e2e359a2568f98041ba0728dd0d6981");
        assert_eq!(ct.len(), 114);
        assert_eq!(crate::pack::hex(&ct[96..]), "5af90bbf74a35be6b40b8eedf2785e42874d", "the last line of RFC 8439 2.4.2");
        assert_eq!(chacha20(&key, 1, &n2, &ct), pt.to_vec());
        assert_eq!(crate::pack::hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_eq!(hexb("0a0b"), vec![10, 11]);
    }

    /// The soft lock: the owners readable in the header, the data back with the right check, a changed byte refused.
    #[test]
    fn soft_lock_round_trip() {
        let l = lock("A+B", b"hello project");
        assert_eq!(owners_of(&l).as_deref(), Some("A+B"));
        assert_ne!(&l[20..], b"hello project", "not plain");
        assert_eq!(unlock(&l).unwrap(), ("A+B".to_string(), b"hello project".to_vec()));
        let mut bad = l.clone(); let k = bad.len() - 40; bad[k] ^= 1;
        assert!(unlock(&bad).is_err());
        assert!(owners_of(b"PK\x03\x04").is_none());
        assert_ne!(lock("A", b"x"), lock("A", b"x"), "a new nonce each time");
    }

    /// Save for later and open: the owner opens it; another student is refused; a plain zip from someone else opens with a history line.
    #[test]
    fn save_and_open() {
        let base = tmp("so");
        let dir = base.join("led4");
        crate::newproject::create(&crate::newproject::NewSpec::new(dir.clone(), "led4")).unwrap();
        let f = save_for_later(&dir, "2006002 2006001", &base).unwrap();
        assert_eq!(f.file_name().unwrap().to_string_lossy(), "2006001+2006002-led4.simlock");
        let dest = base.join("open"); crate::fsx::create_dir_all(&dest).unwrap();
        assert!(open_saved(&f, "2007000", &dest).unwrap_err().contains("belongs to 2006001, 2006002"));
        let o = open_saved(&f, "2006001", &dest).unwrap();
        assert_eq!((o.owners.as_str(), o.foreign), ("2006001+2006002", false));
        assert!(o.dir.join("led4.v").fs_is_file() && o.dir.join(OWNER_FILE).fs_is_file() && history(&o.dir).is_empty());
        let o2 = open_saved(&f, "2006002", &dest).unwrap();
        assert_ne!(o.dir, o2.dir, "a second open gets a new folder");
        // a plain zip (Archive Project) carried by another student
        let z = base.join("p.zip");
        crate::archive::write(&o.dir, &z, crate::archive::Opts { with_runs: false }).unwrap();
        let o3 = open_saved(&z, "2007000", &dest).unwrap();
        assert!(o3.foreign && history(&o3.dir)[0].contains("opened by 2007000") && history(&o3.dir)[0].contains("saved by 2006001+2006002"));
        let _ = crate::fsx::remove_dir_all(&base);
    }
}
