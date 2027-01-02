# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# SIMILERA Web (report 78): builds the browser version into a static folder (default similera/target-web/dist): index.html, similera_web.js
# (wasm-bindgen glue) and similera_web_bg.wasm. Needs the wasm32-unknown-unknown target and wasm-bindgen-cli of the same version as the
# wasm-bindgen crate in Cargo.lock (checked here). wasm-opt (binaryen) is used when it is on PATH. Prints the sizes (raw, gzip, brotli).
#   pwsh -File similera\tools\build-web.ps1 [-Out <folder>] [-Profile release|web] [-NoOpt]
param(
    [string]$Out = "",
    [string]$Profile = "web",
    [switch]$NoOpt
)
$ErrorActionPreference = "Stop"
$ws = Split-Path -Parent $PSScriptRoot            # similera/
if (-not $Out) { $Out = Join-Path $ws "target-web\dist" }

# wasm-bindgen CLI must match the crate version in the lock file exactly
$lock = Get-Content (Join-Path $ws "Cargo.lock") -Raw
$m = [regex]::Match($lock, 'name = "wasm-bindgen"\r?\nversion = "([^"]+)"')
if (-not $m.Success) { throw "wasm-bindgen not found in Cargo.lock" }
$want = $m.Groups[1].Value
$have = (& wasm-bindgen --version 2>$null) -replace '^wasm-bindgen\s+', ''
if ($have -ne $want) { throw "wasm-bindgen-cli $want is needed (found '$have'): cargo install wasm-bindgen-cli --version $want --locked" }

