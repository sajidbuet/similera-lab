// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web (report 78): the browser entry. The page (`web/index.html`) has a canvas `similera_canvas`; this module starts the same app as the
// desktop program (`similera_gui::create_app`, feature `web`: the lab edition named SIMILERA Web) on it with eframe's WebRunner, after the virtual file system is filled (browser storage,
// embedded bundle). Built by `tools/build-web.ps1`.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

mod store;

mod bundle { include!(concat!(env!("OUT_DIR"), "/bundle_files.rs")); }

/// Fills the virtual file system before the app is created: first the files kept in browser storage (`/home`: projects, settings), then the
/// read-only install folder (`/bundle`: samples, templates, packs, boards; embedded at build time by build.rs).
async fn prepare_files() {
    let note = store::restore().await;
    log::info!("{note}");
    match similera_core::fsx::preload(bundle::BUNDLE_FILES.iter().map(|(p, b)| (*p, *b))) {
        Ok(()) => log::info!("SIMILERA: {} bundle files ({} bytes) pre-loaded under {}", bundle::BUNDLE_FILES.len(), bundle::BUNDLE_BYTES, similera_core::fsx::mem::BUNDLE),
        Err(e) => log::error!("SIMILERA: bundle pre-load failed: {e}"),
    }
    store::start();
}

/// Shows a line of text in the page's status element (`similera_status`): why the app could not start. An empty text means the app has
/// started: the loading screen (`similera_loading`: animated logo and status line) is hidden. A failure keeps it, dimmed, with the reason.
fn status(text: &str) {
    let doc = web_sys::window().and_then(|w| w.document());
    // hidden, not removed: the status line's display:none is also the "app ready" signal of tools/web-test.mjs
    if let Some(l) = doc.as_ref().and_then(|d| d.get_element_by_id("similera_loading")) {
        if text.is_empty() { if let Ok(h) = l.clone().dyn_into::<web_sys::HtmlElement>() { let _ = h.style().set_property("display", "none"); } }
        else { let _ = l.set_attribute("class", "failed"); }
    }
    if let Some(el) = doc.and_then(|d| d.get_element_by_id("similera_status")) {
        el.set_text_content(Some(text));
        if let Ok(h) = el.dyn_into::<web_sys::HtmlElement>() { let _ = h.style().set_property("display", if text.is_empty() { "none" } else { "flex" }); }
    }
}

/// Runs when the module is loaded (`init()` in the page).
#[wasm_bindgen(start)]
pub fn start() {
    // eframe's own log lines (and ours) go to the browser console
    let _ = eframe::WebLogger::init(log::LevelFilter::Info);
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("similera_canvas")).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let Some(canvas) = canvas else { status("SIMILERA could not start: the page has no canvas."); return };
        // the tab's title from the same names as the window ("SIMILERA Web 1.0.0")
        if let Some(d) = web_sys::window().and_then(|w| w.document()) { d.set_title(&format!("{} {}", similera_core::PRODUCT, similera_core::SHOWN_VERSION)); }
        prepare_files().await;
        let runner = eframe::WebRunner::new();
        let r = runner.start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(similera_gui::create_app(cc)))).await;
        match r {
            Ok(()) => status(""),
            Err(e) => status(&format!("SIMILERA could not start in this browser: {e:?}. A browser with WebGL is needed.")),
        }
    });
}
