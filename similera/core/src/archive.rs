// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-06 (report 64): Archive Project. One zip of a project for submission or hand-over: every file of the project folder except what the flow
// makes again (build/, generated waveforms and simulator files, older archives), with a manifest of sizes and SHA-256 sums so a marker can check that
// the archive is complete. Run folders (runs/) are added only on request, without their waveform dumps. Writer: datapack::build::zip_of (deflate);
// no Zip64, so the archive is refused above ARCHIVE_MAX_TOTAL.
use crate::fsx::PathExt as _;
use crate::datapack::build::zip_of;
use crate::pack::sha256_hex;
use std::path::{Path, PathBuf};

/// A file larger than this is left out and listed (a source or memory file is far smaller; a large file is a dump or a copied tool output).
pub const ARCHIVE_MAX_FILE: u64 = 20 * 1024 * 1024;
/// The zip writer has no Zip64: the total must stay well under 4 GiB.
pub const ARCHIVE_MAX_TOTAL: u64 = 1024 * 1024 * 1024;
/// Name of the manifest inside the archive (under the project folder name).
pub const MANIFEST: &str = "ARCHIVE-MANIFEST.txt";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Opts { pub with_runs: bool }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// the zip that was written
    pub path: PathBuf,
    /// files stored (the manifest not counted) and their total size before compression
    pub files: usize,
    pub bytes: u64,
    /// files left out on purpose, with the reason (too large, a link)
    pub skipped: Vec<(String, String)>,
}

/// Extensions the flow or the simulator makes again: never archived.
fn generated(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [".vcd", ".fst", ".vvp", ".zip", ".tmp"].iter().any(|e| l.ends_with(e))
}

/// The files to archive, as (path inside the project folder with `/`, absolute path), sorted; and the files left out with a reason.
pub fn select(dir: &Path, o: Opts) -> Result<(Vec<(String, PathBuf)>, Vec<(String, String)>), String> {
    let mut keep = vec![];
    let mut skipped = vec![];
    fn walk(dir: &Path, rel: &str, depth: usize, o: Opts, keep: &mut Vec<(String, PathBuf)>, skipped: &mut Vec<(String, String)>) -> Result<(), String> {
        let rd = crate::fsx::read_dir(dir).map_err(|e| format!("cannot read folder {}: {e}", dir.display()))?;
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let name = e.file_name().to_string_lossy().to_string();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let Ok(md) = crate::fsx::symlink_metadata(e.path()) else { continue };
            if md.file_type().is_symlink() || crate::datapack::is_reparse_point(&md) { skipped.push((r, "a link or junction (not followed)".into())); continue; }
            if name.starts_with('.') && name != ".gitignore" { continue; }
            if md.is_dir() {
                let top = rel.is_empty();
                if top && name.eq_ignore_ascii_case("build") { continue; }
                if top && name.eq_ignore_ascii_case("runs") && !o.with_runs { continue; }
                if depth >= 8 { skipped.push((r, "folder nested too deep".into())); continue; }
                walk(&e.path(), &r, depth + 1, o, keep, skipped)?;
            } else if md.is_file() {
                if generated(&name) { continue; }
                if md.len() > ARCHIVE_MAX_FILE { skipped.push((r, format!("{} MB, larger than {} MB", md.len() / (1024 * 1024), ARCHIVE_MAX_FILE / (1024 * 1024)))); continue; }
                keep.push((r, e.path()));
            }
        }
        Ok(())
    }
    if !dir.join("similera.proj").fs_is_file() { return Err(format!("{} is not a SIMILERA project folder (no similera.proj)", dir.display())); }
    walk(dir, "", 0, o, &mut keep, &mut skipped)?;
    Ok((keep, skipped))
}

/// `<project>-YYYYMMDD-HHMM.zip`
pub fn default_name(dir: &Path) -> String {
    let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    let t = crate::timeutil::now();
    format!("{base}-{:04}{:02}{:02}-{:02}{:02}.zip", t.y, t.mo, t.d, t.h, t.mi)
}

/// Writes the archive of the project in `dir` to `dest`. Entries sit under one folder named like the project folder, so unzipping gives the project
/// folder back; the manifest lists every stored file with its size and SHA-256 and every file left out with the reason.
pub fn write(dir: &Path, dest: &Path, o: Opts) -> Result<Summary, String> {
    let (entries, skipped) = read_selected(dir, o, Some(dest))?;
    write_data(dir, dest, o, entries, skipped)
}

