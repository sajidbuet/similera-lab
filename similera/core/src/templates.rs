// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Template files (spec 4.6, 9.6): header lines `# key: value` until a line `---`, then the body. Text of the templates is ours.
// Parameters (GB-T1): header lines `# param: id | label | kind | default [| extra]` with kind `ident`, `int` (extra `min..max`) or `choice`
// (extra `a,b`). The body holds `{{id}}` markers; `{{rst_active}}`, `{{rst_assert}}` and `{{rst_release}}` are derived from `rst` and `rst_pol`.
// Templates are plain text and never executed (v1 trust model): rendering only substitutes validated values.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind { Ident, Int { min: u32, max: u32 }, Choice(Vec<String>) }

#[derive(Clone, Debug, PartialEq)]
pub struct Param { pub id: String, pub label: String, pub kind: ParamKind, pub default: String }

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub id: String,
    pub format: u32,
    pub name: String,
    pub lang: String,
    pub description: String,
    /// `cursor` (insert at the cursor) or `file` (new file): the preferred use; the window offers both
    pub placement: String,
    /// `elab` (must elaborate with read_slang), `sim` (testbench: compiled together with `design`) or `wrap` (a snippet: tested inside a module made from `wrap`)
    pub test: String,
    pub top: String,
    pub design: Option<String>,
    /// port list of the module a `wrap` snippet is tested in (with markers)
    pub wrap: Option<String>,
    pub params: Vec<Param>,
    pub body: String,
}

/// The templates shipped inside the program, so that it works without any template folder.
pub const BUILTIN: &[(&str, &str)] = &[
    ("always_comb_block", include_str!("../templates/always_comb_block.tpl")),
    ("always_ff_block", include_str!("../templates/always_ff_block.tpl")),
    ("combinational_skeleton", include_str!("../templates/combinational_skeleton.tpl")), // error log S25: a first lab with gates only
    ("counter", include_str!("../templates/counter.tpl")),
    ("fsm", include_str!("../templates/fsm.tpl")),
    ("module_skeleton", include_str!("../templates/module_skeleton.tpl")),
    ("register", include_str!("../templates/register.tpl")),
    ("shift_register", include_str!("../templates/shift_register.tpl")),
    ("synchronizer", include_str!("../templates/synchronizer.tpl")),
    ("tb_counter", include_str!("../templates/tb_counter.tpl")),
    ("video_timing", include_str!("../templates/video_timing.tpl")),
];

fn parse_param(v: &str) -> Option<Param> {
    let f: Vec<&str> = v.split('|').map(|x| x.trim()).collect();
    if f.len() < 4 || f[0].is_empty() { return None; }
    let kind = match f[2] {
        "ident" => ParamKind::Ident,
        "int" => {
            let (a, b) = f.get(4).and_then(|e| e.split_once("..")).unwrap_or(("1", "64"));
            ParamKind::Int { min: a.trim().parse().unwrap_or(1), max: b.trim().parse().unwrap_or(64) }
        }
        "choice" => ParamKind::Choice(f.get(4).map(|e| e.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default()),
        _ => return None,
    };
    Some(Param { id: f[0].into(), label: f[1].into(), kind, default: f[3].into() })
}

/// Parses one template; `None` if there is no `---` line or no `name`.
pub fn parse(id: &str, text: &str) -> Option<Template> {
    let text = text.replace("\r\n", "\n");
    let (head, body) = text.split_once("\n---\n")?;
    let mut body = body.to_string();
    if !body.ends_with('\n') { body.push('\n'); }
    let mut t = Template { id: id.into(), format: 1, name: String::new(), lang: "sv".into(), description: String::new(), placement: "file".into(), test: "elab".into(), top: String::new(), design: None, wrap: None, params: vec![], body };
    for l in head.lines() {
        let Some(rest) = l.strip_prefix('#') else { continue };
        let Some((k, v)) = rest.split_once(':') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "format" => t.format = v.parse().unwrap_or(1), "name" => t.name = v, "lang" => t.lang = v, "description" => t.description = v, "placement" => t.placement = v,
            "test" => t.test = v, "top" => t.top = v, "design" => t.design = Some(v), "wrap" => t.wrap = Some(v),
            "param" => { if let Some(p) = parse_param(&v) { t.params.push(p); } }
            _ => {}
        }
    }
    if t.name.is_empty() { None } else { Some(t) }
}

