# CHANGELOG

Copyright (c) 2026 Sajid Muhaimin Choudhury.

Versions follow the crate version (`similera` and `similera-core`). Dates are the build dates. The only lab-PC trial so far is the one of 1.0.0-beta.2 on one PC, described under 1.0.0; no other entry is a claim about a lab PC.

## 2.0.0-alpha.4 (2027-01-02, branch feature/alpha-3)

**SIMILERA Lab 1.0.x stays the version for the classes of this semester; students are advised to keep using it.** The alpha installs beside it and keeps its own settings.

- **Program Device works for the Tang Nano 9K.** The bitstream (`.fs`) goes into the temporary memory of the chip over the board's own USB cable, with FTDI's driver as Windows installs it: no Zadig. The flash is never written, so after power-off the board starts its old design again. The chip number is checked first, and
  a file for another chip, a cut-off file or a damaged one is refused or reported.
- Tried on one Tang Nano 9K on one PC: the six LEDs one by one, 512 bytes over the serial port, the 27 MHz clock, block memory, multiplier, 53 loads (34 and 19 in a row), wrong files, and loads ended by force. Not tried: a press of S1 and S2, a power-off, a second board, a PC that never had Zadig.
- A load that was ended by force no longer blocks the next one: the loader completes the unfinished USB block, restarts a chip that is stuck, and waits up to two seconds for a board that the driver still holds.
- The Tang Nano 20K, 4K and 1K: building and simulation only, as before.
- The loader of the Nexys A7 is unchanged apart from that waiting time. **This version was not loaded into a Nexys A7.**

## 2.0.0-alpha.3 (2027-01-02, branch feature/alpha-3; SIMILERA Web Alpha; not released)

