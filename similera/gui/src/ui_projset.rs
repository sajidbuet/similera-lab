// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// U-4a: the limits on the Project page of Settings. Each is a key of similera.proj; an absent key means the built-in default (for the time limit,
// the application's value in gui.cfg), so turning "This project" off removes the key and the project falls back again.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use similera_core::project::Project;

/// A limit of the project: its key, label, unit, range and tooltip.
pub struct Limit { pub key: &'static str, pub label: &'static str, pub unit: &'static str, pub min: u64, pub max: u64, pub tip: &'static str }

pub const NETLIST_VCD: &str = "netlist_vcd_cap_mb";
pub const BOARD_VCD: &str = "board_vcd_cap_mb";
pub const SIM_VCD: &str = "sim_vcd_cap_mb";
pub const SIM_TIMEOUT: &str = "sim_timeout_s";
pub const RUNS_KEEP: &str = "runs_keep";

pub const LIMITS: [Limit; 5] = [
    Limit { key: NETLIST_VCD, label: "Netlist VCD limit", unit: " MiB", min: 1, max: 8192, tip: "Simulate Mapped Netlist: above this size of the netlist's VCD file the simulation stops with SIM-004. The netlist's file is about nine times the size of the RTL one." },
    Limit { key: BOARD_VCD, label: "Board-run VCD limit", unit: " MiB", min: 1, max: 8192, tip: "Board Simulation: above this size of the run's VCD file the simulation stops with SIM-004." },
    Limit { key: SIM_VCD, label: "Simulation VCD limit", unit: " MiB", min: 0, max: 8192, tip: "Run Simulation: above this size of the dump file the simulation stops (0 = no limit)." },
    Limit { key: SIM_TIMEOUT, label: "Simulation time limit", unit: " s", min: 0, max: 86_400, tip: "Run Simulation stops after this many seconds if the testbench has not reached $finish (0 = no limit)." },
    Limit { key: RUNS_KEEP, label: "Run retention", unit: " runs", min: 1, max: 1000, tip: "How many runs the project's runs folder keeps: after a successful run the oldest beyond this number are deleted (a run marked Keep never is)." },
];

const MIB: u64 = 1024 * 1024;

/// The project's own value of `l`, when its key is present, a number, and in range.
pub fn value_of(proj: &Project, l: &Limit) -> Option<u64> {
    proj.get(l.key).and_then(|v| v.trim().parse::<u64>().ok()).filter(|v| (l.min..=l.max).contains(v))
}

/// What applies when the project has no key for `l`: the value, and how it is described. `app_timeout_s`: Settings > Flow (gui.cfg).
pub fn default_of(proj: &Project, l: &Limit, app_timeout_s: u64) -> (u64, String) {
    let vcd = similera_core::simnet::DEFAULT_VCD_CAP / MIB;
    match l.key {
        BOARD_VCD => match value_of(proj, &LIMITS[0]) { Some(n) => (n, format!("the netlist limit ({n} MiB)")), None => (vcd, format!("{vcd} MiB")) },
        SIM_TIMEOUT => (app_timeout_s, if app_timeout_s == 0 { "the application's: no limit".into() } else { format!("the application's ({app_timeout_s} s)") }),
        RUNS_KEEP => (20, "20 runs".into()),
        SIM_VCD => { let s = similera_core::simcheck::DEFAULT_SIM_VCD_CAP / MIB; (s, format!("{s} MiB")) }
        _ => (vcd, format!("{vcd} MiB")),
    }
}

/// Writes the project's own value of `key`, or removes the key (`None`); the caller saves the file.
pub fn set_limit(proj: &mut Project, key: &str, v: Option<u64>) { proj.set(key, &v.map(|n| n.to_string()).unwrap_or_default()); }

/// The limits as a grid: "This project" on with its value, or off with the default that applies. Saves similera.proj on a change; true then.
pub fn limits_grid(ui: &mut Ui, p: &Palette, proj: &mut Project, app_timeout_s: u64) -> bool {
    let mut changed = false;
    egui::Grid::new("proj_limits").num_columns(3).spacing([14.0, 8.0]).show(ui, |ui| {
        for l in &LIMITS {
            ui.label(l.label).on_hover_text(l.tip);
            let own = value_of(proj, l);
            let (def, def_text) = default_of(proj, l, app_timeout_s);
            ui.horizontal(|ui| {
                let mut on = own.is_some();
                if ui.checkbox(&mut on, "This project").on_hover_text(format!("On: the project's own value, saved as {} in similera.proj. Off: the key is removed and the default applies.", l.key)).changed() {
                    set_limit(proj, l.key, if on { Some(def.clamp(l.min, l.max)) } else { None });
                    changed = true;
                }
                let mut v = own.unwrap_or(def);
                if ui.add_enabled(on, egui::DragValue::new(&mut v).range(l.min..=l.max).suffix(l.unit)).on_hover_text(l.tip).changed() && on {
                    set_limit(proj, l.key, Some(v));
                    changed = true;
                }
            });
            ui.label(RichText::new(format!("default: {def_text}")).size(12.0).color(p.dim));
            ui.end_row();
        }
    });
    if changed { changed = proj.save_proj_file().is_ok(); }
    changed
}

