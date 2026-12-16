Copyright (c) 2026 Sajid Muhaimin Choudhury.
Toolchain work of 2026-12-09, branch feature/v2-toolchain (author's answers of 2026-12-09: fetch and build an XADC-capable nextpnr into a new
bundle folder, rc3 untouched; Verilator under Artistic-2.0, own build of a tagged release, natively in MSYS2; trim the local MinGW-Builds
GCC 16.2.0). Licences and sources: THIRD_PARTY.md. [M] = run here.

1. XADC bundle  (nextpnr-xadc/build.nix, xadc-temp/)
- Sources (Nix fetchGit, 2026-12-09): openXC7/nextpnr main e3000d059ddbc3a8dbeadbeb6bff7d676e3a0a88 with submodules (meta has
  site_type_XADC.json); openXC7/prjxray-db master 837a9631e18f0ee28bd90036653787da19308bfb (has segbits_monitor_bot.db; rc3's has none).
- Build [M]: from WSL, nix build --impure -f build.nix bbasm / win. nextpnr-himbaechel.exe 6,038,408 bytes,
  SHA-256 bf96515929e866da742577a0614a3bece4add790e96e8af1a78cc5919742949c.
- Chip databases [M]: tools/regenerate-chipdb.sh with NEXTPNR_SRC, XRAY_DB, BBASM of this build: xc7a100t 40,128,339 bytes
  (4e353fb3...ec6d), xc7a50t 30,515,271 bytes (89c212e3...f0ca); the artix7 tree hash and the full manifest are in the bundle's
  data/chipdb/chipdb-manifest-xadc.txt.
- Bundle [M]: C:\Research\rc3-xadc\similera-rc3-xadc = a copy of rc3 with xilinx\nextpnr-himbaechel.exe and its three DLLs
  (libgcc_s_seh-1, libstdc++-6, libmcfgthread-2), data\chipdb\*.bin, data\prjxray-db\artix7 replaced; packs\artix7\pack.json (bytes,
  SHA-256 of the chip databases) and SHA256SUMS.txt (1,427 entries) rewritten for it.
- Results [M]:
  - The XADC gate of the flow (report 66 section 3.1) still stops XADC designs; SIMILERA_XADC_BUILD=1 lets them through. The CLI printed
    only "Run Synthesis FAILED in 0.0 s", not the gate's message.
  - doctor checks the chip databases against the pack built into the program, so it reports DOC-004 for this bundle (expected).
  - xadc_probe (VAUX3 from the JXADC pins) and core/tests/fixtures/xadc-demo: synthesis ok, then nextpnr stops: "XADC 'xadc_i': analog
    input VAUXP3 driven by '$iopadmap$vauxp3' is not supported (dedicated analog routing)." (pack_io.cc of e3000d0: analog inputs are
    accepted only tied to a constant).
  - xadc-temp/ (the probe with VP/VN/VAUX tied to 0; reads the temperature register 00h, LED[11:0] = code[15:4]): synthesis 17.6 s,
    implementation 18.3 s, bitstream 1.9 s, 3,825,892 bytes. Not run on the board yet.
  - Regression [M], SIMILERA_BUNDLE = the XADC bundle: core library 328 passed, 1 failed; integration suites 25 passed, 4 failed (9
    tests). All 10 failures compare the new chip databases with the hashes in the repository's pack (doctor DOC-004, pack refused PCK-002,
    exit 5); none is a place-and-route failure. They pass once the repository's packs/artix7/pack.json takes the new hashes (not done:
    rc3 stays the default bundle until the author decides).
  - mini-cpu and led4 [M] build with both bundles (3,825,892-byte bitstreams; different bytes); mini-cpu Fmax 155.28 MHz (rc3) and 156.01
    MHz (XADC bundle), led4 391.54 MHz both. Neither new bitstream was run on the board.
  - On the board [I, not run]: about 2,585 to 2,707 (A19h to A93h) on LED[11:0] for a die at 45 to 60 C (code = (T + 273.15) x 4096 /
    503.975, UG480); all LEDs off would mean the DRP read never returned.
  - Board run 2026-12-09 [M] (the author, Nexys A7-100T here; similera-cli program ... --bundle C:\Research\rc3-xadc\similera-rc3-xadc,
    loader rc 0, done flag 1): LED[15:12] off, LED[11:0] = 1001 1101 1111 = 9DFh = 2527, i.e. 37.8 C. Reference right after, over JTAG
    (openFPGALoader -c digilent -X, rc3 bundle): temp 35.8823 C (raw 40189, i.e. code 2511 = 9CFh), maxtemp 37.5126, mintemp 35.4439;
    vccint 1.00635 V, vccaux 1.80103 V. The probe's code is 16 codes (about 2 C) above the JTAG reading taken a little later and 2 codes
    above the recorded maximum; the two were not read at the same instant. The prediction (45 to 60 C) was a guess and was too warm.
  - Heater, 2026-12-09 (heater/: heater.v, heater.xdc, similera.proj, pnr-utilisation.txt): the probe's XADC read plus N = 32768
    cells of a cellular automaton toggling about half their flip-flops every 100 MHz clock while SW0 is on, and the temperature on the
    7-segment display (code x 20159 / 2^14 - 273.2, truncated to 0.1 C). Built [M] with the XADC bundle and SIMILERA_XADC_BUILD=1:
    synthesis 314.6 s, implementation 1004.0 s, bitstream 13.7 s (1,333 s in all); 57,343 / 63,400 LUTs (90 %), 33,440 / 126,800
    flip-flops (26 %); Fmax 134.48 MHz (pass at 100 MHz).
    On the board [M] (the author reading the display, Nexys A7-100T here): SW0 off, still air: 37.3 to 37.6 C; a table fan aimed at
    the board: 34.4 C, at full airflow 33.1 C; SW0 on, the same airflow: 47.4 C (about +14 C). The display and the JTAG/LED readings
    agree that the XADC built by the open flow follows the die temperature.
  - Board run 2026-12-12 [M] (the author, Nexys A7-100T here): xadc-temp rebuilt with the 2026-12-12 bundle (the rc.4 toolchain: nextpnr
    e3000d0, no SIMILERA_XADC_BUILD gate; C:\Research\board-run-1212\xadc-temp; 3,825,892 bytes, CLK100MHZ 560.85 MHz vs 100 MHz, met),
    loaded to SRAM (loader rc 0, done flag 1). LED[15:12] off (four LEDs off from the left), LED[11:4] = 1001 1101 steady, LED[3:0] changing
    (the author: LED0-3 flickering at first; later LED2 flickering, LED1 mostly on): code 9D0h to 9DFh = 2512 to 2527, about 35.9 to 37.8 C
    (UG480 formula above). Same range as the 2026-12-09 probe (9DFh) and the JTAG reading then (code 9CFh). The changing low bits are
    conversion-to-conversion noise [I]; on 2026-12-09 they were read as steady 1111. No JTAG reference taken this time.

