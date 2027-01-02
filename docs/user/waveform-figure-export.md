# Waveform figures for documents (SVG and TikZ)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

SIMILERA can turn a simulation's waveform (a VCD file) into a vector figure for a lab report, a thesis or a book: an **SVG** file, or a
**TikZ** picture for LaTeX. The figure is drawn from the exact value changes stored in the VCD file, not from the picture on the screen, so a
pulse shorter than the waveform view's grid still appears. The look comes from a **style file** (JSON); without one, a neutral black-and-grey
style is used.

This is not the same as **Export image** (PNG, SVG, clipboard), which saves a copy of the waveform view as it looks on the screen. That
export is unchanged.

Formats in this version: SVG, a standalone LaTeX document, and the TikZ picture alone. There is no PDF output: compile the `.tex` file
with pdflatex or lualatex, or open the SVG in a vector editor, to get one.

## 1. In the window (both editions)

The Lab edition has no command line, so everything below is also in the window.

1. Run the simulation, or open a VCD file in the Waveform or Simulation view.
2. Arrange the view: the rows you want, in the order you want, each bus in the radix you want (right-click a bus > Radix), buses expanded
   to bits where you want single bits, cursors A and B, and your markers. Zoom to the range you want in the figure.
3. Open the controls of the waveform (the **...** button left of *Name*; a maximized waveform shows them all the time) and click the camera
   button (**Export image**). Open **Figure for a document (SVG or LaTeX)** in that window:
   - **Format:** SVG, TikZ (a `.tex` document you can compile as it is) or TikZ picture only (for `\input` in your own document).
   - **Style:** *Choose...* picks a style file (JSON); the file is checked at once and an error names the wrong key. *Built-in* goes back to
     the neutral style.
   - **Full hierarchical names:** `tb.dut.state` instead of the row name shown in the view.
   - **Clock edges:** a 1-bit row whose edges get tick marks (and, by style, light lines through the rows).
   - **Range** (at the top of the same window) applies too: *Visible range* is the part shown in the view, *Whole waveform* the whole run.
4. Click **Export figure...** and choose the file name. Notes about the drawing (glitches widened, busy regions) are written to Messages.

What the figure takes from the view:

| View | In the figure |
|---|---|
| Signal rows, in their order | one row each, in the same order |
| Expanded bus | the bus row and one row per bit (`name[3]`) |
| Radix of a bus (binary, octal, hexadecimal, unsigned, signed, ASCII, enum names) | the same radix |
| Cursor A / B, when shown | labelled vertical lines `A` / `B` |
| Your markers (G-11) | labelled vertical lines with the marker's name |
| Group headers, dividers | left out |
| Reversed bit order of a bus | not applied: values are written in the bus's true bit order |
| Difference markers of a compare (GS-14, G-11) | left out |

Where the data comes from: in the Simulation view each row that is a VCD variable uses that variable's exact changes. In the waveform
editor (the drawn inputs), and for expression rows and compared rows, the figure uses the view's own samples, which are exact for drawn
signals.

## 2. On the command line (full edition)

```
similera-cli wave-figure <file.vcd> -o <out.svg|out.tex|-> [--format svg|tikz|tikz-body]
    --signals <sig>[,<sig>...] [--from <time>] [--to <time>] [--style <style.json>]
    [--clock <sig>] [--marker <time>[:<label>]]... [--width <units>] [--names short|full]
similera-cli wave-figure --default-style [-o <style.json>]
similera-cli help wave-figure
```

- `-o`: the output file. `.svg` means SVG and `.tex` means a standalone TikZ document unless `--format` says otherwise; `-o -` writes to
  standard output (SVG unless `--format` is given).
- `--format tikz-body`: only the `tikzpicture` environment, for `\input{figure.tex}` inside your own `figure` environment.
- `--signals`: the rows, top to bottom, separated by commas; the option may be given more than once (the lists are joined in order).
- `--from`, `--to`: the time window. A time is a number with a unit: `fs`, `ps`, `ns`, `us` (or `µs`), `ms`, `s` (`35ns`, `1.5us`); `0`
  needs no unit. Default: from 0 to the end of the dump.
- `--clock`: a 1-bit signal (or one bit of a bus) whose edges get tick marks.
- `--marker 35ns:label`: a labelled vertical line; repeat for more. Markers are drawn in time order, whatever order they are given in. A
  marker outside the window is not drawn and a note says so.