/// S29: the project's choice for a clock with a create_clock that fails timing (`timing_allow_fail` in similera.proj). Off (the default): Implementation
/// stops with TIM-010. On: the bitstream is written and TIM-010 is an Important warning. A clock without create_clock never stops the build
/// (TIM-009). Saves similera.proj on a change; true then.
pub fn timing_toggle(ui: &mut Ui, p: &Palette, proj: &mut Project) -> bool {
    let key = similera_core::timingcons::ALLOW_FAIL_KEY;
    let mut on = similera_core::timingcons::allow_fail(proj);
    let r = ui.checkbox(&mut on, "Write the bitstream even when a constrained clock fails timing")
        .on_hover_text(format!("Saved in the project ({key}=1 in similera.proj). Off: Implementation stops when a clock that has a create_clock line misses its period (TIM-010). A clock without create_clock (made by logic, such as a button pulse) never stops the build: it is timed at the default 100 MHz and only warned about (TIM-009)."));
    ui.add(egui::Label::new(RichText::new("Clocks without create_clock (a button or a counter used as a clock) only give a warning and never stop the build.").size(12.0).color(p.dim)).wrap());
    if !r.changed() { return false; }
    proj.set(key, if on { "1" } else { "" });
    proj.save_proj_file().is_ok()
}

/// A5: "Faster place and route (experimental)" (`pnr_fast=1` in similera.proj), for Artix-7 projects. Saves similera.proj on a change; true then.
pub fn pnr_fast_toggle(ui: &mut Ui, p: &Palette, proj: &mut Project) -> bool {
    use similera_core::flow::{pnr_fast, pnr_fast_offered, PNR_FAST_ARG, PNR_FAST_KEY};
    if !pnr_fast_offered(&proj.part) {
        ui.add(egui::Label::new(RichText::new("No options for this chip: its place and route takes seconds.").size(12.0).color(p.dim)).wrap());
        return false;
    }
    let mut on = pnr_fast(proj);
    let r = ui.checkbox(&mut on, "Faster place and route (experimental)")
        .on_hover_text(format!("Saved in the project ({PNR_FAST_KEY}=1 in similera.proj). On: nextpnr runs with {PNR_FAST_ARG}, which its authors call a prototype. Two large sample designs were built in about half and a third of the time, with a clock 4 % and 12 % slower. Off (the default): the usual, tested settings. Small designs gain nothing."));
    ui.add(egui::Label::new(RichText::new("For large designs that take minutes. The clock reached can be lower: look at the timing report.").size(12.0).color(p.dim)).wrap());
    if !r.changed() { return false; }
    proj.set(PNR_FAST_KEY, if on { "1" } else { "" });
    proj.save_proj_file().is_ok()
}

/// B2-06 (author 2026-12-19): Run Simulation compiles with `-Wall` when on (`sim_wall=1` in similera.proj); off by default. Saves
/// similera.proj on a change; true then.
pub fn wall_toggle(ui: &mut Ui, p: &Palette, proj: &mut Project) -> bool {
    let mut on = similera_core::flow::sim_wall(proj);
    let r = ui.checkbox(&mut on, "Show all compile warnings (-Wall)")
        .on_hover_text("Saved in the project (sim_wall=1 in similera.proj). On: Run Simulation compiles with Icarus's -Wall, so warnings such as an implicit wire, a port of the wrong width or a missing timescale appear in Messages. Off (the default): only the warnings Icarus prints without -Wall.");
    ui.add(egui::Label::new(RichText::new("A clean compile prints no warning; turn this on to check that.").size(12.0).color(p.dim)).wrap());
    if !r.changed() { return false; }
    proj.set("sim_wall", if on { "1" } else { "" });
    proj.save_proj_file().is_ok()
}