- **New Project asks for the board first.** Step 2 is the board, step 3 the project type, and From an example lists only the examples written for that board.
- **The breadboard is in Board Simulation.** In a project for a Tang Nano board, the button **Show breadboard** in the pane (and Breadboard in the ribbon's Board Sim tab) puts the breadboard beside the board; Simulate, Live and the other controls stay in place. The board's own buttons (S1, S2) can be pressed there too. A project that has a breadboard shows it at once. Circuits of 74-series chips without an FPGA board keep the Breadboard tab.
- **The Nexys A7 takes the breadboard too, at its Pmod connectors JA to JD.** The board is drawn on the left and the breadboard on its right; wires go from the Pmod pins (pins 5 and 11 are GND, 6 and 12 are 3.3 V) to the holes, the Pins page writes the `.xdc`, and Simulate and Live run the design with the parts. The board's own switches and buttons work in the same picture. JXADC is left out: it is for analog signals. **Join to the board** and **Only chips: 5 V supply, no FPGA board** change between the two uses; the supply wires go along.
- **74LS chips do not work below 4.75 V**, so not on the 3.3 V of a Pmod connector: the simulation shows their outputs as unknown, and BB-011 is an error. New check BB-019 warns when 74LS and 74HC chips are mixed, when a Pmod pin is wired to a 74LS chip, and when a 3.3 V pin drives a 74HC chip on 5 V. **Make all chips 74HC** (right-click a chip) changes them together. Chips placed beside an FPGA board are 74HC from the start, as before.
- Board Simulation in the Home tab, the Flow Navigator or the View menu also brings the ribbon's Board Sim tab.

## 2.0.0-alpha.2 (test build of 2027-01-01, branch feature/celox-polish; not released)

- It installs beside SIMILERA Lab 1.0.x, which stays the version of the class this semester. It replaces 2.0.0-alpha.1, whose Celox can show wrong values (second point below).
- **The icon says ALPHA.** On the taskbar, in the Start menu and in Alt+Tab the alpha has an orange band with the word, and a later beta a green one with BETA, so that they are told apart from SIMILERA Lab 1.0.x at a glance.
- **SIMILERA Web Alpha:** the alpha in the browser has an address of its own beside SIMILERA Web 1.0.x (`/similera/web-alpha/`), with ALPHA in its icon and name and on the loading screen. Its projects are kept apart from those of SIMILERA Web. To move a project: Export Project as Zip there, Open Project from Zip here.
- **A live run with Celox no longer ends at the size limit of the waveform file** (SIMILERA Lab): the file is started again from the time reached, and a line says so. A design with a very fast display scan or PWM stopped after about two minutes before.
- Corrected (Celox, SIMILERA Web since 2026-12-29 and the alpha): in designs with a wire or output that is the lowest bits of a signal (`assign o = led[2:0];`), the upper bits of that signal could get wrong values shortly after the start of a live run.
- **Celox also runs state machines with `default: next = 3'bxxx;`** when the check can prove that this line is never reached; before, they went to Icarus.
- Corrected: a live run with a VGA picture filled the disk while Board Simulation was hidden or the window was minimised (about 18 MB a second with Celox). At most about 320 MB of pictures stay now. The fault is in 1.0.x too, with Verilator and Icarus.

## 2.0.0-alpha.1 (test build of 2027-01-01, branch feature/1.1.0-alpha, started 2026-12-29; not released)

- Development version: plan in `docs/release/2.0.0-alpha-plan.md`. Finished so far: phase 0 (separate from 1.0.x), phase 1 (Sources menu), phase 2 (waveform controls), phase 3 (nothing fixed to the Nexys A7; its check on the board is open), phase 3b (Open Project window), phase 4 (Tang Nano 9K up to the bitstream), phase 4b (its tools, own build), phase 5 (picture and Board Simulation of the Tang Nano 9K; the author has not yet compared the drawing with the board) and phase 7 (every tab for both boards).
- **New: the right-click menu of the Sources panel can manage files.** On a file: Save, Rename, Duplicate, Remove from Project, Set as Simulation Top (testbenches), Use as Constraints File, Copy Path and Show in Folder (desktop). On a group title or the
  empty area: Add Source, Add Existing Files, Put Back Left-out File. Nothing is ever deleted: a removed file stays in the project folder. The testbench and the constraints file in use are marked when there are several; a copy or a new name never
  changes which one is used.
- **Changed: the controls of the Waveform and Simulation views.** While other panes are shown, all controls are behind one **...** button left of "Name", so that the pane shows the waveform; the panel stays open until the button is pressed again or
  Escape, and the tool in use is shown beside the button. With the pane maximized, the controls are shown in one row; groups that do not fit are behind **...** at the right end, with their names.
  Buttons are icons with their name as tooltip. Joined: Clock and Clock..., Value and Value..., Expand all and Collapse all; Grid and Style are under Display; Ports from top, Expression and Hierarchy under Add signals; end time, step and
  DUT parameters under Run settings. All functions and keys are kept.
- **The alpha is a program of its own beside SIMILERA 1.0.x:** its settings, templates and caches (`%APPDATA%\similera-alpha`, `%LOCALAPPDATA%\SIMILERA-alpha`), its installer identity, program folder, Start-menu name ("... Alpha") and icon (orange disc with an
  alpha) are separate. Trial pages of SIMILERA Web keep their projects apart from the published page.
- **New Open Project window.** Recent projects with board, top module and last change on the left; on the right what the chosen one is, or why it cannot be opened. Search by name, paste a folder path, Browse, or open a project zip. A missing
  project can be looked for or taken off the list; nothing on the disk is deleted. In SIMILERA Web it lists the projects kept in the browser. In Lab PC mode the recent lists show only projects opened since the start.
- **Prepared: other FPGA families.** The build steps no longer assume a Xilinx part: a device pack (format 2) can name its own programs, file names, pin file ending and settings, and needs no X-Ray data. No new board yet; builds for the Nexys A7 are equal
  to 1.0.3. A project without a clock in its pin file uses the clock of its board. New Project marks a board that was never tried as "Not tested".
- **New board: Sipeed Tang Nano 9K (Gowin GW1NR-9), from New Project to the bitstream (`.fs`).** Two examples: Six LEDs, and MINI-CPU with a top module for this board. Pin files are `.cst`; the Pin Assignment pane reads and writes them, and wrong
  lines, unknown pins, a voltage the board does not supply, pins used twice and ports without a pin are named with their line before place and route starts (new messages PIN-007 to PIN-009). **Not there yet:** loading into the board (Program Device
  is off and says why, HW-007). The build tools for this board are in the installer of the alpha (folder `gowin`). No design built by SIMILERA has run on the board yet.
- **Tang Nano 9K in Board Simulation:** a picture of the board drawn to scale by us from the maker's measurements, with both pin rows, sockets, chips, the six orange LEDs (lit at low level) and the two buttons, which go down when pressed.
  Six LEDs and MINI-CPU run at the board's 27 MHz in Icarus and Verilator, and in SIMILERA Web in Icarus and Celox. The header pins can be pointed at and selected; levels on them and wiring come with the breadboard. The drawing shows the
  front, so the card slot on the back is not in it.
- **Fixed (SIMILERA Web): Celox refused every board clock that does not divide 200 us** (27 MHz: "the board clock does not fit the polling period") and Icarus ran the design. Not a fault for the Nexys A7 with its 100 MHz.
- The text shown during a live run names only the inputs that the board has.
- **Every tab for both boards** (table: `docs/release/2.0.0-alpha-tabs.md`): Device View, Reports, synthesised schematic, netlist simulation, coverage and the environment check work for the Tang Nano 9K; Timing Constraints and Export for Vivado say why they do not apply.
  The clock a Gowin PLL makes gets its own target from the PLL's settings.
- **New: Speed up in Board Simulation.** One button shortens the slow counters and debounce times of the top module for the simulation only, so that slow LEDs move at once. Command line: `board-sim --speed-up`.
- **New: time estimate.** While synthesis and implementation run, the status bar shows the part of the step and the time it usually takes for this project.
- **New: Faster place and route** (Project Settings, Artix-7 only, off by default). In a trial on two large designs it took 45 % and 71 % less time, and the reached clock frequency was 4 % and 12 % lower (`docs/research/measurements/pnr-options`).
- **Compare with netlist works with changed parameters** (also with Speed up).
- **Check Design:** a button that reads 0 while pressed (an inverter before the two flip-flops) is no longer reported as unsynchronised.
- **New Board Pack** writes no `default.xdc` for a board whose pin files are not XDC.
- **Safer loading:** a chip of another maker, or a known chip of another family, is always refused (HW-001). Before, "I know this is the right board" could be ticked for it.
- **New: virtual breadboard** (Flow Navigator > Breadboard; also in SIMILERA Web). Draw LEDs, resistors, buttons, switches, displays, 74-series chips and coloured wires with the mouse; the wiring is checked (messages BB-001 to BB-018), and nothing leaves the levels 0
  and 1: no currents or voltages. With chips and a 5 V supply it works without an FPGA board, shows its truth table and compares it with your Verilog. Beside a Tang Nano board it writes the pin file, and Simulate and Live run your design together with the parts.
  Two examples: Full adder on a breadboard, 3 LEDs on a breadboard (Tang Nano 4K). Guide: `docs/user/breadboard.md` and Help > Help Topics > The virtual breadboard. Command line: `similera-cli breadboard check|list|table|pins|svg`. No wiring has been tried on a real board yet.
- **Tang Nano 20K, 4K and 1K** (in development): New Project, picture, board simulation and an example that builds for each. No design has run on one of these boards.
- **Friendlier window, first part.** One name for each command everywhere (Run Simulation, Waveform Simulation, Run Synthesis, Run Implementation, Generate Bitstream). The Home tab holds the daily steps, with Board Simulation, and the two
  "Hand in" commands. Messages shows the result of the last step in one line with a button for the next step or the first error, and long messages wrap. Hardware starts with one large Program Device button, the age of the bitstream and a light for
  the board. The schematic editor in a narrow pane, and Board Simulation at every width, show one row of controls and the rest behind "...". In Board Simulation the run length, the parameters, Compare with netlist and the live options are in the pop-up of the Settings button; the board gets the height. Add Source offers a testbench for a module and existing files. In SIMILERA Web the steps that need the desktop version are in one folded group.
- **One switch arranges the window: Write, Simulate, Board, Build** (title bar; also in the Window menu and in Ctrl+Shift+P). Simulate puts the testbench beside its waveform, Board gives the board the whole window, Build adds the messages and
  the Hardware pane. Every open tab stays open, and panes can still be moved by hand. The Flow Navigator and Sources are one column at the left; the navigator lists the steps of a lab, marks the one to do next, and keeps the rest under More.
  Properties, Pin Assignment and Hardware start folded at the right edge.
- **One Help window** (Help > Help Topics): the window, the shortcuts, each step, live board runs, the breadboard and the USB driver, with a search. It replaces three separate windows.
- **A sample project opens with one click on Create.** The window starts at its summary, where the board can be chosen when the sample fits several; the earlier steps are still there.
- **Edit Project has tabs and one Save button** in place of steps with Next and Back; a dot marks a tab with changes. "New Board Pack..." (for instructors) moved from the File menu to Settings > Device packs.
- **Truth Table** (RTL Analysis, and More in the Flow Navigator): the truth table of a module without memory with up to 8 input bits, made by simulating it for every input; the Karnaugh map of an output with 2 to 4 input bits, its groups in colour; and a simplified formula for up to 6 input bits. A module with a flip-flop or a latch is recognised and refused. A click on an output's name shows its map and formula; the table row under the pointer is marked in the map, and the map's cell in the table.
- **Pins on the board picture.** "Assign on the board picture" in Pin Assignment opens a drawing of the board: click the LED, switch, button or pin for each port bit; the next bit without a pin is selected by itself.
- **Small windows:** "Explain this step" goes on to the next step; Open Project offers New Project when its list is empty; About has a button that copies the version, and the licences of the libraries are folded.
- **Editor:** comment and uncomment lines (Ctrl+/), complete a word (Ctrl+Space), go to a line (Ctrl+G), find in all files (Ctrl+Shift+F). **Find a command** by typing a few letters (Ctrl+Shift+P).
- **Each command has an icon of its own** in the Flow Navigator and the ribbon. Reports > Summary says in sentences whether the design fits, is fast enough (estimate) and has a bitstream. Pin Assignment marks "Write constraints" while
  changes are not written, and a build warns about them.
- **Sources:** files can be dropped on the window; they are copied into the project. A file with errors or warnings from the last check shows their number; a click goes to the first line.
- **Shorter windows.** Clock, Grid, Style and Export image show the common choices first and the rest under "More"; Check Submissions keeps the optional fields folded; Language Templates are grouped, with the text first; Compare, Coverage, Memory and State
  Machines have one sentence and a "?" for the rest. Device View names a cell under the pointer.
- **Schematic editor:** the library folds to pictures (it starts folded in a narrow pane). **Breadboard:** an empty one says how to begin and offers an example. **Lab page:** each step shows a picture of the button it means and where that button is.
- **SIMILERA Web shows the RGB LEDs**, in Icarus and in Celox, with their average brightness when the design switches them fast (PWM). **The serial line works there too:** the Serial Monitor shows what the design sends, and text can be sent to it. As on the desktop, text is sent with Simulate, not during a live run.
- **SIMILERA Web shows the VGA picture**, in Icarus and in live runs with Celox, in the same VGA monitor as on the desktop.
- **The fast simulator of SIMILERA Web is now shown as Celox**, the name of the engine it is built on (before: SimileraWeb). Your choice is kept.
- **SIMILERA Lab has Celox too**: a third simulator beside Icarus and Verilator, for live board runs. It starts quickly and runs many lab designs at or near the board's speed. A design it does not run goes to Icarus, with the reason beside Stop. Icarus stays the default.
- Corrected (Celox): a design with a loop that uses `!=` and reads a value before it is set could be accepted; an `always @*` block that reads no signal is now left to Icarus; inputs that change together reach the design together.
- Corrected: a quick move of the PC mouse could be lost in a live run with the PS/2 mouse.
- Corrected: the status bar said "Ready" while a board simulation ran; the waveform's dialogs kept empty space under their contents.
- Corrected: the Simulate button of the Serial Monitor was cut off in a narrow pane. In the browser, PS/2 lines that are not simulated now rest high, as on the board.
- **SIMILERA Web on a phone:** one pane at a time, chosen in a bar at the bottom.
- Corrected: long names in a narrow Flow Navigator ran into the marks; the right end of the Messages list was hidden in a narrow pane; Timing Constraints and Reports call a Gowin PLL by its name (rPLL).
- For developers: `similera/tools/full-tests.sh` (all tests with the real tools; lists what was skipped) and `similera/core/tests/reference.py` (compares the Nexys A7 builds with those of 1.0.3).
- Includes the fixes of 1.0.4, 1.0.5 and 1.0.6, below.

## 1.0.6 (branch fix/usb-help-and-count, 2026-12-31): bug fixes only, no new or moved controls

- **Versioning:** every crate is `1.0.6`.
- **Checked on 2026-12-31:** 1,278 automatic tests passed, 4 ignored, 1 failed: a microphone test that waited too short on the busy PC. With a longer wait it passed five times in a row; the program was not changed for it. Not yet loaded into a board.
- **Fixed, help "USB driver for the board":** it still said that the FTDI driver loader "has not yet been verified on hardware". It has loaded designs into a Nexys A7-100T.
- **Fixed, SIMILERA Web:** while a simulation ran, the status bar said "Ready"; it now shows the running step.
- **Fixed, status bar:** "1 warnings" and "1 errors" now read "1 warning" and "1 error". The count of the last run now begins with "Messages:", so that it does not seem to contradict the live check beside it.
- **Fixed: no explanation when a design does not fit into the FPGA.** Only the tool's own line was shown ("Unable to place cell ... no BELs remaining"); the new message NPR-003 says what it means and what to do.
- **Fixed: Check Design reported a wrong warning (LNT-010)** for a button that reads 0 while pressed: an inverter before the two flip-flops is no fault.
- **Fixed, loading:** a chip that is not from AMD (Xilinx), for example on another make of board, is now always refused (HW-001). Before, "I know this is the right board" could be ticked for it.
- **Fixed, Messages:** a text too long for its row could not be read to the end; it is now in the tooltip.
- **Fixed, Flow Navigator:** in a narrow pane long names ran into the marks at the right.
- **Fixed, Device View:** the picture kept the size of the first pane it was drawn in; it now fits again when the pane changes, until you zoom or move it.
- **Fixed, Settings:** a long choice on the page New project was cut and changed the width of the window; the Nexys A7 was called "incomplete" on the page Device packs although it works.

- **Fixed, SIMILERA Web only (after the installer of 1.0.6 was built; the desktop program does not have this code):** in a live run with SimileraWeb, an output that a switch or button changed at once, and that the next clock edge set back, kept the wrong level in the picture until its next change.
- **Fixed, SIMILERA Web only: SimileraWeb could take a design that it should leave to Icarus, or show a wrong value.** Found on 2027-01-01 by comparing random designs with Icarus; the desktop program does not have this code.
  - A loop with `!=` in its condition was read the wrong way round by the check of the design: a value read before it is set, or a memory filled in such a loop, was not noticed.
  - An `always @*` block that reads no signal of another block never runs in Verilog (its outputs stay x); SimileraWeb showed its computed value. Such a design now runs in Icarus, with the reason shown.
  - A value that begins with 0 followed by x was shown as x from the first bit.
  - Several inputs changed at the same moment now all change before the design runs, as in Icarus.

## 1.0.5 (branch feature/release-1.0.5, 2026-12-31): bug fixes only, no new or moved controls

- **Versioning:** every crate is `1.0.5`.
- **Checked on 2026-12-31:** 1,276 automatic tests passed, 0 failed, 4 ignored. The installer, in a clean Windows 11 (Windows Sandbox, no network): update over 1.0.4 with settings and projects kept, clean install, uninstall without files left, builds of led4 and MINI-CPU, synthesis of MINI-CPU in a folder with a space, simulations with both simulators. On the author's laptop: a new project, simulation, board simulation, synthesis, bitstream, and loading into a Nexys A7.
- **Fixed: unsaved edits were lost without a question** when another project was opened or SIMILERA was closed (1.0.4 and before). "Save changes?" now names the files and offers Save and continue, Don't save, and Cancel.
- **Fixed: a SystemVerilog project in a folder with a space in its path could not be synthesised** ("No such file or directory" for every file; also Check Design, Show Schematic and the netlist simulation). Projects with Verilog files only were not affected. All versions up to 1.0.4 have this fault; until the update, use a folder without a space.
- **Fixed, command line only:** `similera-cli build` ended with FAILED and no reason when place and route refused a design (for example one that does not fit); the tool's error line is now printed. `similera-cli coverage <folder> --lines` did not find
  include files when the folder was given as a relative path; `similera-cli coverage` could show the gates of the mapped netlist when Simulate Mapped Netlist had run last. The window had none of these faults.
- **Fixed: Simulate Mapped Netlist failed when the testbench sets parameters of the design or writes no waveform file** (for example the Four LEDs example). The netlist is now built with the values that the testbench sets, and the waveform is recorded without a `$dumpfile` in the testbench.
- **Fixed: Simulate Mapped Netlist, and Compare with netlist in Board Simulation, reported a correct design with block memory as faulty** ("netlist x"). For these simulations the memory is now made of logic; the bitstream is not affected.
- **Fixed: Run Simulation stopped with a syntax error in a design with a port list such as `output reg [6:0] seg, output [7:0] an`** (a usual 7-segment display header). SIMILERA took the second `output` for a memory and wrote a wrong file for the
  simulator. The student's design was correct.
- **Fixed: a testbench whose file name does not start with `tb_` or end with `_tb`** (`tb.v`, `testbench.v`, `adder_test.v`) was used as a design file, so Check Design, Show Schematic and Run Synthesis failed. SIMILERA now also looks at the
  text: a file that holds only modules without ports, with an `initial` block that runs the test, is a simulation file.
- **Fixed: Simulate Mapped Netlist did not work for a design without a clock** (gates, adders, decoders; SIM-003). The outputs are now compared just before each change of the inputs. It also no longer needs `sim_top` in the project file.
- **Fixed: Simulate Mapped Netlist failed although nothing differed** when the testbench did not print a line with `TB RESULT`; and it stopped with "Unknown module type" when the testbench uses two design modules (for example two versions of one
  adder). Only the project's top module is now replaced by its netlist, the other modules run as they are written.
- **Fixed: Implementation stopped with "port d[0] has no IOSTANDARD property"** when the pin file sets a property for several ports in one line, as `[get_ports {d[*]}]` or `[get_ports d]`. Several lab designs could not be built.
- **Clear messages** when the design has a latch or a logic loop, which the open place-and-route tool cannot build (NPR-010, NPR-011); before, only the tool's own line was shown.

## 1.0.4 (branch feature/release-1.0.4, 2026-12-29): bug fixes only, no new or moved controls

- **Versioning:** every crate is `1.0.4`. This is the first installer built from the main line (author 2026-12-29); 1.0.1 to 1.0.3 came from a release line with the same fixes.
- **Fixed: a maximized Board Simulation fell back to all panes** when a command of the ribbon's Board Sim tab was used (choice of the simulator, Live, Simulate, Stop, ...). It was fixed in SIMILERA Web on 2026-12-29 and now reaches the desktop.
- **Fixed: undo could put the text of another project into the open file.** After opening a second project, Ctrl+Z in the editor brought back the text of the project before it. Undo now stays with its file.
- **Fixed: wrong advice when no FPGA answers** (HW-006, LDR-005). It sent people to the programming-mode jumper, which does not matter for loading over USB on the Nexys A7. It now names the power switch, the power light and the power-source jumper
  (JP3 on the Nexys A7).
- **SIMILERA Web:** a trial page keeps its projects apart from the published page, so that trying a new version cannot change them. The published page keeps its projects.
- **New help topic:** Help > Live board runs and their speed (added on 2026-12-29 with the web update).
- **Checked on 2026-12-29:** full test suite 1262 passed, 0 failed, 4 ignored; update over 1.0.3, clean install and uninstall in Windows Sandbox; on a Nexys A7-100T with FTDI's normal driver, Detect Board and Program Device from the window (four-LED design, 5.6 s).

## SIMILERA Web, update of 2026-12-29: a fast live engine (the version number stays 1.0.3; not yet in a desktop release)

- **New, SIMILERA Web only: the simulator SimileraWeb** beside Icarus in Board Simulation and in the ribbon's Board Sim tab (Verilator is shown there greyed out). With it, a live board run uses a much faster simulator (Celox, modified) when the design is of a kind that was compared with Icarus Verilog; every other design runs in Icarus as before, and the reason is shown beside Stop. Results and limits: `docs/research/83-web-fast-engine-trial.md`.
- **New help topic, both editions:** Help > Live board runs and their speed. User guide: `docs/user/live-board-fast-engine.md`.
- **SIMILERA Web starts better:** the loading screen has a progress bar and the megabytes loaded; the program's file is smaller (16.9 to 10.7 MB before compression); the simulators are loaded in the background as soon as the window has appeared, not at the first run.
- **Fixed:** with Board Simulation maximized, a command of the ribbon's Board Sim tab (the choice of the simulator, Live, Simulate, Stop, ...) restored all panes. The board now stays maximized (desktop and web).
- The engine file is not in the repository. Its licences and the source of its four MPL-2.0 packages are delivered beside it (`similera/tools/gen-fast-licenses.mjs`).

## 1.0.3 on the main line and SIMILERA Web 1.0.3 (branch feature/port-1.0.3, 2026-12-27)

- **Versioning:** every crate is `1.0.3` (author 2026-12-27), so SIMILERA Lab and SIMILERA Web show one number. The published installer SIMILERA Lab 1.0.3 is built from the release line (tag `v1.0.3`), which has the same fixes; no installer is built from this line.
- **Web build:** the build PC's folders are mapped to neutral names, as in the desktop release builds.
- **Fixed: New Project refused Four LEDs with PRJ-005** ("`my_design1.xdc` already exists in the sources") when the project type was switched to an example in the wizard: the board clock chosen automatically for the first template stayed selected. An example now starts with its own constraint file. The same leftover choice gave MINI-CPU a clock-only constraint file in place of its pin assignments.
- About window: how to cite SIMILERA, with its DOI (10.5281/zenodo.25610456).
- **Fixed: windows opened from the taskbar stayed hidden behind SIMILERA.** "Keep window on top" (the pin in the title bar) was saved, so one click on it kept SIMILERA above every other program at every later start. It now lasts until SIMILERA closes, and is paused while the window is maximized or full screen. In 1.0.0: click the pin so that it reads "Keep window on top: off".
- **Brought over from the release line (1.0.2 and 1.0.3; the desktop app and SIMILERA Web unless noted):**
  - **Fixed: the window started larger than the screen** at 150 % scaling on a 1920 x 1080 screen; it is now made to fit the screen it opens on. When Windows opens SIMILERA behind the active window, SIMILERA raises itself once, without taking the keyboard (desktop only).
  - **Fixed: the Four LEDs card was blocked** ("already holds a project") by the `led4` that the first start put into the projects folder. The first start's example now has a folder of its own (`start`; in SIMILERA Web in the browser's storage), and is listed under the recent projects only once it was used. When an example's folder is taken, another folder is proposed; the name stays, because Lab 1 uses it.
  - **Fixed: the parameter box (W) of Board Simulation lost the keyboard** after the first digit once a run existed (20 became 2). The value is now also kept with the project (`build/board-params.txt`).
  - **Fixed: copy and paste with other programs** (desktop: Ctrl+V gave the text last copied inside SIMILERA, or nothing; Ctrl+C did not reach other programs). The editor also has a right-click menu (Cut, Copy, Paste, Select All). In SIMILERA Web, Ctrl+C and Ctrl+V already used the browser's clipboard; the menu's Paste asks the browser for the text, which may need the user's permission, and says to use Ctrl+V when the browser refuses. A copy in the schematic editor no longer shows a false "Copied in the schematic only" warning there.
  - **Fixed: Pin Assignment.** A filter with one match (`J15`) hid it below the edge of the list. An open table now follows the ports of the design as they are edited.
  - **Fixed: Run Simulation showed a green tick for a failing testbench** and for one without checks. A failure now has a red cross, and a run without checks no mark.
  - **Four LEDs example:** its testbench stops between two checks, so the error count of Messages is the count of its result line.
  - **Lab 1 (version 1.1 of the lab file, the file of 1.0.3):** Show me of step A4 points to the Simulation tab; step B2 no longer gives away the answer to its question. Ticks earned with the earlier file stay. Submission codes differ from those of 1.0.0 to 1.0.2, because the file's SHA-256 is a new one.
  - **Wording:** the board card says "Tested board"; the timing report of a design without a clock says so.

