// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// The lab notebook, report 75 stage P3 (author's go 2026-12-13). The lab file (`lab.simlab`) holds the instructor's cells; the student's
// answers are kept beside it in `lab-answers.json` (author 2026-12-13: a separate file, so the lab file and its published hash never
// change). The answers file is a project file like any other: it goes into the submission zip and into the design fingerprint, so the
// submission code covers it, and SUBMISSION.txt names its SHA-256 on a line of its own (the author asked that its hash reach the zip).
// Check Lab leaves it out of its own fingerprint (`lab::practice_fingerprint`), so writing an answer does not make a practice result old.
//
// The report (`lab-report.html`) is made from the project as it is: the cells in order, the answers, the steps ticked, the last Check Lab
// results and the run log (information only). It is a page a TA opens, built from a student's text, so it is sanitised (report 75 section
// 3.5): Markdown through pulldown-cmark with raw HTML dropped (pulldown-cmark would write it unescaped), links kept only for http, https
// and mailto, images only from files inside the project (PNG, JPEG, GIF), embedded as data URLs; no script; a Content-Security-Policy
// that allows no script, no remote file and no form.
#[cfg(test)] use crate::fsx::PathExt as _;
use crate::lab::{Cell, Lab};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The student's answers, in the project folder.
pub const ANSWERS_FILE: &str = "lab-answers.json";
/// The report, in the project folder (made again by Make Submission; not part of the fingerprint, since it is made from the other files).
pub const REPORT_FILE: &str = "lab-report.html";
/// The newest answers-file format this program reads.
pub const ANSWERS_FORMAT: u32 = 1;
/// The largest answers file read (bytes).
const ANSWERS_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// The answers file: the lab it belongs to (id and the lab file's SHA-256 when the answers were last saved) and one text per cell id.
/// A choice question keeps the chosen text, a number question the number as typed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    pub format: u32,
    pub lab: String,
    #[serde(default)]
    pub lab_sha256: String,
    #[serde(default)]
    pub answers: BTreeMap<String, String>,
}

impl Answers {
    pub fn new(lab: &str, lab_sha256: &str) -> Answers { Answers { format: ANSWERS_FORMAT, lab: lab.into(), lab_sha256: lab_sha256.into(), answers: BTreeMap::new() } }
    pub fn get(&self, id: &str) -> &str { self.answers.get(id).map_or("", String::as_str) }
}

/// Reads the project's answers file; no file: None.
pub fn load(dir: &Path) -> Result<Option<Answers>, String> {
    let p = dir.join(ANSWERS_FILE);
    let md = match crate::fsx::metadata(&p) { Ok(m) => m, Err(_) => return Ok(None) };
    if md.len() > ANSWERS_MAX_BYTES { return Err(format!("{ANSWERS_FILE} is larger than {} MB", ANSWERS_MAX_BYTES / (1024 * 1024))); }
    let t = crate::fsx::read_to_string(&p).map_err(|e| format!("cannot read {ANSWERS_FILE}: {e}"))?;
    let a: Answers = serde_json::from_str(&t).map_err(|e| format!("{ANSWERS_FILE} cannot be read: {e}"))?;
    if a.format > ANSWERS_FORMAT { return Err(format!("{ANSWERS_FILE} has format {}; this SIMILERA reads format {ANSWERS_FORMAT}", a.format)); }
    Ok(Some(a))
}

/// Writes the answers file (pretty JSON with LF line endings, through a temporary file, so a crash never leaves half a file).
pub fn save(dir: &Path, a: &Answers) -> Result<(), String> {
    let mut t = serde_json::to_string_pretty(a).map_err(|e| e.to_string())?;
    t.push('\n');
    let tmp = dir.join(format!("{ANSWERS_FILE}.tmp"));
    crate::fsx::write(&tmp, t.as_bytes()).map_err(|e| format!("cannot write {ANSWERS_FILE}: {e}"))?;
    crate::fsx::rename(&tmp, dir.join(ANSWERS_FILE)).map_err(|e| { let _ = crate::fsx::remove_file(&tmp); format!("cannot write {ANSWERS_FILE}: {e}") })
}