/// Settings > New project (U-4b): what the New Project wizard starts from each time it opens, saved in gui.cfg; the limits ticked here are written
/// into each new project's similera.proj at creation (D8), existing projects keep theirs. `boards`: (id, label); `tpls`: (id, name) of the
/// design templates. True when a value changed (the caller saves gui.cfg).
pub fn new_defaults_page(ui: &mut Ui, p: &Palette, d: &mut crate::config::NewDefaults, boards: &[(String, String)], tpls: &[(String, String)], app_timeout_s: u64) -> bool {
    use crate::config::NewDefaults;
    let before = d.clone();
    let label_of = |list: &[(String, String)], id: &str, empty: &str| if id.is_empty() { empty.to_string() } else { list.iter().find(|x| x.0 == id).map_or(format!("{id} (not installed)"), |x| x.1.clone()) };
    egui::Grid::new("np_defaults").num_columns(2).spacing([16.0, 8.0]).min_col_width(130.0).show(ui, |ui| {
        ui.label("Location");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut d.location).desired_width(300.0).hint_text("the folder used last (the projects folder at first)"));
            if ui.button("Browse...").clicked() { if let Some(f) = crate::dlgutil::FileDialog::new().set_title("Folder for new projects").pick_folder() { d.location = f.display().to_string(); } }
        });
        ui.end_row();
        ui.label("Board");
        egui::ComboBox::from_id_salt("np_board").selected_text(label_of(boards, &d.board, "the first board")).show_ui(ui, |ui| {
            ui.selectable_value(&mut d.board, String::new(), "the first board");
            for (id, l) in boards { ui.selectable_value(&mut d.board, id.clone(), l); }
        });
        ui.end_row();
        ui.label("Start from");
        // S25: no value set means an RTL project from a template; "An example" is saved as "example"
        egui::ComboBox::from_id_salt("np_starter").selected_text(NewDefaults::STARTERS.iter().find(|s| s.0 == d.starter).map_or("A template", |s| s.1)).show_ui(ui, |ui| {
            for (k, l) in NewDefaults::STARTERS { let v = if k == "template" { String::new() } else { k.to_string() }; ui.selectable_value(&mut d.starter, v, l); }
        });
        ui.end_row();
        if d.starter == "example" {
            ui.label("Example");
            egui::ComboBox::from_id_salt("np_example").selected_text(similera_core::newproject::EXAMPLES.iter().find(|e| e.id == d.example).map_or(similera_core::newproject::EXAMPLES[0].title, |e| e.title)).show_ui(ui, |ui| {
                for (i, ex) in similera_core::newproject::EXAMPLES.iter().enumerate() { let v = if i == 0 { String::new() } else { ex.id.to_string() }; ui.selectable_value(&mut d.example, v, ex.title); }
            });
            ui.end_row();
        }
        if d.starter.is_empty() || d.starter == "template" {
            ui.label("Template");
            egui::ComboBox::from_id_salt("np_template").selected_text(label_of(tpls, &d.template, "Counter")).show_ui(ui, |ui| {
                for (id, n) in tpls { let v = if id == "counter" { String::new() } else { id.clone() }; ui.selectable_value(&mut d.template, v, n); }
            });
            ui.end_row();
        }
        ui.label("Constraints");
        egui::ComboBox::from_id_salt("np_cons").selected_text(NewDefaults::CONSTRAINTS.iter().find(|s| s.0 == d.constraints).map_or("", |s| s.1)).width(320.0).truncate().show_ui(ui, |ui| {
            for (k, l) in NewDefaults::CONSTRAINTS { ui.selectable_value(&mut d.constraints, k.to_string(), l); }
        });
        ui.end_row();
    });
    ui.add_space(8.0);
    ui.label(RichText::new("LIMITS WRITTEN INTO NEW PROJECTS").size(11.5).color(p.dim));
    egui::Grid::new("np_limits").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
        for l in &LIMITS {
            ui.label(l.label).on_hover_text(l.tip);
            let mut on = d.limit(l.key).is_some();
            let builtin = match l.key { RUNS_KEEP => 20, SIM_TIMEOUT => app_timeout_s, _ => 200 };
            let mut v = d.limit(l.key).unwrap_or(builtin);
            ui.horizontal(|ui| {
                let r = ui.checkbox(&mut on, "Write");
                crate::a11y::name(&r, &format!("Write {}", l.label), true);
                let dv = ui.add_enabled(on, egui::DragValue::new(&mut v).range(l.min..=l.max).suffix(format!(" {}", l.unit)));
                crate::a11y::name(&dv, &format!("{} for new projects", l.label), on);
            });
            d.set_limit(l.key, if on { Some(v.clamp(l.min, l.max)) } else { None });
            ui.label(RichText::new(if on { format!("{}={} in similera.proj", l.key, v) } else { "not written: the built-in default".to_string() }).size(12.0).color(p.dim));
            ui.end_row();
        }
    });
    ui.add(egui::Label::new(RichText::new("The New Project wizard starts from these values each time it opens. Existing projects keep their own values (Settings > Project).").size(12.0).color(p.dim)).wrap());
    // keep the order of the limits stable (LIMITS order), so gui.cfg does not change when nothing changed
    d.limits.sort_by_key(|(k, _)| LIMITS.iter().position(|l| l.key == k).unwrap_or(99));
    let mut b = before.clone(); b.limits.sort_by_key(|(k, _)| LIMITS.iter().position(|l| l.key == k).unwrap_or(99));
    *d != b
}
#[cfg(test)]
mod tests {
    use super::*;

