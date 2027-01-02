// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Editor basics of phase 9e (review R2), without any drawing: comment and uncomment lines, go to a line, complete a word, find in all files.
// Positions are character indices, as in `editor.rs`.

fn line_start(c: &[char], i: usize) -> usize { c[..i.min(c.len())].iter().rposition(|x| *x == '\n').map_or(0, |p| p + 1) }

/// Ctrl+/: comments the lines the selection [a, b] touches with `mark` ("//", "#"), or takes the marks away when every line with text has one.
/// The mark goes to the smallest indentation of the lines, so that a block keeps its shape; empty lines stay empty.
/// Returns the new (anchor, caret); a selection over several lines then covers those lines.
pub fn toggle_comment(text: &mut String, a: usize, b: usize, mark: &str) -> (usize, usize) {
    let c: Vec<char> = text.chars().collect();
    let (lo, hi) = (a.min(b).min(c.len()), a.max(b).min(c.len()));
    let first = line_start(&c, lo);
    // a last line that the selection only touches at its start does not count
    let last = if hi > lo && c[hi - 1] == '\n' { hi - 1 } else { hi };
    let end = c[last..].iter().position(|x| *x == '\n').map_or(c.len(), |p| last + p);
    let block: String = c[first..end].iter().collect();
    let lines: Vec<&str> = block.split('\n').collect();
    let full = |l: &&&str| !l.trim().is_empty();
    if lines.iter().filter(full).count() == 0 { return (a, b); }
    let indent = |l: &str| l.chars().take_while(|x| *x == ' ' || *x == '\t').count();
    let off = lines.iter().filter(full).all(|l| l.trim_start().starts_with(mark));
    let at = lines.iter().filter(full).map(|l| indent(l)).min().unwrap_or(0);
    let mut caret = hi as isize; let mut pos = first;
    let mut out: Vec<String> = vec![];
    for l in &lines {
        let n = l.chars().count();
        if l.trim().is_empty() { out.push(l.to_string()); pos += n + 1; continue; }
        let k = if off { indent(l) } else { at };
        let (head, tail): (String, String) = (l.chars().take(k).collect(), l.chars().skip(k).collect());
        let (new, d) = if off {
            let t = &tail[mark.len()..]; let t2 = t.strip_prefix(' ').unwrap_or(t);
            (format!("{head}{t2}"), -((mark.len() + t.len() - t2.len()) as isize))
        } else { (format!("{head}{mark} {tail}"), mark.len() as isize + 1) };
        if pos + k <= hi { caret += if d < 0 { -(((hi - pos - k) as isize).min(-d)) } else { d }; }
        out.push(new); pos += n + 1;
    }
    let new = out.join("\n");
    let len = new.chars().count();
    *text = c[..first].iter().collect::<String>() + &new + &c[end..].iter().collect::<String>();
    if lines.len() > 1 { (first, first + len) } else { let q = caret.max(first as isize) as usize; (q, q) }
}

/// The comment mark of a file by its name: `#` in constraints of the XDC kind, `//` in all others (Verilog, `.cst`).
pub fn mark_of(file: &str) -> &'static str { let f = file.to_ascii_lowercase(); if f.ends_with(".xdc") || f.ends_with(".tcl") || f.ends_with(".sdc") { "#" } else { "//" } }

/// The line (1-based) and column typed in "Go to line": "12", "12:5" or "12,5". A line after the end becomes the last one. None: not a number.
pub fn parse_goto(s: &str, lines: usize) -> Option<(usize, usize)> {
    let mut it = s.trim().split(|c: char| c == ':' || c == ',');
    let l: usize = it.next()?.trim().parse().ok()?;
    let c = match it.next() { Some(t) if !t.trim().is_empty() => t.trim().parse().ok()?, _ => 1 };
    Some((l.clamp(1, lines.max(1)), c.max(1)))
}

/// The keywords and system tasks a student types, offered beside the names of the file.
const WORDS: &[&str] = &["always", "always_comb", "always_ff", "always_latch", "assign", "begin", "case", "casez", "default", "else", "end", "endcase", "endfunction", "endgenerate", "endmodule", "endtask", "enum", "for",
    "forever", "function", "generate", "genvar", "if", "initial", "inout", "input", "integer", "localparam", "logic", "module", "negedge", "output", "parameter", "posedge", "reg", "repeat", "signed", "task", "typedef", "wait",
    "while", "wire", "$clog2", "$display", "$dumpfile", "$dumpvars", "$error", "$finish", "$monitor", "$random", "$readmemb", "$readmemh", "$signed", "$stop", "$time", "$unsigned"];