/// Loads every `*.tpl` of a folder, sorted by id. Several folders can be merged by the caller (a later id overrides an earlier one).
pub fn load_dir(dir: &Path) -> Vec<Template> {
    let Ok(rd) = crate::fsx::read_dir(dir) else { return vec![] };
    let mut v: Vec<Template> = rd.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |x| x == "tpl"))
        .filter_map(|p| { let id = p.file_stem()?.to_string_lossy().to_string(); parse(&id, &crate::fsx::read_to_string(&p).ok()?) })
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// The per-user template folder: `templates` in the settings folder (`%APPDATA%\similera`, for a pre-release `similera-alpha`). None in a browser.
pub fn user_dir() -> Option<PathBuf> { if cfg!(target_arch = "wasm32") { None } else { Some(crate::datapack::settings_dir().join("templates")) } }

/// All templates: the built-in ones, overridden by id by `<bundle>/templates/` and then by the user folder (spec 4.6 loader path).
pub fn all(bundle: Option<&Path>, user: Option<&Path>) -> Vec<Template> {
    let mut m: BTreeMap<String, Template> = BTreeMap::new();
    for (id, text) in BUILTIN { if let Some(t) = parse(id, text) { m.insert(t.id.clone(), t); } }
    for d in [bundle.map(|b| b.join("templates")), user.map(|u| u.to_path_buf())].into_iter().flatten() {
        for t in load_dir(&d) { m.insert(t.id.clone(), t); }
    }
    let mut v: Vec<Template> = m.into_values().collect();
    // a stable, teaching-friendly order: files first (skeleton, counter, ...), snippets, testbench last
    let rank = |t: &Template| match (t.test.as_str(), t.placement.as_str()) { ("sim", _) => 3, (_, "cursor") => 2, _ => 1 };
    v.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.name.cmp(&b.name)));
    v
}

pub fn default_values(t: &Template) -> BTreeMap<String, String> { t.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect() }

const SV_WORDS: &[&str] = &[
    "module", "endmodule", "input", "output", "inout", "wire", "reg", "logic", "bit", "int", "integer", "begin", "end", "always", "always_ff", "always_comb", "always_latch", "assign",
    "if", "else", "case", "endcase", "for", "while", "initial", "posedge", "negedge", "parameter", "localparam", "function", "endfunction", "task", "endtask", "generate", "endgenerate",
    "typedef", "enum", "struct", "package", "interface", "default", "signed", "unsigned", "real", "time", "genvar", "return", "break", "continue", "do", "repeat", "forever", "fork", "join",
];

/// Checks the values against the parameters: identifiers (letters, digits, `_`; not starting with a digit; not a SystemVerilog keyword; at most 64 characters),
/// integers in range, choices from the list; the clock and the reset must differ. Unknown keys are refused.
pub fn validate(t: &Template, values: &BTreeMap<String, String>) -> Result<(), String> {
    for k in values.keys() { if !t.params.iter().any(|p| &p.id == k) { return Err(format!("`{k}` is not a parameter of the template `{}`", t.id)); } }
    for p in &t.params {
        let v = values.get(&p.id).map(|s| s.as_str()).unwrap_or(&p.default);
        match &p.kind {
            ParamKind::Ident => {
                let ok = !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !v.chars().next().unwrap().is_ascii_digit();
                if !ok { return Err(format!("{}: `{v}` is not a valid name (letters, digits and _, not starting with a digit, at most 64 characters)", p.label)); }
                if SV_WORDS.contains(&v) { return Err(format!("{}: `{v}` is a SystemVerilog keyword", p.label)); }
            }
            ParamKind::Int { min, max } => {
                let n: u32 = v.trim().parse().map_err(|_| format!("{}: `{v}` is not a whole number", p.label))?;
                if n < *min || n > *max { return Err(format!("{}: {n} is outside {min}..{max}", p.label)); }
            }
            ParamKind::Choice(c) => { if !c.iter().any(|x| x == v) { return Err(format!("{}: `{v}` is not one of {}", p.label, c.join(", "))); } }
        }
    }
    let get = |id: &str| t.params.iter().find(|p| p.id == id).map(|p| values.get(id).cloned().unwrap_or_else(|| p.default.clone()));
    if let (Some(c), Some(r)) = (get("clk"), get("rst")) { if c == r { return Err("the clock and the reset need different names".into()); } }
    Ok(())
}

