// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// SIMILERA core: everything that does not need a window. Used by the GUI (`similera`) and the headless entry (`similera-cli`).
// Spec: docs/research/43-gui-feature-specs.md (section 2).

/// The edition of this build (DEC-120): "lab" for the students' lab edition (Cargo feature `lab`), else "full".
pub const EDITION: &str = if cfg!(feature = "lab") { "lab" } else { "full" };
/// The program's version as shown to people (DEC-118, DEC-119): the crate version, with SemVer build metadata `+lab` in the lab edition.
pub const VERSION: &str = if cfg!(feature = "lab") { concat!(env!("CARGO_PKG_VERSION"), "+lab") } else { env!("CARGO_PKG_VERSION") };
/// The product name as shown to people: "SIMILERA Lab" in the lab edition (window title, taskbar, About, reports), else "SIMILERA".
pub const PRODUCT: &str = if cfg!(feature = "lab") { "SIMILERA Lab" } else { "SIMILERA" };
pub mod ascii_path;
pub mod backend;
pub mod board;
pub mod boardlayout;
pub mod boardsim;
pub mod boardwiz;
pub mod bundle;
pub mod clockcfg;
pub mod cli;
pub mod cmdlog;
pub mod datapack;
pub mod doctor;
pub mod drivers;
pub mod exec;
pub mod explain;
pub mod flow;
pub mod d2xx_backend;
pub mod hw;
pub mod lang;
pub mod lab;
pub mod labkey;
pub mod labverify;
pub mod labrun;
pub mod labsave;
pub mod notebook;
pub mod lint;
pub mod messages;
pub mod newproject;
pub mod pack;
pub mod packcheck;
pub mod packcli;
pub mod project;
pub mod report;
pub mod rundiff;
pub mod runlog;
pub mod schem;
pub mod schem_ext;
pub mod simnet;
pub mod simcheck;
pub mod archive;
pub mod enums;
pub mod tbgen;
pub mod vexport;
pub mod lintclk;
pub mod floorplan;
pub mod fsmview;
pub mod memview;
pub mod timingcons;
pub mod coverage;
pub mod trace;
pub mod simsch;
pub mod steps;
pub mod timeutil;
pub mod vcd;
pub mod templates;
pub mod value4;
pub mod verbosity;
pub mod vlt;
pub mod wavefig;
pub mod winerr;
pub mod xprims;
