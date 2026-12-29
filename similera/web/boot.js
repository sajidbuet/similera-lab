// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web: loads the WebAssembly module (a file, not an inline script: the site's CSP has script-src 'self' without 'unsafe-inline').
// The loading screen shows how much of the program (similera_web_bg.wasm: the window itself, needed before anything can be used) has arrived.
// Everything else (the simulators) is loaded in the background once the program has started (flow/flow-client.js, preload).
import init, * as app from "./similera_web.js";

const APP_BYTES = 0;   // the size of similera_web_bg.wasm, set by tools/build-web.ps1 (the length header gives the compressed size)
const el = (id) => document.getElementById(id), mb = (n) => (n / 1048576).toFixed(1);

function progress(got) {
  const pct = APP_BYTES ? Math.min(100, Math.floor(got / APP_BYTES * 100)) : 0, st = el("similera_status");
  if (el("similera_fill")) el("similera_fill").style.width = pct + "%";
  el("similera_bar")?.setAttribute("aria-valuenow", String(pct));
  if (st) st.textContent = APP_BYTES && got >= APP_BYTES ? "Starting SIMILERA..." : `Loading SIMILERA: ${mb(got)}${APP_BYTES ? " of " + mb(APP_BYTES) : ""} MB`;
}

// the program's file, its bytes counted as they arrive (compiled while it loads, as without the counter)
async function program() {
  const res = await fetch(new URL("similera_web_bg.wasm", import.meta.url));
  if (!res.ok) throw new Error(`similera_web_bg.wasm: HTTP ${res.status}`);
  if (!res.body || typeof TransformStream === "undefined") return res;
  let got = 0; progress(0);
  const count = new TransformStream({ transform(chunk, out) { got += chunk.length; progress(got); out.enqueue(chunk); } });
  return new Response(res.body.pipeThrough(count), { headers: { "content-type": "application/wasm" } });
}

init({ module_or_path: program() }).then(() => {
  // the simulation Worker's page side (flow/flow-client.js, built by tools/build-webflow.ps1): Run Simulation and Waveform Simulation
  // reach it through globalThis.simileraFlow; without it a run ends with "the simulation worker could not be started"
  import("./flow/flow-client.js").then((m) => m.installFlowClient(app), (e) => console.warn("SIMILERA: the simulation worker is not available:", e));
}).catch((e) => {
  document.getElementById("similera_status").textContent = "SIMILERA could not be loaded: " + e;
  document.getElementById("similera_loading")?.classList.add("failed");
  console.error(e);
});