2. Trimmed GCC  (trim-mingw.ps1)
- [M] objdump -p: g++, cc1plus, collect2, as, ld, lto-wrapper need Windows' UCRT DLLs and libwinpthread-1.dll only.
- [M] trim-mingw.ps1 -Out <dir>: 3,770 files, 280,895,613 bytes (267.9 MB) of 753 MB; TRIM-MANIFEST.txt lists every file with SHA-256.
- [M] A C++20 test (coroutine header, std::thread, windows.h) builds -static and runs with only the trimmed bin folder on PATH.
- [M] core library tests named "verilator" with SIMILERA_CXX = the trimmed g++: 13 passed and 2 stalled ("live run stalled at 0 ns")
  with 4 test threads and cold compiles; both stalled tests pass alone (38 s). Same tests, same load, the full scoop GCC: not run.

3. Verilator v5.054  (build-verilator.sh)
- [M] MSYS2 2026-11-20 installed by scoop; packages from pacman (gcc 16.2.0-7 Rev7, flex 2.6.4, bison 3.8.2, perl 5.44.0, make 4.4.1,
  help2man 1.49.3, python 3.15.2). The first update stopped at pacman's "close all MSYS2 processes" step; its lock file and python's
  database entry were repaired by hand (rm db.lck; reinstall python); pacman -Dk then found no errors.
- [M] Tag archive v5.054.tar.gz 7,701,366 bytes, SHA-256 18658731...5198; make -j8 744 s. verilator_bin.exe 23,655,638 bytes, imports
  only Windows system DLLs (UCRT, KERNEL32, bcrypt, PSAPI). --version: "Verilator 5.054 2026-11-01 rev vUNKNOWN-built20261209" (the
  archive has no git data).
