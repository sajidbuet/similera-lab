# GS-14 (b2), GS-9, cursor show/hide, Style check: notes (branch feature/p1-core, 2026-12-04)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

## What exists
- Merge of `feature/gs11-gs7` (6f13c01), one conflict in Settings > Flow (both cards kept).
- GS-14 (b2): "Simulate Mapped Netlist" (Flow Navigator, Flow menu, waveform toolbar), worker thread with progress and Stop, messages SIM-nnn in Messages, project key `netlist_vcd_cap_mb` (card in Settings > Flow, default 200 MiB), new tab "Compare RTL vs netlist" (`ui_netcmp.rs`, `Tab::NetCompare`): two read-only rows per compared signal, mismatch markers, list of differences (click moves cursor A, selects the netlist row), note N-1 on screen and as footer band in PNG/SVG.
- GS-9 (`wave_view.rs` pure logic, `wave.rs` UI): groups (from the selected signals, open/close, rename, ungroup, one level of nesting), named dividers, colour per signal (8 theme colours), reverse bit order for buses, drag to reorder (in front of a row, into a group on the middle of its header, to the end), context menu, Ctrl/Shift+click multi-select, every edit one undo step, exports show groups/dividers/colours, `.simwave` keys `layout`, `color`, `reversed`, unknown keys kept.
- Cursors A/B show/hide (request of the coordinator): toolbar button "Cursors" (own glyph, `Glyph::Cursors`), right-click for A or B only, key **K**, Window > Waveform cursors. Hiding keeps the position; hidden cursors are not drawn, not read (strip, Value-at column, Pointer/Interval/Start/End use the selection only), not dragged, not exported; placing a cursor shows it. Saved in `.simwave` (`show_cursor_a`, `show_cursor_b`) and the settings key `wave_cursors` ("", "a", "b", "ab"). Undo/redo keys now also work in read-only views (needed for view edits there).

## Deviations from the spec text
1. Reverse bit order is display-only (value text, order of bit wires); data, edits and the Value tool keep the true order.
2. Groups nest one level (a group inside a group is refused with a note).
3. Colours are stored as an index into the theme palette (they follow the theme), by signal name.
4. The compare view is its own tab, not a mode of the Simulation tab.
5. Shortcut for the cursors is **K**, not C: C is the Clock tool key. The toolbar button toggles the view it is in; the Window menu entry sets all three views (editor, simulation, compare) and the settings.
6. The settings key `wave_cursors` follows the Waveform editor tab only (the sync runs when that tab is drawn).
7. No VCD comment / `estimate` key (feature (d) not built).

## Spec rows to update (43-gui-feature-specs.md)
5.3: GS-14 (b2) built and verified (26/26 real-input rows); GS-9 built. 9.3 `.simwave` keys: `layout`, per-signal `color`, `reversed`, `show_cursor_a`, `show_cursor_b`. Settings: `wave_cursors`. Module table: `ui_netcmp.rs`, `wave_view.rs`, `wave_glyphs.rs` (Cursors glyph). State dump: `net[...]`, `sim_msgs=`, wave line `groups= dividers= colors= reversed= gnames= dnames= cursors= style= order=`.

## R4b size note (GS-9 extras)
`wave_view.rs` about 420 lines with 14 tests; `wave.rs` +about 700 lines (tree rows, names column, menu, rename window, export, view text); `verify-gs9.ps1` about 170 lines. Effort: one working session for model + UI + tests, plus about a third of that for the real-input script and its timing fixes. Cursors toggle: about 80 lines plus 3 tests.

## Verification (measured here)
- GUI unit tests: 184 pass (`cargo test --release`, with the bundle). Workspace run: see the final report.
- Real-input, GS-14 b2: `tools/verify-gs14b.ps1`, 26 of 26 rows (`docs/research/measurements/gui-specs/gs14b-b2/`).
- Real-input, GS-9 + cursors: `tools/verify-gs9.ps1`, last run 29 of 29 rows OK (`.../gs9/verify-gs9-results.md`). Passing: Ctrl+click select, Group, close/open by double click, rename and divider rename (typed text, OK), undo/redo, divider add/remove, colour swatch, two drags (to the front; into a group) and their undo, Cursors hide/show/right-click A only/position kept, SVG export has group and divider, the `.simwave` and Open VCD round trip of group, divider, colour.
- **Defect found and fixed (bus context menu):** the first two items of a bus menu ("Expand bus into its bits", "Reverse bit order") did nothing in the real window. Cause: the menu is taller than the space under the click, egui moves it up to fit; the "press outside" test used the rectangle of the area response (the rectangle it was asked for, not the moved one), so a press on an item above the click position counted as outside and closed the menu before the click. Fix: outside = the topmost layer under the pointer is not the menu (`ctx.layer_id_at`). Reproduced first by the headless click test (failed on the old test, bus item 0), now passes; the test clicks every item of the bus, group, divider and plain-signal menus (none dead). Real input after the fix: `verify-gs9.ps1` 29 of 29.
- Style popover (`tools/verify-wave-style.ps1`, `.../gs9/verify-wave-style-results.md`), PNG at 2x, pixel scan of row 0 (`zero_flag`): Quartus-like level 4 px, edge 2 px; Uniform level 4 px, edge 4 px (as expected). Esc closes the popover; a click outside now closes it too (fixed, headless test and real row; the Style button then only closes it). Edited width row: the slider was found but the keys did not change it (script reason, **unverified**; unit test `wave_style_persists...` covers the values). The settings line `wave_grid` stays empty when the style is changed on the Simulation tab (finding 6).

## Open questions (defaults)
1. Make the cursors setting global from the toolbar button too? Default: no, per view; the menu is global.
