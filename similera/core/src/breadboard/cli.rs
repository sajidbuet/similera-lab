// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// `similera-cli breadboard <check|list|table|pins|svg> <project-dir>`.
use super::*;

const USAGE: &str = "usage: similera-cli breadboard <check|list|table|pins|svg> <project-dir> [--write] [--out <file.svg>] [--bundle <dir>]";

/// The breadboard of a project with the pins of its board (when the board has a breadboard).
pub fn open(dir: &Path) -> Result<(Project, Doc, Option<(BoardPack, BoardPins)>), String> {
    let p = Project::load(dir)?;
    let d = Doc::load(&p.dir).ok_or(format!("{} has no {FILE}", dir.display()))??;
    if d.board.is_empty() { return Ok((p, d, None)); }
    let b = BoardPack::for_part(&p.part).filter(|b| b.id == d.board).ok_or(format!("the breadboard is drawn beside the board `{}`, the project is for {}", d.board, p.part))?;
    let l = Layout::for_board(&b)?.ok_or(format!("there is no drawing of {}", b.title))?;
    let pins = BoardPins::of(&b, &l, Some(&p));
    Ok((p, d, Some((b, pins))))
}

pub fn cli(a: &[String]) -> i32 {
    let (Some(sub), Some(dir)) = (a.first(), a.get(1).filter(|f| !f.starts_with("--"))) else { eprintln!("{USAGE}"); return 2 };
    let (mut p, d, b) = match open(Path::new(dir)) { Ok(x) => x, Err(e) => { eprintln!("{e}"); return 2 } };
    let pins = b.as_ref().map(|b| &b.1);
    let c = Circuit::new(&d, pins);
    match sub.as_str() {
        "check" => {
            let v = checks::check(&d, &c, pins);
            for n in &v { println!("{}: [{}] {}", n.sev.label(), n.id, n.text); }
            let e = v.iter().filter(|n| n.sev == Sev::Error).count();
            println!("breadboard: {} part(s), {} wire(s): {e} error(s), {} warning(s)", d.parts.len(), d.wires.len(), v.iter().filter(|n| n.sev == Sev::Warning).count());
            (e > 0) as i32
        }
        "svg" => {
            let out = a.iter().position(|x| x == "--out").and_then(|i| a.get(i + 1)).map_or_else(|| p.dir.join("breadboard.svg"), std::path::PathBuf::from);
            let (g, v) = art::Pen::sheet(&d, pins, &art::Live { on: c.controls.iter().filter(|k| d.parts[k.part].on >> k.bit & 1 == 1).map(|k| (k.part, k.bit)).collect(), ..Default::default() });
            match crate::fsx::write(&out, art::svg(g.size, &v)) { Ok(()) => { println!("wrote {}", out.display()); 0 } Err(e) => { eprintln!("cannot write {}: {e}", out.display()); 1 } }
        }
        "list" => { for (i, l) in wiring_list(&d).iter().enumerate() { println!("{:>3}. {l}", i + 1); } 0 }
        "table" => {
            let given = a.iter().position(|x| x == "--bundle").and_then(|i| a.get(i + 1)).map(std::path::PathBuf::from);
            let t = match truth_table(&d) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1 } };
            print!("{}", t.text());
            let Some(root) = crate::bundle::find(given.as_deref()) else { return 0 };
            if p.top.is_empty() || !p.docs.iter().any(|x| x.kind == crate::project::Kind::Design) { return 0; }
            match compare::compare(&d, &p, &crate::bundle::Tools::from_bundle(&root)) {
                Ok(r) => {
                    for n in &r.notes { println!("{n}"); }
                    let w = r.wrong();
                    for i in &w { println!("row {}: the chips give {}, `{}` gives {}", i + 1, r.table.rows[*i].1.iter().map(|l| level_char(*l)).collect::<String>(), r.module, r.verilog[*i].iter().map(|l| l.map_or('-', level_char)).collect::<String>()); }
                    println!("chips and `{}`: {}", r.module, if w.is_empty() { format!("the same in all {} rows", r.table.rows.len()) } else { format!("different in {} of {} rows", w.len(), r.table.rows.len()) });
                    !w.is_empty() as i32
                }
                Err(e) => { println!("not compared with the Verilog: {e}"); 0 }
            }
        }
        "pins" => {
            let Some((b, pins)) = &b else { eprintln!("this breadboard has no FPGA board beside it"); return 1 };
            let t = PinTable::from_project(&p, b);
            let rows = pins::rows(&d, &c, pins, &t.bits, &t.assign);
            let mut text = pins::file_of(&p);
            for r in &rows {
                println!("pin {:<4} {:<24} {}", r.key, if r.to.is_empty() { "-" } else { &r.to }, match (&r.port, &r.propose) { (Some(p), _) => p.clone(), (_, Some(p)) => format!("{p}  (proposed)"), _ => "no port".into() });
                if let Some(x) = &r.propose { let net = c.net_at(&Place::Board(r.key.clone())); text.1 = pins::set_pin(&text.0, &text.1, x, b.by_id(&r.res), r.out == Some(false) && net.map_or(false, |n| pins::wants_pull(&c, n))); }
            }
            if a.iter().any(|x| x == "--write") {
                return match crate::board::apply_xdc(&mut p, &text.1).and_then(|n| p.save_all().map(|_| n)) { Ok(n) => { println!("wrote {n}"); 0 } Err(e) => { eprintln!("{e}"); 1 } };
            }
            0
        }
        _ => { eprintln!("{USAGE}"); 2 }
    }
}