- [M] Bundle-shaped folder (bin\verilator_bin.exe + share\verilator) 24.3 MB. Core library tests named "verilator" with
  SIMILERA_VERILATOR = that folder and SIMILERA_CXX = the trimmed g++ (section 2), 2 test threads: 15 passed, 0 failed (147 s); a new
  runtime cache folder was made (its key includes the Verilator binary's size and time and the g++ path).

4. CLI fix found on the way
- similera-cli build printed nothing for the flow's own errors (no top module, no constraints, the XADC gate): they come as promoted
  lines, not messages. cli.rs now prints them ("error: The design uses the XADC. ...").
5. rc.4 bundle (author 2026-12-09: the XADC bundle is the rc.4 default; Verilator and GCC go into it)
- Code: packs/artix7/pack.json and pack.rs's test take the XADC chip databases' sizes and SHA-256; flow.rs drops the XADC gate and
  SIMILERA_XADC_BUILD, and adds XADC_ANALOG_TEXT when nextpnr stops on "dedicated analog routing"; the board-sim note says Build places
  the XADC with its analog inputs tied to 0; tests/xadc.rs build_explains_the_analog_inputs replaces build_stops_before_synthesis.
- make-bundle.ps1: inputs from C:\Research\rc3-xadc\similera-rc3-xadc (xilinx, data\chipdb, data\prjxray-db\artix7) and
  C:\Research\rc4-inputs (verilator-5.054 with the tag's LICENSES, mingw64: the trees of sections 2 and 3, moved out of the session's
  temporary folder); Verilator to oss\bin and oss\share\verilator, GCC to mingw64\ (where vlt::find already looks), its LICENSES to
  LICENSES\verilator; a warning when SOURCES\ has no GCC 16.2.0 sources.
- Bundle [M] 2026-12-10: C:\Research\rc4\similera-rc4, 5,083 files, 856.9 MB unpacked (mingw64 268.3, oss\bin 132.2, oss\lib 115.4,
  SOURCES 118.2, data\prjxray-db 80.4, oss\share 47.7, data\chipdb 38.3, xilinx 18.1 MB); doctor exit 0; one warning: no GCC 16.2.0,
  binutils or MinGW-w64 source archives in SOURCES\ (GPL-3; needed before the bundle leaves the lab).
- Tests [M] 2026-12-10, SIMILERA_BUNDLE = the rc.4 bundle (so vlt::find takes its Verilator and GCC):
  - Core library: 337 passed, 2 failed; again 337/2; third run 339 passed, 0 failed (135 s). The two were the Verilator live runs
    (a_live_run_takes_the_microphone_..._in_verilator, live_run_follows_the_control_file_in_verilator: "live run stalled at 0 ns", the
    tests' 120 s limit includes verilating and compiling). Alone, all 11 "in_verilator" library tests pass (267 s). The same library
    suite with the OSS CAD Suite's Verilator and the scoop GCC (SIMILERA_VERILATOR, SIMILERA_CXX): 339 passed (177 s).
    The two GCC copies are the same build (MinGW-Builds 16.2.0 rev1) and compile verilated.cpp in the same time (10.8 s against 11.2 s);
    a sensor-demo board-sim build compiles in 8.0 s (bundled) against 7.1 s (suite). Cause of the two stalls: not established
    [I: a slow first start of the newly placed tool files, e.g. a virus scan, or the cold caches of new tool paths; not checked].
  - Core integration suites: all pass (xadc 10 including build_explains_the_analog_inputs; eth 9; qspi 7; demos 6; mini_cpu 3; ...),
    except parts_snapshot: the four ps2-keys snapshots were stale since e7e6d59 (the mouse); regenerated in 02c0374.
  - GUI: 258 passed, 1 failed (ui_vga the_monitor_reads_the_index_and_picks_frames_by_skip, "read again only after READ_MS", the
    load-dependent test also seen in report 73 section 5.1); it passes alone.
- Board run 2026-12-10 [M] (the author, Nexys A7-100T here): mini-cpu and led4 built by the rc.4 bundle's similera-cli (3,825,892-byte
  bitstreams) and loaded with `similera-cli program ... --bundle C:\Research\rc4\similera-rc4` (loader rc 0, done flag 1 each).
  mini-cpu, slow mode: LED[7:0] 5, 9, 12, 14, 15, then halt (15, LED12 on, LED15-14 = 11), as the README says; led4: LED0 about
  1.5 Hz with LED3-1 counting, as designed. The rc.4 bundle passes the board check of the author's decision of 2026-12-09.
- Sources [M] 2026-12-10 (the author's go-ahead): gcc-16.2.0.tar.xz and binutils-2.47.tar.xz with signatures from ftp.gnu.org (both
  good against the GNU keyring; the binutils signature date 2026-07-26 equals the bundled as.exe's "2.47.20260726"), and a git archive
  of MinGW-w64 branch v14.x at 8acff4e1 (its 1,524 headers equal the bundled ones), into C:\Research\third-party-sources; listed in
  licenses/SOURCE-ARCHIVES.txt. Bundle rebuilt: 5,088 files, 1,002 MB unpacked (SOURCES 263.2 MB), doctor exit 0. Still missing, and
  warned by make-bundle: GMP 6.2.1, MPFR 4.1.0, MPC 1.2.1 (LGPL-3.0, static in cc1plus).
