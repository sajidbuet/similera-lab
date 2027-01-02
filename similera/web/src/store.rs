// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! SIMILERA Web: the virtual file system's `/home` folder (projects, settings) kept in the browser's IndexedDB (design note
//! `docs/research/measurements/web-plan/deploy-and-storage.md`, section 3; JavaScript side `storage/vfs-store.js`).
//!
//! Start: `restore` loads every stored record into the VFS before the app is created. Saving: one record per path; a save writes only the
//! paths whose bytes changed since the last save and deletes the ones that are gone. When: 1.5 s after the last change (each change restarts
//! the wait), at once after Save / Save All, and at once when the page is hidden (`visibilitychange` to hidden, `pagehide`). The first explicit
//! save asks the browser to keep the storage (`navigator.storage.persist()`). If the store cannot be opened or a save fails, the app keeps
//! running on the in-memory files and shows a notice that offers File > Export Project as Zip; a failed save is tried again after 5 s.

use similera_core::fsx;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/storage/vfs-store.js")]
extern "C" {
    #[wasm_bindgen(js_name = loadAll, catch)]
    async fn load_all() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = saveBatch, catch)]
    async fn save_batch(writes: JsValue, deletes: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = requestPersist)]
    async fn request_persist() -> JsValue;
    #[wasm_bindgen(js_name = onHide)]
    fn on_hide(cb: &Closure<dyn FnMut()>);
    #[wasm_bindgen(js_name = every)]
    fn every(ms: u32, cb: &Closure<dyn FnMut()>) -> JsValue;
}

/// The part of the virtual file system that is kept in the browser.
pub const ROOT: &str = similera_core::fsx::mem::HOME;
/// Wait after the last change before saving.
const DEBOUNCE_MS: f64 = 1500.0;
/// Wait before a failed save is tried again.
const RETRY_MS: f64 = 5000.0;

#[derive(Default)]
struct St {
    /// what the store holds: path -> hash of its bytes
    saved: HashMap<String, u64>,
    saved_gen: u64,
    seen_gen: u64,
    last_change: f64,
    retry_at: f64,
    in_flight: bool,
    failed: bool,
    disabled: bool,
    persist_asked: bool,
    saves: u64,
}

thread_local! { static ST: RefCell<St> = RefCell::new(St::default()); }

fn now() -> f64 { js_sys::Date::now() }
fn clock() -> u64 { js_sys::Date::now() as u64 }
fn hash(b: &[u8]) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); b.hash(&mut h); h.finish() }
fn js_err(e: &JsValue) -> String { e.as_string().or_else(|| js_sys::Reflect::get(e, &"message".into()).ok().and_then(|m| m.as_string())).unwrap_or_else(|| format!("{e:?}")) }

/// Loads the stored files into the virtual file system (call once, before the bundle is pre-loaded and the app is created). Returns a line for
/// the console: how many records were restored, or why the store cannot be used.
pub async fn restore() -> String {
    fsx::set_clock(clock);
    let r = load_all().await;
    match r {
        Ok(v) => {
            let arr = js_sys::Array::from(&v);
            let mut entries = Vec::with_capacity(arr.length() as usize);
            let mut skipped = vec![];
            for it in arr.iter() {
                let pair = js_sys::Array::from(&it);
                let (Some(p), b) = (pair.get(0).as_string(), pair.get(1)) else { continue };
                if !(p == ROOT || p.starts_with(&format!("{ROOT}/"))) { skipped.push(p); continue; }
                let bytes = js_sys::Uint8Array::new(&b).to_vec();
                entries.push((p, bytes));
            }
            let n = entries.len();
            let saved: HashMap<String, u64> = entries.iter().map(|(p, b)| (p.clone(), hash(b))).collect();
            // one bad record must not stop the start: restore what is valid (restore creates the parents itself)
            if let Err(e) = fsx::restore(entries) { log::warn!("SIMILERA storage: restore stopped: {e}"); }
            ST.with(|s| { let mut s = s.borrow_mut(); s.saved = saved; });
            if !skipped.is_empty() { log::warn!("SIMILERA storage: records outside {ROOT} ignored: {}", skipped.join(", ")); }
            format!("SIMILERA storage: {n} records restored from IndexedDB")
        }
        Err(e) => {
            let msg = js_err(&e);
            ST.with(|s| s.borrow_mut().disabled = true);
            similera_gui::dlgutil::web_notice(format!("Not saved in this browser (storage not available: {msg}): use File > Export Project as Zip to keep your work"));
            format!("SIMILERA storage: not available ({msg}); files stay in memory only")
        }
    }
}

