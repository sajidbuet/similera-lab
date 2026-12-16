# Colour themes (GUI)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

## What there is
Eleven built-in themes, chosen in Settings (Appearance > Theme, with colour swatches) or in the menu (Tools > Color theme); the choice applies at once and is saved
(`theme=<id>` in `gui.cfg`). The dark or light variant of the Welcome logo follows the theme's `dark` flag.

| id | name | dark | origin |
|---|---|---|---|
| dark, light | SIMILERA Dark, Light | yes, no | the original palettes of this GUI |
| mavilera-dark, mavilera-light | MAVILERA Dark, Light | yes, no | tokens of the MAVILERA workspace (`src/ui/theme.css` of the author's own project) |
| dim, black, hc-dark | Dim, Black, High contrast dark | yes | the same file |
| hc-light, sepia, green, buet | High contrast light, Sepia, Green, BUET maroon | no | the same file |

The MAVILERA tokens (`--app-bg`, `--surface`, `--surface-3`, `--code-bg`, `--border`, `--ui-text`, `--ui-text-2`, `--primary`, `--ui-success`, `--ui-warning`,
`--ui-error`, `--insight` and the `--tok-*` syntax colours) were read on 2026-12-03 and re-authored as data in `src/theme.rs` (`THEME_DEFS`).
Mapping: window = app-bg, panel = surface, raised = surface-3, editor = code-bg, accent = primary, ok/warn/err = ui-success/warning/error, info = insight,
syntax: keyword = tok-mnemonic, type = tok-register, number and string = tok-immediate and tok-string, comment = tok-comment, system = tok-label.

## User themes
A JSON file in `<settings folder>\themes\` (colours only, no code; read once at start):
```
{"id":"mine","name":"My theme","base":"dark","dark":true,"colors":{"panel":"#101820","accent":"#40c0a0","kw":"#ff8844"}}
```
Colour names: window, panel, raised, editor, border, text, dim, accent, ok, warn, err, info, wave_in, wave_out, cursor, cursor_b, kw, ty, num, string, comment, sys.
An id that equals a built-in id is ignored. Text colours are nudged to meet the limits below.

## Contrast
Limits (WCAG ratio, checked by `cargo test -p similera theme`, which fails if a built-in theme misses one): text and dim text 4.5:1 against panel, editor, raised and window;
status colours (ok, warn, err, info) and syntax colours 4.5:1; accent, gutter, waveform colours and cursors 3:1. A colour that misses a limit is moved toward white (dark theme) or black
(light theme) until it passes; the table is the output of the test on 2026-12-03 (worst case per group; "nudged" lists the authored colours that had to move).

| theme | text | dim | status | syntax | accent | wave graphics | wave text | nudged |
|---|---|---|---|---|---|---|---|---|
| SIMILERA Dark | 11.2 | 4.9 | 5.2 | 4.5 | 5.2 | 5.5 | 4.9 | comment, gutter |
| SIMILERA Light | 12.8 | 4.6 | 4.5 | 4.5 | 3.9 | 4.5 | 4.5 | ok, warn, comment, gutter, wave_in, wave_out, cursor, cursor_b |
| MAVILERA Dark | 12.2 | 5.9 | 6.8 | 5.5 | 5.0 | 6.1 | 5.9 | - |
| MAVILERA Light | 12.5 | 4.8 | 4.5 | 4.5 | 7.3 | 4.5 | 4.7 | comment, gutter |
| Dim | 7.9 | 4.9 | 6.4 | 5.6 | 4.8 | 6.4 | 4.9 | - |
| Black | 14.6 | 7.5 | 8.0 | 6.3 | 7.2 | 8.2 | 7.5 | - |
| High contrast dark | 17.4 | 13.4 | 9.4 | 12.6 | 9.6 | 9.4 | 11.6 | - |
| High contrast light | 17.9 | 13.6 | 8.4 | 8.8 | 9.0 | 8.4 | 8.4 | - |
| Sepia | 10.2 | 5.5 | 5.7 | 5.6 | 5.2 | 5.8 | 5.5 | gutter |
| Green | 11.5 | 5.0 | 4.6 | 4.6 | 5.2 | 4.6 | 4.7 | comment, gutter |
| BUET maroon | 13.4 | 6.2 | 4.6 | 4.6 | 5.8 | 4.6 | 4.7 | comment, gutter |

"wave graphics" is the worst contrast of the trace, X, Z, cursor, accent and snap-marker colours against the waveform background (limit 3:1; they come out at 4.5:1 or more because trace
and cursor colours are also used as text). "wave text" is the worst contrast of the bus value text, signal names, secondary text, ruler text, cursor read-outs and the ink on the cursor chips
against the background each is drawn on (limit 4.5:1). The faint grid lines are decorative and are not constrained.

These are calculated ratios (the output of `cargo test -p similera theme -- --nocapture`, 2026-12-03), not measurements on a screen. Not covered: colour-blind simulation, egui widgets
that take their colours from `Visuals` defaults (not all were looked at in every theme).

## Waveform palette
`Palette.wave` (`WavePalette` in `theme.rs`) gives the waveform viewer its colours per theme; the viewer, its tool glyphs and the SVG/PNG export (drawn with the palette passed in: the current
theme, or the light SIMILERA palette for the print option) read only these fields: background, grid (the theme's text colour at low opacity), ruler band, ruler text and line, level colours for input and
output traces, bus text and stroke, X and Z, cursors A and B with the ink on their chips (black or white, whichever contrasts), selection, snap marker, the accent of selection handles, the signal-name column
(background, text, secondary text, row lines, selected-row tint), the value column and the shade after the end time. User themes inherit the derived waveform colours from their base theme and the colours
they override (`wave_in`, `wave_out`, `cursor`, `cursor_b`, `accent`, ...).

## Logo per theme
`Palette.logo` (`LogoPalette`, computed by `logo_palette` in `theme.rs`) recolours the SIMILERA wordmark and emblem for every theme. The wordmark is two white masks (`assets/similera-wordmark-canvas-{structure,accent}.png`
for the Welcome page and About box, `assets/similera-logo-{structure,accent}.png` for the title bar; made by `assets/make-logo-masks.py` from the two-colour wordmark bitmaps) tinted with the theme's colours; the emblem is
painted natively (`logo.rs`) from the same palette, so the animation follows the theme. Structure (letters, gate cards, traces) is the theme's text colour, the accent is the theme's accent, `ink` is the black or white
(slightly toward the window colour) used for the lines drawn over structure and accent shapes, and `tile` and `alt` (logic tiles, alternate routes) are the accent and structure colours blended into the editor colour and
moved until they pass 3:1. Pulse, card flash and tile sweep are short highlights and are not constrained. The window and exe icon are fixed artwork and do not change with the theme.

| theme | structure (4.5) | accent (3) | tile (3) | alt (3) | ink on structure (4.5) | ink on accent (3) |
|---|---|---|---|---|---|---|
| SIMILERA Dark | 11.2 | 5.2 | 3.1 | 4.1 | 15.4 | 7.1 |
| SIMILERA Light | 12.8 | 3.7 | 3.1 | 3.1 | 15.2 | 4.4 |
| MAVILERA Dark | 12.2 | 5.0 | 3.2 | 4.3 | 17.1 | 7.0 |
| MAVILERA Light | 12.5 | 7.3 | 3.0 | 3.1 | 14.1 | 8.2 |
| Dim | 7.9 | 4.8 | 3.2 | 3.2 | 14.6 | 8.9 |
| Black | 14.6 | 7.2 | 3.1 | 4.5 | 17.1 | 8.4 |
| High contrast dark | 17.4 | 9.6 | 3.2 | 5.2 | 21.0 | 11.6 |
| High contrast light | 17.9 | 9.0 | 3.0 | 4.1 | 21.0 | 10.5 |
| Sepia | 10.2 | 5.2 | 3.1 | 3.1 | 13.0 | 6.7 |
| Green | 11.5 | 5.2 | 3.0 | 3.1 | 13.4 | 6.1 |
| BUET maroon | 13.4 | 5.8 | 3.0 | 3.2 | 16.1 | 7.0 |

Worst case against the panel, editor, raised and window colours of the theme (calculated, not measured on a screen). On light themes the logic tiles and alternate routes are darker and
more visible than in the original light logo (where they were decorative and below 3:1).
