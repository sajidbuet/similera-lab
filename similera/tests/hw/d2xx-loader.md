# Hardware test plan: D2XX loader (branch feature/p2-d2xx-loader)

Copyright (c) 2026 Sajid Muhaimin Choudhury. Status: **written 2026-12-06, nothing in this file has been run on a board.** The loader
(`similera-loader`, `similera-cli load`) has been proven only against a model of the chip (`similera/loader/src/sim.rs`) and with no board plugged in.

Rule of this plan (DEC-103): **no step changes a USB driver.** Interface 0 and interface 1 of the Nexys A7's FT2232H stay on FTDI's driver
(service `FTDIBUS` for both D2XX and the COM port). If a step seems to need Zadig or WinUSB, stop and tell the author.

Results go into `results/` next to this file as plain text, one file per step, named `d2xx-<step>-<PC>-<yyyymmdd>.txt` (PC = `lab` or `home`;
no user name). Every result states: command, full output, exit code, date and time, PC, `similera-cli` build (git head from `similera-cli --version` if present, else the commit).

Build under test: `cargo build --release -p similera-core` in the worktree `C:\Research\similera-d2xx` (or the bundle that contains this branch's
`similera-cli.exe`). `$cli` below is the path to that `similera-cli.exe`.

## Step 0: record the driver state before anything else (read-only)

```powershell
Get-PnpDevice -PresentOnly | Where-Object InstanceId -like 'USB\VID_0403&PID_6010*' |
  ForEach-Object { $_.InstanceId; (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_Service,DEVPKEY_Device_DriverInfPath -ErrorAction SilentlyContinue | Select-Object KeyName,Data | Out-String) }
Get-CimInstance Win32_SerialPort | Where-Object PNPDeviceID -like '*VID_0403*' | Select-Object DeviceID,Name
Test-Path C:\Windows\System32\ftd2xx.dll; (Get-Item C:\Windows\System32\ftd2xx.dll -ErrorAction SilentlyContinue).VersionInfo.FileVersion
```

