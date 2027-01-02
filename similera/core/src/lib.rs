// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// SIMILERA core: everything that does not need a window. Used by the GUI (`similera`) and the headless entry (`similera-cli`).
// Spec: docs/research/43-gui-feature-specs.md (section 2).

/// The edition of this build (DEC-120): "lab" for the students' lab edition (Cargo feature `lab`), else "full".
pub const EDITION: &str = if cfg!(feature = "lab") { "lab" } else { "full" };
/// The program's version as shown to people (DEC-118, DEC-119): the crate version, with SemVer build metadata `+lab` in the lab edition.
pub const VERSION: &str = if cfg!(feature = "lab") { concat!(env!("CARGO_PKG_VERSION"), "+lab") } else { env!("CARGO_PKG_VERSION") };
/// The product name as shown to people: "SIMILERA Web" in the browser build (feature `web`, which implies `lab`: same feature set and
/// submission codes as the lab edition), "SIMILERA Lab" in the lab edition (window title, taskbar, About, reports), else "SIMILERA".
pub const PRODUCT: &str = if cfg!(feature = "web") { "SIMILERA Web" } else if cfg!(feature = "lab") { "SIMILERA Lab" } else { "SIMILERA" };
/// The edition's name beside the version in the window ("Web", "Lab"; empty for the full edition).
pub const EDITION_NAME: &str = if cfg!(feature = "web") { "Web" } else if cfg!(feature = "lab") { "Lab" } else { "" };
/// The version as shown in the window and the About box: the browser build shows the plain version (it is not the installed lab program).
pub const SHOWN_VERSION: &str = if cfg!(feature = "web") { env!("CARGO_PKG_VERSION") } else { VERSION };
pub mod ascii_path;
pub mod backend;
pub mod board;
pub mod boardlayout;
pub mod boardsim;
pub mod breadboard;
pub mod boardwiz;
pub mod bundle;
pub mod celox;     // the desktop's program for live board runs with Celox
pub mod clockcfg;
pub mod cst;       // the pin file of the Gowin boards
pub mod cli;
pub mod cmdlog;
pub mod datapack;
pub mod doctor;
pub mod drivers;
pub mod livehelp;  // the help topic on live board runs (and, in SIMILERA Web, the fast engine)
pub mod exec;
pub mod explain;
pub mod flow;
pub mod fsx;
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
pub mod srcops;    // 2.0.0 A2: rename, duplicate, remove, put back (Sources menu)
pub mod projzip;   // SIMILERA Web: open a project from a zip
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
pub mod gowinclk;  // the clocks a Gowin PLL makes, for the place and route
pub mod fsmview;
pub mod memview;
pub mod timingcons;
pub mod coverage;
pub mod trace;
pub mod simsch;
pub mod steps;
pub mod plat;   // SIMILERA Web: temp_dir and pid without a panic in a browser
pub mod task;   // SIMILERA Web: background work without threads in a browser
pub mod timeutil;
pub mod vcd;
pub mod templates;
pub mod value4;
pub mod truth;
pub mod verbosity;
pub mod vlt;
pub mod wavefig;
pub mod winerr;
pub mod xprims;
pub mod webproto;   // SIMILERA Web: page <-> simulation Worker <-> tool host (data and pure functions)
#[cfg(target_arch = "wasm32")]
pub mod webhost;    // SIMILERA Web: exec::run in the Worker (Icarus Verilog through the JavaScript host)
#[cfg(target_arch = "wasm32")]
pub mod webclient;  // SIMILERA Web: the page's side of a Worker run (flow::Job fed by the Worker's answer)