/// Whether `v` is an acceptable answer for the cell (an empty answer always is: it means "not answered").
pub fn check_answer(c: &Cell, v: &str) -> Result<(), String> {
    if v.is_empty() { return Ok(()); }
    match c {
        Cell::Answer(a) => { let m = a.max_chars.unwrap_or(crate::lab::ANSWER_MAX) as usize; let n = v.chars().count(); if n > m { Err(format!("{n} characters; this answer takes at most {m}")) } else { Ok(()) } }
        Cell::Question(q) => match q.form.as_str() {
            "choice" => if q.choices.iter().any(|c| c == v) { Ok(()) } else { Err("not one of the choices".into()) },
            "number" => number(v).map(|_| ()).ok_or_else(|| "not a number (for example 12, -0.5 or 3.3e-3)".into()),
            _ => if v.contains(['\n', '\r']) { Err("one line only".into()) } else if v.chars().count() > crate::lab::SHORT_MAX { Err(format!("at most {} characters", crate::lab::SHORT_MAX)) } else { Ok(()) },
        },
        _ => Err("this cell takes no answer".into()),
    }
}

/// A number as typed: digits with an optional sign, decimal point and exponent (no thousands separators, no unit).
pub fn number(v: &str) -> Option<f64> {
    let t = v.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) { return None; }
    t.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Whether a cell takes an answer.
pub fn takes_answer(c: &Cell) -> bool { matches!(c, Cell::Answer(_) | Cell::Question(_)) }

/// The cells answered and the cells that take an answer.
pub fn answered(l: &Lab, a: Option<&Answers>) -> (usize, usize) {
    let cells: Vec<&Cell> = l.cells.iter().filter(|c| takes_answer(c)).collect();
    (cells.iter().filter(|c| a.map_or(false, |a| !a.get(c.id()).trim().is_empty())).count(), cells.len())
}

// ---- the report

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() { match ch { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&#39;"), c => o.push(c) } }
    o
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= c.len() { o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char); } else { o.push('='); } }
    }
    o
}

/// The largest image embedded in a report (bytes).
const IMAGE_MAX: u64 = 2 * 1024 * 1024;

/// An image a cell may show: a PNG, JPEG or GIF file inside the project, named by a plain relative path, at most 2 MB, not a link; its
/// MIME type and path.
pub fn project_image(dir: &Path, url: &str) -> Option<(&'static str, PathBuf)> {
    crate::datapack::check_rel_path(url).ok()?;
    let l = url.to_ascii_lowercase();
    let mime = if l.ends_with(".png") { "image/png" } else if l.ends_with(".jpg") || l.ends_with(".jpeg") { "image/jpeg" } else if l.ends_with(".gif") { "image/gif" } else { return None };
    let p = dir.join(url);
    let md = crate::fsx::symlink_metadata(&p).ok()?;
    if !md.is_file() || md.len() > IMAGE_MAX || crate::datapack::is_reparse_point(&md) { return None; }
    Some((mime, p))
}
fn image_data(dir: &Path, url: &str) -> Option<String> {
    let (mime, p) = project_image(dir, url)?;
    Some(format!("data:{mime};base64,{}", base64(&crate::fsx::read(&p).ok()?)))
}
/// The image addresses a Markdown text names (reference-style ones resolved), as written.
pub fn image_refs(text: &str) -> Vec<String> {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    Parser::new_ext(text, Options::ENABLE_TABLES).filter_map(|e| if let Event::Start(Tag::Image { dest_url, .. }) = e { Some(dest_url.to_string()) } else { None }).collect()
}

/// A link kept in the report: http, https and mailto only.
fn link_ok(url: &str) -> bool { let l = url.trim().to_ascii_lowercase(); l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:") }

/// Markdown as sanitised HTML (see the head of this file).
pub fn md_html(text: &str, dir: &Path) -> String {
    use pulldown_cmark::{CowStr, Event, Options, Parser, Tag};
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES;
    let events = Parser::new_ext(text, opts).filter_map(|e| match e {
        Event::Html(_) | Event::InlineHtml(_) => None,
        Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
            let u = image_data(dir, &dest_url).unwrap_or_default();
            Some(Event::Start(Tag::Image { link_type, dest_url: CowStr::from(u), title, id }))
        }
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            let u = if link_ok(&dest_url) { dest_url } else { CowStr::from("") };
            Some(Event::Start(Tag::Link { link_type, dest_url: u, title, id }))
        }
        e => Some(e),
    });
    let mut o = String::new();
    pulldown_cmark::html::push_html(&mut o, events);
    o
}