## SIMILERA Web 1.0.0 (branch feature/web, published 2026-12-24)

- The browser edition, at https://sajidlab.org/similera/web/: the program's code compiled to WebAssembly, for editing, simulation and batch board simulation. Building a design and loading a board need SIMILERA Lab.
- **Checked:** desktop tests 1243 passed, 0 failed; 9 browser scenarios passed in headless Edge. Not tested: Firefox, Safari, phones.

## 1.0.0 (branch feature/release-1.0.0, 2026-12-23): first full release (author's decision 2026-12-23, after the lab-PC trial of 1.0.0-beta.2)

- **Versioning:** every crate is `1.0.0`; the lab edition is `1.0.0+lab`. The program's code is that of 1.0.0-beta.2, and the bundled tools, device data and samples are the files of the 1.0.0-beta.2 installer.
- **Lab-PC trial of 1.0.0-beta.2 (2026-12-23, one Windows 11 PC, Nexys A7-100T):** install, 5205 installed files identical to the release, environment check, `led4` and MINI-CPU built to bitstreams, MINI-CPU simulated, board simulation with Icarus and with Verilator, the board detected and `led4` loaded, and the window checks (open, simulate, build, program) all worked. That PC already had a SIMILERA install folder and FTDI's driver; a PC that never had them has not been tried.
- **Checked:** `cargo test --workspace --release`: 1204 of 1205 passed. The one failure, a live board simulation test of the microphone in Verilator, is a time limit in the test: the change is applied correctly but later than the test allows (seen on the build PC). The Lab installer was installed, its files compared, started and uninstalled.
- **Board test of 1.0.0 (2026-12-23, author's PC, Windows 11, Nexys A7-100T):** the published installer was installed (SHA-256 checked); in the window the Logo breaker sample was built to a bitstream (18.7 minutes: synthesis 77 s, place and route 17.3 minutes, bitstream 6 s) and loaded onto the board twice by the D2XX loader (about 5 s each, DONE set); the game ran as expected.
- **Known:** the Logo breaker sample is paused while SW0 is on (the ball stays on the paddle and the buttons do nothing); switch SW0 off to play. A larger message on the screen is planned for the next release.

## 1.0.0-beta.2 (branch feature/beta2-fixes, 2026-12-19): fixes from the dual run of the book's HDL in Icarus 14.0 and SIMILERA (2026-12-18), and no Windows error box (author's decisions 2026-12-19). **The lab-PC trial (DEC-117 gate) has not been run.**

- **Versioning:** every crate is `1.0.0-beta.2`; the lab edition is `1.0.0-beta.2+lab`. Plan and decisions: `docs/release/beta2-plan.md`.
- **Simulation command (S1):** SIMILERA's helper modules (`similera_dump`, `similera_memdump`) are named with `-s` before the first file; before, a design with a memory and a testbench without `$dumpvars` failed with `-s: No such file or directory` (21 of the book's tests).
- **Memory tab dump (S2):** memories follow the parameter overrides of their instances (`#(.NREG(8))`, positional, nested); before, the dump named words that do not exist and vvp stopped with `$dumpvars cannot dump a vpiConstant` (6 tests). A memory under an override that cannot be evaluated is left out of the dump.
- **Waveform cap (S3):** Run Simulation's default dump-file cap is 1 GiB (was 200 MiB; key `sim_vcd_cap_mb`); the netlist and board simulations keep 200 MiB.
- **Compile order (S4):** files that declare a SystemVerilog `package` are compiled first, ordered by their imports.
- **`similera-cli --version`** (also `version`, `-V`).
- **Show all compile warnings (-Wall):** Project Settings > Simulation, project key `sim_wall=1`, off by default; SIMILERA's helper modules carry a `timescale only when the project does, so they add no warning; the CLI prints the compiler's warnings when it is on.
- **Recent projects** are folded by default on the Welcome page and in Open Project ("Recent projects (n)").
- **No Windows error box (B2-08..B2-10):** SIMILERA's programs set Windows' error mode at start (inherited by the tools), so a tool that cannot load a DLL or crashes shows no system dialog; the exit code is reported as **FLW-003** in Messages with what to do; Check Environment counts such a tool as a problem; a crash of SIMILERA's window, or a window that cannot be opened, is recorded and shown at the next start (**APP-001**). The developer bundle path is no longer built in. Release programs are built by `similera/tools/build-release.ps1`, which maps the build PC's folders to neutral names and checks that no shipped program names them.
- **Checked:** `cargo test --workspace --release`: 1205 passed, 0 failed. The book's 186 HDL tests (harness of RUN-2026-12-18): 186 of 186 give the same `TB RESULT` and exit code as Icarus 14.0 (beta.1: 163), `docs/research/measurements/book-hdl/beta2-rerun186-2026-12-19.csv`.
## 1.0.0-beta.1 (branch feature/v2-ui, 2026-12-16): first public pre-release of the Lab edition (author's decision 2026-12-16). **The lab-PC trial (DEC-117 gate) has not been run; the 2026-12-16 changes are checked with tests and the command line, not in the window.**

