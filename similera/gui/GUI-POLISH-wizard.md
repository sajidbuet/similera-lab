# New Project wizard: UI polish (GB-W1)

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Two passes on `gui/src/ui_wizard.rs` (the Language Templates dialog `ui_templates.rs` was left as built, see "What remains"). Evidence: PrintWindow captures of the real
window (own window only, viewed, then deleted) made with `tools/wizard-shots.ps1`, the real-input checks of `tools/verify-wizard-templates.ps1` (28 rows) and the headless egui
tests in `ui_wizard.rs` (Enter, Esc, validation, spec mapping). Scale 1.0 = the display scale of this PC (175 %); `ui_scale` 1.6 on top of it is the largest tried.

## Alignment targets (taken from Settings, About, Pin Assignment, Hardware, Welcome)
Window chrome and sizing as Settings (default 780x580 pt, clamped to the app window minus 16 pt, resizable, minimum 360x240, body scrolls, footer pinned), small caps page label
(11.5 pt, dim) like the Settings category heading, a step list that plays the role of the category list, the SIMILERA wordmark in the header as About/Welcome, theme cards
drawn as in the Settings theme picker (rounded, accent border when selected, hover state), every colour from the Palette.

## Pass 1 (first aligned version)
Before (functional version, commit fb43a4a): a breadcrumb line, radio buttons, plain text rows, `Next` and `Cancel` as default egui buttons, no inline validation beyond text,
Esc closed at once, the dock chevrons of the main window drew over the dialog.
- Step list on the left with a done mark (check), current mark (dot) and todo mark (ring); clicking a finished step goes back.
- Pinned footer: `Cancel` left, `Back` and `Next` / `Create` right, the primary button filled with the accent, ink (black or white) chosen by contrast ratio against the accent
  (measured on the dark theme: ink 8,12,20 on 53,160,224, about 6.8:1); disabled buttons show the reason as tooltip and beside the buttons; hover, pressed, focus-ring and
  not-allowed cursor states; pointing hand on every card and button.
- Pages: name and location with inline error/hint under each field, a "will be created at" box with the full path, destination state (new, empty, not empty, a file) and a note
  when the path has non-ASCII letters (the tools reach it through an ASCII alias); type, board and constraint choices as cards; example and template cards with a language chip; a
  template list with parameter form and a live preview; board cards with part, package, speed, clock and a status chip (Tested on this PC / Build only); a key/value summary,
  the file list and the exact `similera.proj`.
- Keyboard: focus on the first field, Enter = Next / Create when valid (only while the wizard is the top window), Esc = Cancel, and when something was edited Esc (and Cancel and the
  window's X) ask `Keep editing` / `Discard` first; a second Esc keeps editing.
- Validation: reserved names (CON...), `& % ^ !` and Windows-invalid characters, an empty name or location, a location below a file, a non-empty destination.
- Found and fixed on the way: the dock chevrons (`Order::Foreground`) were drawn over every floating window (now `Background`); `esc_top` never matched the window layer in egui 0.38
  (the wizard and the templates dialog now compare with the layer id of their own `Window`).
- Checks: 73 GUI unit tests (6 new: blockers, Enter, Esc, spec mapping, edited detection) and 28 of 28 rows with real input.

## Pass 2 (fresh eyes: dark, light, sepia, high-contrast dark; scales 1.0 and 1.6; a 1024x600 px window; side by side with Settings and About)
Found and fixed:
1. Constraint card text overflowed its fixed 58 pt card when the description wrapped (and in other cards at narrow widths): every card now measures its text (`text_card`).
2. Footer reason for a blocked page (a long path) ran under the `Back` and `Next` buttons: it is truncated to the room between the buttons, the full text on hover.
3. In the confirmation bar the destructive `Discard` was the emphasised button: `Keep editing` is now primary, `Discard` secondary.
4. A 1024x600 window left the body 280 px high with a 176 pt step list and one-word-per-line cards: below 560 pt the step list is hidden (the caps label and `Step n of 6` name the
   step), cards use 1, 2 or 3 columns by the available width (sources 3/2/1, boards and types 2/1).
5. Board cards: the part, package and speed line wrapped awkwardly; now the part name in monospace, then package, speed and clock as running text; the repeated note under the cards
   is shown only for the build-only board.
6. Card tooltips repeated the card text: removed.
7. "A new folder" was shown under an error about the location: hidden then.
8. Buttons were 30 pt high, Settings' are 28 pt: aligned.
Compared with Settings/About: window chrome, title bar, caps label size and colour, footer rule and body margins match; the step rows are left aligned with marks (Settings' category
buttons are centred boxes: a deliberate difference, the wizard needs the done/current/todo marks).

## What remains
- Not looked at by eye: the other seven themes in the wizard (contrast of the primary button is computed from the accent for all of them, measured on one); 2.25 total scale was not
  reached (1.75 x 1.6 = 2.8 was).
- The Language Templates dialog was not restyled with the same card components (it works, uses the Settings chrome, and was verified with real input).
- `Browse...` opens the native folder/file dialogs, not covered by the real-input script (they block the GUI).
- A non-writable location (permission denied) was not tried because this session runs with administrator rights; the error path (PRJ-003) is covered by the core tests only.
- Held Ctrl/Shift were not used; Enter and Esc went through real key presses with the window in the foreground.
