// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// TA session key for the submission code ("option 1", author's decision 2026-12-16). The source is published, so the unkeyed code of
// `lab::submission_code` can be computed by anyone who has the project files. With a session key the code is an HMAC-SHA-256 (RFC 2104)
// keyed with a random key that the instructor makes for one lab session and gives to the TAs only. The key is never written by SIMILERA:
// not into the source, the lab file, the installer, SUBMISSION.txt, run records, settings or logs. The TA types it once per PC per
// session into the Lab panel, where it stays in memory until SIMILERA closes. SUBMISSION.txt names the key only by its key id, a short
// non-secret value (20 bits of a SHA-256 of the key), so the TA knows which session key to verify with.
// Option 3 (TA-side sealing) is planned for a later version.
// Messages: LAB-020 (a session key that is too short, or a keys file that cannot be read).
use crate::pack::Sha256;

/// The shortest key accepted, in characters after normalisation (spaces and `-` dropped). A generated key has 16 (80 bits).
pub const MIN_KEY_CHARS: usize = 10;
/// The characters of a generated key and of a key id (Crockford base32).
const B32: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// The bytes of randomness in a generated key: 80 bits (the author asked for at least 60).
const KEY_BYTES: usize = 10;

fn sha256(parts: &[&[u8]]) -> [u8; 32] { let mut s = Sha256::new(); for p in parts { s.update(p); } s.finish() }

/// HMAC-SHA-256 (RFC 2104 with SHA-256; tested with the RFC 4231 vectors).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256(&[key])); } else { k[..key.len()].copy_from_slice(key); }
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let inner = sha256(&[&ipad, msg]);
    sha256(&[&opad, &inner])
}

/// Compares two codes in time that does not depend on where they differ (the length is not secret).
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() { return false; }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// A key as it enters the HMAC: upper case, spaces, tabs and `-` dropped, O read as 0, I and L as 1 (as a typed submission code), so
/// `abcd-efgh-...` typed by a TA gives the same key as the printed one.
fn normalise(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| match c.to_ascii_uppercase() { 'O' => '0', 'I' | 'L' => '1', x => x }).collect()
}

/// A TA session key held in memory. `Debug` shows only the key id and the label; there is no `Display`, so the key cannot be formatted
/// into a file or a message by mistake. The key's bytes are overwritten when it is dropped.
#[derive(Clone)]
pub struct SessionKey { norm: String, id: String, pub label: String }

impl SessionKey {
    /// A key from typed or pasted text (`label` names it in reports, e.g. "Sec A2 2026-12-16"). Refused, with LAB-020, when it is shorter
    /// than `MIN_KEY_CHARS`; the message never repeats the key.
    pub fn new(text: &str, label: &str) -> Result<SessionKey, String> {
        let norm = normalise(text);
        if norm.chars().count() < MIN_KEY_CHARS {
            return Err(format!("[LAB-020] a session key needs at least {MIN_KEY_CHARS} characters (spaces and - do not count): use the key the instructor made with similera-cli lab key new"));
        }
        let id = key_id_of(&norm);
        Ok(SessionKey { norm, id, label: label.trim().to_string() })
    }
    /// The key id: 4 Crockford base32 characters of SHA-256("similera-key-id\n" + key). Not secret; it says which key made a code.
    pub fn id(&self) -> &str { &self.id }
    /// The key as reports name it: "label (key id ABCD)" or "key id ABCD".
    pub fn name(&self) -> String { if self.label.is_empty() { format!("key id {}", self.id) } else { format!("{} (key id {})", self.label, self.id) } }
    /// Whether two keys are the same key (labels aside).
    pub fn same(&self, other: &SessionKey) -> bool { ct_eq(&self.norm, &other.norm) }
    /// The HMAC of a message with this key.
    pub fn mac(&self, msg: &[u8]) -> [u8; 32] { hmac_sha256(self.norm.as_bytes(), msg) }
}

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("SessionKey").field("id", &self.id).field("label", &self.label).finish_non_exhaustive() }
}

impl Drop for SessionKey {
    fn drop(&mut self) {
        // SAFETY: zeros are valid UTF-8; the String is not used again
        let b = unsafe { self.norm.as_mut_vec() };
        for x in b.iter_mut() { unsafe { std::ptr::write_volatile(x, 0) }; }
    }
}

fn key_id_of(norm: &str) -> String {
    let h = sha256(&[b"similera-key-id\n", norm.as_bytes()]);
    let v = u32::from_be_bytes([h[0], h[1], h[2], h[3]]);
    (0..4).map(|i| B32[((v >> (27 - 5 * i)) & 31) as usize] as char).collect()
}

/// The keys of a keys file or of pasted text: one key per line, optionally followed by whitespace and a label; empty lines and lines
/// starting with `#` are skipped; the same key twice is kept once. A short key is refused with its line number (LAB-020), never its text.
pub fn parse_keys(text: &str) -> Result<Vec<SessionKey>, String> {
    let mut out: Vec<SessionKey> = vec![];
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') { continue; }
        let (k, label) = match t.find(char::is_whitespace) { Some(i) => (&t[..i], t[i..].trim()), None => (t, "") };
        let key = SessionKey::new(k, label).map_err(|e| format!("line {}: {e}", n + 1))?;
        if !out.iter().any(|x| x.same(&key)) { out.push(key); }
    }
    Ok(out)
}

