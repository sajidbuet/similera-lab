// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Small hand-written highlighter for Verilog / SystemVerilog and constraint (XDC, Tcl-like) files. Not a parser.
use crate::theme::Palette;
use eframe::egui::{text::LayoutJob, Color32, FontId, TextFormat};

pub use similera_core::lang::Lang;

const KW: &[&str] = &[
    "module", "endmodule", "macromodule", "input", "output", "inout", "ref", "assign", "deassign", "force", "release", "always", "always_ff", "always_comb", "always_latch",
    "posedge", "negedge", "edge", "begin", "end", "if", "else", "case", "casez", "casex", "endcase", "default", "unique0", "for", "foreach", "while", "forever", "repeat", "do",
    "parameter", "localparam", "defparam", "initial", "final", "function", "endfunction", "task", "endtask", "generate", "endgenerate", "or", "and", "nand", "nor", "xor", "xnor",
    "not", "buf", "wait", "fork", "join", "join_any", "join_none", "disable", "interface", "endinterface", "modport", "clocking", "endclocking", "package", "endpackage",
    "import", "export", "typedef", "enum", "struct", "union", "packed", "tagged", "class", "endclass", "extends", "implements", "virtual", "new", "this", "super", "extern",
    "return", "break", "continue", "assert", "assume", "cover", "expect", "property", "endproperty", "sequence", "endsequence", "covergroup", "endgroup", "coverpoint", "cross",
    "bins", "constraint", "rand", "randc", "randomize", "with", "inside", "iff", "matches", "dist", "solve", "before", "signed", "unsigned", "automatic", "static", "const", "var",
    "unique", "priority", "program", "endprogram", "specify", "endspecify", "primitive", "endprimitive", "table", "endtable", "config", "endconfig", "bind", "alias", "cell",
    "design", "instance", "liblist", "library", "use", "local", "protected", "type", "void", "null", "cast", "throughout", "until", "within", "intersect", "first_match",
];
const TY: &[&str] = &[
    "wire", "reg", "logic", "integer", "int", "bit", "byte", "shortint", "longint", "real", "realtime", "shortreal", "time", "genvar", "string", "chandle", "event", "tri", "tri0",
    "tri1", "triand", "trior", "trireg", "wand", "wor", "uwire", "supply0", "supply1",
];
const XDC_KW: &[&str] = &[
    "set_property", "create_clock", "create_generated_clock", "get_ports", "get_pins", "get_nets", "get_cells", "get_clocks",
    "set_false_path", "set_input_delay", "set_output_delay", "set_clock_groups", "set_multicycle_path", "set_max_delay", "set_min_delay",
];

pub fn spans(text: &str, lang: Lang, p: &Palette) -> Vec<(usize, usize, Color32)> {
    let b = text.as_bytes();
    let mut out: Vec<(usize, usize, Color32)> = Vec::new();
    let mut i = 0;
    let n = b.len();
    let push = |out: &mut Vec<(usize, usize, Color32)>, s: usize, e: usize, c: Color32| { if e > s { out.push((s, e, c)); } };
    while i < n {
        let c = b[i];
        let start = i;
        if c == b'/' && lang == Lang::Verilog && i + 1 < n && b[i + 1] == b'/' || c == b'#' && lang == Lang::Xdc {
            while i < n && b[i] != b'\n' { i += 1; }
            push(&mut out, start, i, p.comment);
        } else if c == b'/' && lang == Lang::Verilog && i + 1 < n && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(b[i] == b'*' && b[i + 1] == b'/') { i += 1; }
            i = (i + 2).min(n);
            push(&mut out, start, i, p.comment);
        } else if c == b'"' {
            i += 1;
            while i < n && b[i] != b'"' && b[i] != b'\n' { if b[i] == b'\\' { i += 1; } i += 1; }
            i = (i + 1).min(n);
            push(&mut out, start, i, p.string);
        } else if c == b'$' && lang == Lang::Verilog && i + 1 < n && (b[i + 1].is_ascii_alphabetic()) {
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            push(&mut out, start, i, p.sys);
        } else if c == b'`' && lang == Lang::Verilog {
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            push(&mut out, start, i, p.sys);
        } else if c.is_ascii_digit() || (c == b'\'' && i + 1 < n && b[i + 1].is_ascii_alphabetic()) {
            while i < n && (b[i].is_ascii_digit() || b[i] == b'_') { i += 1; }
            if i < n && b[i] == b'\'' {
                i += 1;
                if i < n && matches!(b[i], b's' | b'S') { i += 1; }
                if i < n && b[i].is_ascii_alphabetic() { i += 1; }
                while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'?') { i += 1; }
            } else if i < n && b[i] == b'.' {
                i += 1;
                while i < n && b[i].is_ascii_digit() { i += 1; }
            }
            push(&mut out, start, i, p.num);
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$') { i += 1; }
            let w = &text[start..i];
            let col = match lang {
                Lang::Verilog if KW.contains(&w) => p.kw,
                Lang::Verilog if TY.contains(&w) => p.ty,
                Lang::Xdc if XDC_KW.contains(&w) => p.kw,
                _ => p.ident,
            };
            push(&mut out, start, i, col);
        } else if c == b'-' && lang == Lang::Xdc && i + 1 < n && b[i + 1].is_ascii_alphabetic() {
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            push(&mut out, start, i, p.ty);
        } else {
            i += 1;
            while i < n && !b[i].is_ascii_alphanumeric() && !matches!(b[i], b'_' | b'"' | b'$' | b'`' | b'/' | b'#' | b'\'' | b'-') && b[i] != b'\n' { i += 1; }
            push(&mut out, start, i, p.ident);
        }
        if i == start { i += 1; }
    }
    out
}

/// Byte ranges of the case-insensitive (ASCII) matches of `needle` in `text`.
pub fn find_all(text: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() { return vec![]; }
    let (h, nd) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let mut v = Vec::new();
    let mut from = 0;
    while let Some(pos) = h[from..].find(&nd) { let s = from + pos; v.push((s, s + nd.len())); from = s + nd.len().max(1); }
    v
}

pub fn job(text: &str, lang: Lang, p: &Palette, font: &FontId, matches: &[(usize, usize)], current_match: Option<usize>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let sp = spans(text, lang, p);
    let mut cuts: Vec<usize> = Vec::new();
    for (s, e) in matches { cuts.push(*s); cuts.push(*e); }
    cuts.sort_unstable();
    let mut covered = 0usize;
    let mut all = sp;
    // fill gaps so that the job reproduces the text exactly
    let mut filled = Vec::new();
    all.sort_by_key(|x| x.0);
    for (s, e, c) in all {
        if s > covered { filled.push((covered, s, p.ident)); }
        filled.push((s, e, c));
        covered = e;
    }
    if covered < text.len() { filled.push((covered, text.len(), p.ident)); }
    for (s, e, c) in filled {
        let mut a = s;
        let mut pts: Vec<usize> = cuts.iter().copied().filter(|x| *x > s && *x < e).collect();
        pts.push(e);
        for q in pts {
            let seg = &text[a..q];
            let m = matches.iter().position(|(ms, me)| a >= *ms && q <= *me);
            let bg = match m {
                Some(k) if Some(k) == current_match => Color32::from_rgba_unmultiplied(255, 200, 60, 120),
                Some(_) => Color32::from_rgba_unmultiplied(255, 200, 60, 55),
                None => Color32::TRANSPARENT,
            };
            job.append(seg, 0.0, TextFormat { font_id: font.clone(), color: c, background: bg, ..Default::default() });
            a = q;
        }
    }
    job
}
