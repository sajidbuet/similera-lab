// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Device packs and boards in the GUI (spec 5.1.7, GS-13): the discovered packs (valid ones, and refused ones greyed with their reasons), what the
// choosers of a project offer (`choices`: device pack, part, board; drawn on the Board page of Edit Project, U-5) and "Rescan". The registry is read once, installed for the other choosers (the New
// Project wizard reads the installed boards) and read again by Rescan. The packs are the shipped read-only folders (no per-user folder: DEC-21).
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use crate::theme::Palette;
use eframe::egui::{self, RichText, Ui};
use similera_core::bundle::Tools;
use similera_core::pack::{self, BoardInfo, EntryState, PartInfo, Registry};

#[derive(Default)]
pub struct State { reg: Option<Registry>, key: String }

/// What the three choosers offer for the current choice.
pub struct Choices { pub packs: Vec<(String, String)>, pub parts: Vec<PartInfo>, pub boards: Vec<BoardInfo> }

/// The choosers (5.1.7): with a board chosen only the parts of its device pack are offered; with a device pack chosen its parts and its boards;
/// with neither, every part of every valid device pack and every valid board.
pub fn choices(reg: &Registry, pack: Option<&str>, board: Option<&str>) -> Choices {
    let devices = reg.devices();
    let boards = reg.boards();
    let pack_of_board = board.and_then(|b| boards.iter().find(|x| x.id == b)).map(|b| b.device_pack.clone());
    let pack = pack_of_board.or_else(|| pack.filter(|p| !p.is_empty()).map(String::from));
    let parts: Vec<PartInfo> = match &pack {
        Some(p) => reg.parts_of(p),
        None => { let mut v: Vec<PartInfo> = vec![]; for d in &devices { for p in &d.parts { if !v.iter().any(|x| x.name == p.name) { v.push(p.clone()); } } } v }
    };
    Choices {
        packs: devices.iter().map(|d| (d.id.clone(), d.title.clone())).collect(),
        boards: boards.into_iter().filter(|b| pack.as_ref().map_or(true, |p| &b.device_pack == p)).collect(),
        parts,
    }
}

impl State {
    /// Reads the packs once per tool folder; installs the registry for the wizard's board chooser.
    pub fn ensure(&mut self, tools: &Tools) {
        let key = tools.root.display().to_string();
        if self.reg.is_none() || self.key != key { self.reload(tools); self.key = key; }
    }
    /// "Rescan": reads the shipped folders again.
    pub fn reload(&mut self, tools: &Tools) {
        let r = pack::default_registry(tools);
        pack::install_registry(r.clone());
        self.reg = Some(r);
    }
    /// As `reload`, from given folders (tests, and an instructor's trial folders).
    pub fn reload_from(&mut self, packs: &std::path::Path, boards: &std::path::Path, tools: &Tools) {
        let r = Registry::from_dirs(packs, boards, tools.clone());
        pack::install_registry(r.clone());
        self.key = tools.root.display().to_string();
        self.reg = Some(r);
    }
    pub fn registry(&self) -> Option<&Registry> { self.reg.as_ref() }
}

fn state_label(s: EntryState) -> &'static str { match s { EntryState::Ok | EntryState::Incomplete => "ready", EntryState::Refused => "refused" } }