/// A new random session key, as printed: 16 Crockford base32 characters (80 bits) in groups of four, `XXXX-XXXX-XXXX-XXXX`.
pub fn generate() -> Result<String, String> {
    let mut b = [0u8; KEY_BYTES];
    os_random(&mut b)?;
    let v = b.iter().fold(0u128, |v, x| (v << 8) | *x as u128);
    let mut s = String::new();
    for i in 0..16 { if i > 0 && i % 4 == 0 { s.push('-'); } s.push(B32[((v >> (75 - 5 * i)) & 31) as usize] as char); }
    b.iter_mut().for_each(|x| *x = 0);
    Ok(s)
}

/// Fills `buf` from the operating system's random number generator: BCryptGenRandom with the system-preferred generator on Windows,
/// /dev/urandom elsewhere. No fallback to weaker sources: an error is returned instead.
pub fn os_random(buf: &mut [u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "bcrypt")]
        extern "system" { fn BCryptGenRandom(alg: *mut c_void, buf: *mut u8, len: u32, flags: u32) -> i32; }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
        let st = unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if st != 0 { return Err(format!("the system random number generator failed (BCryptGenRandom status 0x{:08x})", st as u32)); }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(buf)).map_err(|e| format!("cannot read /dev/urandom: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String { crate::pack::hex(b) }

    /// RFC 4231 test cases 1, 2, 3, 4, 6 and 7 for HMAC-SHA-256 (case 5 is a truncated output and is not used here).
    #[test]
    fn hmac_sha256_rfc4231() {
        let k4: Vec<u8> = (1u8..=25).collect();
        let cases: [(Vec<u8>, Vec<u8>, &str); 6] = [
            (vec![0x0b; 20], b"Hi There".to_vec(), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"),
            (b"Jefe".to_vec(), b"what do ya want for nothing?".to_vec(), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"),
            (vec![0xaa; 20], vec![0xdd; 50], "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"),
            (k4, vec![0xcd; 50], "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b"),
            (vec![0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"),
            (vec![0xaa; 131], b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.".to_vec(), "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2"),
        ];
        for (i, (k, m, want)) in cases.iter().enumerate() { assert_eq!(hex(&hmac_sha256(k, m)), *want, "RFC 4231 case {}", [1, 2, 3, 4, 6, 7][i]); }
    }

    /// Keys: short keys refused without repeating them; spelling (case, `-`, spaces, O/0, I/L/1) does not change the key or its id; the
    /// id is 4 base32 characters and differs between keys; Debug never shows the key.
    #[test]
    fn session_keys() {
        let e = SessionKey::new("abc-12 34", "").unwrap_err();
        assert!(e.contains("LAB-020") && !e.contains("abc"), "{e}");
        let a = SessionKey::new("7K3M-Q9TV-2XHD-8RWN", "Sec A2").unwrap();
        let b = SessionKey::new(" 7k3mq9tv 2xhd8rwn ", "").unwrap();
        assert_eq!(a.id(), b.id());
        assert_eq!(a.mac(b"m"), b.mac(b"m"));
        assert_eq!(SessionKey::new("0000-1111-2222", "").unwrap().id(), SessionKey::new("oooo-iiii-2222", "").unwrap().id(), "O as 0, I as 1");
        let c = SessionKey::new("7K3M-Q9TV-2XHD-8RWP", "").unwrap();
        assert_ne!(a.id(), c.id());
        assert_ne!(a.mac(b"m"), c.mac(b"m"));
        assert_eq!(a.id().len(), 4);
        assert!(a.id().bytes().all(|x| B32.contains(&x)));
        assert_eq!(a.name(), format!("Sec A2 (key id {})", a.id()));
        let dbg = format!("{a:?}");
        assert!(!dbg.contains("7K3M") && !dbg.contains("Q9TV") && dbg.contains(a.id()), "{dbg}");
        assert!(ct_eq("ABC", "ABC") && !ct_eq("ABC", "ABD") && !ct_eq("ABC", "AB"));
    }

    /// Keys files: comments, empty lines, labels after whitespace, a byte-order mark, duplicates kept once; a short key names its line.
    #[test]
    fn keys_file() {
        let t = "\u{feff}# lab 3, 2026-12-16\n\n7K3M-Q9TV-2XHD-8RWN   Sec A2 morning\n  # another\n7k3m q9tv\t2xhd 8rwn\nZZZZ-YYYY-XXXX-WWWW\n";
        // "7k3m q9tv ..." splits at the first space: key "7k3m" is too short
        let e = parse_keys(t).unwrap_err();
        assert!(e.starts_with("line 5:") && e.contains("LAB-020"), "{e}");
        let t = "\u{feff}# lab 3\n\n7K3M-Q9TV-2XHD-8RWN   Sec A2 morning\n7k3m-q9tv-2xhd-8rwn\nZZZZ-YYYY-XXXX-WWWW\n";
        let ks = parse_keys(t).unwrap();
        assert_eq!(ks.len(), 2, "the same key twice is kept once");
        assert_eq!(ks[0].label, "Sec A2 morning");
        assert_eq!(ks[1].label, "");
        assert!(parse_keys("# only comments\n").unwrap().is_empty());
    }

    /// Generated keys: 16 base32 characters in four groups, accepted as keys, and different each time (80 bits from the OS generator).
    #[test]
    fn generated_keys() {
        let a = generate().unwrap();
        let b = generate().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 19);
        assert!(a.split('-').all(|g| g.len() == 4 && g.bytes().all(|x| B32.contains(&x))), "{a}");
        assert!(SessionKey::new(&a, "").is_ok());
        let mut z = [0u8; 64];
        os_random(&mut z).unwrap();
        assert!(z.iter().any(|x| *x != 0));
    }
}
