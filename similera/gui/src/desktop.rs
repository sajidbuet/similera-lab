// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The desktop program `similera`: the window of the GUI library (`main.rs`, `run_desktop`). The browser version starts the same app from the
// `similera-web` crate (SIMILERA Web, report 78).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result { similera_gui::run_desktop() }

/// No desktop window in a browser build; `similera-web` is the entry there.
#[cfg(target_arch = "wasm32")]
fn main() {}
