// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Tools of the bundle (Yosys, nextpnr...) are MinGW programs that read their command line as narrow (ANSI) text: measured on this PC, Yosys cannot open a log
// file whose path holds a non-ASCII letter (`Übung`, `ä`, a Bengali or Japanese name), while spaces, `&` and `%` are fine (docs/research/measurements/
// gui-specs/pathprobe). A project in such a folder is therefore reached through an ASCII-only directory junction (`C:\Users\Public\similera-alias\<hash>`),
// which needs no administrator rights; the files stay where they are. Unsafe code: three kernel32 calls to set the junction (no extra crate).
#[cfg(windows)] use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

pub fn is_ascii_path(p: &Path) -> bool { p.to_string_lossy().chars().all(|c| c.is_ascii()) }

/// 64-bit FNV-1a of the path text: names the alias, stable between runs.
fn hash(s: &str) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for b in s.to_lowercase().bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } h }

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    type Handle = *mut core::ffi::c_void;
    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sec: *mut core::ffi::c_void, disp: u32, flags: u32, template: Handle) -> Handle;
        fn DeviceIoControl(h: Handle, code: u32, inb: *const u8, inlen: u32, outb: *mut u8, outlen: u32, ret: *mut u32, ov: *mut core::ffi::c_void) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    fn wide(p: &str) -> Vec<u16> { std::ffi::OsStr::new(p).encode_wide().collect() }

    /// Makes the (existing, empty) folder `link` a junction to `target` (an absolute local path).
    pub fn make_junction(link: &Path, target: &Path) -> std::io::Result<()> {
        let t = target.to_string_lossy().trim_end_matches('\\').to_string();
        let sub: Vec<u16> = wide(&format!("\\??\\{t}"));
        let print: Vec<u16> = wide(&t);
        let mut path_buf: Vec<u8> = vec![];
        for c in sub.iter().chain([0u16].iter()).chain(print.iter()).chain([0u16].iter()) { path_buf.extend_from_slice(&c.to_le_bytes()); }
        let data_len = (8 + path_buf.len()) as u16;
        let mut buf: Vec<u8> = vec![];
        buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        buf.extend_from_slice(&data_len.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());                                   // substitute name offset
        buf.extend_from_slice(&((sub.len() * 2) as u16).to_le_bytes());               // substitute name length (without the NUL)
        buf.extend_from_slice(&(((sub.len() + 1) * 2) as u16).to_le_bytes());         // print name offset
        buf.extend_from_slice(&((print.len() * 2) as u16).to_le_bytes());             // print name length
        buf.extend_from_slice(&path_buf);
        let mut name = wide(&link.to_string_lossy()); name.push(0);
        // SAFETY: plain Win32 calls with buffers that live for the whole call; the handle is closed on every path.
        unsafe {
            let h = CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, core::ptr::null_mut(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, core::ptr::null_mut());
            if h as isize == -1 { return Err(std::io::Error::last_os_error()); }
            let mut ret = 0u32;
            let ok = DeviceIoControl(h, FSCTL_SET_REPARSE_POINT, buf.as_ptr(), buf.len() as u32, core::ptr::null_mut(), 0, &mut ret, core::ptr::null_mut());
            let e = std::io::Error::last_os_error();
            CloseHandle(h);
            if ok == 0 { return Err(e); }
        }
        Ok(())
    }
}

/// Folders that exist on every Windows PC, are writable by every user and have an ASCII path (the user's temp folder may not).
fn alias_roots() -> Vec<PathBuf> {
    let mut v = vec![];
    for k in ["PUBLIC", "ProgramData", "SystemDrive"] {
        if let Ok(x) = std::env::var(k) { let p = if k == "SystemDrive" { PathBuf::from(format!("{x}\\")) } else { PathBuf::from(x) }; if is_ascii_path(&p) { v.push(p.join("similera-alias")); } }
    }
    v
}

/// The ASCII-only path through which the tools reach `dir`: `None` when `dir` is already ASCII (or no alias can be made: the flow then uses `dir` and a
/// tool may fail with a clear log line). The alias is reused if it already exists.
pub fn alias_for(dir: &Path) -> Option<PathBuf> {
    if is_ascii_path(dir) { return None; }
    #[cfg(windows)]
    {
        let abs = if dir.is_absolute() { dir.to_path_buf() } else { crate::fsx::current_dir().ok()?.join(dir) };
        // `\\?\C:\...` (verbatim) paths become plain ones
        let abs = PathBuf::from(abs.to_string_lossy().trim_start_matches("\\\\?\\").to_string());
        let key = format!("{:016x}", hash(&abs.to_string_lossy()));
        for root in alias_roots() {
            let link = root.join(&key);
            if link.join(".").fs_exists() { return Some(link); }
            if crate::fsx::create_dir_all(&root).is_err() { continue; }
            if crate::fsx::create_dir(&link).is_err() { continue; }
            match win::make_junction(&link, &abs) { Ok(()) if link.join(".").fs_exists() => return Some(link), _ => { let _ = crate::fsx::remove_dir(&link); } }
        }
    }
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn ascii_check_and_hash() {
        assert!(is_ascii_path(Path::new("C:\\Users\\Public\\a b & c%")));
        assert!(!is_ascii_path(Path::new("C:\\Übung")) && !is_ascii_path(Path::new("D:\\日本")));
        assert_eq!(hash("C:\\A"), hash("c:\\a"));
        assert_ne!(hash("C:\\A"), hash("C:\\B"));
        assert!(alias_for(Path::new("C:\\plain\\path")).is_none());
    }

    #[test]
    fn a_non_ascii_folder_is_reached_through_an_ascii_junction() {
        let d = crate::fsx::temp_dir().join(format!("similera-ü-alias-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(d.join("sub ä")).unwrap();
        crate::fsx::write(d.join("sub ä").join("f.txt"), "hello").unwrap();
        let dir = d.join("sub ä");
        let a = alias_for(&dir).expect("an alias is made");
        assert!(is_ascii_path(&a), "{}", a.display());
        assert_eq!(crate::fsx::read_to_string(a.join("f.txt")).unwrap(), "hello");
        crate::fsx::write(a.join("g.txt"), "via alias").unwrap();
        assert_eq!(crate::fsx::read_to_string(dir.join("g.txt")).unwrap(), "via alias", "writes through the alias land in the real folder");
        assert_eq!(alias_for(&dir), Some(a.clone()), "the alias is reused");
        // removing the junction must not remove the folder it points to
        crate::fsx::remove_dir(&a).unwrap();
        assert!(dir.join("f.txt").fs_exists());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}
