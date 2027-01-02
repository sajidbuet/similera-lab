// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web (report 78): the module of the simulation Worker (web/js/flow-worker.js). It holds its own in-memory file system and
//! runs similera-core's flow there; `exec::run` reaches Icarus Verilog through the JavaScript host (core/src/webhost.rs, web/js/host.js),
//! which reads and writes this file system through the `vfs_*` exports below while the flow waits in `flow_run` (a re-entrant call).
//! The protocol is in core/src/webproto.rs.
#![cfg(target_arch = "wasm32")]

use similera_core::webproto::{self, FlowReq, FlowResp};
use std::cell::RefCell;
use std::path::Path;
use wasm_bindgen::prelude::*;

thread_local! { static FILES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) }; }

fn fail(text: String) -> String {
    let events = vec![
        similera_core::flow::Event::Line { tool: "flow".into(), sev: similera_core::flow::Sev::Error, text, promote: true, loc: None },
        similera_core::flow::Event::Done { ok: false },
    ];
    serde_json::to_string(&FlowResp { ok: false, events, removed: vec![], board: None, breadboard: None, truth: None }).unwrap_or_default()
}

/// One flow run: `req_json` is a `webproto::FlowReq`, `files` a `webproto::pack` of the project folder. Returns a `webproto::FlowResp`
/// (JSON); the created or changed files are then taken with `flow_take_files`.
#[wasm_bindgen]
pub fn flow_run(req_json: &str, files: &[u8]) -> String {
    FILES.with(|f| f.borrow_mut().clear());
    let req: FlowReq = match serde_json::from_str(req_json) { Ok(r) => r, Err(e) => return fail(format!("simulation worker: the request cannot be read: {e}")) };
    let files = match webproto::unpack(files) { Ok(f) => f, Err(e) => return fail(format!("simulation worker: the project files cannot be read: {e}")) };
    let tools = similera_core::bundle::Tools::from_bundle(Path::new(webproto::WEB_BUNDLE));
    let (resp, pack) = webproto::serve(&req, &files, &tools);
    FILES.with(|f| *f.borrow_mut() = pack);
    serde_json::to_string(&resp).unwrap_or_else(|e| fail(format!("simulation worker: the answer cannot be written: {e}")))
}

/// The pack of files the last `flow_run` created or changed (taken once).
#[wasm_bindgen]
pub fn flow_take_files() -> Vec<u8> { FILES.with(|f| std::mem::take(&mut *f.borrow_mut())) }

/// A file of the Worker's file system (None: no such file).
#[wasm_bindgen]
pub fn vfs_read(path: &str) -> Option<Vec<u8>> { similera_core::fsx::read(path).ok() }

/// Writes a file, creating its parent folders; false when it cannot be written.
#[wasm_bindgen]
pub fn vfs_write(path: &str, data: &[u8]) -> bool {
    if let Some(p) = Path::new(path).parent() { if similera_core::fsx::create_dir_all(p).is_err() { return false; } }
    similera_core::fsx::write(path, data).is_ok()
}

#[wasm_bindgen]
pub fn vfs_is_file(path: &str) -> bool { similera_core::fsx::is_file(path) }

#[wasm_bindgen]
pub fn vfs_is_dir(path: &str) -> bool { similera_core::fsx::is_dir(path) }

/// Creates a folder and its parents.
#[wasm_bindgen]
pub fn vfs_mkdir(path: &str) -> bool { similera_core::fsx::create_dir_all(path).is_ok() }

/// The names in a folder, one per line (folders end with `/`); empty when it is not a folder.
#[wasm_bindgen]
pub fn vfs_list(path: &str) -> String {
    let Ok(rd) = similera_core::fsx::read_dir(path) else { return String::new() };
    let mut v: Vec<String> = rd.flatten().map(|e| { let n = e.file_name().to_string_lossy().to_string(); if similera_core::fsx::is_dir(e.path()) { format!("{n}/") } else { n } }).collect();
    v.sort();
    v.join("\n")
}

/// The SIMILERA version of this module.
#[wasm_bindgen]
pub fn similera_version() -> String { similera_core::VERSION.to_string() }
