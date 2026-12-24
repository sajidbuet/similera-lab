// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Checks of device packs and board packs that are about text and files, not about the manifest's shape (spec 5.1.6, GS-13):
//   * the template-line guard (PCK-022): every command of a Yosys template is on the list of known commands and no path leaves the folders a
//     template may use;
//   * containment (PCK-005): a file a pack names lies inside the pack folder and no component of its path is a symbolic link, junction or other
//     reparse point;
//   * the SVG allowlist of a board's drawing (PCK-020).
// Trust model (5.1.2): packs are trusted and ship with the program. These checks catch the mistakes of a pack's author; they are not a security
// boundary and the module says so wherever it could be read as one.
use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------------------------------------------------------ template guard

/// Yosys commands a template may use. The list is the commands of the shipped Artix-7 templates plus the ones a pack of another family is
/// likely to need; a command that is not here is refused (`PCK-022`) until the list is extended in a release.
pub const YOSYS_COMMANDS: &[&str] = &[
    "read_verilog", "read_slang", "hierarchy", "proc", "flatten", "opt", "opt_expr", "opt_clean", "opt_merge", "opt_dff", "opt_lut", "opt_lut_ins",
    "abc", "abc9", "clean", "techmap", "techmap_map", "dfflegalize", "dffinit", "stat", "tee", "check", "write_json", "write_verilog", "write_blif",
    "synth", "synth_xilinx", "synth_gowin", "synth_ice40", "synth_ecp5", "xilinx_srl", "xilinx_dffopt", "memory", "fsm", "share", "peepopt",
    "wreduce", "alumacc", "setattr", "splitnets", "autoname", "rename", "select", "ls", "design", "async2sync", "clk2fflogic", "setundef",
    "expose", "scratchpad", "tribuf",   // tribuf: the Artix-7 templates run it before synth_xilinx's CHECK (S31, 2026-12-16)
];
/// Commands that start another program or run code: refused even if somebody adds them to the list by mistake.
pub const YOSYS_FORBIDDEN: &[&str] = &["shell", "plugin", "script", "exec", "python", "tcl", "source", "history", "help", "cd", "ls_dir"];

const PATH_PLACEHOLDERS: &[&str] = &["json", "mapped", "stat", "build", "run", "pack", "project", "bundle", "fasm", "bit", "report", "xdc", "chipdb", "xray_db", "sim_models"];

/// Does a token look like a path (a place a command can write to or read from)?
fn looks_like_path(t: &str) -> bool {
    let b = t.as_bytes();
    t.contains('/') || t.contains('\\') || (b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic())
}

/// A token that names a file must start with a path placeholder or with `+/` (Yosys's own share folder) and must not climb out with `..`.
fn path_token_ok(t: &str) -> Result<(), String> {
    if t.split(['/', '\\']).any(|c| c == "..") { return Err(format!("`{t}` climbs out of its folder with `..`")); }
    if let Some(rest) = t.strip_prefix('{') {
        let name = rest.split('}').next().unwrap_or("");
        return if PATH_PLACEHOLDERS.contains(&name) { Ok(()) } else { Err(format!("`{t}` starts with `{{{name}}}`, which is not a path placeholder")) };
    }
    if t.starts_with("+/") { return Ok(()); }
    Err(format!("`{t}` is a path outside {{pack}}, {{project}}, {{build}}, {{run}} and {{bundle}}"))
}

/// Checks the text of a Yosys template. Returns `(line number, reason)` for every refused line (empty: all lines pass).
pub fn check_template(text: &str) -> Vec<(usize, String)> {
    let mut bad = vec![];
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        // Yosys splits a line at `;` as well
        for cmd in line.split(';').map(|c| c.trim()).filter(|c| !c.is_empty()) {
            let mut toks = cmd.split_whitespace();
            let first = toks.next().unwrap_or("");
            if first.starts_with('!') { bad.push((n + 1, "a line starting with `!` runs a shell command".into())); continue; }
            if first.starts_with('{') {
                if cmd != "{read_sources}" { bad.push((n + 1, format!("only the line `{{read_sources}}` may start with a placeholder, not `{cmd}`"))); }
                continue;
            }
            let name = first.to_ascii_lowercase();
            if YOSYS_FORBIDDEN.contains(&name.as_str()) { bad.push((n + 1, format!("`{first}` starts another program or runs a script"))); continue; }
            if !YOSYS_COMMANDS.contains(&name.as_str()) { bad.push((n + 1, format!("`{first}` is not on the list of known Yosys commands"))); continue; }
            let args: Vec<&str> = toks.collect();
            // output files: `tee -o <file>` and the `write_*` commands write only to a placeholder path
            if name == "tee" {
                if let Some(i) = args.iter().position(|a| *a == "-o" || *a == "-a") {
                    match args.get(i + 1) { Some(t) => if let Err(e) = path_token_ok(t) { bad.push((n + 1, e)); }, None => bad.push((n + 1, "`tee -o` has no file".into())) }
                }
            }
            if name.starts_with("write_") {
                match args.iter().rev().find(|a| !a.starts_with('-')) { Some(t) => if let Err(e) = path_token_ok(t) { bad.push((n + 1, e)); }, None => bad.push((n + 1, format!("`{first}` has no file"))) }
            }
            for t in &args { if *t != "-o" && looks_like_path(t) && !t.starts_with('-') { if let Err(e) = path_token_ok(t) { bad.push((n + 1, e)); } } }
        }
    }
    bad.dedup();
    bad
}