/// The selected files read once, as (path inside the project folder with `/`, bytes), with the files left out; `skip`: a file not to read
/// (the zip being written, when it sits inside the project). Make Submission hashes these bytes and zips the same bytes (report 76 fix a).
pub fn read_selected(dir: &Path, o: Opts, skip: Option<&Path>) -> Result<(Vec<(String, Vec<u8>)>, Vec<(String, String)>), String> {
    let (keep, skipped) = select(dir, o)?;
    let mut v = vec![];
    let mut total = 0u64;
    for (rel, abs) in keep {
        if skip.and_then(|d| d.fs_canonicalize().ok()).zip(abs.fs_canonicalize().ok()).map_or(false, |(a, b)| a == b) { continue; }
        let data = crate::fsx::read(&abs).map_err(|e| format!("cannot read {rel}: {e}"))?;
        total += data.len() as u64;
        if total > ARCHIVE_MAX_TOTAL { return Err(format!("the project is larger than {} MB: not archived", ARCHIVE_MAX_TOTAL / (1024 * 1024))); }
        v.push((rel, data));
    }
    Ok((v, skipped))
}

/// Writes the archive of `entries` (from `read_selected`, possibly with files added) to `dest`, with the manifest.
pub fn write_data(dir: &Path, dest: &Path, o: Opts, entries: Vec<(String, Vec<u8>)>, skipped: Vec<(String, String)>) -> Result<Summary, String> {
    let base = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    let mut total = 0u64;
    let mut man = format!("SIMILERA project archive\nproject folder: {base}\nwritten: {}\nrun folders: {}\n\nsize\tsha256\tpath\n", crate::timeutil::now().iso(), if o.with_runs { "included (without waveform dumps)" } else { "not included" });
    for (rel, data) in entries {
        total += data.len() as u64;
        man.push_str(&format!("{}\t{}\t{rel}\n", data.len(), sha256_hex(&data)));
        files.push((format!("{base}/{rel}"), data));
    }
    if !skipped.is_empty() {
        man.push_str("\nleft out\n");
        for (p, why) in &skipped { man.push_str(&format!("{p}\t{why}\n")); }
    }
    let n = files.len();
    files.push((format!("{base}/{MANIFEST}"), man.into_bytes()));
    let zip = zip_of(&files, true, b"SIMILERA project archive");
    if let Some(p) = dest.parent() { if !p.as_os_str().is_empty() { crate::fsx::create_dir_all(p).map_err(|e| format!("cannot create {}: {e}", p.display()))?; } }
    // write to a temporary name first, so a failed write never leaves half an archive under the final name
    let tmp = dest.with_extension("zip.part");
    crate::fsx::write(&tmp, &zip).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    crate::fsx::rename(&tmp, dest).map_err(|e| { let _ = crate::fsx::remove_file(&tmp); format!("cannot write {}: {e}", dest.display()) })?;
    Ok(Summary { path: dest.to_path_buf(), files: n, bytes: total, skipped })
}

/// One line for the Messages panel and the command line.
pub fn describe(s: &Summary) -> String {
    let kb = (s.bytes + 1023) / 1024;
    let left = if s.skipped.is_empty() { String::new() } else { format!("; left out: {}", s.skipped.iter().map(|(p, w)| format!("{p} ({w})")).collect::<Vec<_>>().join(", ")) };
    format!("Archived {} file(s), {kb} KB, to {}{left}", s.files, s.path.display())
}

