# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Builds the SIMILERA tool bundle for release 1 (Nexys A7-100T) from its parts, in one script, reproducibly:
#
#   <Out>\similera.exe, similera-cli.exe        the program (release build)
#   <Out>\oss\bin       yosys, yosys-abc, openFPGALoader, iverilog, vvp + only the DLLs they need (found with objdump; GTKWave and its GTK DLLs are NOT shipped: DEC-9)
#   <Out>\oss\lib\ivl   Icarus Verilog's compiler and run-time modules (+ the DLLs they need beside them)
#   <Out>\oss\share     Yosys cell libraries/techmaps, openFPGALoader board list
#   <Out>\oss\bin\verilator_bin.exe, oss\share\verilator   Verilator 5.054 (own static build, Artistic-2.0; rc.4, author 2026-12-09) unless -NoVerilator
#   <Out>\mingw64       the trimmed MinGW-Builds GCC 16.2.0 that compiles Verilator's simulations (trim-mingw.ps1; rc.4) unless -NoVerilator
#   <Out>\xilinx        nextpnr-himbaechel.exe and fpga-as.exe (our Windows cross-builds, K2) + their DLLs
#   <Out>\gowin         the tools of the Tang Nano boards (own nextpnr build, Apicula, a small Python; build-nextpnr-gowin.sh, gowin-bundle.py) unless -NoGowin
#   <Out>\data\chipdb   chipdb-xc7a100t.bin (SHA-256 checked); the 50T chip database only with -With50T (optional, not default: DEC-49)
#   <Out>\data\prjxray-db\artix7   the Project X-Ray database TRIMMED to the xc7a100t default set (docs/research/measurements/gui-specs/xray-trim/)
#   <Out>\packs, boards, templates              pack seed, Nexys A7 board data, template files
#   <Out>\samples\logo-breaker, lab-station     the two sample projects as files (U-6, D2), with their LICENSE-ARTWORK.txt; the Welcome cards copy them
#   <Out>\celox         similera-celox.exe, the simulator Celox of the live board runs, with LICENSES.txt, SOURCE.txt and the source of its four MPL-2.0
#                       packages (build-celox.sh, then gen-fast-licenses.mjs --exe; phase 9h) unless -NoCelox
#   <Out>\samples\<s>\prebuilt                  each sample's Verilator program built with this bundle (report 74; not with -NoVerilator)
#   <Out>\LICENSES, NOTICES.md, SOURCE-OFFER.md, THIRD_PARTY.md, CHANGELOG.md, README-bundle.txt, SHA256SUMS.txt, bundle-manifest.json
#
# The three built inputs (XilinxDir, ChipDbDir, XrayDb) are artefacts that are NOT in git: defaults point at where they are on the author's PC.
# Needs MinGW objdump (scoop install mingw: the same prerequisite as building the program). Does not modify anything outside -Out.
# Usage:  powershell -File similera\tools\make-bundle.ps1 -Out D:\similera-bundle [-Zip] [-With50T] [-SourcesDir <folder>] [-ExcludeLargeSources] [-Edition Full|Lab] [-CliExe <full similera-cli.exe>] [-Installer]
# -Edition Lab (DEC-120): -AppDir holds the lab build (cargo build --release --features lab --target-dir <dir>); the bundle gets NO similera-cli.exe.
#   The build steps that need the command line (vlt-prebuild, doctor) use -CliExe, a full-edition similera-cli.exe outside the bundle.
# -Installer (DEC-121): also makes the per-user setup program with Inno Setup (similera.iss) beside -Out, and its .sha256 (DEC-125).
# SOURCES\: the source archives of the GPL and LGPL components and of Eigen (licenses\SOURCE-ARCHIVES.txt lists them; the author chose to ship them, 2026-12-05; Eigen 2026-12-06). They are copied from -SourcesDir (default C:\Research\third-party-sources, not in git);
# since 2026-12-16 ONLY the top-level files named in a row of licenses\SOURCE-ARCHIVES.txt are copied: subfolders (superseded-2026-12-16\, licence-texts-2026-12-16\) and unlisted files are never shipped.
# -ExcludeLargeSources leaves out files over 50 MB (the GCC runtime SRPM and the GCC 16.2.0 source, about 185 MiB together) for quick test bundles; a bundle meant for people outside the lab must not use it.
# -CheckSourcesOnly: checks -SourcesDir against licenses\SOURCE-ARCHIVES.txt (names, sizes; -HashSources adds SHA-256) and exits; builds nothing, -Out is not needed.
param(
  [string]$Out,
  [switch]$CheckSourcesOnly,
  [switch]$HashSources,
  [string]$Oss = 'C:\Users\Sajid\AppData\Local\Programs\oss-cad-suite',
  # rc.4 (author 2026-12-09): the XADC-capable nextpnr, chip databases and X-Ray database, first taken from the rc3-xadc bundle folder
  # (docs/research/measurements/v2-toolchain/README.txt section 1); Verilator 5.054 and the trimmed MinGW GCC first from rc4-inputs.
  # Since 2026-12-12 (author) all five live in one folder, C:\Research\similera-bundle-inputs (rc3-xadc and rc4-inputs removed).
  [string]$XilinxDir = 'C:\Research\similera-bundle-inputs\xilinx',
  [string]$ChipDbDir = 'C:\Research\similera-bundle-inputs\chipdb',
  [string]$XrayDb = 'C:\Research\similera-bundle-inputs\prjxray-db\artix7',
  [string]$VerilatorDir = 'C:\Research\similera-bundle-inputs\verilator-5.054',
  [string]$MingwDir = 'C:\Research\similera-bundle-inputs\mingw64',
  [switch]$NoVerilator,
  # 2.0.0-alpha (phase 4b): the work folder of build-nextpnr-gowin.sh (its out\ and dl\)
  [string]$GowinDir = 'C:\Research\similera-bundle-inputs\gowin',
  [switch]$NoGowin,
  # the folder made by gen-fast-licenses.mjs --exe
  [string]$CeloxDir = 'C:\Research\similera-bundle-inputs\celox',
  [switch]$NoCelox,
  [string]$AppDir = 'C:\Research\similera-p1-target-gs1\release',
  [string]$ProvenanceDir = 'C:\Research\similera\docs\research\measurements\gui-specs\r6-provenance',
  [string]$Objdump = "$env:USERPROFILE\scoop\apps\mingw\current\bin\objdump.exe",
  [string]$SourcesDir = 'C:\Research\third-party-sources',
  [switch]$ExcludeLargeSources,
  [switch]$Zip,
  [switch]$With50T,
  [ValidateSet('Full', 'Lab')][string]$Edition = 'Full',
  [string]$CliExe = '',
  [switch]$Installer,
  [string]$Iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
  [switch]$Force)
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
# the version (DEC-118): the GUI crate's; the lab edition adds +lab (DEC-119)
$appVersion = ((Get-Content -LiteralPath "$Repo\similera\gui\Cargo.toml" | Select-String '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value)
if (-not $appVersion) { throw 'no version in similera\gui\Cargo.toml' }
$fullVersion = if ($Edition -eq 'Lab') { "$appVersion+lab" } else { $appVersion }
$warnings = New-Object System.Collections.Generic.List[string]
function Warn($m) { $warnings.Add($m); Write-Host "WARNING: $m" -ForegroundColor Yellow }
function Need($p, $what) { if (-not (Test-Path -LiteralPath $p)) { throw "missing input: $what ($p). Pass the right folder with the parameter named in the header of make-bundle.ps1." } }

# ---- the SOURCES\ manifest (licenses\SOURCE-ARCHIVES.txt): rows "<file> <bytes> <sha256> <text>"; recognised kinds: .tar.gz .tar.xz .tar.bz2 .sig .asc .src.rpm .diff
function Get-SourceRows {
  $rows = @()
  foreach ($row in (Get-Content -LiteralPath "$Repo\licenses\SOURCE-ARCHIVES.txt" -ErrorAction SilentlyContinue)) {
    if ($row -match '^(\S+)\s+(\d+)\s+([0-9a-f]{64})\s') {
      $name = $Matches[1]; $bytes = [int64]$Matches[2]; $sha = $Matches[3]
      if ($name -notmatch '\.(tar\.gz|tar\.xz|tar\.bz2|sig|asc|src\.rpm|diff)$') { Warn "SOURCES: manifest row $name has a kind make-bundle.ps1 does not know (.tar.gz .tar.xz .tar.bz2 .sig .asc .src.rpm .diff): check it" }
      $rows += [pscustomobject]@{ Name = $name; Bytes = $bytes; Sha = $sha }
    }
  }
  if (-not $rows.Count) { Warn "SOURCES: no rows found in licenses\SOURCE-ARCHIVES.txt" }
  $rows
}
# checks -SourcesDir against the manifest: every row present at the top level with its size (and SHA-256 with -HashSources); top-level files not in the manifest are reported (they are not shipped)
function Test-SourceRows($rows, [switch]$Hash) {
  $bad = 0
  foreach ($r in $rows) {
    $p = Join-Path $SourcesDir $r.Name
    if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { Warn "SOURCES: $($r.Name) is listed in licenses\SOURCE-ARCHIVES.txt but is not in $SourcesDir"; $bad++; continue }
    $len = (Get-Item -LiteralPath $p).Length
    if ($len -ne $r.Bytes) { Warn "SOURCES: $($r.Name) has $len bytes, the manifest says $($r.Bytes)"; $bad++; continue }
    if ($Hash) { $h = (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLower(); if ($h -ne $r.Sha) { Warn "SOURCES: $($r.Name) has SHA-256 $h, the manifest says $($r.Sha)"; $bad++ } }
  }
  $listed = @{}; foreach ($r in $rows) { $listed[$r.Name.ToLower()] = 1 }
  foreach ($f in (Get-ChildItem -LiteralPath $SourcesDir -File)) { if (-not $listed.ContainsKey($f.Name.ToLower()) -and $f.Name -ne 'gnu-keyring.gpg') { Write-Host "SOURCES: $($f.Name) is in $SourcesDir but not in the manifest: not shipped" } }
  foreach ($d in (Get-ChildItem -LiteralPath $SourcesDir -Directory)) { Write-Host "SOURCES: subfolder $($d.Name)\ is not shipped" }
  $bad
}
if ($CheckSourcesOnly) {
  if (-not (Test-Path -LiteralPath $SourcesDir)) { throw "-SourcesDir $SourcesDir not found" }
  $rows = @(Get-SourceRows)
  $bad = Test-SourceRows $rows -Hash:$HashSources
  $sum = ($rows | Measure-Object Bytes -Sum).Sum
  $large = ($rows | Where-Object { $_.Bytes -gt 50MB } | Measure-Object Bytes -Sum).Sum
  Write-Host ("SOURCES check: {0} manifest rows, {1:N0} bytes ({2:N1} MiB); over 50 MB (left out by -ExcludeLargeSources): {3:N0} bytes; problems: {4}{5}" -f $rows.Count, $sum, ($sum / 1MB), $large, $bad, $(if ($HashSources) { ' (SHA-256 checked)' } else { ' (sizes only; -HashSources checks SHA-256)' }))
  exit $(if ($bad) { 1 } else { 0 })
}
if (-not $Out) { throw '-Out is required (the bundle folder to make)' }

# the XADC-capable chip databases (rc.4; v2-toolchain README section 1, the same values as packs/artix7/pack.json). rc.3's were
# 5fedc027...188f and ee4ff400...bd59b21 (chipdb-manifest.txt, 2026-12-03)
$chipdbSha = @{ 'chipdb-xc7a100t.bin' = '4e353fb3d94f6b6a540776457c9cb0985cfdfc4a2661ef274eaf138458e8ec6d'; 'chipdb-xc7a50t.bin' = '89c212e36ccb75da4be09d0f2e5765e6ccd542b39058545a193ee613a72bf0ca' }

Need $Oss 'OSS CAD Suite'; Need "$Oss\bin\yosys.exe" 'yosys.exe in the suite'; Need $XilinxDir 'folder with nextpnr-himbaechel.exe and fpga-as.exe'
Need "$XilinxDir\nextpnr-himbaechel.exe" 'nextpnr-himbaechel.exe'; Need "$XilinxDir\fpga-as.exe" 'fpga-as.exe'; Need $XrayDb 'Project X-Ray database (artix7 folder)'
Need "$AppDir\similera.exe" 'similera.exe (cargo build --release)'
# the command line used while building: the bundle's own (Full), or -CliExe (Lab: none is shipped)
if (-not $CliExe) { $CliExe = "$AppDir\similera-cli.exe" }
Need $CliExe 'similera-cli.exe (cargo build --release; for -Edition Lab pass the full build with -CliExe)'
if ($Edition -eq 'Lab' -and (Split-Path $CliExe) -eq $AppDir.TrimEnd('\')) { throw '-Edition Lab: -AppDir must be the lab build and -CliExe the full build (they are in the same folder now)' }
if ($Installer) { Need $Iscc 'Inno Setup 6 ISCC.exe (THIRD_PARTY.md)' }
 Need $Objdump 'objdump.exe (scoop install mingw)'
foreach ($c in @('chipdb-xc7a100t.bin') + $(if ($With50T) { @('chipdb-xc7a50t.bin') } else { @() })) { Need (Join-Path $ChipDbDir $c) $c }
$xroot = if (Test-Path -LiteralPath (Join-Path $XrayDb 'artix7')) { Join-Path $XrayDb 'artix7' } else { $XrayDb }
Need (Join-Path $xroot 'mapping') 'X-Ray database root (mapping folder not found)'

if (Test-Path -LiteralPath $Out) {
  if (-not $Force -and (Get-ChildItem -LiteralPath $Out -Force | Select-Object -First 1)) { throw "$Out exists and is not empty: choose a new folder, or pass -Force to delete it first" }
  Remove-Item -LiteralPath $Out -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $Out, "$Out\oss\bin", "$Out\oss\lib", "$Out\oss\share", "$Out\xilinx", "$Out\data\chipdb", "$Out\data\prjxray-db", "$Out\LICENSES" | Out-Null

# ---- DLLs: copy only what each program needs (Windows searches the program's own folder first, so no PATH is needed) -------------
$sysdlls = @{}
Get-ChildItem "$env:SystemRoot\System32" -Filter *.dll | ForEach-Object { $sysdlls[$_.Name.ToLower()] = 1 }
function Get-Deps($exe, $searchDirs) {
  $seen = @{}; $queue = New-Object System.Collections.Queue; $queue.Enqueue($exe); $missing = @()
  while ($queue.Count) {
    $f = $queue.Dequeue()
    $names = & $Objdump -p $f 2>$null | Select-String 'DLL Name:' | ForEach-Object { ($_ -replace '.*DLL Name:\s*', '').Trim() }
    foreach ($n in $names) {
      $k = $n.ToLower()
      if ($seen.ContainsKey($k) -or $sysdlls.ContainsKey($k) -or $k -like 'api-ms-win-*' -or $k -like 'ext-ms-*') { continue }
      $hit = $null
      foreach ($d in $searchDirs) { $c = Join-Path $d $n; if (Test-Path -LiteralPath $c) { $hit = $c; break } }
      if ($hit) { $seen[$k] = $hit; $queue.Enqueue($hit) } else { $missing += $n }
    }
  }
  [pscustomobject]@{ Dlls = @($seen.Values); Missing = @($missing | Sort-Object -Unique) }
}
$report = New-Object System.Collections.Generic.List[string]
$ossDirs = @("$Oss\bin", "$Oss\lib")
foreach ($e in 'yosys.exe', 'yosys-abc.exe', 'openFPGALoader.exe', 'iverilog.exe', 'vvp.exe') {
  $src = "$Oss\bin\$e"
  if (-not (Test-Path -LiteralPath $src)) { throw "$e not found in the suite ($src)" }
  Copy-Item -LiteralPath $src -Destination "$Out\oss\bin\$e"
  $d = Get-Deps $src $ossDirs
  foreach ($x in $d.Dlls) { Copy-Item -LiteralPath $x -Destination "$Out\oss\bin\" -Force }
  $report.Add("$e : $($d.Dlls.Count) DLLs; missing: $($d.Missing -join ', ')")
  if ($d.Missing.Count) { Warn "$e imports DLLs that were not found: $($d.Missing -join ', ')" }
}
# Icarus: compiler and run-time modules, plus the DLLs they import (they sit elsewhere in the suite: found by the clean-environment test of 2026-12-03)
Need "$Oss\lib\ivl" 'Icarus module folder lib\ivl'
Copy-Item -LiteralPath "$Oss\lib\ivl" -Destination "$Out\oss\lib\ivl" -Recurse -Force
$ivlDirs = @("$Oss\bin", "$Oss\lib", "$Oss\lib\ivl")
# The .vpi modules are loaded by vvp.exe, and Windows searches the DEPENDENCIES of a loaded module in vvp's own folder (oss\bin), not in the module's folder:
# found by `tools\clean-run.ps1` on 2026-12-04 (system.vpi needs libbz2-1.dll, which only GTKWave had pulled into oss\bin before): so the DLLs of a .vpi go to BOTH folders.
Get-ChildItem -LiteralPath "$Out\oss\lib\ivl" -File | Where-Object { $_.Extension -in '.exe', '.vpi', '.tgt', '.dll' } | ForEach-Object {
  $isVpi = $_.Extension -eq '.vpi'
  $d = Get-Deps $_.FullName $ivlDirs
  foreach ($x in $d.Dlls) {
    $t = Join-Path "$Out\oss\lib\ivl" (Split-Path $x -Leaf); if (-not (Test-Path -LiteralPath $t)) { Copy-Item -LiteralPath $x -Destination $t -Force }
    if ($isVpi) { $t2 = Join-Path "$Out\oss\bin" (Split-Path $x -Leaf); if (-not (Test-Path -LiteralPath $t2)) { Copy-Item -LiteralPath $x -Destination $t2 -Force } }
  }
  if ($d.Missing.Count) { Warn "lib\ivl\$($_.Name) imports DLLs that were not found: $($d.Missing -join ', ')" }
}
foreach ($s in 'yosys', 'openFPGALoader') { Need "$Oss\share\$s" "suite share\$s"; Copy-Item -LiteralPath "$Oss\share\$s" -Destination "$Out\oss\share\$s" -Recurse -Force }
$report | Set-Content "$Out\bundle-report.txt"

# ---- nextpnr and fpga-as (cross-builds) ---------------------------------------------------------------------------------------------
Get-ChildItem -LiteralPath $XilinxDir -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination "$Out\xilinx\" -Force }

# ---- Tang Nano tools (own build; every download checked by SHA-256 in gowin-bundle.py; pack.json carries the chip databases') ------------
if (-not $NoGowin) {
  Need "$GowinDir\out\nextpnr-himbaechel.exe" 'own Gowin nextpnr (sh similera/tools/build-nextpnr-gowin.sh; or pass -NoGowin)'
  & python "$Repo\similera\tools\gowin-bundle.py" $GowinDir $Out | Out-Host
  if ($LASTEXITCODE -ne 0) { throw 'gowin-bundle.py failed' }
}

# ---- Celox (phase 9h): only a program that belongs to its licence files ----------------------------------------------------------------
if (-not $NoCelox) {
  Need "$CeloxDir\similera-celox.exe" 'Celox for the live board runs (sh similera/tools/build-celox.sh, then node similera/tools/gen-fast-licenses.mjs --exe; or pass -NoCelox)'
  Need "$CeloxDir\LICENSES.txt" 'the licence texts of Celox'; Need "$CeloxDir\source" 'the source of the MPL-2.0 packages of Celox'
  $h = (Get-FileHash -Algorithm SHA256 -LiteralPath "$CeloxDir\similera-celox.exe").Hash.ToLower()
  if (-not (Select-String -LiteralPath "$CeloxDir\SOURCE.txt" -SimpleMatch "sha256 $h" -Quiet)) { throw "SOURCE.txt in $CeloxDir does not belong to its similera-celox.exe" }
  Copy-Item -LiteralPath $CeloxDir -Destination "$Out\celox" -Recurse -Force
}

# ---- Verilator and the trimmed GCC (rc.4; vlt.rs finds them at oss\ and mingw64\) ----------------------------------------------------
if (-not $NoVerilator) {
  Need "$VerilatorDir\bin\verilator_bin.exe" 'verilator_bin.exe (docs/research/measurements/v2-toolchain/build-verilator.sh)'
  Need "$VerilatorDir\share\verilator\include\verilated.cpp" 'Verilator share\verilator folder'
  Need "$MingwDir\bin\g++.exe" 'trimmed MinGW (docs/research/measurements/v2-toolchain/trim-mingw.ps1)'
  Copy-Item -LiteralPath "$VerilatorDir\bin\verilator_bin.exe" -Destination "$Out\oss\bin\verilator_bin.exe"
  Copy-Item -LiteralPath "$VerilatorDir\share\verilator" -Destination "$Out\oss\share\verilator" -Recurse -Force
  $d = Get-Deps "$Out\oss\bin\verilator_bin.exe" @("$Out\oss\bin")
  if ($d.Dlls.Count -or $d.Missing.Count) { Warn "verilator_bin.exe should import Windows DLLs only (static build); it imports: $(@($d.Dlls) + @($d.Missing) -join ', ')" }
  if (Test-Path -LiteralPath "$VerilatorDir\LICENSES") { Copy-Item -LiteralPath "$VerilatorDir\LICENSES" -Destination "$Out\LICENSES\verilator" -Recurse -Force } else { Warn "Verilator's LICENSES folder (Artistic-2.0 text) not found in $VerilatorDir" }
  Copy-Item -LiteralPath $MingwDir -Destination "$Out\mingw64" -Recurse -Force
  if (-not (Test-Path -LiteralPath "$Out\mingw64\licenses")) { Warn 'mingw64\licenses (GCC, binutils, MinGW-w64 notices) is missing' }
  foreach ($s in 'gcc-16.2.0', 'binutils-2.47', 'mingw-w64-v14.x', 'gmp-6.2.1', 'mpfr-4.1.0', 'mpc-1.2.1', 'mingw-builds-') {
    if (-not (Get-ChildItem -LiteralPath $SourcesDir -Filter "$s*" -ErrorAction SilentlyContinue)) { Warn "SOURCES: no $s* source archive for the bundled mingw64 (licenses\SOURCE-ARCHIVES.txt): add it to $SourcesDir before giving this bundle to anyone outside the lab" }
  }
}

# ---- chip databases, hash-checked ---------------------------------------------------------------------------------------------------
foreach ($c in @('chipdb-xc7a100t.bin') + $(if ($With50T) { @('chipdb-xc7a50t.bin') } else { @() })) {
  $h = (Get-FileHash -LiteralPath (Join-Path $ChipDbDir $c) -Algorithm SHA256).Hash.ToLower()
  if ($h -ne $chipdbSha[$c]) { throw "$c has SHA-256 $h, recorded $($chipdbSha[$c]) (chipdb-manifest.txt): wrong or regenerated file; regenerate and record before bundling" }
  Copy-Item -LiteralPath (Join-Path $ChipDbDir $c) -Destination "$Out\data\chipdb\$c"
}

# ---- X-Ray database, trimmed to the default set --------------------------------------------------------------------------------------
# keep: root files, mapping/, cells_data/, timings/, the xc7a100t fabric dir and the xc7a100t* package dirs; drop gridinfo/, harness/ and every other part
# (xray-trim/README.md measured a MINI-CPU build on trimmed copies: 3,825,892 bytes; this script's output is verified by tools\clean-run.ps1)
$xd = "$Out\data\prjxray-db\artix7"
New-Item -ItemType Directory -Force -Path $xd | Out-Null
$keepPrefix = @('xc7a100t') + $(if ($With50T) { @('xc7a50t') } else { @() })
Get-ChildItem -LiteralPath $xroot -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $xd -Force }
Get-ChildItem -LiteralPath $xroot -Directory | Where-Object {
  $n = $_.Name; ($n -in 'mapping', 'cells_data', 'timings') -or ($keepPrefix | Where-Object { $n -eq $_ -or $n -like "$_*" })
} | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $xd $_.Name) -Recurse -Force }
function SizeMB($p) { if (Test-Path -LiteralPath $p) { [math]::Round((Get-ChildItem -LiteralPath $p -Recurse -File -Force | Measure-Object Length -Sum).Sum / 1MB, 1) } else { 0 } }
$xrayFull = SizeMB $xroot; $xrayTrim = SizeMB $xd

# ---- the program, packs, boards, templates ------------------------------------------------------------------------------------------
Copy-Item -LiteralPath "$AppDir\similera.exe" -Destination "$Out\similera.exe"
if ($Edition -eq 'Full') { Copy-Item -LiteralPath $CliExe -Destination "$Out\similera-cli.exe" }   # DEC-120: the lab edition ships no command line
# every device pack and every board pack of the repository; a board is left out when its part needs an optional chip database that this bundle does not
# carry (the Nexys A7-50T without -With50T)
New-Item -ItemType Directory -Force -Path "$Out\packs", "$Out\boards" | Out-Null
$packDirs = Get-ChildItem -LiteralPath "$Repo\similera\packs" -Directory | Where-Object { Test-Path -LiteralPath "$($_.FullName)\pack.json" }
$partsOut = @()
foreach ($d in $packDirs) {
  New-Item -ItemType Directory -Force -Path "$Out\packs\$($d.Name)" | Out-Null
  Get-ChildItem -LiteralPath $d.FullName -File | Where-Object { $_.Name -ne '.gitignore' } | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination "$Out\packs\$($d.Name)\" }
  $pj = Get-Content -LiteralPath "$($d.FullName)\pack.json" -Raw -Encoding utf8 | ConvertFrom-Json
  if ($NoGowin -and $d.Name -eq 'gowin') { $partsOut += @($pj.parts | ForEach-Object { $_.name }) }
  foreach ($c in $pj.chipdbs) {
    if ($c.optional -and -not (Test-Path -LiteralPath "$Out\data\chipdb\$(Split-Path $c.file -Leaf)")) { $partsOut += @($pj.parts | Where-Object { $_.chipdb -eq $c.id } | ForEach-Object { $_.name }) }
  }
}
Copy-Item -LiteralPath "$Repo\similera\packs\README.md" -Destination "$Out\packs\README.md" -ErrorAction SilentlyContinue
foreach ($d in (Get-ChildItem -LiteralPath "$Repo\similera\boards" -Directory | Where-Object { Test-Path -LiteralPath "$($_.FullName)\board.json" })) {
  $bj = Get-Content -LiteralPath "$($d.FullName)\board.json" -Raw -Encoding utf8 | ConvertFrom-Json
  if ($partsOut -contains $bj.part.name) { continue }
  Copy-Item -LiteralPath $d.FullName -Destination "$Out\boards\$($d.Name)" -Recurse -Force
}
Copy-Item -LiteralPath "$Repo\similera\core\templates" -Destination "$Out\templates" -Recurse -Force
# the sample projects (U-6, D2): the bitmaps ship as files beside LICENSE-ARTWORK.txt, not inside the program. A run in the fixture folder
# leaves build\, runs\, board-state\ and waveform dumps there: they are not copied.
foreach ($s in 'logo-breaker', 'lab-station') {
  $src = "$Repo\similera\core\tests\fixtures\$s"; Need "$src\similera.proj" "sample $s"; Need "$src\LICENSE-ARTWORK.txt" "artwork licence of sample $s"
  $skip = '\\(build|runs|board-state|target)(\\|$)'
  Get-ChildItem -LiteralPath $src -Recurse -File -Force | Where-Object { $_.FullName.Substring($src.Length) -notmatch $skip -and $_.Extension -ne '.vcd' } | ForEach-Object {
    $t = Join-Path "$Out\samples\$s" $_.FullName.Substring($src.Length + 1); New-Item -ItemType Directory -Force -Path (Split-Path $t) | Out-Null; Copy-Item -LiteralPath $_.FullName -Destination $t
  }
}
# each sample's Verilator program, built with this bundle's tools (profile-guided, as the samples ask; about 1 minute each), ships in
# samples\<s>\prebuilt (report 74): a fresh copy of the sample then simulates at once, until the student changes the design. vlt-prebuild
# removes the build\ and runs\ folders it makes. A failure is a warning: the students' PCs then build the program themselves.
if (-not $NoVerilator) {
  foreach ($s in 'logo-breaker', 'lab-station') {
    Remove-Item -LiteralPath "$Out\samples\$s\prebuilt" -Recurse -Force -ErrorAction SilentlyContinue
    & $CliExe vlt-prebuild "$Out\samples\$s" --bundle $Out | Out-Host
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath "$Out\samples\$s\prebuilt\sim.exe")) { Warn "sample ${s}: no prebuilt Verilator program (vlt-prebuild exited $LASTEXITCODE); students' PCs build it (about 1 minute)" }
  }
}

# ---- licences and notices ------------------------------------------------------------------------------------------------------------
$lic = "$Oss\license"
foreach ($l in 'LICENSE.yosys', 'LICENSE.abc', 'LICENSE.yosys-slang-plugin', 'LICENSE.iverilog', 'LICENSE.openfpgaloader', 'LICENSE.nextpnr', 'LICENSE.libusb', 'LICENSE.libftdi') {
  if (Test-Path -LiteralPath "$lic\$l") { Copy-Item -LiteralPath "$lic\$l" -Destination "$Out\LICENSES\$l" } else { Warn "licence file $l not found in the suite's license folder" }
}
$fa = Join-Path $ProvenanceDir 'lromor-fpga-assembler__COPYING.txt'
if (Test-Path -LiteralPath $fa) { Copy-Item -LiteralPath $fa -Destination "$Out\LICENSES\LICENSE.fpga-as" } else { Warn 'fpga-as licence (lromor-fpga-assembler__COPYING.txt) not found: pass -ProvenanceDir' }
Copy-Item -LiteralPath "$Repo\licenses\egui-fonts" -Destination "$Out\LICENSES\egui-fonts" -Recurse -Force
# licence texts collected locally on 2026-12-04 (provenance and SHA-256 in licenses\SOURCES.txt)
Get-ChildItem -LiteralPath "$Repo\licenses" -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination "$Out\LICENSES\$($_.Name)" -Force }
Get-ChildItem -LiteralPath "$Repo\licenses" -Directory | Where-Object { $_.Name -ne 'egui-fonts' } | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination "$Out\LICENSES\$($_.Name)" -Recurse -Force }
foreach ($t in @('GPL-3.0.txt', 'GPL-2.0.txt', 'LGPL-2.0.txt', 'LGPL-2.1.txt', 'LGPL-3.0.txt', 'CC0-1.0.txt', 'MPL-2.0.txt', 'GCC-RUNTIME-LIBRARY-EXCEPTION-3.1.txt', 'Apache-2.0.txt', 'RapidJSON-license.txt', 'Boost-1.0.txt', 'LICENSE.hidapi', 'LICENSE.tcl', 'LICENSE.libffi', 'LICENSE.mcfgthread', 'LICENSE.slang', 'LICENSE.fmt', 'LICENSE.json11', 'LICENSE.mingw-w64-runtime', 'SOURCES.txt', 'SOURCE-ARCHIVES.txt', 'abc', 'crates')) { if (-not (Test-Path -LiteralPath "$Out\LICENSES\$t")) { Warn "LICENSES\$t is missing (it is in the repository's licenses\ folder: check -Repo)" } }
# LICENSES\TODO.txt is no longer written (2026-12-17): the internal licence tracking is docs/release/licence-tracking.md (not shipped); NOTICES.md section 5 states the known limitations
# THIRD_PARTY_LICENSES.txt: licence texts of the linked Rust crates; generated now when missing (cargo metadata only, offline)
if (-not (Test-Path -LiteralPath "$Repo\THIRD_PARTY_LICENSES.txt")) { try { & powershell -NoProfile -File "$Repo\similera\tools\gen-third-party-licenses.ps1" | Out-Host } catch { Warn "THIRD_PARTY_LICENSES.txt could not be generated: $($_.Exception.Message)" } }
if (-not (Test-Path -LiteralPath "$Repo\THIRD_PARTY_LICENSES.txt")) { Warn 'THIRD_PARTY_LICENSES.txt is missing: the bundle has no licence texts for the Rust crates' }
foreach ($f in 'LICENSE', 'NOTICE', 'NOTICES.md', 'SOURCE-OFFER.md', 'THIRD_PARTY.md', 'THIRD_PARTY_LICENSES.txt') { if (Test-Path -LiteralPath "$Repo\$f") { Copy-Item -LiteralPath "$Repo\$f" -Destination "$Out\$f" } }