// ------------------------------------------------------------------------------------------------------------------------ containment

/// Is this a symbolic link, junction or other reparse point?
pub fn is_reparse(p: &Path) -> bool {
    let Ok(m) = crate::fsx::symlink_metadata(p) else { return false };
    if m.file_type().is_symlink() { return true; }
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; if m.file_attributes() & 0x400 != 0 { return true; } }
    false
}

/// `rel` names a file inside `dir`: no absolute path, drive letter or `..`, and no component below `dir` is a link, junction or reparse point.
/// `Ok(path)` also for a file that does not exist (the caller reports that separately).
pub fn contained(dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() || rel.contains(':') || rel.starts_with(['/', '\\']) || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("`{rel}` is outside the pack folder"));
    }
    let mut cur = dir.to_path_buf();
    for c in p.components() {
        cur.push(c);
        if !cur.fs_exists() && crate::fsx::symlink_metadata(&cur).is_err() { break; }
        if is_reparse(&cur) { return Err(format!("`{rel}` goes through a link or junction ({})", cur.display())); }
    }
    Ok(dir.join(p))
}

// ------------------------------------------------------------------------------------------------------------------------------ SVG

const SVG_ELEMENTS: &[&str] = &["svg", "g", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "text", "tspan", "defs", "title", "desc"];
const SVG_ATTRS: &[&str] = &[
    "id", "class", "d", "x", "y", "cx", "cy", "r", "rx", "ry", "x1", "y1", "x2", "y2", "width", "height", "viewBox", "transform", "fill", "stroke",
    "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "fill-opacity", "stroke-opacity", "points", "font-size", "font-family",
    "font-weight", "text-anchor", "dominant-baseline", "opacity", "style", "xmlns", "version", "preserveAspectRatio",
];

