<!-- Copyright (c) 2026 Sajid Muhaimin Choudhury. GS-16 notes for the coordinator (spec 43 section 5.5, DEC-42, DEC-48). Measured here 2026-12-04. -->
# GS-16 Editor font and size defaults: notes

Branch `feature/p1-core`. Labels: [M] measured here, [I] inferred.

## What exists
- `gui/src/fonts.rs` (new): font choice, installed-font scan, custom-file check, font installation, the Settings > Editor page, the log text scale.
- Settings > Editor: **family chooser** (built-in default, installed fixed-pitch fonts, "Other fonts" whose pitch is unreadable, "Custom file..."), custom file field with
  Browse and Use, **size** slider 8 to 40 pt step 0.5 with a number box, a **live preview**, **Reset to default**, and "log and console text follows the editor size".
  Every change applies and saves at once (no Apply button: egui's fonts are global, so the preview is the editor's real font).
- Keys in `gui.cfg`: `editor_font` (`""` default, `custom`, or the family name of an installed font; `builtin` of older files means the default),
  `editor_font_path` (the font file of an installed or custom font; only the path is stored, no font is copied), `log_follow` (0/1); `editor_pt` keeps its key.
- The loader clamp of `editor_pt` is **8 to 40** (was 9 to 28: a saved 30 pt loaded as 28). `config::EDITOR_PT_MIN/MAX` are used by the slider, Ctrl+wheel and the loader.
- Fallback: a saved font that is missing, unreadable or not a font gives the built-in font, the Warning **FNT-001** in Messages, a toast, and a line in Settings; no panic.
  A custom file picked in Settings is checked first: refused with **FNT-002** (Error) and the old family stays. A proportional custom font is accepted with a toast hint.
- Rows `FNT-001`/`FNT-002` in `messages::CODE_ROWS`; explanation entries in `core/explanations.md` (the GS-2 drift tests pass).
- All monospace text (editor, Build Log, Messages, Reports, wizard, wave value fields) uses egui's Monospace family, so the chosen family reaches every pane at once.
  `fonts::mono(base)` is used by the Build Log, Messages, Reports and Pin panes for their painted text; with `log_follow` on it scales by editor size / 14, limited to 0.85..1.3
  (the rows of those panes have fixed heights).

## main.rs hunks (small, for the merge with feature/gs15)
1. `mod fonts;` after `mod export;`.
2. `Shell::set_editor_pt`: the clamp uses `config::EDITOR_PT_MIN/MAX`.
3. `fn main()` startup: `Config::load()` first, then `theme::install_fonts(&ctx, &fonts::Choice::of(&cfg))` (returns `fonts::Applied`), `fonts::sync_log_scale(&cfg)`;
   after `Shell::new(...)` a fallback posts `FNT-001` and a toast.
4. `settings_window`: `let mut font_out = None;` at the top; page `2 =>` replaced by `fonts::settings_page(ui, &mut self.s.cfg, &p)`; after `set_theme` the outcome's messages and toast are posted.
5. `App::ui`: one line `fonts::sync_log_scale(&self.s.cfg);` after `self.s.hw.level = ...`.
6. `state_text` (the test state dump): three fields `editor_font=`, `font_fallback=`, `log_scale=` after `verbosity=`.
Other files: `theme.rs` (`install_fonts` is now a thin wrapper; unused imports removed), `config.rs` (3 fields, clamp, keys, test), `consoles.rs`, `msgview.rs`, `ui_reports.rs`, `ui_pins.rs`
(`FontId::monospace(x)` became `crate::fonts::mono(x)`), `core/src/messages.rs`, `core/explanations.md`.

## Deviations from spec 5.5
1. **Default family.** The spec says "Built-in monospace (default)", which is what the app always showed: the Consolas file that `theme.rs` looked for was named `consolas.ttf`,
   but Windows names it `consola.ttf`, so it was never loaded [M: the preview line measured 505 px, the width of egui's Hack, not Consolas's 461 px]. The chooser's default entry is
   therefore "Built-in monospace (default)"; Consolas is a normal installed-font entry.
2. **No Apply button** (see above); the preview is live.
3. **Log panes.** `log_follow` (default off) with the ratio size / 14 (0.85..1.3) replaces the spec's `log_pt_delta` (-4..+4 added to the editor size): adding the delta to the editor size
   would have made the log text 14 pt by default (it is 12 to 13.5 pt today).
4. **Installed fonts store their file path** in `editor_font_path` next to the family name in `editor_font` (so the font loads at start without scanning the folder); `custom` uses the same key.
5. **`.ttc` collections:** only the first face (as in the spec); the Browse filter offers `.ttf` and `.otf`; installed `.ttc` files are scanned.
6. **Fixed-pitch rule:** equal advance widths of 'i' and 'W'; the `post` table flag is used only when one of those glyphs is missing. Symbol fonts also pass on this PC (Marlett, Symbol Tiger...):
   not filtered [M scan list].
7. FNT-001 is also used when a *saved* custom file is invalid at start; FNT-002 only when a file is picked in Settings.

## Measured [M], this PC
- Scan of the Windows fonts folder on a worker thread: 302 faces, 162 families, **16 fixed-pitch**, 6 pitch unknown; 227 to 469 ms over runs. The list has Consolas, Courier New, Lucida Console
  and does not have Segoe UI.
- Glyph width of 'i' at 40 pt: built-in 24.08, Consolas 21.99 (headless test; the family change shows on the next pass).
- Release build (own target folder): cold 225 s, incremental 26 to 33 s; `similera.exe` 24.7 MB.
- Tests (`cargo test --release --workspace`, `SIMILERA_BUNDLE` set): 313 passed, 0 failed in 20 suites; GUI 102 (10 new in `fonts` and `config`), core lib 151.
- Real-input script `tools/verify-gs16.ps1`: **20 of 20 rows** (UI Automation reads, real clicks, real Ctrl+plus key, text typed into the field): the page and the scan; Consolas picked from the list
  (preview line 505 -> 461 px, saved with its file); Courier New (504 px); no Segoe UI; Ctrl+plus 14 -> 15 pt with the preview growing (540 px); Reset; a text file typed as the custom font
  refused with FNT-002 and the family stays; a real font file typed as custom accepted; restart with 40 pt and a saved family (not clamped to 28); the Settings window stays inside the main window at 40 pt;
  a saved font file that is gone gives the fallback, a message and the Settings line, and the app keeps running.

## Not verified
- The native Browse dialog by hand (the typed path and Use button were tested; the dialog itself was not driven).
- The light and other themes of the new page, scales other than 175%, a real held Ctrl with the wheel (Ctrl+plus was a real key; the wheel path is the same code).
- The effect of `log_follow` by eye (unit test of the scale only), fonts with Bangla or CJK glyphs, a `.ttc` custom file, a very large installed font (the 20 MiB cap is tested with a sparse file).
- The Settings page at 1024x600 with the long preview (the page scrolls; not looked at).

## Spec rows to update
- 5.5.2: default family text (deviation 1), no Apply button, `log_follow` instead of `log_pt_delta`, installed fonts keep their file path.
- 5.5.3: checks (1) to (5) pass as unit tests, (6) as the 20 rows above; the fixed-pitch list [M] for check (4).
- 9.7 keys: `editor_font`, `editor_font_path`, `log_follow`; `editor_pt` limits 8 to 40 in the loader too. 9.4: FNT-001 Warning, FNT-002 Error (texts as in `CODE_ROWS`).
- Module table: `fonts.rs`. 5.3 status: GS-16 done (credit 1.5). Also record that the earlier "Consolas" install never worked (file name) so the look did not change.