# the build PC's folders get neutral names, as in build-release.ps1 (B2-10): Rust puts source paths into panic messages
$repo = Split-Path -Parent $ws
$maps = @("--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$repo=similera")
if ($env:CARGO_HOME) { $maps += "--remap-path-prefix=$env:CARGO_HOME=~/.cargo" }
if ($env:RUSTUP_HOME) { $maps += "--remap-path-prefix=$env:RUSTUP_HOME=~/.rustup" }
$old = $env:RUSTFLAGS
$env:RUSTFLAGS = (@($old) + $maps | Where-Object { $_ }) -join ' '
Push-Location $ws
try {
    $t0 = Get-Date
    cargo build -p similera-web --target wasm32-unknown-unknown --profile $Profile
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $dir = if ($Profile -eq "dev") { "debug" } else { $Profile }
    $wasm = Join-Path $ws "target\wasm32-unknown-unknown\$dir\similera_web.wasm"
    if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
    New-Item -ItemType Directory -Force $Out | Out-Null
    wasm-bindgen --target web --no-typescript --out-dir $Out $wasm
    if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen failed" }
    $bg = Join-Path $Out "similera_web_bg.wasm"
    $opt = Get-Command wasm-opt -ErrorAction SilentlyContinue
    if ($opt -and -not $NoOpt) {
        & $opt.Source -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals -o "$bg.opt" $bg
        if ($LASTEXITCODE -ne 0) { throw "wasm-opt failed" }
        Move-Item -Force "$bg.opt" $bg
        Write-Host "wasm-opt: $($opt.Source)"
    } else { Write-Host "wasm-opt: not used (not on PATH or -NoOpt)" }
    # no shipped file may name the builder's profile folder or repository
    $s = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($bg))
    $n = ([regex]::Matches($s, [regex]::Escape($env:USERPROFILE))).Count + ([regex]::Matches($s, [regex]::Escape($repo))).Count
    if ($n) { throw "similera_web_bg.wasm still contains $n build-PC path(s)" }
    Write-Host "similera_web_bg.wasm: no build-PC path"
    Copy-Item (Join-Path $ws "web\index.html") $Out
    # boot.js with the program's size, for the progress bar of the loading screen (after wasm-opt)
    $boot = [IO.File]::ReadAllText((Join-Path $ws "web\boot.js")); $sized = $boot.Replace("const APP_BYTES = 0;", "const APP_BYTES = $((Get-Item $bg).Length);")
    if ($sized -eq $boot) { throw "boot.js: APP_BYTES not found" }
    [IO.File]::WriteAllText((Join-Path $Out "boot.js"), $sized, (New-Object System.Text.UTF8Encoding($false)))   # the page's start-up script (no inline script: CSP)
    # the Web edition's icon (same-origin files, img-src 'self'; made by assets/logo/tools/build_app_icons.py)
    foreach ($f in "favicon.svg", "favicon.ico", "apple-touch-icon.png") { Copy-Item (Join-Path $ws "web\$f") $Out }
    # a pre-release (a version with "-") says so: name of the page, a line on the loading screen, icons with ALPHA or BETA, not for search engines.
    # prepare-web.ps1 reads data-stage and refuses to put such a page at the address of the released one.
    $ver = [regex]::Match((Get-Content (Join-Path $ws "web\Cargo.toml") -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    if ($ver -match '-') {
        $stage = if ($ver -match '-alpha') { "Alpha" } else { "Beta" }; $lc = $stage.ToLower()
        Copy-Item (Join-Path $ws "web\favicon-$lc.ico") (Join-Path $Out "favicon.ico") -Force
        Copy-Item (Join-Path $ws "web\apple-touch-icon-$lc.png") (Join-Path $Out "apple-touch-icon.png") -Force
        Remove-Item (Join-Path $Out "favicon.svg")
        $page = [IO.File]::ReadAllText((Join-Path $Out "index.html"))
        foreach ($r in @('<html lang="en">', "<html lang=`"en`" data-stage=`"$lc`">"),
                       @('<title>SIMILERA Web</title>', "<title>SIMILERA Web $stage</title>`n<meta name=`"robots`" content=`"noindex`">"),
                       @('<link rel="icon" type="image/svg+xml" href="favicon.svg">', ''),
                       @('<div id="similera_bar"', "<p style=`"margin:0;color:#ffb27a;font:600 16px/1.5 system-ui,sans-serif;text-align:center`">$stage test version $ver. Its projects are kept apart from SIMILERA Web.</p><div id=`"similera_bar`"")) {
            if (-not $page.Contains($r[0])) { throw "index.html: '$($r[0])' not found" }
            $page = $page.Replace($r[0], $r[1])
        }
        [IO.File]::WriteAllText((Join-Path $Out "index.html"), $page, (New-Object System.Text.UTF8Encoding($false)))
        Write-Host "pre-release page: SIMILERA Web $stage, $ver"
    }
    # loading screen: the animated full logo (dark variant), without its script (CSP: no script in SVG; an <img> would not run it anyway),
    # looping (its last frame equals its first, assets/logo/README.md); its own prefers-reduced-motion rule gives the still logo
    $logo = [IO.File]::ReadAllText((Join-Path (Split-Path -Parent $ws) "assets\logo\similera-logo-animated-dark.svg"))
    $logo = [regex]::Replace($logo, '<script>.*?</script>', '', [Text.RegularExpressions.RegexOptions]::Singleline)
    if ($logo -match '<script' -or ([regex]::Matches($logo, '</style>')).Count -ne 1) { throw "unexpected structure of similera-logo-animated-dark.svg" }
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    # still copy for prefers-reduced-motion, chosen by the page (<picture media>): a media query inside an SVG image is not relied on
    $still = $logo.Replace('class="sl sl-play"', 'class="sl"')
    if ($still -eq $logo) { throw "similera-logo-animated-dark.svg: class sl-play not found" }
    [IO.File]::WriteAllText((Join-Path $Out "loading-logo-still.svg"), $still, $utf8)
    $logo = $logo.Replace('</style>', '.sl-play *{animation-iteration-count:infinite!important}</style>')
    [IO.File]::WriteAllText((Join-Path $Out "loading-logo.svg"), $logo, $utf8)
    # a single file must stay under Cloudflare's 25 MiB per-file limit (deploy-and-storage.md 1a)
    $big = Get-ChildItem $Out -File -Recurse | Where-Object { $_.Length -gt 25MB }
    if ($big) { throw "over 25 MiB: $($big.Name -join ', ')" }

    # sizes: raw, gzip and brotli (optimal), as a web server would send them
    Add-Type -AssemblyName System.IO.Compression
    function Get-Packed([byte[]]$b, [string]$kind) {
        $ms = New-Object System.IO.MemoryStream
        $z = if ($kind -eq "gzip") { New-Object System.IO.Compression.GZipStream($ms, [System.IO.Compression.CompressionLevel]::SmallestSize) }
             else { New-Object System.IO.Compression.BrotliStream($ms, [System.IO.Compression.CompressionLevel]::SmallestSize) }
        $z.Write($b, 0, $b.Length); $z.Dispose(); return $ms.ToArray().Length
    }
    "{0,-26} {1,12} {2,12} {3,12}" -f "file", "raw bytes", "gzip", "brotli"
    foreach ($f in Get-ChildItem $Out -File) {
        $b = [IO.File]::ReadAllBytes($f.FullName)
        "{0,-26} {1,12} {2,12} {3,12}" -f $f.Name, $b.Length, (Get-Packed $b "gzip"), (Get-Packed $b "brotli")
    }
    "built in {0:N0} s into {1}" -f ((Get-Date) - $t0).TotalSeconds, $Out
} finally { $env:RUSTFLAGS = $old; Pop-Location }