/// The "Device packs" page of Settings (Application, U-4a): the discovered packs and boards, and Rescan. Saves nothing.
pub fn settings_page(ui: &mut Ui, st: &mut State, p: &Palette, tools: &Tools) {
    st.ensure(tools);
    let mut rescan = false;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Rescan").on_hover_text("Read the shipped packs and boards again").clicked() { rescan = true; }
        let from = pack::shipped_dirs(tools).map(|(a, _)| a.display().to_string()).unwrap_or_else(|| "built into the program (no packs folder found)".into());
        ui.add(egui::Label::new(RichText::new(format!("packs from {from}")).size(12.0).color(p.dim)).wrap());
    });
    if rescan { st.reload(tools); }
    let Some(reg) = st.reg.clone() else { return };
    ui.add_space(6.0);
    ui.label(RichText::new("INSTALLED").size(11.5).color(p.dim));
    for e in reg.listing() {
        let (col, ink) = match e.state { EntryState::Ok | EntryState::Incomplete => (p.ok, p.text), EntryState::Refused => (p.dim, p.dim) };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{:<10}", state_label(e.state))).monospace().size(12.0).color(col));
            ui.label(RichText::new(format!("{} {}", e.kind, e.id)).color(ink).strong());
            let d = if e.title.is_empty() { e.detail.clone() } else if e.detail.is_empty() { e.title.clone() } else { format!("{}  ({})", e.title, e.detail) };
            ui.add(egui::Label::new(RichText::new(d).size(12.5).color(p.dim)).wrap());
        }).response.on_hover_text(format!("folder: {}", e.folder));
        // review F7: the open points of a pack that works are for developers; only a refused pack shows its reasons at once
        if e.state == EntryState::Incomplete {
            egui::CollapsingHeader::new(RichText::new(format!("Notes for developers ({})", e.reasons.len())).size(12.0).color(p.dim)).id_salt(("pack_notes", &e.kind, &e.id)).show(ui, |ui| {
                for r in &e.reasons { ui.add(egui::Label::new(RichText::new(format!("{} {}: {}", r.id, r.key, r.text)).size(12.0).color(p.dim)).wrap()); }
            });
            continue;
        }
        for r in &e.reasons {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(24.0);
                ui.add(egui::Label::new(RichText::new(format!("{} {}: {}", r.id, r.key, r.text)).size(12.0).color(p.err)).wrap());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixtures() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("core").join("tests").join("fixtures") }
    fn reg() -> Registry {
        Registry::from_dirs(&fixtures().join("packs-test"), &fixtures().join("boards-test"), Tools::from_bundle(Path::new("C:\\similera fake bundle")))
    }

    #[test]
    fn chooser_offers_the_dummy_pack_and_follows_the_board() {
        let r = reg();
        let all = choices(&r, None, None);
        assert!(all.packs.iter().any(|p| p.0 == "dummy") && all.packs.iter().any(|p| p.0 == "mini"), "{:?}", all.packs);
        assert!(all.parts.iter().any(|p| p.name == "dummy-1") && all.parts.iter().any(|p| p.name == "mini-a-1"));
        assert!(all.boards.iter().any(|b| b.id == "dummy_board") && all.boards.iter().any(|b| b.id == "mini_board"));
        // a board chosen: only the parts of its device pack
        let c = choices(&r, None, Some("dummy_board"));
        assert_eq!(c.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["dummy-1"]);
        assert_eq!(c.boards.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), vec!["dummy_board"]);
        // a pack chosen: its parts and its boards
        let c = choices(&r, Some("mini"), None);
        assert_eq!(c.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["mini-a-1", "mini-b-1"]);
        assert_eq!(c.boards.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), vec!["mini_board"]);
    }

    #[test]
    fn page_runs_headless_and_lists_refused_packs_greyed() {
        let t = std::env::temp_dir().join(format!("similera-ui-packs-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&t);
        let (packs, boards) = (t.join("packs"), t.join("boards"));
        for (src, dst) in [("packs-test/dummy", "packs/dummy"), ("packs-broken/pck-006-unknown-tool", "packs/broken")] {
            let (s, d) = (fixtures().join(src), t.join(dst));
            similera_core::fsx::create_dir_all(d.join("chipdb")).unwrap();
            for e in similera_core::fsx::read_dir(&s).unwrap().filter_map(|e| e.ok()) {
                if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), d.join(e.file_name())).unwrap(); }
            }
            if let Ok(rd) = similera_core::fsx::read_dir(s.join("chipdb")) { for e in rd.filter_map(|e| e.ok()) { similera_core::fsx::copy(e.path(), d.join("chipdb").join(e.file_name())).unwrap(); } }
        }
        similera_core::fsx::create_dir_all(&boards).unwrap();
        let tools = Tools::from_bundle(Path::new("C:\\similera fake bundle"));
        let mut st = State::default();
        st.reload_from(&packs, &boards, &tools);
        let ctx = egui::Context::default();
        let pal = crate::theme::palette_by_id("dark");
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0)));
        // U-4a: the discovery page (Application); the project's pack, part and board are on Edit Project's Board page (U-5)
        let mut o = ctx.run_ui(raw, |ui| settings_page(ui, &mut st, &pal, &tools));
        o.textures_delta.clear();
        let reg = st.registry().unwrap();
        let broken = reg.listing().iter().find(|e| e.folder == "broken").expect("the broken pack is listed");
        assert_eq!(broken.state, EntryState::Refused);
        assert!(broken.reasons.iter().any(|r| r.id == "PCK-006"));
        assert!(reg.listing().iter().any(|e| e.id == "dummy" && e.state == EntryState::Ok));
        // the wizard's board chooser is fed by the installed registry
        assert!(pack::installed(|r| r.has_packs()).unwrap_or(false));
    }
}