/// What the report is made from (the rest is read from the project folder).
pub struct ReportIn<'a> {
    pub dir: &'a Path,
    /// the lab with the student's variant applied
    pub lab: &'a Lab,
    pub lab_file: &'a str,
    pub lab_hash: &'a str,
    /// the student id (or team), normalised; empty when not entered
    pub student: &'a str,
    /// the ids of the steps ticked
    pub ticked: &'a [String],
    pub made_utc: &'a str,
}

const CSS: &str = "body{font-family:Segoe UI,Arial,sans-serif;max-width:56em;margin:2em auto;padding:0 1em;color:#222;line-height:1.45}\
h1{font-size:1.6em}h2{border-bottom:1px solid #bbb;margin-top:1.6em}h3{font-size:1.05em;margin-bottom:.3em}\
table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:.2em .5em;text-align:left;vertical-align:top}\
.meta td:first-child{color:#555}.cell{margin:1em 0}.answer{border-left:4px solid #2a6;padding:.2em .8em;background:#f4fbf6}\
.empty{color:#a33;font-style:italic}.pass{color:#161}.fail{color:#a11}.dim{color:#666;font-size:.9em}\
pre{background:#f6f6f6;padding:.6em;overflow-x:auto;font-size:.85em}code{font-family:Consolas,monospace}img{max-width:100%}";

/// The largest project file shown whole in a `file` cell of the report (bytes); larger files are named with their hash only.
const FILE_SHOW_MAX: u64 = 200 * 1024;

/// The report's HTML.
pub fn report_html(r: &ReportIn) -> String {
    let l = r.lab;
    let ans = load(r.dir).ok().flatten();
    let ans_note = match (&ans, load(r.dir)) {
        (_, Err(e)) => format!("<span class=\"fail\">{}</span>", esc(&e)),
        (None, _) => "none".into(),
        (Some(a), _) if a.lab != l.id => format!("<span class=\"fail\">made for the lab \"{}\", not \"{}\"</span>", esc(&a.lab), esc(&l.id)),
        (Some(_), _) => "present".into(),
    };
    let ans_hash = crate::fsx::read(r.dir.join(ANSWERS_FILE)).map(|b| crate::lab::text_hash(&b)).unwrap_or_else(|_| "-".into());
    let ans = ans.filter(|a| a.lab == l.id);
    let practice = crate::labrun::practice_results(r.dir);
    let variant = crate::lab::variant_line(&crate::lab::variant_of(l, r.student));
    let (n_ans, n_cells) = answered(l, ans.as_ref());
    let mut b = String::new();
    b.push_str(&format!("<h1>{}</h1>\n<table class=\"meta\">\n", esc(&l.title)));
    let row = |b: &mut String, k: &str, v: &str| b.push_str(&format!("<tr><td>{k}</td><td>{v}</td></tr>\n"));
    row(&mut b, if r.student.contains('+') { "team" } else { "student" }, &esc(if r.student.is_empty() { "(not entered)" } else { r.student }));
    if !variant.is_empty() { row(&mut b, "variant", &esc(&variant)); }
    row(&mut b, "lab", &esc(&format!("{} {}", l.id, l.version)));
    row(&mut b, "lab file", &format!("{} <span class=\"dim\">SHA-256 {}</span>", esc(r.lab_file), esc(r.lab_hash)));
    row(&mut b, "answers file", &format!("{ANSWERS_FILE}: {ans_note} <span class=\"dim\">SHA-256 {}</span>", esc(&ans_hash)));
    row(&mut b, "answered", &format!("{n_ans} of {n_cells}"));
    row(&mut b, "steps ticked", &esc(&if r.ticked.is_empty() { "-".to_string() } else { r.ticked.join(", ") }));
    row(&mut b, "made (UTC)", &esc(r.made_utc));
    row(&mut b, crate::PRODUCT, crate::VERSION);
    b.push_str("</table>\n<p class=\"dim\">Made on the student's PC from the project folder. Ticks and Check Lab results are information only; marks come from the TA's own run and reading.</p>\n");
    for p in &l.parts {
        b.push_str(&format!("<h2>{}</h2>\n", esc(&p.title)));
        if !p.intro.is_empty() { b.push_str(&format!("<p>{}</p>\n", esc(&p.intro))); }
        for c in l.cells.iter().filter(|c| c.part() == Some(p.id.as_str())) { cell_html(&mut b, r, c, ans.as_ref(), &practice); }
    }
    let other: Vec<String> = l.cells.iter().filter_map(|c| if let Cell::Other { kind, id } = c { Some(format!("{id} ({kind})")) } else { None }).collect();
    if !other.is_empty() { b.push_str(&format!("<p class=\"dim\">Cells this SIMILERA does not show: {}</p>\n", esc(&other.join(", ")))); }
    // the run log, for information (report 75 decision Q7)
    let runs = crate::runlog::list_runs(r.dir);
    b.push_str("<h2>Run log (information only)</h2>\n");
    if runs.is_empty() { b.push_str("<p class=\"dim\">No runs in the project folder.</p>\n"); } else {
        b.push_str("<table><tr><th>started</th><th>run</th><th>status</th><th>seconds</th></tr>\n");
        for x in runs.iter().take(40) { b.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1}</td></tr>\n", esc(&x.started), esc(&x.target), esc(&x.status), x.secs)); }
        b.push_str("</table>\n");
        if runs.len() > 40 { b.push_str(&format!("<p class=\"dim\">{} older runs not listed.</p>\n", runs.len() - 40)); }
    }
    let sum = crate::lab::sha256(b.as_bytes());
    format!("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'\">\n<title>{} - {}</title>\n<style>{CSS}</style>\n</head>\n<body>\n{b}<hr>\n<p class=\"dim\">Checksum (for identification only, not a protection): SHA-256 {sum} over the text above.</p>\n</body>\n</html>\n",
        esc(&l.title), esc(if r.student.is_empty() { "report" } else { r.student }))
}