/// Starts the save timer and the page-hide handler (after `restore` and the pre-load; their changes are not saved again).
pub fn start() {
    let g = fsx::mem::global().generation();
    ST.with(|s| { let mut s = s.borrow_mut(); s.saved_gen = g; s.seen_gen = g; });
    let timer = Closure::<dyn FnMut()>::new(|| tick(false));
    every(250, &timer);
    timer.forget();
    let hide = Closure::<dyn FnMut()>::new(|| tick(true));
    on_hide(&hide);
    hide.forget();
}

/// The timer (every 250 ms) and the page-hide handler (`now_please`).
fn tick(now_please: bool) {
    let explicit = similera_gui::dlgutil::take_saved();
    let g = fsx::mem::global().generation();
    let t = now();
    let due = ST.with(|s| {
        let mut s = s.borrow_mut();
        if g != s.seen_gen { s.seen_gen = g; s.last_change = t; }
        if s.disabled || s.in_flight { return false; }
        let dirty = g != s.saved_gen;
        if explicit || now_please { return dirty || explicit; }
        dirty && t - s.last_change >= DEBOUNCE_MS && t >= s.retry_at
    });
    if explicit { ask_persist(); }
    if due { flush(); }
}

/// After the first explicit save: asks the browser to keep the storage; says so when it will not.
fn ask_persist() {
    let first = ST.with(|s| { let mut s = s.borrow_mut(); let f = !s.persist_asked && !s.disabled; s.persist_asked = true; f });
    if !first { return; }
    wasm_bindgen_futures::spawn_local(async {
        let ok = request_persist().await.as_bool().unwrap_or(false);
        log::info!("SIMILERA storage: persist() = {ok}");
        if !ok { similera_gui::dlgutil::web_notice("This browser may delete your projects when space runs low or after days without a visit: export a zip (File > Export Project as Zip) to keep a copy"); }
    });
}

/// Writes the changed files of `/home` to the store (one transaction).
fn flush() {
    let g = fsx::mem::global().generation();
    // the VGA pictures of a run are large and made again by the next run
    let snap: Vec<_> = fsx::mem::global().snapshot_under(ROOT).into_iter().filter(|(p, _)| !p.contains("/build/board_vga/")).collect();
    let now_map: HashMap<String, u64> = snap.iter().map(|(p, b)| (p.clone(), hash(b))).collect();
    let (writes, deletes) = ST.with(|s| {
        let s = s.borrow();
        let w: Vec<&(String, Vec<u8>)> = snap.iter().filter(|(p, _)| s.saved.get(p) != now_map.get(p)).collect();
        let d: Vec<String> = s.saved.keys().filter(|k| !now_map.contains_key(*k)).cloned().collect();
        let wa = js_sys::Array::new();
        for (p, b) in &w { let pair = js_sys::Array::new(); pair.push(&JsValue::from_str(p)); pair.push(&js_sys::Uint8Array::from(b.as_slice())); wa.push(&pair); }
        let da = js_sys::Array::new();
        for p in &d { da.push(&JsValue::from_str(p)); }
        (wa, da)
    });
    if writes.length() == 0 && deletes.length() == 0 { ST.with(|s| s.borrow_mut().saved_gen = g); return; }
    let (nw, nd) = (writes.length(), deletes.length());
    ST.with(|s| s.borrow_mut().in_flight = true);
    wasm_bindgen_futures::spawn_local(async move {
        let r = save_batch(writes.into(), deletes.into()).await;
        ST.with(|s| {
            let mut s = s.borrow_mut();
            s.in_flight = false;
            match r {
                Ok(_) => {
                    s.saved = now_map; s.saved_gen = g; s.saves += 1;
                    if s.failed { s.failed = false; similera_gui::dlgutil::web_notice("Saved in this browser again"); }
                    log::info!("SIMILERA storage: saved {nw} file(s), removed {nd} (save {})", s.saves);
                }
                Err(e) => {
                    let msg = js_err(&e);
                    s.retry_at = now() + RETRY_MS;
                    log::warn!("SIMILERA storage: save failed: {msg}");
                    if !s.failed { s.failed = true; similera_gui::dlgutil::web_notice(format!("Not saved in this browser ({msg}): use File > Export Project as Zip to keep your work")); }
                }
            }
        });
    });
}
