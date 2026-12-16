// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Text operations of the code editor (all on character indices, as egui's cursors use): auto-indent, Tab and Shift+Tab, bracket matching.

const INDENT: usize = 4;

fn line_start(c: &[char], i: usize) -> usize { c[..i.min(c.len())].iter().rposition(|x| *x == '\n').map_or(0, |p| p + 1) }

/// Enter: replaces the selection [a, b) by a newline plus the indentation of the current line (one level deeper after `begin`, `(`, `{`).
/// Returns the new caret index.
pub fn enter(text: &mut String, a: usize, b: usize) -> usize {
    let mut c: Vec<char> = text.chars().collect();
    let (a, b) = (a.min(c.len()), b.min(c.len()));
    c.drain(a..b);
    let ls = line_start(&c, a);
    let indent: String = c[ls..a].iter().take_while(|x| **x == ' ' || **x == '\t').collect();
    let before: String = c[ls..a].iter().collect();
    let t = before.trim_end();
    let deeper = t.ends_with("begin") || t.ends_with('(') || t.ends_with('{') || t.ends_with("else") && false;
    let ins: String = format!("\n{}{}", indent, if deeper { " ".repeat(INDENT) } else { String::new() });
    let n = ins.chars().count();
    for (k, ch) in ins.chars().enumerate() { c.insert(a + k, ch); }
    *text = c.into_iter().collect();
    a + n
}

/// Tab / Shift+Tab. Without a multi-line selection: Tab inserts spaces up to the next multiple of 4 (replacing the selection),
/// Shift+Tab removes up to 4 leading spaces of the line. With a multi-line selection every selected line is indented or outdented.
/// Returns the new (anchor, caret).
pub fn tab(text: &mut String, a: usize, b: usize, shift: bool) -> (usize, usize) {
    let mut c: Vec<char> = text.chars().collect();
    let (lo, hi) = (a.min(b).min(c.len()), a.max(b).min(c.len()));
    let multi = c[lo..hi].contains(&'\n');
    let res;
    if !shift && !multi {
        c.drain(lo..hi);
        let col = lo - line_start(&c, lo);
        let n = INDENT - col % INDENT;
        for k in 0..n { c.insert(lo + k, ' '); }
        res = (lo + n, lo + n);
    } else {
        // lines touched: from the line of `lo` to the line of `hi` (not counting a last line the selection only touches at its start)
        let first = line_start(&c, lo);
        let last_end = if hi > lo && hi > 0 && c[hi - 1] == '\n' { hi - 1 } else { hi };
        let mut starts = vec![first];
        for i in first..last_end { if c[i] == '\n' { starts.push(i + 1); } }
        let (mut dlo, mut dhi) = (0isize, 0isize);
        for (k, &s0) in starts.iter().enumerate().rev() {
            if shift {
                let mut rm = 0;
                while rm < INDENT && s0 + rm < c.len() && (c[s0 + rm] == ' ') { rm += 1; }
                if rm == 0 && s0 < c.len() && c[s0] == '\t' { rm = 1; }
                c.drain(s0..s0 + rm);
                let rmi = rm as isize;
                if s0 + rm <= lo { dlo -= rmi; } else if s0 < lo { dlo -= (lo - s0) as isize; }
                if s0 + rm <= hi { dhi -= rmi; } else if s0 < hi { dhi -= (hi - s0) as isize; }
            } else {
                for _ in 0..INDENT { c.insert(s0, ' '); }
                if s0 <= lo && k == 0 { dlo += INDENT as isize; } else if s0 < lo { dlo += INDENT as isize; }
                if s0 <= hi { dhi += INDENT as isize; }
            }
        }
        let (nlo, nhi) = ((lo as isize + dlo).max(0) as usize, (hi as isize + dhi).max(0) as usize);
        res = if a <= b { (nlo, nhi) } else { (nhi, nlo) };
    }
    *text = c.into_iter().collect();
    res
}