Expected (inferred, not seen on a board here): two entries (`...&MI_00` and `...&MI_01`) or the `USB\VID_0403&PID_6010\<serial>` composite parent with services `FTDIBUS`
for the two channels, one serial port (COM number varies; COM6 on the author's PC), `ftd2xx.dll` present. **If an `MI_00` entry shows service `WinUSB`:
stop** (a driver was changed by an earlier test); record it and ask the author before continuing.

## Step 1: no board plugged in (measured on the author's PC 2026-12-06 with no board; repeat on the lab PC)

```powershell
& $cli load --detect --backend d2xx; "exit=$LASTEXITCODE"
```

Expected: `NoBoard`, a line `OFL-001: No board found...`, exit 4. Measured on the author's PC 2026-12-06 (board unplugged): exactly that, with `ftd2xx.dll` 3.2.21.1 loaded from System32.
Also run with `ftd2xx.dll` hidden is **not** part of this plan (it needs a change to System32); `LDR-010` is covered by a unit test only.

## Step 2: board plugged in, power switch on, JTAG jumper set: detect

```powershell
& $cli load --detect --backend d2xx --project <led4 project dir>; "exit=$LASTEXITCODE"
```

Expected: `Ready xc7a100t (idcode 0x3631093, family artix a7 100t, cable digilent)`, exit 0, `commands.jsonl` of the new run folder with tool `d2xx`. The detect text
includes `(raw IDCODE read 0x?3631093, revision ?)`: **record the revision digit**: it is the first time the raw value is seen (UG470 only says revision "1 or later" for this part).
Repeat three times; the three raw values must be equal. Fail: `LDR-004` (sync), `LDR-003` (open), `LDR-002` (listed no channel A: record the list in the output).

If channel A is not found although the board is plugged in, record the line `no Digilent FT2232 channel A among the N listed FTDI device(s): ...`: it shows what serial/description the driver reports,
and `pick_channel_a` (suffix `A`) is **inferred** and may need to change.

## Step 3: IDCODE and chain checks

3a. Power switch off, board still on USB: `load --detect --backend d2xx` → state `NoFpgaOnChain` (LDR-005), exit 4 (the USB chip stays powered from USB; whether the JTAG buffer answers is not known).
3b. Power on, JTAG jumper set to a non-JTAG mode (author's choice, board-specific): expected `NoFpgaOnChain` or a valid IDCODE; record which.
3c. Power on, jumper JTAG: detect again → Ready (the failed cases must not leave the chip in a state that blocks the next detect).

## Step 4: load led4 three times (SRAM only)

```powershell
& $cli load --bit <led4 project>\build\led4.bit --project <led4 project dir>; "exit=$LASTEXITCODE"   # run 3 times in a row
```

Expected each time: guard line `board is xc7a100t, matches the project`, `loaded ... to SRAM (loader rc 0, done flag 1)`, exit 0; the author confirms the four LEDs count as before.
Record: wall time of each load (`Done (... s ...)` line), TCK (6.00 MHz), run folder. Estimate to compare with (inferred, not measured): 3,825,892 bytes x 8 / 6 MHz = 5.1 s plus overhead.
Then the large design: MINI-CPU `.bit` (3,825,892 bytes as well): load once, author checks the behaviour of the design (UART text / LEDs as in the K1 notes).
Fail signs: exit 1 with `LDR-006` (`IR capture` value in the message: record it), `LDR-009`.
After the loads: Step 0 again; the driver state must be identical to the state before.

## Step 5: the UART channel is untouched

During and after step 4: `Get-CimInstance Win32_SerialPort` still lists the board's COM port; open it with a terminal at the design's baud rate after the load; the design's UART text arrives.
The loader opens channel A only (`pick_channel_a`); channel B must never be listed as opened (`[open]` appears in the summary only for a port held open).

## Step 6: two programs at once and unplug cases

6a. Start a load of the MINI-CPU bitstream; in a second window run `load --detect --backend d2xx` while it runs: expected `LDR-003` (channel open) for the second, the first completes.
6b. Unplug the USB cable in the middle of a load (author's decision to do this: the FPGA keeps a partial design until reloaded; no flash is written): expected exit 1 with `LDR-009` (or `LDR-006`); replug, wait for Windows, `load --detect` → Ready; load again → exit 0.
6c. Cancel from the GUI hardware window (once the GUI uses the backend; not part of this branch): expected `LDR-008`.
6d. Drain before close and the 0xFB mask (added 2026-12-06, report 59 section 5; neither run on a board): after 6b's replug and after any `LDR-008`/`LDR-009`, the next
`load --detect --backend d2xx` must be Ready at the first try (no `LDR-004` sync failure from bytes left in the queue). A close after a normal load must not add more than
about 0.5 s (`DRAIN_WAIT`). If `LDR-004` appears at the first open after a cancel, record it: the drain did not echo `FA AB`.

## Step 7: comparison with openFPGALoader (baseline of DEC-103)

With the FTDI driver still bound: `& $cli load --detect --backend ofl --bundle <bundle>` → expected `WrongDriver` or `CannotOpen` (`usb_open() failed -4`, measured 2026-12-02 with FTDI's driver bound).
Same board, same PC, same minute: `--backend d2xx` → Ready. This pair is the evidence that the new backend removes the need for the driver step.

## Step 8: fresh PC (the question DEC-103 depends on)

On a Windows 11 PC that never had the board plugged in and has no FTDI software installed (lab PC or a student's): before plugging in, `Test-Path C:\Windows\System32\ftd2xx.dll`; plug the board in (with and without internet; record which),
wait until Windows finishes ("Device setup complete"), then `Test-Path` again and Step 0. **Expected: unknown.** On the author's PC the DLL (3.2.21.1, FTDIChip CDM Drivers, signed by Microsoft's hardware publisher) was created 2026-12-02 04:29, the day the board was first used here; whether Windows put it there by itself was not recorded.
If the DLL does not appear: record it; the answer decides whether SIMILERA must ship FTDI's CDM installer or ask FTDI for redistribution rights (see `docs/research/54-d2xx-loader.md` section 2).

## Not covered (stated so nobody assumes it was tested)

Flash programming (version 2), boards other than the Nexys A7-100T, JTAG chains with more than one device, TCK above 6 MHz, 32-bit Windows, ARM64 Windows, a hub between PC and board, the 50T guard.

## Driver help topic (added 2026-12-06, DEC-105): what is tested and what is not

- **Unit-tested, run here:** the topic text (`core/src/drivers.rs`) contains the approved parts and the three links; the LDR-010 explanation names the same two links as the topic; the topic names the real setting (Settings > Tools and paths > Loader backend).
- **Not tested:** the Device Manager way back to FTDI's driver (uninstall the device, tick "delete the driver software for this device", scan for hardware changes). The tested way back is the author's K1 script (`docs/research/measurements/k1/undo-winusb-interface0.ps1`, output in `undo-output.txt`); the Device Manager route is the author's adaptation for students and has **not** been run.
- **Not verified:** the FTDI and Digilent links (automated fetches got HTTP 403). The author must open both in a browser. Zadig's page was read on 2026-12-06.
- **GUI check by eye (lab PC, one minute):** Help menu shows "USB driver for the board"; the window opens, scrolls, closes with Esc and the three links open in the browser.

## Loader backend setting (added 2026-12-06): Auto, FTDI driver (D2XX), openFPGALoader

Setting: Settings > Tools and paths > Loader backend (gui.cfg key `loader_backend`: `auto` default, `ftdi`, `ofl`; unknown value = auto). No driver is changed by choosing a backend. Command-line equivalent: `--backend auto|d2xx|ofl` on `detect`, `program` and `load`. Every Hardware-window run writes one `commands.jsonl` record with tool `backend` (args: `setting=...`, `used=d2xx|ofl`, the reason, and the "not yet verified" note when D2XX was used); the Hardware window shows the same line under the result. The text "D2XX loader: not yet verified on hardware" is one constant (`core/src/backend.rs`, `D2XX_UNVERIFIED`): delete its text when the author's test below has passed.

**Run here (headless, unit tests):** the selection table (driver state x library present x setting), the Auto cases with stored loader texts, the run-folder record, the settings round-trip and the unknown-value default. **Not run:** anything below on a board.

| # | Setup (driver state of interface 0) | Setting | Expected (what to write down) |
|---|---|---|---|
| B1 | FTDI driver (default), `ftd2xx.dll` present, board on | Auto | Detect board: Ready; line "Loader used: FTDI driver loader (D2XX) (D2XX loader: not yet verified on hardware). Auto: the board's JTAG interface is on FTDI's driver."; run folder has the `backend` record with `used=d2xx` |
| B2 | same | FTDI driver (D2XX) | Ready; reason "Chosen in Settings."; same unverified note |
| B3 | same | openFPGALoader | WrongDriver or CannotOpen (`usb_open() failed -4`); the card says the board's JTAG driver is not the one the loader needs; no unverified note |
| B4 | WinUSB on interface 0 (the author's hand-done Zadig step, only if the author decides to do it) | Auto | Ready through openFPGALoader; "Auto: the board answers on a libusb/WinUSB-type driver." No unverified note. Undo afterwards (`k1/undo-winusb-interface0.ps1`) |
| B5 | WinUSB on interface 0 | FTDI driver (D2XX) | not Ready (the FTDI library cannot see a WinUSB-bound interface); write down the exact message |
| B6 | FTDI driver, `ftd2xx.dll` renamed or absent (do not delete a system file: test on a PC without it, or with a copy of the program started where the DLL cannot be found) | Auto | message LDR-010 with its three steps; line says "FTDI's driver library was not found ... the answer below is LDR-010" |
| B7 | board unplugged | Auto | NoBoard; no crash; the reason line says no board answered on either driver |
| B8 | any | each of the three, then restart the program | the choice is still the one set; Settings shows it selected |
| B9 | FTDI driver, board on, tool bundle missing the openFPGALoader program | Auto | Ready through D2XX; the Hardware window says openFPGALoader was not found and only the FTDI driver loader is available |
| B10 | same as B9 | openFPGALoader | the red text "openFPGALoader.exe not found ... choose another Loader backend" |

After B1 to B3 pass three times each with the author watching the LEDs after a load (Step 4 above), remove the unverified note (one constant) in the next build.