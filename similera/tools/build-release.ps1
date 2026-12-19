# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# B2-10 (author 2026-12-19): the release builds of SIMILERA (full and Lab) with the build PC's folders mapped to neutral names, so the shipped
# programs do not carry the builder's user name or folders (Rust puts source paths into panic messages). Mapped: the user profile (cargo
# registry, rustup toolchain) to `~`, and the repository to `similera`. Separate target folders keep the ordinary development builds as they are.
# Usage: pwsh -File similera\tools\build-release.ps1 [-Edition Full|Lab|Both]
# Output: similera\target-release\release (full: similera.exe, similera-cli.exe) and similera\target-release-lab\release (Lab: similera.exe).
param([ValidateSet('Full', 'Lab', 'Both')][string]$Edition = 'Both')
$ErrorActionPreference = 'Stop'
$ws = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$repo = (Resolve-Path (Join-Path $ws '..')).Path
$maps = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$repo=similera")
if ($env:CARGO_HOME) { $maps += "--remap-path-prefix=$env:CARGO_HOME=~/.cargo" }
if ($env:RUSTUP_HOME) { $maps += "--remap-path-prefix=$env:RUSTUP_HOME=~/.rustup" }
$old = $env:RUSTFLAGS
$env:RUSTFLAGS = (@($old) + $maps | Where-Object { $_ }) -join ' '
Push-Location $ws
try {
    if ($Edition -in 'Full', 'Both') {
        cargo build --release --target-dir target-release
        if ($LASTEXITCODE) { throw "full build failed ($LASTEXITCODE)" }
    }
    if ($Edition -in 'Lab', 'Both') {
        cargo build --release --features lab --target-dir target-release-lab
        if ($LASTEXITCODE) { throw "Lab build failed ($LASTEXITCODE)" }
    }
    # the check: no shipped program may name the builder's profile folder
    $exes = @()
    if ($Edition -in 'Full', 'Both') { $exes += 'target-release\release\similera.exe', 'target-release\release\similera-cli.exe' }
    if ($Edition -in 'Lab', 'Both') { $exes += 'target-release-lab\release\similera.exe' }
    $needle = [Text.Encoding]::ASCII.GetBytes($env:USERPROFILE)
    foreach ($e in $exes) {
        $s = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $ws $e)))
        $n = ([regex]::Matches($s, [regex]::Escape($env:USERPROFILE))).Count + ([regex]::Matches($s, [regex]::Escape($repo))).Count
        if ($n) { throw "$e still contains $n build-PC path(s)" }
        Write-Host "$e : no build-PC path"
    }
} finally { $env:RUSTFLAGS = $old; Pop-Location }