    fn work(tag: &str) -> (std::path::PathBuf, Project) {
        let w = std::env::temp_dir().join(format!("similera-u4-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&w); similera_core::fsx::create_dir_all(&w).unwrap();
        let from = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4");
        for e in similera_core::fsx::read_dir(&from).unwrap().flatten() { if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), w.join(e.file_name())).unwrap(); } }
        let p = Project::load(&w).unwrap();
        (w, p)
    }

    /// U-4a: the five limits are written to similera.proj, read back after a reload, and used by the flow's own readers; off removes the keys.
    #[test]
    fn u4_vcd_caps_and_runs_keep_round_trip_in_proj() {
        use similera_core::{boardsim::RunOpts, rundiff::keep_setting, simcheck::Limits};
        let (w, mut p) = work("limits");
        for l in &LIMITS { assert_eq!(value_of(&p, l), None, "led4 has no {}", l.key); }
        assert_eq!(default_of(&p, &LIMITS[1], 60).0, 200, "the board limit falls back to 200 MiB");
        assert_eq!(default_of(&p, &LIMITS[2], 60).0, 1024, "Run Simulation's limit is 1 GiB by default (beta.2)");
        set_limit(&mut p, NETLIST_VCD, Some(64));
        assert_eq!(default_of(&p, &LIMITS[1], 60), (64, "the netlist limit (64 MiB)".to_string()), "then to the netlist limit");
        set_limit(&mut p, BOARD_VCD, Some(32));
        set_limit(&mut p, SIM_VCD, Some(0));
        set_limit(&mut p, SIM_TIMEOUT, Some(5));
        set_limit(&mut p, RUNS_KEEP, Some(7));
        p.save_proj_file().unwrap();
        let q = Project::load(&w).unwrap();
        let got: Vec<Option<u64>> = LIMITS.iter().map(|l| value_of(&q, l)).collect();
        assert_eq!(got, vec![Some(64), Some(32), Some(0), Some(5), Some(7)]);
        assert_eq!(crate::ui_netcmp::cap_mib(&q), 64);
        assert_eq!(RunOpts::for_project(&q).vcd_cap, 32 * MIB);
        let lim = Limits::from_project(&q, 60);
        assert_eq!((lim.timeout, lim.vcd_cap), (Some(std::time::Duration::from_secs(5)), u64::MAX), "0 MiB = no limit");
        assert_eq!(keep_setting(&q), 7);
        // the other keys of the file are kept
        assert_eq!((q.part.as_str(), q.top.as_str(), q.docs.len()), (p.part.as_str(), p.top.as_str(), p.docs.len()));
        // off: the keys are removed and the defaults apply again
        let mut q = q;
        for l in &LIMITS { set_limit(&mut q, l.key, None); }
        q.save_proj_file().unwrap();
        let r = Project::load(&w).unwrap();
        for l in &LIMITS { assert!(r.get(l.key).is_none(), "{} removed", l.key); }
        assert_eq!((keep_setting(&r), RunOpts::for_project(&r).vcd_cap, Limits::from_project(&r, 60)), (20, 200 * MIB, Limits::default()));
        let text = similera_core::fsx::read_to_string(w.join("similera.proj")).unwrap();
        assert!(!LIMITS.iter().any(|l| text.contains(l.key)), "{text}");
        // an out-of-range value in the file is not the project's own value
        let mut s = r;
        s.set(RUNS_KEEP, "5000");
        assert_eq!(value_of(&s, &LIMITS[4]), None);
        let _ = similera_core::fsx::remove_dir_all(&w);
    }
}