/// The drawing of a board must pass the allowlist (spec 5.1.6): elements and attributes of geometry, colour and text only. Returns one reason
/// per problem (empty: passes). Not a security boundary (5.1.2): it keeps a copied picture from carrying scripts or references.
pub fn check_svg(text: &str) -> Vec<String> {
    let mut bad: Vec<String> = vec![];
    let lower = text.to_ascii_lowercase();
    if lower.contains("<!doctype") { bad.push("a DOCTYPE declaration".into()); }
    if lower.contains("<![cdata[") { bad.push("a CDATA section".into()); }
    if lower.contains("data:") { bad.push("a `data:` URI".into()); }
    if lower.contains("javascript:") { bad.push("a `javascript:` URI".into()); }
    let b = text.as_bytes();
    let mut i = 0;
    let mut root_seen = false;
    while i < b.len() {
        if b[i] != b'<' { i += 1; continue; }
        if text[i..].starts_with("<!--") { i = text[i..].find("-->").map_or(b.len(), |j| i + j + 3); continue; }
        if text[i..].starts_with("<?") { i = text[i..].find("?>").map_or(b.len(), |j| i + j + 2); continue; }
        if text[i..].starts_with("<!") { i = text[i..].find('>').map_or(b.len(), |j| i + j + 1); continue; }
        // a tag: find its end, honouring quotes
        let mut j = i + 1;
        let mut q = 0u8;
        while j < b.len() {
            let c = b[j];
            if q != 0 { if c == q { q = 0; } } else if c == b'"' || c == b'\'' { q = c; } else if c == b'>' { break; }
            j += 1;
        }
        let inner = &text[i + 1..j.min(b.len())];
        i = j + 1;
        let inner = inner.trim_end_matches('/').trim();
        if inner.starts_with('/') { continue; }
        let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
        let name = &inner[..name_end];
        if !SVG_ELEMENTS.contains(&name) { bad.push(format!("the element <{name}>")); continue; }
        if !root_seen { root_seen = true; if name != "svg" { bad.push("the root element is not <svg>".into()); } }
        let mut rest = inner[name_end..].trim_start();
        while !rest.is_empty() {
            let Some(eq) = rest.find('=') else { bad.push(format!("an attribute without a value in <{name}>")); break };
            let attr = rest[..eq].trim();
            let after = rest[eq + 1..].trim_start();
            let quote = after.chars().next().unwrap_or(' ');
            if quote != '"' && quote != '\'' { bad.push(format!("the attribute `{attr}` of <{name}> is not quoted")); break; }
            let Some(end) = after[1..].find(quote) else { bad.push(format!("an unterminated value of `{attr}`")); break };
            let value = &after[1..1 + end];
            rest = after[end + 2..].trim_start();
            if !SVG_ATTRS.contains(&attr) { bad.push(format!("the attribute `{attr}` of <{name}>")); continue; }
            let lv = value.to_ascii_lowercase();
            if lv.contains("url(") || lv.contains("@import") || lv.contains("data:") || lv.contains("javascript:") { bad.push(format!("the value of `{attr}` in <{name}> (`url(`, `@import` or a URI)")); }
        }
    }
    bad.sort();
    bad.dedup();
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_templates_pass_the_guard() {
        for (n, t) in [("synth", include_str!("../../packs/artix7/synth.ys.tpl")), ("netlist", include_str!("../../packs/artix7/netlist.ys.tpl"))] {
            assert!(check_template(t).is_empty(), "{n}: {:?}", check_template(t));
        }
    }

    #[test]
    fn guard_refuses_shells_scripts_and_foreign_paths() {
        for (t, why) in [
            ("!echo hi", "shell"), ("shell dir", "shell"), ("plugin -i x", "script"), ("script evil.ys", "script"), ("frobnicate x", "list of known"),
            ("tee -o C:/out.txt stat", "outside"), ("tee -o ../x stat", "climbs"), ("write_json /tmp/x.json", "outside"), ("write_verilog -noattr", "no file"),
            ("{top}", "only the line"), ("stat; shell cmd", "shell"),
        ] {
            let bad = check_template(t);
            assert!(!bad.is_empty() && bad.iter().any(|(_, r)| r.contains(why)), "`{t}` -> {bad:?}");
        }
        assert!(check_template("{read_sources}\nwrite_json {json}\ntee -q -o {stat} stat # fine\nabc -luts 2:2,3,6:5,10,20\ntechmap -map +/xilinx/lut_map.v").is_empty());
    }

    #[test]
    fn containment_refuses_outside_and_links() {
        let d = crate::fsx::temp_dir().join(format!("similera-contain-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(d.join("a")).unwrap();
        crate::fsx::write(d.join("a").join("f.txt"), "x").unwrap();
        assert!(contained(&d, "a/f.txt").is_ok());
        for bad in ["../x", "/abs", "C:\\x", "", "a/../../x"] { assert!(contained(&d, bad).is_err(), "{bad}"); }
        // a directory junction (Windows) or symlink inside the pack is refused
        let outside = crate::fsx::temp_dir().join(format!("similera-contain-out-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&outside);
        crate::fsx::create_dir_all(&outside).unwrap();
        crate::fsx::write(outside.join("g.txt"), "y").unwrap();
        #[cfg(windows)]
        { let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(d.join("link")).arg(&outside).output().map_or(false, |o| o.status.success());
          if ok { assert!(contained(&d, "link/g.txt").is_err(), "junction not refused"); } else { eprintln!("junction test skipped: mklink /J unavailable"); } }
        #[cfg(not(windows))]
        { if std::os::unix::fs::symlink(&outside, d.join("link")).is_ok() { assert!(contained(&d, "link/g.txt").is_err()); } }
        let _ = crate::fsx::remove_dir_all(&d);
        let _ = crate::fsx::remove_dir_all(&outside);
    }

    #[test]
    fn svg_allowlist() {
        let ok = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="100" height="100"><g id="a"><rect x="1" y="1" width="3" height="3" fill="#123456"/><text x="2" y="2" font-size="3">LED</text></g></svg>"##;
        assert!(check_svg(ok).is_empty(), "{:?}", check_svg(ok));
        for (t, why) in [
            (r#"<svg><script>alert(1)</script></svg>"#, "<script>"), (r#"<svg><foreignObject/></svg>"#, "foreignObject"), (r##"<svg><use href="#a"/></svg>"##, "<use>"),
            (r#"<svg><image href="data:image/png;base64,AAAA"/></svg>"#, "data:"), (r#"<svg onload="x()"></svg>"#, "onload"),
            (r#"<svg><rect style="fill:url(#g)"/></svg>"#, "url("), (r#"<svg><style>@import 'x';</style></svg>"#, "<style>"),
            (r#"<svg><rect xlink:href="x"/></svg>"#, "xlink:href"),
        ] {
            let bad = check_svg(t);
            assert!(bad.iter().any(|r| r.contains(why)), "`{t}` -> {bad:?}");
        }
    }
}
