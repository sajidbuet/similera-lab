# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# SIMILERA Web (report 78): builds the simulation Worker into <dist>/flow (default similera/target-web/dist/flow): similera_webflow.js and
# similera_webflow_bg.wasm (crate webflow, wasm-bindgen --target web), the JavaScript of web/js (flow-worker.js, flow-client.js, host.js,
# icarus.js, minwasi.js, pack.js, live.js) and, through build-icarus-wasm.ps1, icarus/ivlpp.wasm, ivl.wasm, vvp.wasm. Run it after build-web.ps1
# (which empties the dist folder). Prints the sizes (raw, gzip, brotli).
#   pwsh -File similera\tools\build-webflow.ps1 [-Dist <folder>] [-Profile release|web] [-IcarusFrom <dir>] [-CeloxFrom <folder>]
# -CeloxFrom (trial, report 83): the folder made by gen-fast-licenses.mjs (celox.wasm, LICENSES.txt, SOURCE.txt, source\); it also puts the fast
# live engine into flow\fast. Without it the choice SimileraWeb is greyed out and
# every live run goes to Icarus. 
param(
    [string]$Dist = "",
    [string]$Profile = "web",
    [string]$IcarusFrom = "C:\Research\similera-icarus-wasm\out\stripped",
    [string]$CeloxFrom = ""
)
$ErrorActionPreference = "Stop"
$ws = Split-Path -Parent $PSScriptRoot            # similera/
if (-not $Dist) { $Dist = Join-Path $ws "target-web\dist" }
$out = Join-Path $Dist "flow"
$lock = Get-Content (Join-Path $ws "Cargo.lock") -Raw
$want = [regex]::Match($lock, 'name = "wasm-bindgen"\r?\nversion = "([^"]+)"').Groups[1].Value
$have = (& wasm-bindgen --version 2>$null) -replace '^wasm-bindgen\s+', ''
if ($have -ne $want) { throw "wasm-bindgen-cli $want is needed (found '$have')" }
# the build PC's folders get neutral names, as in build-release.ps1 (B2-10): Rust puts source paths into panic messages
$repo = Split-Path -Parent $ws
$maps = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$repo=similera")
if ($env:CARGO_HOME) { $maps += "--remap-path-prefix=$env:CARGO_HOME=~/.cargo" }
if ($env:RUSTUP_HOME) { $maps += "--remap-path-prefix=$env:RUSTUP_HOME=~/.rustup" }
$old = $env:RUSTFLAGS
$env:RUSTFLAGS = (@($old) + $maps | Where-Object { $_ }) -join ' '
Push-Location $ws
try {
    cargo build -p similera-webflow --target wasm32-unknown-unknown --profile $Profile
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $dir = if ($Profile -eq "dev") { "debug" } else { $Profile }
    New-Item -ItemType Directory -Force $out | Out-Null
    wasm-bindgen --target web --no-typescript --out-dir $out (Join-Path $ws "target\wasm32-unknown-unknown\$dir\similera_webflow.wasm")
    if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen failed" }
    # no shipped file may name the builder's profile folder or repository
    $s = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $out "similera_webflow_bg.wasm")))
    $n = ([regex]::Matches($s, [regex]::Escape($env:USERPROFILE))).Count + ([regex]::Matches($s, [regex]::Escape($repo))).Count
    if ($n) { throw "similera_webflow_bg.wasm still contains $n build-PC path(s)" }
    Write-Host "similera_webflow_bg.wasm: no build-PC path"
    foreach ($f in "flow-worker.js", "flow-client.js", "host.js", "icarus.js", "minwasi.js", "pack.js", "live.js") { Copy-Item (Join-Path $ws "web\js\$f") $out -Force }
    $fast = Join-Path $out "fast"
    if (Test-Path $fast) { Remove-Item -Recurse -Force $fast }
    if ($CeloxFrom) {
        New-Item -ItemType Directory -Force $fast | Out-Null
        Copy-Item (Join-Path $ws "web\js\fast\*.js") $fast
        foreach ($f in "celox.wasm", "LICENSES.txt", "SOURCE.txt", "source") { Copy-Item (Join-Path $CeloxFrom $f) $fast -Recurse }
        if ((Get-Item (Join-Path $fast "celox.wasm")).Length -gt 25MB) { throw "celox.wasm is over 25 MiB" }
        $s = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $fast "celox.wasm")))
        $n = ([regex]::Matches($s, [regex]::Escape($env:USERPROFILE))).Count + ([regex]::Matches($s, [regex]::Escape($repo))).Count
        if ($n) { throw "celox.wasm contains $n build-PC path(s): build it with --remap-path-prefix" }
    }
    # what this build has: the page shows SimileraWeb's loading with this size (0: not in this build)
    $n = if ($CeloxFrom) { (Get-Item (Join-Path $fast "celox.wasm")).Length } else { 0 }
    [IO.File]::WriteAllText((Join-Path $out "parts.json"), "{`"fast`":$n}`n", (New-Object System.Text.UTF8Encoding($false)))
    & (Join-Path $PSScriptRoot "build-icarus-wasm.ps1") -From $IcarusFrom -Out (Join-Path $out "icarus")
    Add-Type -AssemblyName System.IO.Compression
    function Get-Packed([byte[]]$b, [string]$kind) {
        $ms = New-Object System.IO.MemoryStream
        $z = if ($kind -eq "gzip") { New-Object System.IO.Compression.GZipStream($ms, [System.IO.Compression.CompressionLevel]::SmallestSize) }
             else { New-Object System.IO.Compression.BrotliStream($ms, [System.IO.Compression.CompressionLevel]::SmallestSize) }
        $z.Write($b, 0, $b.Length); $z.Dispose(); return $ms.ToArray().Length
    }
    "{0,-30} {1,12} {2,12} {3,12}" -f "file", "raw bytes", "gzip", "brotli"
    foreach ($f in Get-ChildItem $out -File -Recurse) {
        $b = [IO.File]::ReadAllBytes($f.FullName)
        "{0,-30} {1,12} {2,12} {3,12}" -f $f.FullName.Substring($out.Length + 1), $b.Length, (Get-Packed $b "gzip"), (Get-Packed $b "brotli")
    }
} finally { $env:RUSTFLAGS = $old; Pop-Location }
