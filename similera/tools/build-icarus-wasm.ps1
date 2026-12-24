# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# SIMILERA Web (report 78): puts Icarus Verilog's WebAssembly programs (ivlpp.wasm, ivl.wasm, vvp.wasm; GPL-2.0-or-later) into the web dist
# folder (default similera/target-web/dist/flow/icarus) with a note on their source. With -Build it first runs the recipe of spike S-1 in
# MSYS2 bash (docs/research/measurements/web-plan/s1-icarus: 00-all.sh .. 03-link.sh, icarus-wasi.patch, gperf_sub.py; WASI SDK 35;
# source: the bundle's Icarus tarball SOURCES/iverilog-633cc63a1a8f.tar.gz), in the work folder -Work. The SHA-256 of each file is
# compared with the build measured on 2026-12-23 (s1-icarus-wasm.md section 4); a different file is copied with a warning.
#   pwsh -File similera\tools\build-icarus-wasm.ps1 [-From <dir with the three .wasm>] [-Out <dir>] [-Build [-Work <dir>] [-Bash <bash.exe>]]
param(
    [string]$From = "C:\Research\similera-icarus-wasm\out\stripped",
    [string]$Out = "",
    [switch]$Build,
    [string]$Work = "C:\Research\similera-icarus-wasm",
    [string]$Bash = "$env:USERPROFILE\scoop\apps\msys2\current\usr\bin\bash.exe"
)
$ErrorActionPreference = "Stop"
$ws = Split-Path -Parent $PSScriptRoot            # similera/
$repo = Split-Path -Parent $ws
if (-not $Out) { $Out = Join-Path $ws "target-web\dist\flow\icarus" }
$known = @{
    "ivlpp.wasm" = "142e53287cf7dd8771fec781f4ea527d84906e5e513413a6aa504868976fc963"
    "ivl.wasm"   = "bbd2676f72398661c45dca35094b8fecb73c78eb12a5061c1cb31835aad7f329"
    "vvp.wasm"   = "7facf2a127e9da1c940d0e926f35d086e64a0371c1a18c12c33eb9f5ebaa295a"
}
if ($Build) {
    $rec = Join-Path $repo "docs\research\measurements\web-plan\s1-icarus"
    $scripts = Join-Path $Work "scripts"
    New-Item -ItemType Directory -Force $scripts | Out-Null
    foreach ($f in "00-all.sh", "01-configure.sh", "02-make.sh", "03-link.sh", "gperf_sub.py", "icarus-wasi.patch") { Copy-Item (Join-Path $rec $f) $scripts -Force }
    if (-not (Test-Path $Bash)) { throw "MSYS2 bash not found at $Bash (pass -Bash)" }
    $unix = "/" + ($scripts -replace ':', '' -replace '\\', '/').ToLower().Substring(0, 1) + ($scripts -replace ':', '' -replace '\\', '/').Substring(1)
    & $Bash -lc "bash $unix/00-all.sh repro"
    if ($LASTEXITCODE -ne 0) { throw "the Icarus WebAssembly recipe failed (exit $LASTEXITCODE)" }
    $From = Join-Path $Work "out-repro\stripped"
}
New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($n in "ivlpp.wasm", "ivl.wasm", "vvp.wasm") {
    $src = Join-Path $From $n
    if (-not (Test-Path $src)) { throw "$src not found" }
    $h = (Get-FileHash -Algorithm SHA256 $src).Hash.ToLower()
    if ($h -ne $known[$n]) { Write-Warning "$n has SHA-256 $h, not the measured $($known[$n])" }
    Copy-Item $src (Join-Path $Out $n) -Force
    "{0,-12} {1,10} bytes  sha256 {2}" -f $n, (Get-Item $src).Length, $h
}
@"
Icarus Verilog (ivlpp, ivl with the vvp code generator, vvp with its VPI modules), built for wasm32-wasip1 with WASI SDK 35.
Licence: GPL-2.0-or-later (Icarus Verilog), combined with wasi-libc and libc++ (permissive; see THIRD_PARTY.md of SIMILERA).
Corresponding source: Icarus Verilog git 633cc63a1a8fe10c749d858f90e494eaa29ad13e (the tarball iverilog-633cc63a1a8f.tar.gz shipped
in SOURCES/ of the desktop SIMILERA), the patch icarus-wasi.patch and the build scripts 00-all.sh .. 03-link.sh and gperf_sub.py in
docs/research/measurements/web-plan/s1-icarus of the SIMILERA source; see SOURCE-OFFER.md.
"@ | Set-Content -Encoding utf8 (Join-Path $Out "SOURCE.txt")
"copied into $Out"