/// Inserts a code snippet over the selection [a, b) (character indices). The snippet's own lines keep their relative indentation and are shifted by
/// the indentation of the caret's line; if the caret is not at the start of the line's text (only blanks before it) the snippet starts on a new line.
/// Returns the new caret index (the end of the inserted text). The text always ends the snippet with a newline when the caret was at a line start.
pub fn insert_snippet(text: &mut String, a: usize, b: usize, snippet: &str) -> usize {
    let mut c: Vec<char> = text.chars().collect();
    let (lo, hi) = (a.min(b).min(c.len()), a.max(b).min(c.len()));
    c.drain(lo..hi);
    let ls = line_start(&c, lo);
    let before: String = c[ls..lo].iter().collect();
    let indent: String = before.chars().take_while(|x| *x == ' ' || *x == '\t').collect();
    let blank_before = before.trim().is_empty();
    let body = snippet.trim_end_matches('\n');
    let mut ins = String::new();
    if !blank_before { ins.push('\n'); ins.push_str(&indent); }
    for (k, line) in body.split('\n').enumerate() {
        if k > 0 { ins.push('\n'); if !line.is_empty() { ins.push_str(&indent); } }
        ins.push_str(line);
    }
    // a snippet inserted at a line start keeps the line structure: the rest of the line (if any) moves to a new line
    let rest_blank = c[lo..].iter().take_while(|x| **x != '\n').all(|x| *x == ' ' || *x == '\t');
    if !rest_blank { ins.push('\n'); ins.push_str(&indent); } else if lo >= c.len() || c[lo] != '\n' { ins.push('\n'); }
    let n = ins.chars().count();
    for (k, ch) in ins.chars().enumerate() { c.insert(lo + k, ch); }
    *text = c.into_iter().collect();
    lo + n
}

/// The bracket next to the caret (after it, else before it) and its partner: (index, partner index).
pub fn match_bracket(text: &str, caret: usize) -> Option<(usize, usize)> {
    let c: Vec<char> = text.chars().collect();
    let try_at = |i: usize| -> Option<(usize, usize)> {
        let ch = *c.get(i)?;
        let (open, close, fwd) = match ch { '(' => ('(', ')', true), '[' => ('[', ']', true), '{' => ('{', '}', true), ')' => ('(', ')', false), ']' => ('[', ']', false), '}' => ('{', '}', false), _ => return None };
        let mut depth = 0i32;
        if fwd {
            for j in i..c.len().min(i + 40000) { if c[j] == open { depth += 1; } else if c[j] == close { depth -= 1; if depth == 0 { return Some((i, j)); } } }
        } else {
            for j in (i.saturating_sub(40000)..=i).rev() { if c[j] == close { depth += 1; } else if c[j] == open { depth -= 1; if depth == 0 { return Some((i, j)); } } }
        }
        None
    };
    try_at(caret).or_else(|| if caret > 0 { try_at(caret - 1) } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enter_keeps_indent_and_deepens_after_begin() {
        let mut t = "    always @(posedge clk) begin".to_string();
        let n = t.chars().count();
        let c = enter(&mut t, n, n);
        assert_eq!(t, "    always @(posedge clk) begin\n        ");
        assert_eq!(c, t.chars().count());
    }
    #[test]
    fn tab_and_shift_tab() {
        let mut t = "a\nb\nc".to_string();
        let (a, b) = tab(&mut t, 0, 5, false);
        assert_eq!(t, "    a\n    b\n    c");
        assert!(a < b);
        let n = t.chars().count();
        tab(&mut t, 0, n, true);
        assert_eq!(t, "a\nb\nc");
        let mut u = "ab".to_string();
        assert_eq!(tab(&mut u, 1, 1, false), (4, 4));
        assert_eq!(u, "a   b");
    }
    #[test]
    fn snippet_at_a_line_start_and_in_the_middle() {
        let sn = "always_ff @(posedge clk) begin\n  q <= d;\nend\n";
        // empty file
        let mut t = String::new();
        let c = insert_snippet(&mut t, 0, 0, sn);
        assert_eq!(t, "always_ff @(posedge clk) begin\n  q <= d;\nend\n");
        assert_eq!(c, t.chars().count());
        // inside an indented block, at the start of the text of a line: lines get the indentation
        let mut t = "module m;\n  \nendmodule\n".to_string();
        let caret = "module m;\n  ".chars().count();
        insert_snippet(&mut t, caret, caret, sn);
        assert_eq!(t, "module m;\n  always_ff @(posedge clk) begin\n    q <= d;\n  end\nendmodule\n");
        // in the middle of a line: starts on a new line, and the rest of the line follows on its own line
        let mut t = "  wire a; wire b;".to_string();
        let caret = "  wire a;".chars().count();
        insert_snippet(&mut t, caret, caret, "assign b = a;");
        assert_eq!(t, "  wire a;\n  assign b = a;\n   wire b;");
        // replaces a selection
        let mut t = "x\nOLD\ny\n".to_string();
        insert_snippet(&mut t, 2, 5, "NEW\n");
        assert_eq!(t, "x\nNEW\ny\n");
    }

    #[test]
    fn brackets() {
        assert_eq!(match_bracket("f(a[1], b)", 1), Some((1, 9)));
        assert_eq!(match_bracket("f(a[1], b)", 10), Some((9, 1)));
        assert_eq!(match_bracket("abc", 1), None);
    }
}
