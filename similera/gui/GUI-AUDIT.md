# GUI audit (2026-12-03, this PC, Windows at 175% scale, screen 2560x1440, app window 1280x740 points)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

How it was done: the release build was started with a private settings folder (`SIMILERA_CONFIG_DIR`) so the author's settings were not touched; screenshots are
`PrintWindow` captures of the app's own window only, viewed and then deleted; clicks were real mouse input (`SetCursorPos` + `mouse_event`) or posted mouse messages;
shortcuts that need Ctrl or Alt went through the injection hook (`SIMILERA_INJECT`), because keyboard focus stays in the terminal. Status: **OK** = checked in the
real window in this pass; **fixed** = was wrong, fixed and re-checked; **not verified** = not looked at in this pass (it is **not** claimed to work).
This is a partial audit: the items below are the ones covered in this pass; the long tail of menu items, ribbon buttons and shortcuts is listed at the end as not verified.

## Settings window (the overflow the author reported)
| item | expected | observed | status |
|---|---|---|---|
| size at scale 1.0 | fits the app window, Close visible | before: 640 pt wide and as tall as its content (about 1.4 times the window; the Close row of the old window did not exist, the tool list ran off the bottom). After: 820x600 pt at (230,70) inside a 1248x708 pt work area | fixed |
| size at interface scale 1.6 | window shrinks to the available area | 768x430 pt at (16,16) = the whole 768x430 area, scrolling body, Close visible | fixed |
| window 1366x768 px, scale 1.0 | fits | 749x407 pt = available area | fixed |
| window 1366x768 px, scale 1.6 (2.8x effective) | fits | 456x242 pt = available area (a 10 pt overshoot at first was removed by narrowing the category column) | fixed |
| window 1024x600 px, scale 1.0 | fits, category list scrolls | 553x311 pt = available area; the category list scrolls, Close row visible (captured and viewed) | fixed |
| categories General, Appearance, Editor, Waveform, Tools and paths, Flow, Advanced | each page reachable | Appearance (11 theme cards with swatches) and Tools and paths (6 tools, "found") viewed; General viewed; the other four built, not looked at | OK / not verified |
| resize by dragging the edge | body follows | the body height is derived from the measured window height (overhead measured once); by-hand dragging not tried | not verified |
| layout bug found on the way | none | the vertical separator inside the horizontal row grew the window to the full height each frame; replaced by a fixed-height line | fixed |

Before/after rectangles (points): old Settings window = 640 wide x content-height (not clamped, could exceed the screen); new = min(820, area width) x min(600, area height) at the saved position, clamped by `constrain_to` to the app window minus 16 pt.

## Other windows
| item | expected | observed | status |
|---|---|---|---|
| About, New Project, Open Project, Language Templates, Grid, Wave style, Export image, Clock generator, Set value, Suppressed messages | constrained to the app window, scrollable, never taller than the window | all ten now have `vscroll(true)`, `max_height = window height - 24 pt` and `constrain_to(window - 8 pt)`; About captured in a 1024x600 window: fits, logo recoloured | fixed (About viewed; the other nine by code, not looked at) |
| context menus and tooltips near the screen edge | stay on screen | egui keeps popups on screen by default; not tried at every edge | not verified |
| ribbon overflow on a narrow window, Output dock filter and chips on a narrow window, info strip | wrap or scroll | seen wrapping in the 1024x600 capture (toolbar and info strip wrap); the ribbon was not opened | not verified |

## Docks, title bar and themes
| item | expected | observed | status |
|---|---|---|---|
| chevron on the left pane header | folds the left pane into a strip | real click at the chevron: left pane folded, strip 26 pt wide (45 px), titles "Flow Navigator" and "Sources" rotated bottom to top, the waveform area grew from 420 pt to 1200 pt | OK |
| click a strip title | overlay opens over the central area | overlay with title, Dock and x buttons, accent mark on the strip title | OK |
| Dock button in the overlay | pane returns to the layout | tabs list shows Flow and Sources back in the dock | OK |
| Ctrl+B, Ctrl+Alt+B, Ctrl+J | fold or unfold left, right, bottom (hook) | all three panes folded; strips: left rotated up, right rotated down, bottom horizontal "Output"; layout2.json has 3 collapsed panes | OK (through the injection hook) |
| restart | collapsed state restored | after a restart without the demo flag only the central tabs are in the dock and the three strips are drawn | OK |
| double-click on a strip title, double-click on a pane header | dock again / fold | coded; not exercised by real double-clicks | not verified |
| slide animation (120 ms, setting "Short slide animation...") | slides | coded (animate_value_with_time); not looked at frame by frame | not verified |
| pin on top button | toggles WS_EX_TOPMOST, default off | real click: off -> on (ex style 0x40110 -> 0x40118); real click again: on -> off (0x40118 -> 0x40110). The first retry attempt did not toggle because the test driver itself resets the window from topmost before each click | OK |
| theme: MAVILERA Light | everything recoloured, logo too | captured: light panels, navy and blue logo (emblem and wordmark), Welcome credit link in accent | OK for this theme; the other ten themes: contrast checked by test only |
| logo per theme | structure and accent follow the theme | test `every_theme_meets_the_contrast_limits` (11 themes) passes; Welcome and About viewed in 2 themes | OK (2 of 11 viewed) |
| waveform palette per theme | traces, cursors, X/Z follow the theme | test passes for 11 themes; the waveform viewed in the dark theme only after the change | not verified in other themes |

## Not verified in this pass (no claim)
Every File, Edit, Flow, Tools and Window menu item except those above; every ribbon tab and button; toolbar buttons Save, Run Simulation, Run Synthesis, Run Implementation,
Generate Bitstream (these ran earlier in the session through the GUI on MINI-CPU, but were not re-run after the merge); Program Device button (ran earlier, before the merge);
keyboard shortcuts F5 to F8, F11, Ctrl+S/Z/Y/F/H/O/N, Ctrl+wheel; title-bar buttons minimize, maximize, full screen, close after the merge; context menu on signal names closing
(fixed in an earlier commit, not re-tested here); tooltips; cursors on every widget; high-DPI scales other than 175% at the OS level.
Next audit pass: walk the menus with real clicks and fill this table; a script that opens each menu with the hamburger button and captures it would make that a one-hour job.