fn cell_html(b: &mut String, r: &ReportIn, c: &Cell, ans: Option<&Answers>, practice: &[crate::labrun::Practice]) {
    let l = r.lab;
    let given = |id: &str| ans.map_or("", |a| a.get(id));
    let empty = "<p class=\"empty\">(no answer)</p>\n";
    match c {
        Cell::Text(t) => b.push_str(&format!("<div class=\"cell\">{}</div>\n", md_html(&t.body, r.dir))),
        Cell::Step(s) => {
            let done = r.ticked.iter().any(|x| *x == s.id);
            b.push_str(&format!("<div class=\"cell\"><h3>{} {} <span class=\"{}\">{}</span></h3>\n", esc(&l.label(s)), esc(&s.title), if done { "pass" } else { "dim" }, if done { "done" } else { "not done" }));
            if !s.body.is_empty() { b.push_str(&format!("<p>{}</p>\n", esc(&s.body))); }
            for ch in &s.check {
                if let crate::lab::Check::Groups { tb, groups } = ch {
                    match practice.iter().find(|p| p.tb == *tb) {
                        None => b.push_str(&format!("<p class=\"dim\">Check Lab ({}): not run.</p>\n", esc(tb))),
                        Some(p) => {
                            let now = crate::lab::practice_fingerprint(r.dir).map_or(false, |f| f == p.fingerprint);
                            b.push_str(&format!("<p class=\"dim\">Check Lab ({}), {}: {}{}</p>\n<table>", esc(tb), esc(&p.when), esc(&p.status), if now { "" } else { " (the files changed since)" }));
                            for g in groups.keys() {
                                let v = p.groups.iter().find(|(n, _)| n == g).map_or("not reported", |(_, v)| v.as_str());
                                b.push_str(&format!("<tr><td>{}</td><td class=\"{}\">{}</td></tr>", esc(g), if v.starts_with("PASS") { "pass" } else { "fail" }, esc(v)));
                            }
                            b.push_str("</table>\n");
                            if !p.flags.is_empty() { b.push_str(&format!("<p class=\"fail\">flags: {}</p>\n", esc(&p.flags.join(", ")))); }
                        }
                    }
                }
            }
            b.push_str("</div>\n");
        }
        Cell::Answer(a) => {
            b.push_str(&format!("<div class=\"cell\"><h3>{}</h3>\n{}", esc(if a.title.is_empty() { "Answer" } else { &a.title }), md_html(&a.prompt, r.dir)));
            let v = given(&a.id);
            if v.trim().is_empty() { b.push_str(empty); } else { b.push_str(&format!("<div class=\"answer\">{}</div>\n", md_html(v, r.dir))); }
            b.push_str("</div>\n");
        }
        Cell::Question(q) => {
            b.push_str(&format!("<div class=\"cell\">{}", md_html(&q.prompt, r.dir)));
            let v = given(&q.id);
            if q.form == "choice" {
                b.push_str("<ul>");
                for x in &q.choices { b.push_str(&format!("<li>{}{}</li>", if x == v { "&#9745; " } else { "&#9744; " }, esc(x))); }
                b.push_str("</ul>\n");
                if v.is_empty() { b.push_str(empty); } else if !q.choices.iter().any(|x| x == v) { b.push_str(&format!("<p class=\"fail\">answer not among the choices: {}</p>\n", esc(v))); }
            } else if v.trim().is_empty() { b.push_str(empty); } else {
                let bad = check_answer(c, v).err().map_or(String::new(), |e| format!(" <span class=\"fail\">({})</span>", esc(&e)));
                b.push_str(&format!("<div class=\"answer\"><p>{}{}{bad}</p></div>\n", esc(v), if q.unit.is_empty() { String::new() } else { format!(" {}", esc(&q.unit)) }));
            }
            b.push_str("</div>\n");
        }
        Cell::File(f) => {
            b.push_str(&format!("<div class=\"cell\"><h3>{}</h3>\n", esc(&f.file)));
            if !f.body.is_empty() { b.push_str(&md_html(&f.body, r.dir)); }
            let p = r.dir.join(&f.file);
            match (crate::datapack::check_rel_path(&f.file), crate::fsx::metadata(&p)) {
                (Ok(_), Ok(m)) if m.is_file() => {
                    let bytes = crate::fsx::read(&p).unwrap_or_default();
                    let h = crate::lab::text_hash(&bytes);
                    if m.len() <= FILE_SHOW_MAX { b.push_str(&format!("<pre><code>{}</code></pre>\n", esc(&String::from_utf8_lossy(&bytes)))); }
                    else { b.push_str(&format!("<p class=\"dim\">{} KB: not shown.</p>\n", m.len() / 1024)); }
                    b.push_str(&format!("<p class=\"dim\">SHA-256 {h}</p>\n"));
                }
                _ => b.push_str("<p class=\"empty\">(the file is not in the project)</p>\n"),
            }
            b.push_str("</div>\n");
        }
        Cell::Other { .. } => {}
    }
}

