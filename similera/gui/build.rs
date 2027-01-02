// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Embeds assets/similera.ico (assets/similera-lab.ico in the Lab edition, S-01) as the executable's file icon with windres (MinGW), without a build dependency.
// If windres is not on PATH the build still succeeds (the window icon is set at run time); a warning says so.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.rc");
    println!("cargo:rerun-if-changed=assets/similera.ico");
    // A pre-release has icons of its own with the word ALPHA or BETA (assets/make-alpha-icons.py); the version decides which.
    let v = env!("CARGO_PKG_VERSION");
    let (stage, stage_name) = if !v.contains('-') { ("", "") } else if v.contains("-alpha") { ("-alpha", " Alpha") } else { ("-beta", " Beta") };
    let lab = std::env::var_os("CARGO_FEATURE_LAB").is_some();
    let stem = format!("{}{stage}", if lab { "similera-lab" } else { "similera" });
    for s in ["similera", "similera-lab", "similera-alpha", "similera-lab-alpha", "similera-beta", "similera-lab-beta"] { println!("cargo:rerun-if-changed=assets/{s}.ico"); }
    // the window's own icon at 100, 150 and 200 % (src/main.rs, app_icon); the released icon is one picture that Windows reduces
    for n in [32, 48, 64] { println!("cargo:rustc-env=SIMILERA_ICON_{n}={stem}-icon-{}.png", if stage.is_empty() { 64 } else { n }); }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let out: PathBuf = std::env::var_os("OUT_DIR").map(PathBuf::from).unwrap_or_default();
    let obj = out.join("similera-icon.o");
    // The icon plus a version resource, so Windows (Task Manager, a pinned taskbar button, file Properties) names the edition:
    // "SIMILERA Lab" when the Cargo feature `lab` is on (DEC-120), else "SIMILERA".
    let (product, ver) = if lab { (format!("SIMILERA Lab{stage_name}"), format!("{v}+lab")) } else { (format!("SIMILERA{stage_name}"), v.to_string()) };
    let num = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
    let nums = format!("{},{},{},0", num("CARGO_PKG_VERSION_MAJOR"), num("CARGO_PKG_VERSION_MINOR"), num("CARGO_PKG_VERSION_PATCH"));
    let ico = std::env::current_dir().unwrap_or_default().join("assets").join(format!("{stem}.ico")).display().to_string().replace('\\', "/");
    let rc = out.join("similera-app.rc");
    let text = format!("1 ICON \"{ico}\"\n1 VERSIONINFO\nFILEVERSION {nums}\nPRODUCTVERSION {nums}\nFILEOS 0x40004\nFILETYPE 0x1\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904B0\"\n  BEGIN\n   VALUE \"FileDescription\", \"{product}\"\n   VALUE \"ProductName\", \"{product}\"\n   VALUE \"FileVersion\", \"{ver}\"\n   VALUE \"ProductVersion\", \"{ver}\"\n   VALUE \"LegalCopyright\", \"Copyright (c) 2026 Sajid Muhaimin Choudhury.\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n");
    if std::fs::write(&rc, text).is_err() { println!("cargo:warning=could not write {}", rc.display()); return; }
    let mut names: Vec<String> = Vec::new();
    if let Ok(w) = std::env::var("WINDRES") { names.push(w); }
    names.push("windres".into());
    names.push("x86_64-w64-mingw32-windres".into());
    if let Some(h) = std::env::var_os("USERPROFILE") { names.push(PathBuf::from(h).join("scoop/apps/mingw/current/bin/windres.exe").display().to_string()); }
    for n in names {
        let r = Command::new(n).current_dir("assets").args(["-O", "coff", "-i"]).arg(&rc).arg("-o").arg(&obj).status();
        if matches!(r, Ok(s) if s.success()) {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
            return;
        }
    }
    println!("cargo:warning=windres not found: the executable has no file icon (the window icon is still set at run time)");
}

