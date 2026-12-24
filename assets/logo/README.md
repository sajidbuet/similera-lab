# SIMILERA logo assets (2026-12-03)

Copyright (c) 2026 Sajid Muhaimin Choudhury. The code of the project is under Apache-2.0 (author's choice, 2026-12-05); **this artwork is not**: The SIMILERA name, wordmark, emblem, animated logo and icon (`assets/logo/` and the PNG/ICO copies embedded in the app) are the author's artwork, **ALL RIGHTS RESERVED**. They are **not** covered by the Apache-2.0 licence of the code. They may be displayed as part of an unmodified SIMILERA and of distributions of it; the name and the logo are not licensed for any other use (Apache-2.0 section 6 already excludes trademark use). Exception: The two 320x128 logo pictures of the sample projects (`SIMILERA.BMP`, `SAJIDLAB.BMP` in the `sdcard` folders of `logo-breaker` and `lab-station`; also `logo-breaker`'s `logo_rom.mem` and `logo_pal.mem`, the SIMILERA picture as the design's built-in logo) are licensed under CC BY-NC-ND 4.0 (https://creativecommons.org/licenses/by-nc-nd/4.0/, legal code read 2026-12-11; author decision 2026-12-10): "© 2026 Sajid Muhaimin Choudhury (SajidLab). Licensed under CC BY-NC-ND 4.0." Each sample carries `LICENSE-ARTWORK.txt` beside its `sdcard` folder. That licence grants no trademark rights (its section 2(b)(2)); the full-resolution logos keep the terms above. Labels: [M] measured here, [I] inferred.

## Provenance
- **Wordmark**: `gui-concept/similera-text.png`, the author's approved artwork (1850 x 850 PNG). Only a raster existed, so `tools/trace_wordmark.py` traced it into vector paths.
- **Emblem concept**: `gui-concept/topL.png`, a mock-up the author made with ChatGPT from the author's prompt (folded L, gates left, state machine right). The SVG emblem in this folder is **re-drawn by hand** (coordinates in `tools/build_logo.py`); no pixel of the mock-up is used. Whether an AI-generated concept carries copyright of its own: **Could not verify**; the vector drawing here is original work of the author's project.
- **Animation style**: studied from the MAVILERA landing page (https://sajidlab.org/mavilera/, read 2026-12-03: inline SVG, CSS keyframes, colour tokens `--mv-navy/--mv-blue/--mv-pale`; hover sends one pulse if idle, click replays the intro, an idle pulse every 8 s, reduced motion shows a still frame) and `pips-riscv-lab/docs/branding/logo-animation.md` (read-only). The code here is newly written, not copied.

## Files
| File | What |
|---|---|
| `similera-emblem.svg`, `-dark.svg` | static emblem (opening frame), no script |
| `similera-logo-full.svg`, `-dark.svg` | emblem above the traced wordmark, same width, static |
| `similera-logo-animated.svg`, `-dark.svg` | full logo with the animation (CSS keyframes) and a small script for hover and click |
| `logo-demo.html` | light and dark backgrounds, a 400 px copy, replay button, optional idle replay every 12 s |
| `similera-icon.svg`, `similera-lab-icon.svg`, `similera-web-icon.svg`, `favicon.svg`, `similera-web-favicon.svg`, `similera-icon-small.svg`, `similera{,-lab,-web}-icon-{16,20,24,32,40,48,64,96,128,180,256}.png`, `similera.ico`, `similera-lab.ico`, `similera-web.ico` | square app icon ("tuned fold", concept A, adopted 2026-12-23): see "Square icon" below |
| `preview/*.png` | one small render of each deliverable |
| `tools/` | `trace_wordmark.py`, `build_logo.py`, `build_app_icons.py` (square icon), `wordmark-paths.json` (the traced paths) |
| `concepts-2026-12/` | the three icon concepts the author chose from (A adopted; B and C are drafts only, used nowhere), with their sheets and the geometry used by `build_app_icons.py` |

Rebuild: `python tools/trace_wordmark.py ../../gui-concept/similera-text.png tools/wordmark-paths.json`, then `python tools/build_logo.py tools/wordmark-paths.json .`, then `python tools/build_app_icons.py <scratch-dir>` for the square icon (needs Python with numpy and OpenCV for the first two, Pillow and Microsoft Edge for the icon).

## Colours (sampled from the PNG, median of the pixels)
Navy `#122953`, medium blue `#63A1DE`, pale surface `#ECF0F6`. Derived: tile `#A5BCD9`, alternate route `#AFC6E4`. Dark variant: ink `#E7EEF9` in place of navy, surface `#0D1A33`, tile `#2E4A78`, alternate `#3A5C92`; the blue is kept. All colours are CSS custom properties on the root `svg` (`--sl-navy`, `--sl-blue`, `--sl-surf`, `--sl-tile`, `--sl-alt`, `--sl-pulse`), so a page can theme an inline copy. The background is transparent; the pale channel of the L and the gaps are real cut-outs.

## Composition (emblem 1570 x 392 units, the wordmark's width)
Left: three modules (AND, OR, XOR) with traces to the L; centre: the folded L (navy upright with chamfer, long foot, pale bent channel, blue fold triangle, inset logic tile) with a 3 x 4 array of logic tiles and switch squares beside it, one blue selected route and pale-blue alternates that share switch points; right: S0, S1, S2 with arrows, a return arc beneath and a dashed skip arc above (S0 to S2, needed by the second sequence), framed by four secondary traces. The only text is S0, S1, S2, drawn as paths (no font is used). The emblem's L is placed above the wordmark's L (shifted 60 units, not exactly centred).

## Animation (11.6 s, plays once)
0.35 s the OR gate and its trace carry a pulse; 1.0 s the pulse runs down the L's channel; 1.9 s along the selected route into S0 (S0 flashes); clock steps S0 to S1 (3.4 s), S1 to S2 (4.3 s), S2 to S0 (5.2 s) with the arrow lit each time; 6.3 s configuration sweep over the tiles (diagonal wave); 7.65 s the middle segment dims and an alternate path through the same tiles lights at two switch points; 8.6 s S0 to S2 over the skip arc, 9.5 s S2 to S0; 10.75 s the original route returns. [M] The last frame equals the first (0 differing pixels in a render at 0 s and 11.5 s). Only fill, stroke, colour, opacity and stroke-dashoffset change; the geometry never moves; the wordmark is not animated.

Interaction (`similera-logo-animated.svg` opened directly or inline in a page whose parser runs SVG scripts): plays once on load; **hover** plays one cycle if idle; **click** (or Enter/Space, the SVG is focusable) restarts it; animations pause when the tab is hidden; `prefers-reduced-motion` shows the still frame. Differences from MAVILERA: no once-per-session memory, no idle beat in the SVG file (the demo page has an optional one), no off-screen pause (IntersectionObserver). Used as `<img>` the file plays once and has no hover or click (browsers do not run scripts in images).

## Wordmark trace
[M] Rendered in Edge and compared with the PNG (navy mask, threshold at the midpoint): intersection over union 0.991; 1,546 of 174,909 navy pixels differ, all in one-pixel-wide edge lines. The straight letters (I, M, I, E, A and the L's outline) are polygons with corners found by intersecting fitted lines; S, R and the L's channel are cubic Bezier fits with 0.55 px tolerance. Approximations: the original PNG is anti-aliased and slightly wavy, so edges can differ by about 0.5 px; the blue triangle of the L, the small blue tile and the A's triangle are polygons from the pixel data (hull simplification), not constructed geometry. The wordmark L is not scaled or edited.

## Square icon (2026-12-23: concept A, "tuned fold", adopted by the author)
Replaces the earlier icon (next section) everywhere the square icon is used; the wordmark, the emblem, the full logo and the animated logo are unchanged. It is the folded L redrawn on a 16-unit grid: chamfered upright (widened to 64 of 256 units), pale channel from 64 px, blue fold triangle, 3 x 3 logic tiles (2 x 2 at 16 to 48 px) with a selected route in the channels between them, a thin rim. Editions: from 32 px the edition word sits in its own space between the tiles and the foot, in the edition colour (Lab yellow `#FFD60A`, Web green `#4ADE80`; TA `#FF7EB6` is defined but not in use; base: no word); the fold triangle and the foot's end tile take the edition colour at every size, which is the edition mark below 32 px. Pixel grid: 16, 20, 24 px drawn by hand, 32, 40, 48 px are the medium layout snapped to whole pixels, 64, 96, 128, 180, 256 px are rendered from the 256-unit master (96 px therefore has soft edges). Letters are drawn shapes (no font): a 7-row bitmap at 32 and 40 px, monoline strokes from 48 px. Rationale, the WCAG ratios (Lab 10.1, Web 8.2 on navy) and the two other concepts: `concepts-2026-12/README.md`. Generator: `tools/build_app_icons.py` (geometry: `concepts-2026-12/tools/concepts.py`, `concept_a`); it writes the files here and copies them to the places below. Each .ico holds 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px as PNG entries.

| File in the repository | Used by | Source here |
|---|---|---|
| `similera/gui/assets/similera.ico` | exe file icon (windres, `similera/gui/build.rs`) and setup program of the full edition (`similera/tools/similera.iss`, SetupIconFile) | `similera.ico` |
| `similera/gui/assets/similera-lab.ico` | the same for the Lab edition (`lab` feature; Lab installer) | `similera-lab.ico` |
| `similera/gui/assets/similera-icon-64.png` | window and taskbar icon at run time (`similera/gui/src/main.rs`, `app_icon`) | `similera-icon-64.png` |
| `similera/gui/assets/similera-lab-icon-64.png` | the same, Lab edition | `similera-lab-icon-64.png` |
| `similera/gui/assets/similera-web-icon-64.png` | the same, browser build (feature `web`; a browser shows the page's favicon, so this is for consistency only) | `similera-web-icon-64.png` |
| `site/brand/apple-touch-icon.png` (180 px) | landing page (`site/template.html`; copied by `site/build.py --dist`) | `similera-icon-180.png` |
| `site/dist/similera/brand/favicon.svg`, `favicon.ico` | landing page favicons (copied from here by `site/build.py --dist`) | `favicon.svg` (base, 16 px grid), `similera.ico` |
| `similera/web/favicon.svg`, `favicon.ico`, `apple-touch-icon.png` | SIMILERA Web page (`similera/web/index.html`; copied by `similera/tools/build-web.ps1`) | `similera-web-favicon.svg`, `similera-web.ico`, `similera-web-icon-180.png` |

`site/brand/social-preview.png` shows the full logo, not the square icon, and is unchanged. The old generators (`tools/build_icon.py`, `similera/gui/assets/make-lab-icon.py`) were removed because rerunning them would put the old icon back; they remain in the git history.

## Icon (until 2026-12-23)
The folded L on a navy rounded square (own padding, readable on light and dark). 64 px and larger use the full form (with the channel); 16, 32 and 48 px use a simplified form without the channel and with a bolder fold and tile. `similera.ico` holds 16, 32, 48, 64, 128 and 256 px as PNG entries (Windows Vista and later). [M] Rendered and viewed at 16 px: the L, the blue triangle and the tile are distinguishable; the channel is intentionally absent at that size.

## Verified and not verified
- [M] Frames of the animation rendered at 0, 1.5, 2.5, 3.7, 4.7, 5.6, 6.8, 7.3, 7.8, 8.3, 8.4, 9.1, 9.9 s in Edge (static check of each state), light and dark full logos, the 400 px size, and the demo page (autoplay visible in a screenshot).
- [M] The hover, click, reduced-motion and replay logic of the page script was run in Node with stubbed DOM objects (hover starts when idle, is ignored while playing; click restarts; reduced motion never plays). Not run with a real mouse or a screen reader.
- [M] The demo page and the animated SVG rendered and played in Edge (screenshots); the browser console was **not** captured reliably (the headless dump failed), so absence of console errors is not claimed. Other browsers (Firefox, Safari) were not tried.
- Not verified: other browsers, print, accessibility testing with a screen reader (the SVG has `role="img"` and an accessible name), an actual `<img>` embed, the colours on a calibrated display, trademark clearance of the name or the mark (CLAUDE.md: open).

## Dark variant, second pass and icon redesign (2026-12-03)
- **Dark palette** (was too dark: tiles #2E4A78 and alternates #3A5C92 had 1.9:1 and 2.5:1 against the app's dark panel): structure and wordmark #EEF4FC, accent blue #6DB4F7, logic tiles #5679AC, alternate routes #7C96BB, pulse #FFFFFF, ink on the light gate cards and node cards #0D1A33. Geometry is unchanged. The values are CSS variables (--sl-navy, --sl-blue, --sl-tile, --sl-alt, --sl-surf, --sl-pulse), so an inline copy can be re-themed. The demo page's dark panel is #1A1E25, the egui dark panel colour.
- **Contrast** (WCAG ratio, graphic against the background, computed by tools/contrast.py from the sRGB values, output in tools/contrast-dark.txt; [M] calculated here, not measured on a screen):

| Element | on panel #1A1E25 | on editor #16191F | on black | on #2B2B2B |
|---|---|---|---|---|
| structure / wordmark #EEF4FC | 15.1 | 15.9 | 19.0 | 12.8 |
| accent blue #6DB4F7 | 7.6 | 8.0 | 9.5 | 6.4 |
| logic tiles #5679AC | 3.8 | 4.0 | 4.7 | 3.2 |
| alternate routes #7C96BB | 5.5 | 5.8 | 6.9 | 4.7 |
| faint mesh lines (#EEF4FC at 55% opacity) | 5.5 | 5.7 | 5.8 | 5.1 |

  The S0, S1, S2 text is #0D1A33 on the card colours: 15.7:1 on #EEF4FC and 7.9:1 on the active blue #6DB4F7 (above 4.5:1). Every graphic element is above 3:1 on all four backgrounds.
- **Icon**: now the folded L together with the logic-tile array and the selected blue route. 64 px and larger: 3x3 tiles with switch dots, the pale channel, the blue fold and the foot tile. 16, 32 and 48 px: 2x2 tiles, no dots, no channel, bolder fold, plus a faint rim (#4F74A6) so the navy badge separates from dark taskbars and tabs. favicon.svg and similera-icon-small.svg use the simplified form. [M] Rendered at 16, 32, 48, 64, 128 and 256 px and viewed (also the 16 px at 4x): at 16 px the L, the blue triangle and the two-by-two block with its route are recognisable but soft; the route and the gaps between tiles are under one pixel wide there.

## Native animated logo in the egui app, hover speed and browser demo (2026-12-03)
- **egui cannot play SVG/SMIL**, so the emblem is repainted natively: `tools/gen_scene.py` turns `similera-emblem.svg` into a flattened scene (109 elements: rounded rectangles, convex polygons, polylines with their class names; Bezier and arc segments are flattened), written to `docs/research/measurements/gui/egui-polish/src/logo_scene.rs` (generated, do not edit). `logo.rs` there paints it with colours from a timeline that mirrors the animated SVG (same keyframe times: OR-gate pulse 0.35 s, channel 1.0 s, route 1.9 s, S0>S1>S2>S0 at 3.4/4.3/5.2 s, tile sweep 6.3 s, reroute 7.65 s, S0>S2>S0 at 8.6/9.5 s, return to the opening state at 10.75 s, cycle 11.6 s); the geometry never moves. The wordmark is a fixed bitmap (`similera-wordmark-canvas-{dark,light}.svg`, rendered to PNG) on the full logo's canvas. The L's channel is drawn as a thick stroke in the background colour (egui fills only convex polygons).
- **Behaviour in the app**: Welcome page: loops continuously (20 fps cap), paused while the tab is hidden or the window is minimised, off with Settings > Animate the logo; About box: one cycle when the pointer enters. Hover: playback rate eases to exactly 2x within about 180 ms and back to 1x on leave; the phase is the integral of the rate, so there is no jump. A click restarts the cycle and opens https://sajidlab.org (a fixed constant, `ShellExecuteW`, no new dependency). Windows' "show animations" setting off gives the still logo. Pointing-hand cursor and the tooltip "sajidlab.org".
- **Browser**: `logo-demo.html` wraps each logo in an anchor to https://sajidlab.org; hover eases `playbackRate` to 2x through the Web Animations API (`updatePlaybackRate`, ramp 180 ms), click restarts. [M] The rate logic ran against stubbed DOM and animation objects in Node: 1.000 s of animation per second without hover, ramp 1.09 ... 1.98, 2.00 within about 100 ms, 2.000 s per second while hovered, back to 1.000 after leave. **Not verified in a real browser with a pointer**: headless Edge did not tick animation frames in that run.
- The animated SVG file carries the same ramp code in its own script (hover 2x).
