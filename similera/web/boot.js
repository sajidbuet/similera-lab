// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web: loads the WebAssembly module (a file, not an inline script: the site's CSP has script-src 'self' without 'unsafe-inline').
import init, * as app from "./similera_web.js";
init().then(() => {
  // the simulation Worker's page side (flow/flow-client.js, built by tools/build-webflow.ps1): Run Simulation and Waveform Simulation
  // reach it through globalThis.simileraFlow; without it a run ends with "the simulation worker could not be started"
  import("./flow/flow-client.js").then((m) => m.installFlowClient(app), (e) => console.warn("SIMILERA: the simulation worker is not available:", e));
}).catch((e) => {
  document.getElementById("similera_status").textContent = "SIMILERA could not be loaded: " + e;
  document.getElementById("similera_loading")?.classList.add("failed");
  console.error(e);
});
