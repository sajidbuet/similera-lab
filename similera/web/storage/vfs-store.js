// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// SIMILERA Web: browser storage of the virtual file system (design: docs/research/measurements/web-plan/deploy-and-storage.md, section 3).
// IndexedDB database "similera-vfs" (other pages: see dbName), version 1: store "files" (key = path, value = { bytes: Uint8Array, mtime }) and store "meta".
// Imported by similera/web/src/store.rs (wasm-bindgen copies it next to the glue as a same-origin file: the CSP allows no inline script).
// Every page folder has its own database, so that a trial page (web-preview) never opens or changes the projects of the published page. The published
// page /similera/web/ and a page at the root of a server (local tests) keep the plain name "similera-vfs". tools/web-test.mjs uses the same rule.
export function dbName(pathname) {
  const p = String(pathname).replace(/index\.html$/, "").replace(/\/*$/, "/");
  return p === "/" || p === "/similera/web/" ? "similera-vfs" : `similera-vfs:${p}`;
}
const DB = dbName(location.pathname), FILES = "files", META = "meta";
let dbp = null;

function req(r) { return new Promise((ok, err) => { r.onsuccess = () => ok(r.result); r.onerror = () => err(r.error); }); }
function done(tx) { return new Promise((ok, err) => { tx.oncomplete = () => ok(); tx.onerror = () => err(tx.error); tx.onabort = () => err(tx.error || new Error("transaction aborted")); }); }

// Opens the database once; fails after 5 s (some Safari 14 releases never finish the first open, WebKit bug 226547).
export function openStore() {
  if (!dbp) {
    dbp = new Promise((ok, err) => {
      if (typeof indexedDB === "undefined") { err(new Error("IndexedDB is not available")); return; }
      let r;
      try { r = indexedDB.open(DB, 1); } catch (e) { err(e); return; }
      const t = setTimeout(() => err(new Error("indexedDB.open timed out")), 5000);
      r.onupgradeneeded = () => {
        const db = r.result;
        if (!db.objectStoreNames.contains(FILES)) db.createObjectStore(FILES);
        if (!db.objectStoreNames.contains(META)) db.createObjectStore(META);
      };
      r.onsuccess = () => { clearTimeout(t); ok(r.result); };
      r.onerror = () => { clearTimeout(t); err(r.error); };
      r.onblocked = () => { clearTimeout(t); err(new Error("indexedDB.open blocked by another tab")); };
    });
    dbp.catch(() => { dbp = null; });
  }
  return dbp;
}

// Every stored record as [[path, Uint8Array], ...]; folders are paths that end with "/" and have empty bytes.
export async function loadAll() {
  const db = await openStore();
  const tx = db.transaction(FILES, "readonly"), st = tx.objectStore(FILES);
  const [keys, vals] = await Promise.all([req(st.getAllKeys()), req(st.getAll())]);
  const out = [];
  for (let i = 0; i < keys.length; i++) {
    const v = vals[i];
    if (typeof keys[i] === "string" && v && v.bytes instanceof Uint8Array) out.push([keys[i], v.bytes]);
  }
  return out;
}

// writes: [[path, Uint8Array], ...]; deletes: [path, ...]. One readwrite transaction: all or nothing.
export async function saveBatch(writes, deletes) {
  const db = await openStore();
  const tx = db.transaction([FILES, META], "readwrite"), st = tx.objectStore(FILES), now = Date.now();
  for (const [p, b] of writes) st.put({ bytes: b, mtime: now }, p);
  for (const p of deletes) st.delete(p);
  tx.objectStore(META).put({ schema: 1, saved_at: now }, "meta");
  const d = done(tx);
  if (tx.commit) tx.commit();
  await d;
  try { new BroadcastChannel(DB).postMessage({ saved_at: now }); } catch (_) {}
}

// Asks the browser to keep this site's storage (call after a user action; Firefox shows a prompt). Resolves to true or false.
export async function requestPersist() {
  try { return !!(navigator.storage && navigator.storage.persist && await navigator.storage.persist()); } catch (_) { return false; }
}

// Calls cb when the page is hidden (also a phone's app switch) or unloaded: the last moments that are reliably seen.
export function onHide(cb) {
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") cb(); });
  window.addEventListener("pagehide", () => cb());
}

// Calls cb every ms milliseconds (the debounce check of the Rust side).
export function every(ms, cb) { return setInterval(() => cb(), ms); }
