//! Source preparation for the engine: include files in place, memory files as assignments, `posedge c[3]` through a named wire, a loop counter for
//! each block. Port of `web/js/fast/prep.js`; the prepared text is the same byte for byte.
//!
//! JavaScript counts a text in UTF-16 units, and some rules look at a window of so many units. A source is therefore kept as its units, beside one
//! byte for each unit with what the rules need to know of it (`kinds`): places in one are places in the other.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use crate::accept::{binary, js};
use regex::bytes::Regex;
use std::collections::HashSet;

/// The kinds of units outside ASCII: any other one, a space, a line end (U+2028, U+2029; a space as well).
const OTHER: u8 = 0x80;
const SPACE: u8 = 0x81;
const LINE_END: u8 = 0x82;

/// A regular expression over kinds, in JavaScript's meaning.
fn regex(p: &str) -> Result<Regex, String> {
    regex::bytes::RegexBuilder::new(&js::pattern(p, r"\t-\r \x81\x82", r"[^\n\r\x82]")).unicode(false).build().map_err(|_| "a name the source preparation cannot search for".to_string())
}
macro_rules! rb { ($p:expr) => {{ static R: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| regex($p).expect("a pattern of the program")); &*R }}; }

fn units(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
fn string(u: &[u16]) -> String { String::from_utf16_lossy(u) }
fn kinds(u: &[u16]) -> Vec<u8> {
    u.iter().map(|&c| match c { 0..=0x7f => c as u8, 0x2028 | 0x2029 => LINE_END, _ if char::from_u32(c as u32).is_some_and(js::is_space) => SPACE, _ => OTHER }).collect()
}
fn is_space(c: u8) -> bool { matches!(c, b'\t'..=b'\r' | b' ' | SPACE | LINE_END) }
fn is_word(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' }
fn is_line_end(c: u8) -> bool { matches!(c, b'\n' | b'\r' | LINE_END) }
fn find(t: &[u8], what: &[u8], from: usize) -> Option<usize> { t.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| i + from) }
fn trim(mut t: &[u8]) -> &[u8] { while let [c, r @ ..] = t { if is_space(*c) { t = r } else { break } } while let [r @ .., c] = t { if is_space(*c) { t = r } else { break } } t }
fn word_len(t: &[u8]) -> usize { t.iter().take_while(|&&c| is_word(c)).count() }
/// `text.slice(from, to)` with `to` the place `indexOf` gave: without a place, all but the last unit.
fn cut<T>(t: &[T], from: usize, to: Option<usize>) -> &[T] { let to = to.unwrap_or(t.len().saturating_sub(1)); if from < to { &t[from..to] } else { &[] } }

/// The kinds of a source with spaces in place of comments and texts in quotes; line ends stay.
fn blank(u: &[u16]) -> Vec<u8> {
    let mut b = kinds(u); let (n, mut i) = (b.len(), 0); let mut open = true;   // open: a `*/` may still follow
    while i < n {
        let end = match (b[i], b.get(i + 1)) {
            (b'/', Some(b'/')) => Some(find(&b, b"\n", i).unwrap_or(n)),
            (b'/', Some(b'*')) if open => { let e = find(&b, b"*/", i + 2).map(|e| e + 2); open = e.is_some(); e }
            (b'"', _) => {
                let mut j = i + 1;
                loop { match b.get(j) { None => break None, Some(b'"') => break Some(j + 1), Some(b'\\') => { if b.get(j + 1).is_none_or(|&c| is_line_end(c)) { break None; } j += 2; } _ => j += 1 } }
            }
            _ => None,
        };
        if let Some(e) = end { for c in &mut b[i..e] { if *c != b'\n' { *c = b' '; } } i = e; } else { i += 1; }
    }
    b
}

/// A source with its blanked kinds; both are changed together.
struct Source { u: Vec<u16>, b: Vec<u8> }
impl Source {
    fn new(u: Vec<u16>) -> Source { let b = blank(&u); Source { u, b } }
    /// The text of a part, comments blanked.
    fn code(&self, r: std::ops::Range<usize>) -> String { string(&r.map(|i| if self.b[i] == b' ' { 32 } else { self.u[i] }).collect::<Vec<_>>()) }
    fn renew(&mut self) { self.b = blank(&self.u); }
}
fn insert(u: &mut Vec<u16>, r: std::ops::Range<usize>, s: &str) { u.splice(r, s.encode_utf16()); }

/// From `i` on past the next closed pair of parentheses.
fn past_parens(b: &[u8], mut i: usize) -> usize {
    let mut d = 0; while i < b.len() { match b[i] { b'(' => d += 1, b')' => { d -= 1; if d == 0 { return i + 1; } } _ => {} } i += 1; } i
}
/// From `i` on past spaces, `(* attributes *)` and lines of the preprocessor (each at most 400 units long).
fn past_space(b: &[u8], mut i: usize) -> usize {
    loop {
        let w = &b[i.min(b.len())..(i + 400).min(b.len())];
        let n = match w {
            [c, ..] if is_space(*c) => w.iter().take_while(|&&c| is_space(c)).count(),
            [b'(', b'*', r @ ..] => match r.iter().position(|&c| c == b')') { Some(p) if p > 0 && r[p - 1] == b'*' => p + 3, _ => return i },
            [b'`', r @ ..] => match (word_len(r), r.iter().position(|&c| c == b'\n')) { (1.., Some(p)) => p + 2, _ => return i },
            _ => return i,
        };
        i += n;
    }
}

/// The end of the statement that starts at `i` in blanked text.
fn stmt_end(b: &[u8], mut i: usize) -> Result<usize, String> {
    let past_condition = |i: usize| { let i = past_space(b, i); if b.get(i) == Some(&b'(') { past_parens(b, i) } else { i } };
    let mut ifs = 0u32;   // how many `if` wait for the end of their first branch
    loop {
        i = past_space(b, i); let w = &b[i..(i + 40).min(b.len())]; let w = &w[..word_len(w)];
        match w {
            b"begin" | b"case" | b"casez" | b"casex" | b"unique" | b"priority" => i = block_end(b, i)?,
            b"if" => { i = past_condition(i + 2); ifs += 1; continue; }
            b"for" | b"while" | b"repeat" => { i = past_condition(i + w.len()); continue; }
            _ => i = find(b, b";", i).ok_or("a statement without its end")? + 1,
        }
        // a branch has ended: an `else` goes with the last `if` that waits
        loop {
            if ifs == 0 { return Ok(i); } ifs -= 1;
            if let Some(m) = rb!(r"^\s*else\b").find(&b[i..]) { i += m.end(); break; }
        }
    }
}
/// The end of the `begin` or `case` at or after `i`, with its label.
fn block_end(b: &[u8], mut i: usize) -> Result<usize, String> {
    let mut d = 0;
    while i < b.len() {
        let n = word_len(&b[i..]); if n == 0 { i += 1; continue; } let whole = i == 0 || !is_word(b[i - 1]); let w = &b[i..i + n]; i += n; if !whole { continue; }
        match w {
            b"endmodule" => break,
            b"begin" | b"case" | b"casex" | b"casez" => d += 1,
            b"end" | b"endcase" => { d -= 1; if d == 0 { return Ok(i + rb!(r"^\s*:\s*\w+").find(&b[i..]).map_or(0, |l| l.end())); } }
            _ => {}
        }
    }
    Err("a block without its end".into())
}

/// The first place from which only spaces lead to `at` and that starts a line (`^\s*`), not before `from`.
fn line_start(b: &[u8], at: usize, from: usize) -> Option<usize> {
    let mut w = at; while w > from && is_space(b[w - 1]) { w -= 1; } (w..=at).find(|&p| p == 0 || is_line_end(b[p - 1]))
}

/// `.a(b + c)` into a wider port: Icarus computes the expression in its own width, the standard in the port's. `log`: Icarus' messages. Gives the
/// reason to refuse, or an empty text.
pub fn port_trouble(files: &[(String, String)], log: &str) -> String {
    let number = |s: &str| s.parse::<f64>().unwrap_or(0.0);
    let wider: HashSet<&[u8]> = crate::accept::re!(r"Port \d+ \((\w+)\) of module \w+ expects (\d+) bit\(s\), given (\d+)").captures_iter(log)
        .filter(|m| number(&m[3]) < number(&m[2])).map(|m| m.get(1).unwrap().as_str().as_bytes()).collect();
    if wider.is_empty() { return String::new(); }
    for (_, t) in files {
        let u = units(t); let b = blank(&u);
        if rb!(r"(?:\A|[\n\r\x82])\s*\w+\s*(#\s*\([^;]*?\)\s*)?\w+\s*\(\s*[^.\s)]").is_match(&without_statements(&b)) { return "an instance with ports by position and different widths".into(); }
        for m in rb!(r"\.(\w+)\s*\(").captures_iter(&b) {
            if !wider.contains(&m[1]) { continue; }
            let s = m.get(0).unwrap().end(); let (mut i, mut d) = (s, 1); while i < b.len() && d > 0 { match b[i] { b'(' => d += 1, b')' => d -= 1, _ => {} } i += 1; }
            // whole signals, selects, sized constants and lists of them keep their width
            let e = rb!(r"\/\/[^\n]*|\/\*[\s\S]*?\*\/").replace_all(&kinds(cut(&u, s, Some(i - 1))), &b""[..]).into_owned();
            if !rb!(r"^(\w+(\.\w+)*(\s*\[[^\]]*\])*|[\d']*'[sS]?[bodhBODH][\w]+|\{[^+\-*\/%<>!~&|^?=]*\}|)$").is_match(trim(&e)) { return "an expression on a wider port".into(); }
        }
    }
    String::new()
}
/// Without the lines that start a module, a statement or a block: what is left at the start of a line can be an instance.
fn without_statements(b: &[u8]) -> Vec<u8> {
    const WORDS: [&[u8]; 17] = [b"module", b"function", b"task", b"if", b"for", b"while", b"case", b"casex", b"casez", b"assign", b"else", b"begin", b"end", b"return", b"repeat", b"primitive", b"assert"];
    let (mut o, mut done, mut i) = (Vec::with_capacity(b.len()), 0, 0);
    while i < b.len() {
        let n = word_len(&b[i..]); if n == 0 { i += 1; continue; }
        let w = &b[i..i + n]; let at = if WORDS.contains(&w) || w.starts_with(b"always") { line_start(b, i, done) } else { None };
        i += n; if let Some(p) = at { o.extend_from_slice(&b[done..p]); done = find(b, b"\n", i).unwrap_or(b.len()); i = done; }
    }
    o.extend_from_slice(&b[done..]); o
}

/// The prepared files, and notes about what was changed.
pub type Prepared = (Vec<(String, String)>, Vec<String>);

/// Prepares the sources. `read`: the text of a memory or include file; `shared`: from the design check. Err: the reason to refuse.
pub fn prepare(files: &[(String, String)], read: &dyn Fn(&str) -> Result<String, String>, shared: &[(String, String)]) -> Result<Prepared, String> {
    let (mut out, mut notes, mut n) = (vec![], vec![], 0);
    for (f, t) in files {
        let mut s = Source::new(includes(units(t), read)?);
        drop_delays(&mut s);
        name_clock_bits(&mut s, f, &mut n, &mut notes)?;
        for (module, v) in shared { own_counters(&mut s, f, module, v, &mut n, &mut notes)?; }
        blocking_in_comb(&mut s, f, &mut notes)?;
        memory_files(&mut s, f, read, &mut notes)?;
        out.push((f.strip_suffix(".v").map_or_else(|| f.clone(), |q| format!("{q}.sv")), s));
    }
    // Celox 0.19.0 takes a signed >>> inside a larger expression as an unsigned one
    for (_, Source { b, .. }) in &out { for m in rb!(">>>").find_iter(b) {
        let from = b[..m.start()].iter().rposition(|&c| c == b'=').map_or(0, |a| a + 1); let by = cut(b, m.end(), find(b, b";", m.start()));
        if !rb!(r"^\s*(\$signed\(\s*\w+(\s*\[[^\]]*\])?\s*\)|\w+)\s*$").is_match(&b[from..m.start()]) || !rb!(r"^[\s\w'\[\]:]+$").is_match(by) { return Err("a signed >>> shift inside a larger expression".into()); }
    } }
    Ok((out.into_iter().map(|(f, s)| (f, string(&s.u))).collect(), notes))
}

/// Puts include files in place, up to eight deep.
fn includes(mut u: Vec<u16>, read: &dyn Fn(&str) -> Result<String, String>) -> Result<Vec<u16>, String> {
    const WORD: &[u8] = b"`include";
    for _ in 0..8 {
        let b = kinds(&u); let (mut o, mut done, mut at, mut any) = (vec![], 0, 0, false);
        while let Some(q) = find(&b, WORD, at) {
            at = q + 1; let Some(p) = line_start(&b, q, done) else { continue };
            let Some(m) = rb!(r#"^\s+""#).find(&b[q + WORD.len()..]) else { continue }; any = true;
            let name = q + WORD.len() + m.end(); let Some(e) = find(&b, b"\"", name).filter(|&e| e > name) else { continue };
            o.extend_from_slice(&u[done..p]); o.extend(read(&string(&u[name..e]))?.encode_utf16());
            done = b[e..].iter().position(|&c| is_line_end(c)).map_or(b.len(), |i| e + i); at = done;
        }
        if !any { break; } o.extend_from_slice(&u[done..]); u = o;
    }
    Ok(u)
}

/// `q <= #1 d` loses its delay: the check has made sure that the delay ends long before the next edge.
fn drop_delays(s: &mut Source) {
    let mut from = 0;
    while let Some(m) = rb!(r"<=\s*#\s*(\([^()]*\)|[\w.`]+)").find_at(&s.b, from).map(|m| m.range()) { from = m.start; s.u[m.start + 2..m.end].fill(32); s.b[m.start + 2..m.end].fill(b' '); }
}

/// `posedge c[3]` runs through a named wire.
fn name_clock_bits(s: &mut Source, f: &str, n: &mut u32, notes: &mut Vec<String>) -> Result<(), String> {
    while let Some(m) = rb!(r"\b(posedge|negedge)\s+(\w+)\s*\[([^\]:]+)\]").captures(&s.b) {
        let part = |i: usize| m.get(i).unwrap().range(); let (all, bit) = (part(0), s.code(part(3)));
        let at = s.b[..(all.start + 6).min(s.b.len())].windows(6).rposition(|w| w == b"always").ok_or("a clock bit outside an always block")?;
        let (edge, name, bit, w) = (s.code(part(1)), s.code(part(2)), js::trim(&bit), format!("similera_ck_{n}")); *n += 1;
        insert(&mut s.u, all, &format!("{edge} {w}")); insert(&mut s.u, at..at, &format!("wire {w} = {name}[{bit}]; "));
        notes.push(format!("{f}: {edge} {name}[{bit}] runs through a named wire")); s.renew();
    }
    Ok(())
}

/// One `integer i` for the loops of several blocks: each block gets its own (the check has shown that no value passes between them).
fn own_counters(s: &mut Source, f: &str, module: &str, v: &str, n: &mut u32, notes: &mut Vec<String>) -> Result<(), String> {
    if !module.is_ascii() || !v.is_ascii() { return Ok(()); }   // no `\b` beside such a name
    let b = &s.b; let Some(from) = regex(&format!(r"\bmodule\s+{module}\b"))?.find(b).map(|m| m.start()) else { return Ok(()) };
    let Some(to) = find(b, b"endmodule", from) else { return Ok(()) };
    let Some(decl) = regex(&format!(r"\b(integer|int|reg|logic|bit|byte)\b([^;()]*?)\b{v}\b"))?.captures(&b[from..to]).map(|m| (m.get(1).unwrap().range(), m.get(2).unwrap().range())) else { return Ok(()) };
    let sign_and_range = rb!(r"^\s*(signed\s*)?(\[[^\]]*\])?").find(&b[from..][decl.1.clone()]).map_or(0, |m| m.end());
    let kind = s.code(from + decl.0.start..from + decl.0.end) + &s.code(from + decl.1.start..from + decl.1.start + sign_and_range);
    let name = regex(&format!(r"\b{v}\b"))?; let (mut cuts, mut at) = (vec![], from);
    while let Some(m) = rb!(r"\balways(_ff|_comb|_latch)?\b").find_at(b, at).filter(|m| m.start() < to) {
        let mut i = m.end(); if let Some(e) = rb!(r"^\s*@\s*(\*|\w+)?").captures(&b[i..]) { i += e[0].len(); if e.get(1).is_none() { i = past_parens(b, i); } }
        at = stmt_end(b, i)?; if name.is_match(&b[i..at]) { cuts.push((m.start(), i, at)); }
    }
    if cuts.len() < 2 { return Ok(()); }
    for &(start, i, e) in cuts.iter().rev() {
        let new = format!("{v}_similera_{n}"); *n += 1; let body = &s.b[i..e];
        // not a port or member name (`.i`), not a digit of a constant (`'b`)
        let uses: Vec<usize> = name.find_iter(body).map(|m| m.start()).filter(|&q| q == 0 || !matches!(body[q - 1], b'.' | b'\'')).collect();
        for q in uses.into_iter().rev() { insert(&mut s.u, i + q..(i + q + v.len()).min(s.b.len()), &new); }
        insert(&mut s.u, start..start, &format!("{kind} {new}; "));
    }
    notes.push(format!("{f}: each block has its own {v}")); s.renew(); Ok(())
}

/// `<=` in a combinational block becomes `=` (the check has shown that both settle on the same values).
fn blocking_in_comb(s: &mut Source, f: &str, notes: &mut Vec<String>) -> Result<(), String> {
    let b = &s.b; let (mut at, mut places) = (0, vec![]);
    while let Some(m) = rb!(r"\balways(_comb|_latch)?\b").captures_at(b, at) {
        let mut i = m.get(0).unwrap().end(); at = i; let ev = rb!(r"^\s*@\s*(\*|\w+)?").captures(&b[i..(i + 200).min(b.len())]);
        if m.get(1).is_none() && ev.is_none() { continue; }
        if let Some(e) = ev { i += e[0].len(); if e.get(1).is_none() { let from = i; i = past_parens(b, i); if rb!(r"\b(pos|neg)edge\b").is_match(&b[from..i]) { continue; } } }
        at = stmt_end(b, i)?; assignments(b, i, at, &mut places);
    }
    for &j in &places { s.u[j] = b' ' as u16; s.u[j + 1] = b'=' as u16; }
    if !places.is_empty() { notes.push(format!("{f}: <= in a combinational block runs as =")); s.renew(); } Ok(())
}
/// The places of the `<=` that assign (not compare) in the statement from `i` to `e`: the first `<=` or `=` after the start of a statement, outside
/// parentheses, with a target before it.
fn assignments(b: &[u8], i: usize, e: usize, places: &mut Vec<usize>) {
    let (mut d, mut start, mut done, mut j) = (0i32, i, false, i);
    while j < e {
        let c = b[j]; j += 1;   // from here on `j` is the place after `c`
        match c { b'(' | b'[' | b'{' => d += 1, b')' | b']' | b'}' => { d -= 1; if c == b')' && d == 0 && !done { start = j; } } _ => {} }
        if d != 0 { continue; } if c == b';' { start = j; done = false; continue; } if done { continue; } if c == b':' { start = j; continue; }
        if is_word(c) && (j < 2 || !is_word(b[j - 2])) { let w = &b[j - 1..j - 1 + word_len(&b[j - 1..])]; if matches!(w, b"begin" | b"else" | b"end" | b"endcase" | b"fork" | b"join" | b"default") { j += w.len() - 1; start = j; continue; } }
        if c == b'=' { done = true; continue; }
        if c == b'<' && b.get(j) == Some(&b'=') { if rb!(r"^\s*(:\s*\w+\s+)?(\{[^}]*\}|[\w.]+(\s*\[[^\]]*\])*)\s*$").is_match(cut(b, start, Some(j - 1))) { places.push(j - 1); } done = true; j += 1; }
    }
}

/// `$readmemh("file", memory)` becomes one assignment for each word of the file.
fn memory_files(s: &mut Source, f: &str, read: &dyn Fn(&str) -> Result<String, String>, notes: &mut Vec<String>) -> Result<(), String> {
    let mut from = 0;
    while let Some(m) = rb!(r"\$readmem([hb])\s*\(").captures(&s.b[from..]) {
        let start = from + m.get(0).unwrap().start(); let (hex, raw) = (&m[1] == b"h", kinds(&s.u)); let close = find(&raw, b")", start); let call = cut(&raw, start, close);
        if close.is_none() { return Err("a $readmem call without its end".into()); }
        let q = rb!(r#"\(\s*"([^"]+)"\s*,\s*(\w+)\s*(,[^)]*)?"#).captures(call).filter(|q| q.get(3).is_none()).ok_or("a $readmem call with a computed name or a range")?;
        let part = |i: usize| { let r = q.get(i).unwrap().range(); string(&s.u[start + r.start..start + r.end]) }; let (file, name) = (part(1), part(2));
        let mut words = vec![]; let mut at = 0.0; let u = units(&read(&file)?); let b = blank(&u); let mut i = 0;
        while i < b.len() {
            if is_space(b[i]) { i += 1; continue; } let e = b[i..].iter().position(|&c| is_space(c)).map_or(b.len(), |n| i + n); let x = string(&u[i..e]); let k = word_len(&b[i..e]); let whole = k == e - i || b[i + k] == b';'; i = e;
            if let Some(a) = x.strip_prefix('@') { at = address(a); continue; }
            // with its width, as a plain constant would be 32 bits wide
            let width = if k > 0 && whole { (x[..k].bytes().filter(|&c| c != b'_').count() * if hex { 4 } else { 1 }).to_string() } else { String::new() };
            words.push(format!("{name}[{}] = {width}'{}{x};", number(at), if hex { 'h' } else { 'b' })); at += 1.0;
        }
        let end = find(&raw, b";", start.max(close.unwrap_or(0))).map_or(0, |e| e + 1);
        let mut new = s.u[..start].to_vec(); new.extend(format!("begin {} end", words.join(" ")).encode_utf16()); new.extend_from_slice(&s.u[end..]);
        s.u = new; s.renew(); from = start; notes.push(format!("{f}: {file} is loaded into the design"));
    }
    Ok(())
}
/// `parseInt(text, 16)`.
fn address(s: &str) -> f64 {
    let (neg, s) = match s.as_bytes() { [b'-', ..] => (true, &s[1..]), [b'+', ..] => (false, &s[1..]), _ => (false, s) }; let s = s.strip_prefix("0x").or(s.strip_prefix("0X")).unwrap_or(s);
    let bits: String = s.chars().map_while(|c| c.to_digit(16)).map(|d| format!("{d:04b}")).collect(); if bits.is_empty() { return f64::NAN; }
    let v = binary(&bits); if neg { -v } else { v }
}
/// A whole number as JavaScript writes it.
fn number(v: f64) -> String { if v.abs() >= 1e21 { format!("{v:e}").replace('e', "e+") } else if v == 0.0 { "0".into() } else { v.to_string() } }