# ---- SOURCES\: source archives of the GPL and LGPL components (author's decision 2026-12-05) and of Eigen (MPL-2.0, 2026-12-06); list: licenses\SOURCE-ARCHIVES.txt --
if (Test-Path -LiteralPath $SourcesDir) {
  New-Item -ItemType Directory -Force -Path "$Out\SOURCES" | Out-Null
  # only the top-level files named in the manifest are shipped (2026-12-16): subfolders (superseded-*, licence-texts-*) and unlisted files never are;
  # a listed file that is missing or has the wrong size is a warning (Test-SourceRows)
  $rows = @(Get-SourceRows)
  [void](Test-SourceRows $rows)
  foreach ($r in $rows) {
    $p = Join-Path $SourcesDir $r.Name
    if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { continue }
    if ($ExcludeLargeSources -and (Get-Item -LiteralPath $p).Length -gt 50MB) { Warn "SOURCES: $($r.Name) left out (-ExcludeLargeSources): do not give this bundle to anyone outside the lab"; continue }
    Copy-Item -LiteralPath $p -Destination "$Out\SOURCES\$($r.Name)"
  }
  Copy-Item -LiteralPath "$Repo\licenses\SOURCE-ARCHIVES.txt" -Destination "$Out\SOURCES\SOURCE-ARCHIVES.txt" -ErrorAction SilentlyContinue
} else { Warn "SOURCES: $SourcesDir not found: this bundle has NO source archives (the GPL and LGPL components then rest on SOURCE-OFFER.md only); see licenses\SOURCE-ARCHIVES.txt" }
if (Test-Path -LiteralPath "$Repo\CHANGELOG.md") { Copy-Item -LiteralPath "$Repo\CHANGELOG.md" -Destination "$Out\CHANGELOG.md" }
$cliLine = if ($Edition -eq 'Lab') { 'Lab edition: there is no command line (similera-cli); everything is done in the window.' } else { 'Command line: similera-cli doctor' }
Set-Content "$Out\README-bundle.txt" (@'
@PRODUCT@ bundle, version @VERSION@ (Nexys A7-100T).
Start: double-click similera.exe (the program finds the tools in the folders next to it; no installation, no PATH, no administrator rights).
First start: the Check Environment page lists what is found. @CLI@
Fast simulation: Verilator (oss\bin\verilator_bin.exe, oss\share\verilator) and the C++ compiler it needs (mingw64\) are included.
Board: a Nexys A7-100T is programmed through FTDI's own driver (the D2XX loader, Settings > Tools and paths > Loader backend: Auto); no driver change. Building and simulating need no board.
Licence: SIMILERA is under the Apache-2.0 licence (LICENSE, NOTICE). Third-party components: NOTICES.md, THIRD_PARTY.md and THIRD_PARTY_LICENSES.txt (Rust crates), LICENSES\ (texts); SOURCES\ holds the source archives of the GPL and LGPL components (SOURCE-ARCHIVES.txt) and SOURCE-OFFER.md the written offer.
'@).Replace('@PRODUCT@', $(if ($Edition -eq 'Lab') { 'SIMILERA Lab' } else { 'SIMILERA' })).Replace('@VERSION@', $fullVersion).Replace('@CLI@', $cliLine)

# ---- checksums, manifest, doctor check -----------------------------------------------------------------------------------------------
$files = Get-ChildItem -LiteralPath $Out -Recurse -File -Force | Where-Object { $_.Name -ne 'SHA256SUMS.txt' }
$sums = foreach ($f in $files) { $rel = $f.FullName.Substring($Out.Length).TrimStart('\'); "{0}  {1}" -f (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLower(), $rel }
Set-Content "$Out\SHA256SUMS.txt" $sums
$parts = [ordered]@{}
foreach ($p in 'oss\bin', 'oss\lib', 'oss\share', 'mingw64', 'xilinx', 'gowin', 'celox', 'data\chipdb', 'data\prjxray-db', 'packs', 'boards', 'templates', 'LICENSES', 'SOURCES') { $parts[$p] = SizeMB "$Out\$p" }
$total = [math]::Round(($files | Measure-Object Length -Sum).Sum / 1MB, 1)
$man = [ordered]@{ built = (Get-Date -Format s); version = $appVersion; edition = $Edition.ToLower(); files = $files.Count; total_mb = $total; parts_mb = $parts; xray_full_mb = $xrayFull; xray_trimmed_mb = $xrayTrim; with_50t = [bool]$With50T; warnings = @($warnings); oss_cad_suite_build = '20261007 (per the suite folder; see NOTICES.md)'; exe_mb = [math]::Round((Get-Item "$Out\similera.exe").Length / 1MB, 1) }
($man | ConvertTo-Json -Depth 5) | Set-Content "$Out\bundle-manifest.json"
Write-Host ("bundle: {0} files, {1} MB unpacked; X-Ray {2} MB (full {3} MB); parts: {4}" -f $files.Count, $total, $xrayTrim, $xrayFull, (($parts.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', '))
$doc = & $CliExe doctor --bundle $Out --no-board 2>&1 | Out-String
$docRc = $LASTEXITCODE
Set-Content "$Out\doctor-at-build.txt" $doc
Write-Host "doctor on the new bundle: exit $docRc (0 = every required check passed)"
if ($docRc -ne 0) { Warn "similera-cli doctor exited $docRc on the new bundle: see doctor-at-build.txt" }

if ($Zip) {
  $zipPath = "$Out.zip"; if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
  $sz = (Get-Command 7z.exe -ErrorAction SilentlyContinue).Source; if (-not $sz) { foreach ($c in "$env:ProgramFiles\7-Zip\7z.exe", "$env:USERPROFILE\scoop\apps\7zip\current\7z.exe") { if (Test-Path -LiteralPath $c) { $sz = $c; break } } }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($sz) { & $sz a -tzip -mx=5 $zipPath "$Out\*" | Out-Null } else { Compress-Archive -Path "$Out\*" -DestinationPath $zipPath -CompressionLevel Optimal }
  $zh = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLower()
  "{0}  {1}" -f $zh, (Split-Path $zipPath -Leaf) | Set-Content "$zipPath.sha256"
  Write-Host ("zip: {0} MB in {1:N0} s with {2}; SHA-256 {3}" -f [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 1), $sw.Elapsed.TotalSeconds, $(if ($sz) { '7-Zip' } else { 'Compress-Archive' }), $zh)
}
if ($Installer) {
  # DEC-121: per-user setup program (Inno Setup); DEC-125: unsigned, published with its SHA-256
  $outDir = Split-Path -Parent ([IO.Path]::GetFullPath($Out))
  $sw = [Diagnostics.Stopwatch]::StartNew()
  & $Iscc /Q "/DAppVersion=$appVersion" "/DEdition=$Edition" "/DSourceDir=$([IO.Path]::GetFullPath($Out))" "/DOutputDir=$outDir" "/DRepoDir=$Repo" "$PSScriptRoot\similera.iss" | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "ISCC exited $LASTEXITCODE" }
  $setup = Join-Path $outDir "SIMILERA-$fullVersion-setup.exe"
  if (-not (Test-Path -LiteralPath $setup)) { throw "setup program not found: $setup" }
  $sh = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLower()
  "{0}  {1}" -f $sh, (Split-Path $setup -Leaf) | Set-Content "$setup.sha256"
  Write-Host ("setup: {0} ({1} MB in {2:N0} s); SHA-256 {3}" -f $setup, [math]::Round((Get-Item -LiteralPath $setup).Length / 1MB, 1), $sw.Elapsed.TotalSeconds, $sh)
}if ($warnings.Count) { Write-Host "$($warnings.Count) warning(s) (also in bundle-manifest.json)" -ForegroundColor Yellow }
exit 0
