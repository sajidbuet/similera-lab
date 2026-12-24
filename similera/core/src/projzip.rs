// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! Open a project from a zip (SIMILERA Web, report 78): the reverse of `archive::write`. A zip that holds one project (its `similera.proj`
//! at the top or inside one top folder, as Archive Project writes it) is unpacked into a new folder under `parent` and that folder returned.
//! Reading uses the zip reader of `datapack` (stored and deflate, CRC checked); every file goes through `fsx`, so it works on the desktop and
//! in the browser's virtual file system. Unsafe entry names (absolute, `..`, drive letters) refuse the whole zip; nothing is written then.

use crate::archive::{ARCHIVE_MAX_TOTAL, MANIFEST};
use crate::datapack::Source;
use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

/// At most this many files in one project zip.
pub const MAX_FILES: usize = 20_000;

/// A safe relative path inside the zip, as its `/`-separated parts; `None` for a name that could leave the folder.
fn safe_parts(name: &str) -> Option<Vec<&str>> {
    let n = name.trim_end_matches('/');
    if n.is_empty() || n.starts_with('/') || n.starts_with('\\') || n.contains('\\') || n.contains(':') { return None; }
    let parts: Vec<&str> = n.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") { return None; }
    Some(parts)
}

/// A folder name made from `s`: letters, digits, `-`, `_` and `.` kept, other characters `_`; never empty.
fn folder_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let t = t.trim_matches('.').to_string();
    if t.is_empty() { "project".into() } else { t }
}

/// Unpacks the project zip `zip` into a new folder under `parent` (named like the zip's top folder, else like the zip file; `-2`, `-3`, ...
/// when taken) and returns that folder. The archive manifest (`ARCHIVE-MANIFEST.txt`) is not unpacked: the folder is the project as it was.
pub fn unpack(zip: &Path, parent: &Path) -> Result<PathBuf, String> {
    let src = Source::open(zip).map_err(|e| format!("cannot read {}: {e}", zip.display()))?;
    if !src.is_zip { return Err(format!("{} is not a zip file", zip.display())); }
    let mut files = vec![];
    for e in &src.entries {
        if e.path.ends_with('/') { continue; }
        let parts = safe_parts(&e.path).ok_or_else(|| format!("the zip holds an unsafe file name ({}): not opened", e.path))?;
        files.push((parts.iter().map(|s| s.to_string()).collect::<Vec<String>>(), e));
    }
    if files.len() > MAX_FILES { return Err(format!("the zip holds more than {MAX_FILES} files: not opened")); }
    // where the project file is: at the top, or in one top folder that holds everything
    let top_proj = files.iter().any(|(p, _)| p.len() == 1 && p[0] == "similera.proj");
    let first = files.first().map(|(p, _)| p[0].clone()).unwrap_or_default();
    let one_folder = !files.is_empty() && files.iter().all(|(p, _)| p.len() > 1 && p[0] == first);
    let (strip, base) = if top_proj {
        (0, zip.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())
    } else if one_folder && files.iter().any(|(p, _)| p.len() == 2 && p[1] == "similera.proj") {
        (1, first.clone())
    } else {
        return Err(format!("{} holds no SIMILERA project (no similera.proj at the top or in one top folder)", zip.display()));
    };
    let total: u64 = files.iter().map(|(_, e)| e.size).sum();
    if total > ARCHIVE_MAX_TOTAL { return Err(format!("the project is larger than {} MB: not opened", ARCHIVE_MAX_TOTAL / (1024 * 1024))); }
    let base = folder_name(&base);
    let mut dir = parent.join(&base);
    let mut k = 2;
    while dir.fs_exists() { dir = parent.join(format!("{base}-{k}")); k += 1; }
    let write_all = || -> Result<(), String> {
        for (parts, e) in &files {
            let rel = &parts[strip..];
            if rel.len() == 1 && rel[0] == MANIFEST { continue; }
            let mut out = dir.clone();
            for c in rel { out.push(c); }
            if let Some(p) = out.parent() { crate::fsx::create_dir_all(p).map_err(|er| format!("cannot create {}: {er}", p.display()))?; }
            let mut data = Vec::with_capacity(e.size as usize);
            src.read(e, None, &mut |b| { data.extend_from_slice(b); Ok(()) }).map_err(|er| format!("cannot unpack {}: {er}", e.path))?;
            crate::fsx::write(&out, &data).map_err(|er| format!("cannot write {}: {er}", out.display()))?;
        }
        Ok(())
    };
    crate::fsx::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    if let Err(e) = write_all() { let _ = crate::fsx::remove_dir_all(&dir); return Err(e); }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datapack::build::zip_of;

    fn tmp(tag: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("projzip_{tag}_{}", crate::plat::pid())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }

    #[test]
    fn an_archived_project_unpacks_to_the_same_files_without_the_manifest() {
        let t = tmp("rt");
        let p = t.join("lab3");
        crate::fsx::create_dir_all(p.join("mem")).unwrap();
        crate::fsx::write(p.join("similera.proj"), "format=1\nname=lab3\ntop=cnt\npart=xc7a100tcsg324-1\n").unwrap();
        crate::fsx::write(p.join("cnt.v"), "module cnt; endmodule\n").unwrap();
        crate::fsx::write(p.join("mem").join("rom.hex"), "00\n").unwrap();
        let z = t.join("lab3.zip");
        crate::archive::write(&p, &z, crate::archive::Opts::default()).unwrap();
        let out = t.join("open");
        let d = unpack(&z, &out).unwrap();
        assert_eq!(d, out.join("lab3"));
        assert_eq!(crate::fsx::read_to_string(d.join("cnt.v")).unwrap(), "module cnt; endmodule\n");
        assert_eq!(crate::fsx::read_to_string(d.join("mem").join("rom.hex")).unwrap(), "00\n");
        assert!(!d.join(MANIFEST).fs_exists());
        // a second time: a new folder, the first one is kept
        assert_eq!(unpack(&z, &out).unwrap(), out.join("lab3-2"));
        let _ = crate::fsx::remove_dir_all(&t);
    }

    #[test]
    fn a_flat_zip_takes_the_zip_name_and_unsafe_or_foreign_zips_are_refused() {
        let t = tmp("flat");
        let z = t.join("my proj.zip");
        crate::fsx::write(&z, zip_of(&[("similera.proj".into(), b"format=1\n".to_vec()), ("a.v".into(), b"x".to_vec())], true, b"")).unwrap();
        let d = unpack(&z, &t.join("o")).unwrap();
        assert_eq!(d.file_name().unwrap().to_string_lossy(), "my_proj");
        assert!(d.join("a.v").fs_is_file());
        let bad = t.join("bad.zip");
        crate::fsx::write(&bad, zip_of(&[("p/similera.proj".into(), b"f".to_vec()), ("p/../../evil.v".into(), b"x".to_vec())], false, b"")).unwrap();
        assert!(unpack(&bad, &t.join("o2")).unwrap_err().contains("unsafe"));
        assert!(!t.join("o2").join("p").fs_exists(), "nothing written");
        let none = t.join("none.zip");
        crate::fsx::write(&none, zip_of(&[("a/x.v".into(), b"x".to_vec()), ("b/y.v".into(), b"y".to_vec())], false, b"")).unwrap();
        assert!(unpack(&none, &t.join("o3")).unwrap_err().contains("no SIMILERA project"));
        let _ = crate::fsx::remove_dir_all(&t);
    }
}