fn marker_value(t: &Template, values: &BTreeMap<String, String>, key: &str) -> Result<String, String> {
    let get = |id: &str, fallback: &str| -> String {
        values.get(id).cloned().or_else(|| t.params.iter().find(|p| p.id == id).map(|p| p.default.clone())).unwrap_or_else(|| fallback.to_string())
    };
    let high = get("rst_pol", "low") == "high";
    match key {
        "rst_active" => { let r = get("rst", "rst_n"); Ok(if high { r } else { format!("!{r}") }) }
        "rst_assert" => Ok(if high { "1'b1" } else { "1'b0" }.into()),
        "rst_release" => Ok(if high { "1'b0" } else { "1'b1" }.into()),
        k if t.params.iter().any(|p| p.id == k) => Ok(get(k, "")),
        k => Err(format!("template `{}` uses the unknown marker `{{{{{k}}}}}`", t.id)),
    }
}

/// Substitutes the `{{id}}` markers of `src` (no validation: see `render`).
pub fn substitute(t: &Template, src: &str, values: &BTreeMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(src.len() + 64);
    let mut rest = src;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else { return Err(format!("template `{}`: a marker `{{{{` is not closed", t.id)) };
        out.push_str(&marker_value(t, values, after[..j].trim())?);
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The text to insert or to write for the given values; refuses invalid values.
pub fn render(t: &Template, values: &BTreeMap<String, String>) -> Result<String, String> {
    validate(t, values)?;
    substitute(t, &t.body, values)
}

/// The module a `wrap` snippet is tested in: the rendered snippet inside a module whose ports come from the `wrap` header.
pub fn render_wrapped(t: &Template, values: &BTreeMap<String, String>) -> Result<String, String> {
    let body = render(t, values)?;
    let ports = substitute(t, t.wrap.as_deref().unwrap_or(""), values)?;
    Ok(format!("module wrap_t ({ports});\n{body}endmodule\n"))
}

/// Name of the first module declared in `text` (the top of a rendered template).
pub fn first_module(text: &str) -> Option<String> {
    for l in text.lines() {
        let l = l.trim_start();
        if let Some(r) = l.strip_prefix("module ") { return Some(r.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect()); }
    }
    None
}

/// File name for a template written as a new file: the module it declares (`counter.sv`), else the template id.
pub fn file_name(t: &Template, rendered: &str) -> String {
    let base = first_module(rendered).filter(|m| !m.is_empty()).unwrap_or_else(|| t.id.clone());
    format!("{base}.{}", if t.lang == "v" { "v" } else { "sv" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Vec<Template> { let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates"); load_dir(&dir) }

    #[test]
    fn shipped_templates_parse_and_are_consistent() {
        let all = shipped();
        assert!(all.len() >= 9, "{} templates", all.len());
        assert_eq!(all.len(), BUILTIN.len(), "BUILTIN must list every file of core/templates");
        for t in &all {
            assert_eq!(t.format, 1);
            assert!(!t.body.trim().is_empty() && !t.top.is_empty() && !t.description.is_empty(), "{}", t.id);
            let r = render(t, &default_values(t)).unwrap_or_else(|e| panic!("{}: {e}", t.id));
            assert!(!r.contains("{{"), "{}: unresolved marker", t.id);
            if t.test != "wrap" { assert!(r.contains(&format!("module {}", t.top)), "{}: top `{}` not declared", t.id, t.top); }
            assert!(!r.contains("$dumpfile"), "{}: templates must not call $dumpfile (spec 4.6)", t.id);
            if t.test == "sim" {
                let d = t.design.as_ref().expect("a sim template names its design");
                assert!(all.iter().any(|x| &x.id == d), "{}: design `{d}` missing", t.id);
                assert!(r.contains("TB RESULT:") && r.contains("$finish"), "{}", t.id);
            }
            if t.test == "wrap" { assert!(t.wrap.is_some() && t.placement == "cursor", "{}", t.id); }
        }
        assert!(all.iter().any(|t| t.test == "sim") && all.iter().any(|t| t.id == "counter"));
        for id in ["counter", "register", "shift_register", "synchronizer", "fsm", "tb_counter", "module_skeleton", "always_ff_block", "always_comb_block"] { assert!(all.iter().any(|t| t.id == id), "{id}"); }
    }

    #[test]
    fn builtin_equals_the_files() {
        let files = shipped();
        for (id, text) in BUILTIN { let b = parse(id, text).unwrap(); assert_eq!(&b, files.iter().find(|t| &t.id == id).unwrap(), "{id}"); }
    }

    #[test]
    fn header_parsing() {
        let t = parse("x", "# name: A\n# test: sim\n# design: counter\n# param: w | Width | int | 8 | 2..16\n# param: c | Clock | ident | clk\n# param: p | Pol | choice | low | low,high\n---\nmodule a;\nendmodule\n").unwrap();
        assert_eq!((t.name.as_str(), t.test.as_str(), t.design.as_deref()), ("A", "sim", Some("counter")));
        assert_eq!(t.body, "module a;\nendmodule\n");
        assert_eq!(parse("y", "# name: B\n---\nmodule b; endmodule").unwrap().body, "module b; endmodule\n", "a body always ends with a newline");
        assert_eq!(t.params.len(), 3);
        assert_eq!(t.params[0].kind, ParamKind::Int { min: 2, max: 16 });
        assert_eq!(t.params[2].kind, ParamKind::Choice(vec!["low".into(), "high".into()]));
        assert!(parse("x", "no separator").is_none());
    }

    #[test]
    fn render_substitutes_and_derives_reset() {
        let t = shipped().into_iter().find(|t| t.id == "counter").unwrap();
        let d = render(&t, &default_values(&t)).unwrap();
        assert!(d.contains("module counter (") && d.contains("[8-1:0] q") && d.contains("!rst_n ? 8'd0 : q + 8'd1"), "{d}");
        let mut v = default_values(&t);
        v.insert("module".into(), "cnt32".into()); v.insert("width".into(), "32".into()); v.insert("rst".into(), "reset".into()); v.insert("rst_pol".into(), "high".into());
        let r = render(&t, &v).unwrap();
        assert!(r.contains("module cnt32 (") && r.contains("[32-1:0] q") && r.contains("reset ? 32'd0 : q + 32'd1") && !r.contains("!reset"), "{r}");
        assert_eq!(file_name(&t, &r), "cnt32.sv");
    }

    #[test]
    fn validation_refuses_bad_values() {
        let t = shipped().into_iter().find(|t| t.id == "counter").unwrap();
        let bad = |k: &str, v: &str| { let mut m = default_values(&t); m.insert(k.into(), v.into()); validate(&t, &m).is_err() };
        assert!(bad("module", "1abc") && bad("module", "a b") && bad("module", "a;b") && bad("module", "") && bad("module", "module") && bad("module", &"x".repeat(65)));
        assert!(bad("width", "0") && bad("width", "65") && bad("width", "x") && bad("width", "-1"));
        assert!(bad("rst_pol", "medium"));
        assert!(bad("clk", "rst_n"), "clock and reset must differ");
        let mut m = default_values(&t); m.insert("nope".into(), "1".into());
        assert!(validate(&t, &m).is_err());
        assert!(!bad("module", "ok_name2") && !bad("width", "64"));
        let sr = shipped().into_iter().find(|t| t.id == "shift_register").unwrap();
        let mut m = default_values(&sr); m.insert("width".into(), "1".into());
        assert!(validate(&sr, &m).is_err(), "a shift register needs at least 2 bits");
    }

    #[test]
    fn wrapped_snippets_form_a_module() {
        let t = shipped().into_iter().find(|t| t.id == "always_ff_block").unwrap();
        let w = render_wrapped(&t, &default_values(&t)).unwrap();
        assert!(w.starts_with("module wrap_t (input logic clk, input logic rst_n, input logic [7:0] d, output logic [7:0] q);") && w.ends_with("endmodule\n"), "{w}");
        assert_eq!(first_module(&w).as_deref(), Some("wrap_t"));
    }

    #[test]
    fn user_templates_override_by_id() {
        let d = crate::fsx::temp_dir().join(format!("similera-tpl-user-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d); crate::fsx::create_dir_all(&d).unwrap();
        crate::fsx::write(d.join("counter.tpl"), "# name: My counter\n# description: mine\n# top: counter\n---\nmodule counter; endmodule\n").unwrap();
        crate::fsx::write(d.join("extra.tpl"), "# name: Extra\n# description: e\n# top: e\n---\nmodule e; endmodule\n").unwrap();
        crate::fsx::write(d.join("junk.txt"), "ignored").unwrap();
        let v = all(None, Some(&d));
        assert_eq!(v.iter().find(|t| t.id == "counter").unwrap().name, "My counter");
        assert!(v.iter().any(|t| t.id == "extra") && v.len() == BUILTIN.len() + 1);
        crate::fsx::remove_dir_all(&d).unwrap();
    }
}