/// `similera-cli archive <project-dir> [--out <file.zip>] [--with-runs]`: exit 0 written, 1 refused or failed, 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|x| !x.starts_with("--")) else { eprintln!("usage: similera-cli archive <project-dir> [--out <file.zip>] [--with-runs]"); return 2 };
    let dir = match crate::fsx::canonicalize(dir) { Ok(d) => PathBuf::from(d.display().to_string().trim_start_matches(r"\\?\")), Err(e) => { eprintln!("cannot open {dir}: {e}"); return 1 } };
    let out = a.iter().position(|x| x == "--out").and_then(|i| a.get(i + 1)).map(PathBuf::from)
        .unwrap_or_else(|| dir.parent().unwrap_or(&dir).join(default_name(&dir)));
    match write(&dir, &out, Opts { with_runs: a.iter().any(|x| x == "--with-runs") }) {
        Ok(s) => { println!("{}", describe(&s)); 0 }
        Err(e) => { eprintln!("Error: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datapack::Source;

    fn tmp(tag: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("archive_{tag}_{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); d }

    fn project(d: &Path) {
        crate::fsx::create_dir_all(d.join("mem")).unwrap();
        crate::fsx::create_dir_all(d.join("build")).unwrap();
        crate::fsx::create_dir_all(d.join("runs").join("20261208-120000")).unwrap();
        crate::fsx::create_dir_all(d.join(".git")).unwrap();
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=p\ntop=cnt\npart=xc7a100tcsg324-1\n").unwrap();
        crate::fsx::write(d.join("cnt.sv"), "module cnt; endmodule\n").unwrap();
        crate::fsx::write(d.join("tb_cnt.sv"), "module tb_cnt; endmodule\n").unwrap();
        crate::fsx::write(d.join("board.xdc"), "# pins\n").unwrap();
        crate::fsx::write(d.join(".gitignore"), "build/\n").unwrap();
        crate::fsx::write(d.join("mem").join("prog.hex"), "00\n01\n").unwrap();
        crate::fsx::write(d.join("tb.vcd"), "$date\n").unwrap();
        crate::fsx::write(d.join("old-20261201-0900.zip"), "PK").unwrap();
        crate::fsx::write(d.join("build").join("cnt.bit"), "bits").unwrap();
        crate::fsx::write(d.join("runs").join("20261208-120000").join("run.json"), "{}").unwrap();
        crate::fsx::write(d.join("runs").join("20261208-120000").join("sim.vcd"), "$date\n").unwrap();
        crate::fsx::write(d.join(".git").join("HEAD"), "ref").unwrap();
    }

    fn read_back(zip: &Path) -> Vec<(String, Vec<u8>)> {
        let s = Source::open(zip).unwrap();
        let mut out = vec![];
        for e in &s.entries { let mut b = vec![]; s.read(e, None, &mut |x| { b.extend_from_slice(x); Ok(()) }).unwrap(); out.push((e.path.clone(), b)); }
        out.sort();
        out
    }

    #[test]
    fn sources_constraints_memory_files_and_the_project_file_are_archived_and_generated_files_are_not() {
        let d = tmp("sel");
        project(&d);
        let (keep, _) = select(&d, Opts::default()).unwrap();
        let names: Vec<&str> = keep.iter().map(|(r, _)| r.as_str()).collect();
        assert_eq!(names, vec![".gitignore", "board.xdc", "cnt.sv", "mem/prog.hex", "similera.proj", "tb_cnt.sv"]);
        let (keep, _) = select(&d, Opts { with_runs: true }).unwrap();
        let names: Vec<&str> = keep.iter().map(|(r, _)| r.as_str()).collect();
        assert!(names.contains(&"runs/20261208-120000/run.json") && !names.iter().any(|n| n.ends_with(".vcd")), "runs on request, without dumps: {names:?}");
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn the_archive_reads_back_byte_for_byte_with_a_manifest_of_sha256_sums() {
        let d = tmp("rt");
        project(&d);
        let out = crate::fsx::temp_dir().join(format!("archive_rt_{}.zip", std::process::id()));
        let s = write(&d, &out, Opts::default()).unwrap();
        assert_eq!(s.files, 6);
        let back = read_back(&out);
        let base = d.file_name().unwrap().to_string_lossy().to_string();
        for (r, abs) in select(&d, Opts::default()).unwrap().0 {
            let want = crate::fsx::read(&abs).unwrap();
            let got = back.iter().find(|(p, _)| *p == format!("{base}/{r}")).map(|(_, b)| b.clone());
            assert_eq!(got.as_deref(), Some(want.as_slice()), "{r}");
        }
        let man = back.iter().find(|(p, _)| p.ends_with(MANIFEST)).map(|(_, b)| String::from_utf8_lossy(b).to_string()).unwrap();
        assert!(man.contains(&format!("{}\tcnt.sv", sha256_hex(b"module cnt; endmodule\n"))), "{man}");
        assert!(!out.with_extension("zip.part").fs_exists(), "no temporary file is left");
        assert!(describe(&s).starts_with("Archived 6 file(s)"));
        let _ = crate::fsx::remove_file(&out);
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn a_large_file_is_left_out_and_listed_and_a_non_project_folder_is_refused() {
        let d = tmp("big");
        project(&d);
        let f = crate::fsx::File::create(d.join("huge.dat")).unwrap();
        f.set_len(ARCHIVE_MAX_FILE + 1).unwrap();
        let out = crate::fsx::temp_dir().join(format!("archive_big_{}.zip", std::process::id()));
        let s = write(&d, &out, Opts::default()).unwrap();
        assert_eq!(s.skipped.len(), 1);
        assert!(s.skipped[0].0 == "huge.dat" && describe(&s).contains("left out: huge.dat"), "{:?}", s.skipped);
        let man = read_back(&out).into_iter().find(|(p, _)| p.ends_with(MANIFEST)).map(|(_, b)| String::from_utf8_lossy(&b).to_string()).unwrap();
        assert!(man.contains("left out\nhuge.dat"), "{man}");
        let _ = crate::fsx::remove_file(&out);
        crate::fsx::remove_file(d.join("similera.proj")).unwrap();
        assert!(write(&d, &out, Opts::default()).unwrap_err().contains("not a SIMILERA project folder"));
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn the_default_name_is_the_folder_name_and_the_time() {
        let n = default_name(Path::new("C:/labs/lab3_counter"));
        assert!(n.starts_with("lab3_counter-") && n.ends_with(".zip") && n.len() == "lab3_counter-".len() + 13 + 4, "{n}");
    }
}