/// Writes the report into the project folder; returns its path.
pub fn write_report(r: &ReportIn) -> Result<PathBuf, String> {
    let p = r.dir.join(REPORT_FILE);
    crate::fsx::write(&p, report_html(r)).map_err(|e| format!("cannot write {REPORT_FILE}: {e}"))?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf { let d = crate::fsx::temp_dir().join(format!("similera-nb-{name}-{}", std::process::id())); let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap(); d }

    pub(crate) const NB: &str = r#"{ "format": 1, "id": "nb", "version": "1", "title": "Notebook test",
      "project": { "top": "led4", "files": ["led4.v"] },
      "parts": [ { "id": "a", "title": "Part A" } ],
      "cells": [
        { "kind": "text", "id": "t1", "part": "a", "body": "Read **this**. <script>alert(1)</script> [x](javascript:alert(1)) [ok](https://example.org) ![p](pic.png) ![far](../far.png)" },
        { "kind": "answer", "id": "w1", "part": "a", "title": "Why", "prompt": "Explain the counter.", "max_chars": 50 },
        { "kind": "question", "id": "q1", "part": "a", "prompt": "Which edge?", "form": "choice", "choices": ["rising", "falling"] },
        { "kind": "question", "id": "q2", "part": "a", "prompt": "Clock period?", "form": "number", "unit": "ns" },
        { "kind": "question", "id": "q3", "part": "a", "prompt": "Module name?", "form": "text" },
        { "kind": "file", "id": "f1", "part": "a", "file": "led4.v", "body": "The design." },
        { "kind": "check", "id": "c1", "part": "a", "title": "Check the counter", "tb": "tb_p.sv", "groups": { "count": 10 } }
      ] }"#;

    /// P3: the notebook cells read; bad cells are refused with LAB-010; a check cell is a step with one groups check.
    #[test]
    fn p3_cells_read_and_validate() {
        let l = crate::lab::parse(NB).unwrap();
        assert_eq!(l.cells.len(), 7);
        assert!(matches!(&l.cells[0], Cell::Text(_)) && matches!(&l.cells[1], Cell::Answer(_)) && matches!(&l.cells[5], Cell::File(_)));
        let s = l.steps().next().unwrap();
        assert!(s.id == "c1" && matches!(s.check.as_slice(), [crate::lab::Check::Groups { .. }]));
        assert_eq!(l.label(s), "A1");
        for (from, to) in [
            (r#""form": "choice", "choices": ["rising", "falling"]"#, r#""form": "choice", "choices": ["rising"]"#),
            (r#""form": "choice", "choices": ["rising", "falling"]"#, r#""form": "choice", "choices": ["rising", "rising"]"#),
            (r#""form": "choice", "choices": ["rising", "falling"]"#, r#""form": "pick", "choices": ["rising", "falling"]"#),
            (r#""form": "text" }"#, r#""form": "text", "unit": "V" }"#),
            (r#""form": "text" }"#, r#""form": "text", "choices": ["a", "b"] }"#),
            (r#""max_chars": 50"#, r#""max_chars": 0"#),
            (r#""max_chars": 50"#, r#""max_chars": 50, "points": 3"#),
            (r#""file": "led4.v""#, r#""file": "../led4.v""#),
            (r#""prompt": "Explain the counter.""#, r#""prompt": " ""#),
            (r#""id": "t1", "part": "a""#, r#""id": "t1", "part": "z""#),
            (r#""id": "q3""#, r#""id": "q2""#),
            (r#""prompt": "Module name?""#, r#""prompt": "Module {v:w}?""#),
        ] {
            let t = NB.replacen(from, to, 1);
            assert_ne!(t, NB, "{from}");
            let e = crate::lab::parse(&t).unwrap_err();
            assert!(e.id == "LAB-010" || e.id == "LAB-011", "{to}: {e}");
        }
    }

    /// P3: answers are checked by cell kind, saved and read back; the answers file counts in the submission fingerprint but not in Check
    /// Lab's.
    #[test]
    fn p3_answers_file() {
        let l = crate::lab::parse(NB).unwrap();
        let cell = |id: &str| l.cells.iter().find(|c| c.id() == id).unwrap();
        assert!(check_answer(cell("w1"), &"x".repeat(50)).is_ok() && check_answer(cell("w1"), &"x".repeat(51)).is_err());
        assert!(check_answer(cell("q1"), "rising").is_ok() && check_answer(cell("q1"), "up").is_err());
        assert!(check_answer(cell("q2"), "10").is_ok() && check_answer(cell("q2"), "-2.5e-3").is_ok());
        assert!(check_answer(cell("q2"), "10 ns").is_err() && check_answer(cell("q2"), "1,000").is_err() && check_answer(cell("q2"), "inf").is_err());
        assert!(check_answer(cell("q3"), "led4").is_ok() && check_answer(cell("q3"), "a\nb").is_err());
        assert!(check_answer(cell("t1"), "x").is_err() && check_answer(cell("t1"), "").is_ok());
        let d = tmp("answers");
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        crate::fsx::write(d.join("led4.v"), "module led4; endmodule\n").unwrap();
        assert_eq!(load(&d).unwrap(), None);
        assert_eq!(answered(&l, None), (0, 4));
        let fp_sub = crate::lab::design_fingerprint(&crate::lab::project_files(&d).unwrap());
        let fp_prac = crate::lab::practice_fingerprint(&d).unwrap();
        let mut a = Answers::new("nb", "abc");
        a.answers.insert("q1".into(), "rising".into());
        a.answers.insert("w1".into(), "It counts.".into());
        save(&d, &a).unwrap();
        assert_eq!(load(&d).unwrap().as_ref(), Some(&a));
        assert_eq!(answered(&l, Some(&a)), (2, 4));
        assert!(!d.join(format!("{ANSWERS_FILE}.tmp")).fs_exists());
        assert_ne!(crate::lab::design_fingerprint(&crate::lab::project_files(&d).unwrap()), fp_sub, "the answers enter the submission fingerprint");
        assert_eq!(crate::lab::practice_fingerprint(&d).unwrap(), fp_prac, "but not Check Lab's");
        crate::fsx::write(d.join(ANSWERS_FILE), "{ \"format\": 1, \"lab\": \"nb\", \"extra\": 1 }").unwrap();
        assert!(load(&d).is_err(), "unknown keys are refused");
        crate::fsx::write(d.join(ANSWERS_FILE), "{ \"format\": 9, \"lab\": \"nb\" }").unwrap();
        assert!(load(&d).unwrap_err().contains("format 9"));
    }

    /// P3: the report holds the answers and no script, no javascript: link, no raw HTML and no image from outside the project; images
    /// inside the project are embedded.
    #[test]
    fn p3_report_is_sanitised() {
        let d = tmp("report");
        crate::fsx::write(d.join("similera.proj"), "format=1\nname=led4\ntop=led4\n").unwrap();
        crate::fsx::write(d.join("led4.v"), "module led4(output <x>); endmodule\n").unwrap();
        crate::fsx::write(d.join("pic.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
        crate::fsx::write(d.parent().unwrap().join("far.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
        let l = crate::lab::parse(NB).unwrap();
        let mut a = Answers::new("nb", "abc");
        a.answers.insert("w1".into(), "It <img src=x onerror=alert(1)> counts. [click](javascript:alert(2)) ![s](C:/Windows/x.png)".into());
        a.answers.insert("q2".into(), "10".into());
        a.answers.insert("q3".into(), "<b>led4</b>".into());
        save(&d, &a).unwrap();
        let ticked = vec!["c1".to_string()];
        let h = report_html(&ReportIn { dir: &d, lab: &l, lab_file: "lab.simlab", lab_hash: "abc", student: "U1", ticked: &ticked, made_utc: "2026-12-13T00:00:00Z" });
        let low = h.to_ascii_lowercase();
        for bad in ["<script", "javascript:", "onerror", "<img src=x", "c:/windows", "<b>led4"] { assert!(!low.contains(bad), "{bad} in the report"); }
        assert!(h.contains("<strong>this</strong>") && h.contains("href=\"https://example.org\""));
        assert!(h.contains("data:image/png;base64,iVBORw=="), "the project image is embedded");
        assert_eq!(image_refs("![a](pic.png) and ![b][r]\n\n[r]: x/y.png"), vec!["pic.png".to_string(), "x/y.png".to_string()]);
        assert!(project_image(&d, "pic.png").is_some() && project_image(&d, "../far.png").is_none() && project_image(&d, "led4.v").is_none());
        assert_eq!(h.matches("data:image").count(), 1, "the image outside the project is not");
        assert!(h.contains("It  counts.") || h.contains("It counts."), "the answer text stays");
        assert!(h.contains("10 ns") && h.contains("&lt;b&gt;led4&lt;/b&gt;") && h.contains("&lt;x&gt;"));
        assert!(h.contains("(no answer)"), "q1 is not answered");
        assert!(h.contains("Content-Security-Policy") && h.contains("default-src 'none'"));
        assert!(h.contains("U1") && h.contains("A1 Check the counter") && h.contains("Check Lab (tb_p.sv): not run"));
        let p = write_report(&ReportIn { dir: &d, lab: &l, lab_file: "lab.simlab", lab_hash: "abc", student: "U1", ticked: &ticked, made_utc: "x" }).unwrap();
        let files = crate::lab::project_files(&d).unwrap();
        assert!(p.fs_is_file() && !files.iter().any(|(n, _)| n == REPORT_FILE), "the report is not in the fingerprint");
    }

    /// Remote images stay off: no `ehttp` (egui's HTTP loader) in the lock file (report 75 section 3.5; Cargo merges features across the
    /// tree, so a later dependency could turn it on).
    #[test]
    fn p3_no_remote_image_loader() {
        let lock = crate::fsx::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("Cargo.lock")).unwrap();
        assert!(lock.contains("name = \"egui_commonmark\""), "the lock file was read");
        assert!(!lock.contains("name = \"ehttp\""), "ehttp is in Cargo.lock: remote images could be loaded");
    }
}