fn word_char(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// The start of the word that ends at the caret, and the word.
pub fn word_before(text: &str, caret: usize) -> (usize, String) {
    let c: Vec<char> = text.chars().take(caret).collect();
    let n = c.iter().rev().take_while(|x| word_char(**x)).count();
    (c.len() - n, c[c.len() - n..].iter().collect())
}

/// The names that complete `prefix`, at most `max`: names of `texts` (the open file first), then keywords; the shorter first. `prefix` itself is
/// left out. Comments are not searched. Nothing for a number or for fewer than two letters.
pub fn complete(prefix: &str, texts: &[&str], max: usize) -> Vec<String> {
    if prefix.len() < 2 || prefix.starts_with(|c: char| c.is_ascii_digit()) { return vec![]; }
    let mut out: Vec<String> = vec![];
    for t in texts {
        let mut v: Vec<String> = vec![];
        for l in t.lines() {
            let l = l.split("//").next().unwrap_or("");
            for w in l.split(|c: char| !word_char(c)) { if w.len() > prefix.len() && w.starts_with(prefix) && !v.iter().any(|x| x == w) && !out.iter().any(|x| x == w) { v.push(w.to_string()); } }
        }
        v.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        out.extend(v);
    }
    for w in WORDS { if w.len() > prefix.len() && w.starts_with(prefix) && !out.iter().any(|x| x == w) { out.push(w.to_string()); } }
    out.truncate(max);
    out
}

/// One hit of Find in all files: file index, line (1-based), character column of the match in the line (0-based), and the line's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit { pub doc: usize, pub line: usize, pub col: usize, pub text: String }

/// Every line of `texts` that contains `what` (upper and lower case alike, as Find does), at most `max` hits.
pub fn find_in(texts: &[&str], what: &str, max: usize) -> Vec<Hit> {
    if what.is_empty() { return vec![]; }
    let w = what.to_ascii_lowercase();
    let mut out = vec![];
    for (doc, t) in texts.iter().enumerate() {
        for (i, l) in t.lines().enumerate() {
            if let Some(b) = l.to_ascii_lowercase().find(&w) { out.push(Hit { doc, line: i + 1, col: l[..b].chars().count(), text: l.to_string() }); if out.len() >= max { return out; } }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_and_back_is_the_same_text() {
        let src = "module m;\n    wire a;\n\n        wire b;\nendmodule\n";
        let mut t = src.to_string();
        // the three lines of the wires, the empty one stays empty, the mark is at the smaller indentation
        let sel = toggle_comment(&mut t, 12, 30, "//");
        assert_eq!(t, "module m;\n    // wire a;\n\n    //     wire b;\nendmodule\n");
        assert_eq!(toggle_comment(&mut t, sel.0, sel.1, "//").0, 10);
        assert_eq!(t, src);
        // one line: the caret stays at its letter
        let mut t = "  assign y = a;".to_string();
        assert_eq!(toggle_comment(&mut t, 9, 9, "//"), (12, 12));
        assert_eq!(t, "  // assign y = a;");
        assert_eq!(toggle_comment(&mut t, 12, 12, "//"), (9, 9));
        assert_eq!(t, "  assign y = a;");
        // a comment without a blank after the mark; an empty line; the mark of a file
        let mut t = "//x\n".to_string(); toggle_comment(&mut t, 0, 0, "//"); assert_eq!(t, "x\n");
        let mut t = "\n".to_string(); assert_eq!(toggle_comment(&mut t, 0, 0, "//"), (0, 0)); assert_eq!(t, "\n");
        assert_eq!([mark_of("a.xdc"), mark_of("a.cst"), mark_of("A.SV")], ["#", "//", "//"]);
    }

    #[test]
    fn a_mixed_block_is_commented_not_uncommented() {
        let mut t = "// a\nb\n".to_string();
        toggle_comment(&mut t, 0, 6, "//");
        assert_eq!(t, "// // a\n// b\n");
    }

    #[test]
    fn goto_reads_a_line_and_a_column() {
        assert_eq!([parse_goto("12", 40), parse_goto(" 3:7 ", 40), parse_goto("99", 40), parse_goto("0", 40), parse_goto("x", 40), parse_goto("", 40)], [Some((12, 1)), Some((3, 7)), Some((40, 1)), Some((1, 1)), None, None]);
    }

    #[test]
    fn completion_offers_the_names_of_the_file_first() {
        let t = "wire count_en; reg [3:0] count; // counter_old\nassign x = coun";
        let (at, w) = word_before(t, t.chars().count());
        assert_eq!((at, w.as_str()), (t.chars().count() - 4, "coun"));
        assert_eq!(complete(&w, &[t, "wire counted;"], 8), ["count", "count_en", "counted"]);
        assert_eq!(complete("always_", &[], 8), ["always_comb", "always_ff", "always_latch"]);
        assert!(complete("a", &[t], 8).is_empty() && complete("4b", &[t], 8).is_empty());
        assert_eq!(complete("$cl", &[], 8), ["$clog2"]);
    }

    #[test]
    fn find_in_all_files_names_the_place() {
        let h = find_in(&["a\nassign LED = b;", "wire led;"], "led", 10);
        assert_eq!(h.iter().map(|x| (x.doc, x.line, x.col)).collect::<Vec<_>>(), vec![(0, 2, 7), (1, 1, 5)]);
        assert!(find_in(&["x"], "", 10).is_empty() && find_in(&["x\nx\nx"], "x", 2).len() == 2);
    }
}