- `--width`: the figure width in drawing units (replaces the style's `width`).
- `--names full`: full hierarchical names (`tb.dut.q`); default `short` (the variable's own name).
- `--default-style`: prints the built-in style as JSON (every key), a starting point for your own style file.

Signal names (`<sig>`): `name[range or bit][:radix][=label]`

| Part | Meaning |
|---|---|
| `tb.dut.q` | the full path of the variable (scope path and name) |
| `q`, `dut.q` | the end of a path: the match with the fewest scope levels; two matches at the same level are an error that lists them |
| `tb.data[7:0]` | the whole bus; the range must be as wide as the variable (its numbers are not otherwise checked: the VCD reader keeps the width, not the declared range) |
| `tb.data[3]` | bit 3 as a 1-bit row, counted from the least significant bit (bit 0) |
| `:bin` `:oct` `:hex` `:dec` `:sdec` `:ascii` | the radix of a bus (default hexadecimal) |
| `=Data bus` | the text shown instead of the name (no commas) |

A VCD name that itself contains brackets (`q[3]` written as one name) is found as it is first.

Example (the fixture of the tests):

```
similera-cli wave-figure demo.vcd -o demo.svg --signals tb.clk,tb.rst_n,tb.en,tb.q,tb.data[7:0]:hex,tb.hold,tb.noise --clock tb.clk --marker 35ns:A --marker 103ns:glitch
similera-cli wave-figure demo.vcd -o demo.tex --signals tb.clk,tb.q --from 40ns --to 120ns --style my-style.json
```

Exit codes: 0 written; 1 the VCD file, the style file or a signal could not be used (the message says which and why); 2 usage (an unknown
option, a missing value, an unknown format or radix).

## 3. What is drawn, and the rules

- **Levels:** a 1-bit signal is a line at the high or low level with vertical edges. A bus is a row of value shapes with slanted ends; the
  value is written in the middle when it fits (the width of the text is estimated from `char_width`); a value that does not fit is left out,
  never cut.
- **X (unknown):** a band with a light fill and diagonal hatching (style keys `x_fill`, `x_hatch`, `x_color`). For a bus that is all X, the
  value shape is filled the same way.
- **Z (high impedance):** a line at mid level, grey and dashed by default (`z_color`, `z_dash`).
- **Partly unknown buses** show their value by the program's display rules (the same as the waveform view): in hexadecimal or octal, a
  digit whose bits are all X is `X`, all Z is `Z`, and a mix is `?`; in decimal any unknown bit makes the value `X` (all Z gives `Z`); in
  binary each bit is `0`, `1`, `X` or `Z`. Such shapes can get their own fill (`partial_fill`).
- **Before the first change** a signal is X.
- **Changes at one time stamp:** the last one counts. A "change" to the value already shown is not a change.
- **Time axis:** below the rows by default (`axis`), with a unit chosen from the window (fs, ps, ns, µs, ms or s) so that every tick label is
  a whole number; the unit is written as `t (ns)` at the left. Ticks are at least `tick_spacing` units apart.
- **Window edges:** a value cut by the start or the end of the window is drawn with a straight edge there (no slant), so a cut pulse does
  not look like a short value.

### Short pulses and dense activity (the minimum-width rule)

The drawing has a smallest useful width, `min_pulse` drawing units (default 1). Nothing is dropped silently:

1. **A glitch:** one value that lasts less than `min_pulse` between two longer ones is drawn `min_pulse` wide (the next value starts that
   much later in the drawing) and, when `glitch_mark` is on (the default), marked with a small triangle above the row. A note says how many
   values were widened.
2. **Busy:** two or more such short values in a row (more changes than the drawing has columns for) become one grey band (`busy_fill`) from
   the first of those changes to the last, at least `min_pulse` wide. A note says how many busy bands there are. Zoom in (a shorter window)
   to see every change.
3. A short value cut by the window's start or end is kept `min_pulse` wide inside the window; it is not counted as a glitch.
4. Clock tick marks: when a clock has more edges than drawable columns, no ticks are drawn and a note says so.

### The same input gives the same file

The same VCD file, the same options and the same style give the same bytes on every run and every PC: the file has no date, time or
program version in it, every number is written with at most two decimals by one formatter, and markers are sorted by time, then by label.
The order of command-line options and of the keys in a style file does not matter. (The tests check this.)

## 4. The style file

A JSON object. Every key is optional: a key that is not given keeps its built-in value. An **unknown key is an error** that names it (a
misspelt key would otherwise be ignored without a word). Lengths are drawing units: in SVG, user units (pixels at 100 %); in TikZ,
points (1/72.27 inch). Colours are `#RRGGBB`; `null` means none where allowed.

| Key | Built-in | Meaning |
|---|---|---|
| `comment` | `null` | free text, ignored |
| `width` | `360` | width of the whole figure (the `--width` option replaces it) |
| `name_width` | `null` | width of the names column; `null`: from the longest name (and the axis title) |
| `margin` | `4` | space around the figure |
| `row_height` | `14` | height of a row (low level to high level) |
| `row_gap` | `6` | space between rows (the glitch mark is drawn in it) |
| `font_family` | `"sans-serif"` | SVG font list (no quotes, `<`, `>` or `&`) |
| `font_size` | `7` | text size, SVG and TikZ |
| `tikz_font` | `"\\sffamily"` | LaTeX font commands put before the size (for example `"\\rmfamily"`, or your book's own command) |
| `char_width` | `0.6` | estimated width of one character, as a fraction of `font_size` |
| `background` | `null` | fill behind the whole figure; `null`: transparent |
| `text_color` | `"#000000"` | names, values, axis labels |
| `line_color` | `"#000000"` | levels, edges, bus outlines |
| `line_width` | `0.8` | width of those lines |
| `bus_slant` | `2` | horizontal size of a bus value's slanted end |
| `bus_fill` | `null` | fill of known bus values |
| `partial_fill` | `null` | fill of bus values with some X or Z bits |
| `x_color` | `"#000000"` | X outline and hatching |
| `x_fill` | `"#E0E0E0"` | X fill; `null`: none |
| `x_hatch` | `true` | diagonal hatching in X |
| `hatch_spacing` | `3` | distance of the hatching lines (more than 0) |
| `hatch_width` | `0.4` | width of the hatching lines |
| `z_color` | `"#808080"` | Z line |
| `z_dash` | `true` | Z line dashed (2 on, 1.5 off) |
| `busy_fill` | `"#A0A0A0"` | fill of busy bands |
| `min_pulse` | `1` | the minimum drawable width (more than 0), see section 3 |
| `glitch_mark` | `true` | a triangle above a widened glitch |
| `glitch_color` | `"#000000"` | its colour |
| `show_grid` | `false` | vertical lines through the rows at the axis ticks |
| `grid_color` | `"#D0D0D0"` | their colour |
| `grid_width` | `0.4` | their width |
| `axis` | `"bottom"` | `"bottom"`, `"top"` or `"none"` |
| `axis_color` | `"#000000"` | axis line, ticks and clock tick marks |
| `axis_width` | `0.6` | their width |
| `tick_spacing` | `40` | smallest distance between axis ticks (more than 0) |
| `clock_edges` | `"rising"` | edges of the clock that get ticks: `"rising"`, `"falling"`, `"both"` |
| `clock_lines` | `true` | also a dotted line through the rows at each such edge |
| `clock_line_color` | `"#B0B0B0"` | its colour |
| `clock_line_width` | `0.4` | its width |
| `marker_color` | `"#000000"` | marker and cursor lines and labels |
| `marker_width` | `0.6` | their width |
| `marker_dash` | `true` | marker lines dashed (3 on, 2 off) |

`similera-cli wave-figure --default-style` prints this table's values as a file. An example style is in
[`wave-figure-style.example.json`](wave-figure-style.example.json); it uses navy `#1F4E79` only as an example colour:

```json
{
  "comment": "Example style. Keys not given keep the built-in values.",
  "width": 340,
  "font_family": "Helvetica, Arial, sans-serif",
  "line_color": "#1F4E79",
  "bus_fill": "#EAF0F6",
  "show_grid": true,
  "marker_color": "#1F4E79"
}
```

A book or a course can ship its own style file; SIMILERA ships only the neutral built-in style.

## 5. Using the figure

**SVG:** open it in a browser or a vector editor, or put it in a web page or a word processor that reads SVG. The text is real text in the
font list of `font_family`; a viewer without those fonts uses another sans-serif font, so text widths may differ a little from the
estimate.

**TikZ, standalone:** `pdflatex figure.tex` (or `lualatex`) makes a PDF of exactly the figure's size; include that PDF with
`\includegraphics`. It needs only the `standalone` class and TikZ.

**TikZ picture only:** in your own document (TikZ loaded):

```latex
\begin{figure}
  \centering
  \input{figure.tex}
  \caption{Counter with a glitch on q.}
\end{figure}
```

The picture defines its colours itself (`\definecolor` inside the picture, names `wfca`, `wfcb`, ...) and needs no TikZ library. It is
drawn at its natural size in points; to scale it, use `\resizebox{\linewidth}{!}{\input{figure.tex}}` or set `width` in the style.

## 6. Limits of this version

- No PDF output (compile the `.tex` file).
- Text widths are estimated (`char_width`), not measured in the font: a value that only just fits may touch its outline in another font.
- Marker labels close to each other may overlap; there is no automatic placement.
- Group headers, dividers, reversed bit order and compare-difference markers of the waveform view are not in the figure (section 1).
- Real and string variables of a VCD are not read (as in the waveform view).
- The window, cursors and markers of the window version are whole or fractional ns as the view keeps them; the command line takes any
  time down to the VCD's own unit.