- **Versioning:** every crate is `1.0.0-beta.1`; the lab edition is `1.0.0-beta.1+lab`. It also contains everything of 1.0.0-alpha.1 (2026-12-14, lab installer built, never published), listed below it.
- **TA session key for the submission code (author's decision 2026-12-16, option 1; tested with unit tests, not yet tried in a window or a new bundle):** `similera-cli lab key new [--label <text>]` (Full edition) prints a random 80-bit key and its key id; the TA types it once per PC per session into **Session key (TA)** in the Lab panel (masked, memory only, **Clear key**; kept across projects and Finish and clear until SIMILERA closes); the code is then HMAC-SHA-256 with the key (version line `similera-submission-3`, same format and check character), else the old code labelled "unkeyed". SUBMISSION.txt gets `key_id:` (never the key). `lab verify --keys <file>` and Check Submissions (keys file or pasted key, memory only) accept a keyed code and name the key, accept an unkeyed code with the flag `unkeyed`, keep `edition_mismatch`/`full_edition`, and flag `key_not_loaded(<id>)`; the results CSV has a last column `key`. `lab code`/`lab submit --key <key>`. LAB-020 refuses keys shorter than 10 characters. HMAC written on the crate's own SHA-256 (RFC 4231 vectors in the tests); key generation uses BCryptGenRandom (no new dependency). User guide `docs/user/lab-session-key.md`. Option 3 (TA-side sealing) is planned for a later version.
- **Small updates (docs/small-updates.md, 2026-12-16):** the Lab edition's window, taskbar, exe and setup program show the SIMILERA icon with a yellow "Lab" (S-01; `gui/assets/make-lab-icon.py`); the Lab edition installs to `%LOCALAPPDATA%\Programs\similera-lab` (S-02; an existing install keeps its folder).
- **Waveform figures for documents (branch feature/wave-figure, 2026-12-16; not yet in a bundle):** `similera-cli wave-figure <file.vcd> -o out.svg|out.tex` and, in the waveform views, Export image > **Export figure...** (also in the Lab edition) draw an SVG, a standalone TikZ document or a TikZ picture for `\input` from the exact VCD changes (core `wavefig.rs`, not the view's grid): rows in order with a radix per bus, bit rows, time window, clock-edge ticks, cursors and markers, a time axis with a fitting unit; X hatched, Z at mid level, partly unknown buses by the display rules; a value shorter than the minimum drawable width is drawn at that width and marked, two or more become a "busy" band (never dropped). Look from a JSON style file (unknown keys refused; neutral built-in style; `--default-style` prints it). Same VCD and options give the same bytes. User guide `docs/user/waveform-figure-export.md` with an example style; tests `core/tests/wave_figure.rs` (golden SVG/TikZ files, byte for byte) and a GUI unit test. No PDF output in this version; no new dependency. `similera-cli help [wave-figure]` prints the usage.
- **Fixes from the faculty-solution error log (SIMILERA-error-log.md, 2026-12-16; checked with tests and the command line, not yet in the window or a new bundle):**
  - Build: a clock without create_clock (made by logic, such as a button pulse) that misses the default 100 MHz no longer stops Generate Bitstream: TIM-009 warning and the bitstream is written; nextpnr runs with `--timing-allow-fail` (S29). A constrained clock that fails stops Implementation with TIM-010 unless Settings > Project > "Write the bitstream even when a constrained clock fails timing" (`timing_allow_fail=1`) is on. Timing figures use nextpnr's own PASS/FAIL and target per clock.
  - Synthesis turns tri-state buses into logic before Yosys's design check, so correct tri-state buses give no "multiple conflicting drivers" warnings (S31); YOS-009 explains "already driven by" in student words (S2); YOS-008 lists Yosys `file:line: Warning:` lines with a link (S30); Digilent's `create_clock -add -name … -waveform {0 5}` line is accepted without warnings (S15); a regression test checks that every synthesis script uses `abc -luts`, never ABC9 (S1). The status-bar counts show the latest run only (S27).
  - Pin Assignment reads non-ANSI (Verilog-2001) port headers, including parameterised ones; PIN-002..006 reach Messages; New Testbench accepts non-ANSI modules (S7). Assign by name maps `seg[6:0]` to CA..CG (seg[0] = segment a), matches `btn_c`/`anode`/`ld` names and lists the ports it could not match (S10).
  - Run Simulation finds a testbench written in a design file by its content (S24); an empty project can be created (S21); ICV-022 names a SystemVerilog keyword used as an identifier, e.g. `sequence` (S14); ICV-023 Info: always @(*) outputs may be x from 0 ns when inputs get their value in a declaration (S6); a testbench with `$dumpvars` but no `$dumpfile` is handled, and a commented-out `$dumpvars` no longer turns off the program's dump (S5).
  - Window: New Project is modal and a failed Create says why (S22, S23); Add Sources asks for a name and type (S23); Open Project opens a Recent entry on a click and uses the typed path, forward slashes allowed (S9, S28); the BOARD PIN filter takes typing (S8); files changed on disk are reloaded, or "Reload from disk / Keep mine" is offered (S11); waveform zoom to one grid interval, Zoom to selection, typed Start/End (S19, S26); dialogs stay inside the work area (S13/B1); source file dialogs open over the main window (S20); New Project defaults to an RTL project, with constraints None when the top has no clock, and a combinational module skeleton template (S25).
  - Device pack `artix7` revision 2 (the synthesis scripts and `--timing-allow-fail` changed); the Nexys A7 board packs accept revisions 1..2. NPR-001 reports nextpnr's routed clock frequencies, not the estimate after placement. Yosys's "only limited support for tri-state logic" note is one Info row per build (YOS-008 tristate-note). LDR-010 names FTDI's D2XX download page, https://ftdichip.com/drivers/d2xx-drivers/ (not verified: ftdichip.com refuses automated fetches; check it in a browser).

## 1.0.0-alpha.1 (branch feature/v2-ui, 2026-12-14): first lab installer. **Not released: the lab-PC demo decides the gate (DEC-117).**

- **Versioning (DEC-118, DEC-119):** Semantic Versioning; every crate is `1.0.0-alpha.1`. The lab edition is `1.0.0-alpha.1+lab`. The title bar shows the version beside the logo ("1.0.0-alpha.1 Lab" in the lab edition); About names the edition.
- **Lab edition (DEC-120, Cargo feature `lab`):** no `similera-cli.exe` in the bundle; the window's test hooks (`SIMILERA_INJECT`, `SIMILERA_STATE`, `SIMILERA_DEMO`, `SIMILERA_VCD`, `SIMILERA_CMP_VCD`, `SIMILERA_EXPORT_DIR`, `SIMILERA_DUMP_DIR`, `SIMILERA_LABPC_IDS`) do nothing in it. `SUBMISSION.txt` has an `edition:` line and the lab edition's submission code differs from the full edition's (the full edition's code is the code of before). A lab file may say `"edition": "lab"`: `lab verify` / Check Submissions then flag `full_edition`, and a recorded code of the other edition shows as `edition_mismatch(recorded_...)`. `similera-cli lab code` prints both codes. This raises the effort of driving SIMILERA from a script; it does not stop a design written by an AI (report 75 section 7).
- **Installers (DEC-121, DEC-125):** `make-bundle.ps1 -Edition Full|Lab [-CliExe <full similera-cli.exe>] -Installer` makes a per-user setup program with Inno Setup 6.7.3 (`similera/tools/similera.iss`; no administrator rights, Start-menu shortcut, uninstaller; the two editions install side by side), unsigned, with its SHA-256.
- **D2XX loader merged (DEC-123):** `feature/p2-d2xx-loader` merged into `feature/v2-ui`; Settings > Tools and paths > Loader backend (Auto, FTDI driver D2XX, openFPGALoader); Help > USB driver for the board. No FTDI file is shipped (DEC-124: the licence does not allow it without FTDI's written agreement).
- **D2XX loader checked on the board (2026-12-14, author's Nexys A7-100T on this PC, `similera/tests/hw/results/`):** detect Ready 3 of 3 (raw IDCODE 0x13631093, revision 1); led4 loaded 3 of 3 and MINI-CPU once from the command line; in the window, Auto and FTDI driver (D2XX) loaded 7 of 7 (5.3 s each), openFPGALoader reported the wrong driver as expected. The note "not yet verified on hardware" is removed. Fixed from that run: a board held by another program is LDR-003 (was "no board"); a JTAG interface on WinUSB is named as such; the card shows the LDR id; the command line names the D2XX loader. Not run: the UART check, unplug during a load, a fresh PC (plan step 8).

## Unreleased (branch feature/licence-notices, 2026-12-05)

- **Licence:** the project licence is **Apache-2.0** only (author's choice, 2026-12-05); LICENSE and NOTICE added; license = "Apache-2.0" in the crate manifests (this replaces the earlier direction "MIT OR Apache-2.0"; third-party components keep their own licences).
- **Notices:** NOTICES.md and SOURCE-OFFER.md finalised for author review (source archives of the GPL and LGPL components are shipped in the bundle's SOURCES\ folder); licence texts for Eigen, RapidJSON, Boost and Apache-2.0 added under licenses\.

## 0.1.0-rc.2 (2026-12-04): release 1 candidate 2, Nexys A7-100T. **Not released: the audit, the flow regression and the lab-PC trial are still to be run (DEC-35).**

### Added since rc.1 (the Should-tier items, all on `feature/p1-core`; "built" means built and tested, not that every real-input row was run: see the notes files named below)
- **Split view (GS-15):** tab context menu (Split right / Split down / Move to other pane / Close), Window > Split view, toolbar button, Ctrl+\; two views of one file share text and undo; a source beside the waveform or the schematic; layout saved. On by default; a split in a narrow window is refused with a toast (`similera/gui/GS15-NOTES.md`).
- **Editor font and size (GS-16):** Settings > Editor: installed fixed-pitch fonts or a custom .ttf/.otf, live preview, reset, fallback with `FNT-001`/`FNT-002`. The old Consolas lookup used the wrong file name (`consola.ttf`) and never loaded it (`GS16-NOTES.md`).
- **Clock-period field (GS-7)** and **run history with log diff (GS-11)**: `CLK-001..003`, `RUN-001..003`, `similera-cli runs list|diff|keep|rm` (`GS11-GS7-NOTES.md`).
- **Waveform:** the post-synthesis functional-simulation overlay (GS-14: Simulate Mapped Netlist, RTL against netlist, first mismatch, the note "Estimates, not vendor timing."), groups, dividers, signal colours and reversed bit order (GS-9), A/B cursor show/hide (shortcut **K**), I/O bank table in Reports (GS-8). Fixed: two bus right-click items (Expand bus, Reverse bit order) did nothing, and the Style popover did not close on a click outside (`GS14B-GS9-NOTES.md`).
- **Schematic (GS-6):** Show Schematic (Flow menu, Flow Navigator, ribbon): modules, clusters and lines levels, focus mode, kept hierarchy, port grouping, net-label stubs, saved box positions, minimap, keyboard navigation, cluster names from the source, cross-probing with the waveform (`docs/research/measurements/gui-specs/gs6v/GS6V-FINAL.md`); `similera-cli schem`.
- **Device and board packs (GS-13):** `similera-cli validate-pack`, `packs list`, `new-board`; Settings > Device packs; File > New Board Pack; the flow reads the pack through the disk resolver; `docs/packs/BUILDING.md` (`GS13-NOTES.md`).
- **Additional device data (GS-17):** Settings > Device data: import of a folder or a .zip with a shipped hash index and a trust log (no download code); `similera-cli data list|import|remove|verify|build`; `DAT-001..013` (`GS17-NOTES.md`, `packs/BUILDING-DATA.md`).
- **Integration (this candidate):** the flow holds the data build lock for a whole run (`BuildGuard`, `DAT-011`) and stops Implementation and Bitstream with `DAT-005` on the chip database path it resolved; `similera/core/tests/flow_gate.rs`. Settings has nine categories ("Device packs" and "Device data").

### Fixed (after the first rc.2 build)
- **OQ-45:** `similera-cli validate-pack packs\artix7` exits 0 on the default bundle. The device pack schema gets `"optional": true` per chip database entry; the xc7a50t entry is optional, the xc7a100t one stays required. An absent optional database is listed as `optional, not installed` (no `PCK-005`), a present one is still verified (`PCK-002` on a mismatch), `packs list` and Settings > Device packs mark the part `(optional, not installed)`, and the DAT-005 gate names the missing file for a 50T project. The unit test `chipdb_verified_against_bundle_when_present` now passes on the default and on the full bundle.

### Measured for this candidate (2026-12-04, this PC; details in `similera/gui/INTEGRATION-NOTES.md`)
- `cargo test --workspace --release` with the bundle set: 27 suites, 568 passed, 0 failed; the tool-backed tests ran (they print `skipped` otherwise); the one skip is a symlink check in a GS-17 unit test that needs the privilege to create links.
- Bundle (`similera/tools/make-bundle.ps1`): see INTEGRATION-NOTES.md for the sizes; clean-environment run from the unpacked zip: 6 of 6 checks, MINI-CPU simulation PASS (32 checks), bitstream 3,825,892 bytes.

### Known issues and unverified items (in addition to those of rc.1 below)
- (Fixed after the first rc.2 build, see "Fixed" above: `validate-pack packs\artix7` exited 5 on the default bundle because the pack listed the 50T chip database that DEC-49 left out; the schema now has `optional`.) A bundle built before this fix carries the old `packs\artix7\pack.json` without the flag until it is rebuilt with `make-bundle.ps1`.
- Several real-input rows of the Should features are unverified (see each notes file): sync scrolling, Split down / Move to other pane by mouse, Shift+Tab in the schematic, the minimap/drag/cross-probe rows of the schematic script, the Style slider edit, the verified-pack dialog of GS-17, zips written by 7-Zip or Explorer.
- The Nexys A7 on this PC currently answers `NoFpgaOnChain` (power switch or JTAG jumper to check): no board load was made for this candidate.
- Remaining items of rc.1 (lab-PC trial, licence drafts, GPL-3.0/CC0 texts, settings folder name) are unchanged.

## 0.1.0-rc.1 (2026-12-04): release 1 candidate 1, Nexys A7-100T. **Not released: the audit, the flow regression and the lab-PC trial are still to be run (DEC-35).**

### What is in it
- **Flow** (Vivado-convention step names): Run Simulation, Waveform Simulation, Check Design (Lint), Run Synthesis, Run Implementation, Generate Bitstream, Program Device; open-source back end (Yosys with `read_slang`, nextpnr-himbaechel Xilinx, fpga-as, openFPGALoader, Icarus Verilog), natively on Windows, no Vivado install. SystemVerilog supported.
- **Hardware:** programming to the Nexys A7-100T's SRAM (no flash: version 2), IDCODE part guard, board states NoBoard / WrongDriver / CannotOpen / **NoFpgaOnChain (HW-006)** / Ready. Loads of `led4` and MINI-CPU were confirmed by the author by eye on 2026-12-03.
- **Editor, waveform editor** (Quartus-style vector waveforms with buses, radix, X and Z, grid, snap, image export, wave style options), **Reports** (utilisation, Fmax, critical paths, Markdown/CSV), **pin assignment** (Nexys A7), **New Project wizard**, **language templates**, **Messages** (four severities, IDs, filters, suppression, lint chip, explanations), **Consoles** (Build Log, Tools, Runs), **Check Environment** (`similera-cli doctor`), verbosity levels and "Explain this step", post-synthesis functional simulation (`similera-cli simulate-netlist`), 11 themes, collapsible docks, custom title bar, animated logo.
- **Command line:** `similera-cli` (`build`, `simulate`, `lint`, `detect`, `program`, `doctor`, `report`, `pins`, `explain`, `new`, `simulate-netlist`, `paths`).

### Changed in this candidate (release pre-work)
- Version 0.1.0-rc.1 (was 0.0.0); the window title and About box show it and no longer say "GUI prototype".
- **Esc closes the eight floating windows** (About, Open Project, Settings, Grid, Wave style, Export image, Clock generator, Set value): egui 0.38 gives `Window::new(title)` a unique id, so the title-based check never matched; the windows now have fixed ids (two headless tests).
- Board state `NoFpgaOnChain` (HW-006) with an explanation (power switch, JTAG programming-mode jumper, USB cable).
- `NOTICES.md`, `SOURCE-OFFER.md` (both DRAFT), `THIRD_PARTY.md` with the full generated crate table (135 crates), `licenses/egui-fonts`.
- `similera/tools/make-bundle.ps1` builds the whole bundle from its parts in one script: GTKWave and the GTK DLL set are no longer in it; the X-Ray database is trimmed to the xc7a100t default set; the Nexys A7-50T chip database is not in the default bundle (optional).
- `similera/tools/gui-audit.ps1`: single-command mode, nonzero exit code on a broken item, golden-image mode, `README-gui-audit.md`. `tools/clean-run.ps1` uses MINI-CPU.

### Known issues and unverified items
- **Not run:** the scripted GUI audit and the flow regression through the GUI (planned just before the release build), the lab-PC trial (16 GB RAM limit, other Windows user, SmartScreen/antivirus, other graphics hardware), a non-ASCII path inside the tool bundle itself.
- **Held keys:** Ctrl/Shift/Alt combinations were tested through an injection hook, not with real held keys; the right-click menus and Ctrl+F in the Build Log likewise.
- **Themes:** the waveform, logo and wizard were looked at in a few of the 11 themes only; the light theme in several places was calculated for contrast, not looked at.
- **Board:** the scripted WinUSB rebind is a dry-run draft (Zadig is still a manual step); the real wrong-driver text is not captured; no 50T or Basys 3 board exists to test; the MINI-CPU load through the GUI's Program Device button was not confirmed by eye (the command-line load was).
- **Bitstreams are not bit-for-bit reproducible** (SHA-256 differs between two builds of the same project); only size and return code are comparable.
- **Licences:** NOTICES.md and SOURCE-OFFER.md are drafts; open items listed in NOTICES.md section 5 (GPL-3.0 and CC0 texts, MPL-2.0/Eigen, MinGW runtime notices, upstream revisions of the nextpnr and fpga-as sources, the OSS CAD Suite's terms as a distribution).
- **Settings folder name:** the settings are still kept in `%APPDATA%\similera\gui-polish` (kept so that existing settings survive the rename; to be changed with a migration).
- **Window state:** the layout file `layout2.json` is new since the docks were made collapsible: a layout from an older prototype build starts with the default layout.
- **Should-tier items not built:** split view (GS-15), editor font chooser (GS-16), clock-period field (GS-7), run diff (GS-11), the rest of waveform extras (GS-9), device-pack discovery (GS-13), additional device data (GS-17), schematic viewer (GS-6v; the prototype GS-6p is on a separate branch). Release 2 (Tang Nano 9K) starts only after release 1 ships.
