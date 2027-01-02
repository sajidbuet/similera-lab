# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# SIMILERA Web (report 78): writes the licence page of the web build and the files it links to, into -Out (a web dist or staging folder):
#   web-licenses.html                       the page (static HTML, no script: the web CSP allows no inline script)
#   licenses/LICENSE-SIMILERA.txt, NOTICE-SIMILERA.txt   SIMILERA's Apache-2.0 licence and NOTICE (repository LICENSE, NOTICE)
#   licenses/third-party-licenses-rust.txt  licence texts of the Rust crates compiled into the two wasm modules (gen-third-party-licenses.ps1,
#                                            target wasm32-unknown-unknown, roots similera-web and similera-webflow)
#   licenses/egui-fonts/*                   the fonts embedded through epaint_default_fonts (repository licenses/egui-fonts/)
#   with -WithIcarus also:
#   licenses/GPL-2.0.txt                    (repository licenses/GPL-2.0.txt)
#   sources/icarus/                         the corresponding source of the Icarus Verilog wasm files: the tarball (-IcarusTarball, SHA-256
#                                            checked), icarus-wasi.patch and the build scripts of docs/research/measurements/web-plan/s1-icarus/
#   with -CeloxFrom <dist>/flow/fast also (the simulator Celox of the live board runs):
#   licenses/celox-LICENSES.txt, sources/celox/   the files gen-fast-licenses.mjs put beside celox.wasm (its SHA-256 is checked against SOURCE.txt)
# The crate list comes from `cargo metadata --offline` (features are resolved for the whole workspace, so the list may name a crate that the
# wasm build does not link: it errs on the side of listing). Not a legal review.
#   pwsh -File similera\tools\gen-web-licenses.ps1 -Out <folder> [-WithIcarus] [-IcarusTarball <iverilog-633cc63a1a8f.tar.gz>] [-CeloxFrom <folder>] [-Version 1.0.0]
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [switch]$WithIcarus,
    [string]$IcarusTarball = "$env:LOCALAPPDATA\Programs\similera-lab\SOURCES\iverilog-633cc63a1a8f.tar.gz",
    [string]$CeloxFrom = "",
    [string]$Version = ""
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$ws = Join-Path $repo "similera"
$icarusSha = "01795fd50c1c2865e10aa400c0351ced6a84902e902bb3047e61f3150fc235fe"   # licenses/SOURCE-ARCHIVES.txt
if (-not $Version) { $Version = [regex]::Match((Get-Content (Join-Path $ws "web\Cargo.toml") -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value }
New-Item -ItemType Directory -Force $Out | Out-Null
$lic = Join-Path $Out "licenses"
New-Item -ItemType Directory -Force $lic, (Join-Path $lic "egui-fonts") | Out-Null
Copy-Item (Join-Path $repo "LICENSE") (Join-Path $lic "LICENSE-SIMILERA.txt") -Force
Copy-Item (Join-Path $repo "NOTICE") (Join-Path $lic "NOTICE-SIMILERA.txt") -Force
Get-ChildItem (Join-Path $repo "licenses\egui-fonts") -File | Copy-Item -Destination (Join-Path $lic "egui-fonts") -Force

# Rust crates: the licence texts file, then the table parsed from it (one source for both)
$rustTxt = Join-Path $lic "third-party-licenses-rust.txt"
$genOut = & (Join-Path $PSScriptRoot "gen-third-party-licenses.ps1") -Platform wasm32-unknown-unknown -RootPackages @("similera-web", "similera-webflow") `
    -Label "the SIMILERA Web WebAssembly modules (similera_web_bg.wasm, flow/similera_webflow_bg.wasm)" -Out $rustTxt
if ($LASTEXITCODE -ne 0) { throw "gen-third-party-licenses.ps1 failed (exit $LASTEXITCODE): $genOut" }
$crates = @(); $cur = $null
foreach ($line in [IO.File]::ReadAllLines($rustTxt)) {
    if ($line -match '^Crate: (\S+) (\S+)$') { $cur = [ordered]@{ name = $Matches[1]; version = $Matches[2]; license = ""; repo = "" }; $crates += $cur }
    elseif ($cur -and $line -match '^Licence field \(Cargo\.toml\): (.+)$') { $cur.license = $Matches[1] }
    elseif ($cur -and $line -match '^Repository \(Cargo\.toml\): (.+)$') { $cur.repo = $Matches[1] }
}
if (-not $crates.Count) { throw "no crates parsed from $rustTxt" }
function Get-HtmlText([string]$s) { [Net.WebUtility]::HtmlEncode($s) }
$rows = ($crates | ForEach-Object {
    $r = if ($_.repo -match '^https://') { "<a href=""$(Get-HtmlText $_.repo)"">$(Get-HtmlText $_.repo)</a>" } else { Get-HtmlText $_.repo }
    "<tr><td>$(Get-HtmlText $_.name)</td><td>$(Get-HtmlText $_.version)</td><td>$(Get-HtmlText $_.license)</td><td>$r</td></tr>"
}) -join "`n"

# Digilent MIT notice (board pin data compiled into the GUI module), verbatim from NOTICES.md
$digilent = (Select-String -Path (Join-Path $repo "NOTICES.md") -Pattern '^\*\*MIT License, Copyright \(c\) 2017 Digilent\.\*\*').Line
if (-not $digilent) { throw "Digilent MIT notice not found in NOTICES.md" }
$digilent = Get-HtmlText (($digilent -replace '\*\*', '') -replace '\s*\(The standard MIT text.*$', '')
# Project Apicula MIT notice (the Gowin tile map compiled into the GUI module), verbatim from NOTICES.md
$apicula = (Select-String -Path (Join-Path $repo "NOTICES.md") -Pattern '^\*\*MIT License, Copyright \(c\) 2019 Pepijn de Vos').Line
if (-not $apicula) { throw "Project Apicula MIT notice not found in NOTICES.md" }
$apicula = Get-HtmlText (($apicula -replace '\*\*', '') -replace '\s*\(The standard MIT text.*$', '')

$icarus = ""
if ($WithIcarus) {
    Copy-Item (Join-Path $repo "licenses\GPL-2.0.txt") (Join-Path $lic "GPL-2.0.txt") -Force
    $src = Join-Path $Out "sources\icarus"
    New-Item -ItemType Directory -Force $src | Out-Null
    if (-not (Test-Path -LiteralPath $IcarusTarball)) { throw "Icarus source tarball not found: $IcarusTarball (the GPL needs it next to the wasm files; pass -IcarusTarball)" }
    $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $IcarusTarball).Hash.ToLower()
    if ($h -ne $icarusSha) { throw "$IcarusTarball has SHA-256 $h, licenses/SOURCE-ARCHIVES.txt says $icarusSha" }
    Copy-Item -LiteralPath $IcarusTarball (Join-Path $src "iverilog-633cc63a1a8f.tar.gz") -Force
    $rec = Join-Path $repo "docs\research\measurements\web-plan\s1-icarus"
    foreach ($f in "icarus-wasi.patch", "00-all.sh", "01-configure.sh", "02-make.sh", "03-link.sh", "gperf_sub.py") { Copy-Item (Join-Path $rec $f) (Join-Path $src $f) -Force }
    $icarus = @"
<!-- icarus:begin -->
<h2 id="icarus">Icarus Verilog (the simulator)</h2>
<p>The files <code>flow/icarus/ivlpp.wasm</code>, <code>ivl.wasm</code> and <code>vvp.wasm</code> are Icarus Verilog, a separate program, built
for WebAssembly (wasm32-wasip1, WASI SDK 35.0) and run by SIMILERA's JavaScript host in a Web Worker. They are not part of SIMILERA's own code
and are not covered by its Apache-2.0 licence.</p>
<ul>
<li>Licence: <strong>GNU General Public License, version 2 or (at your option) any later version</strong> (GPL-2.0-or-later, from the Icarus
source file headers). Text: <a href="licenses/GPL-2.0.txt">licenses/GPL-2.0.txt</a>.</li>
<li>Version: Icarus Verilog git revision <code>633cc63a1a8fe10c749d858f90e494eaa29ad13e</code> (the same revision as the simulator in the desktop
SIMILERA), <strong>modified</strong> for WebAssembly by the patch below (a static table of the VPI modules and the code generator instead of
loading them from files; no <code>popen</code>).</li>
<li>Linked into the three files: wasi-libc (WASI SDK 35.0, commit <code>1b72a152edb3</code>; licensed Apache-2.0 WITH LLVM-exception OR
Apache-2.0 OR MIT, with parts under CC0-1.0 (dlmalloc), BSD-2-Clause (cloudlibc), MIT (musl) and BSD-3-Clause (musl-fts), according to the
wasi-libc LICENSE file on its main branch: <a href="https://github.com/WebAssembly/wasi-libc/blob/main/LICENSE">github.com/WebAssembly/wasi-libc</a>)
and libc++ of LLVM (commit <code>5b10d2d74929</code>; Apache-2.0 WITH LLVM-exception, LLVM's licence).</li>
</ul>
<h3>Corresponding source</h3>
<p>The complete corresponding source is offered here, from the same place as the program:</p>
<ul>
<li><a href="sources/icarus/iverilog-633cc63a1a8f.tar.gz">sources/icarus/iverilog-633cc63a1a8f.tar.gz</a>: the Icarus Verilog source
(SHA-256 <code>$icarusSha</code>; the file also shipped in <code>SOURCES\</code> of the desktop SIMILERA).</li>
<li><a href="sources/icarus/icarus-wasi.patch">sources/icarus/icarus-wasi.patch</a>: the changes made for WebAssembly (apply with <code>patch -p1</code>).</li>
<li>The build scripts: <a href="sources/icarus/00-all.sh">00-all.sh</a>, <a href="sources/icarus/01-configure.sh">01-configure.sh</a>,
<a href="sources/icarus/02-make.sh">02-make.sh</a>, <a href="sources/icarus/03-link.sh">03-link.sh</a> and
<a href="sources/icarus/gperf_sub.py">gperf_sub.py</a> (run in MSYS2 bash with WASI SDK 35.0, release <code>wasi-sdk-35</code> of
<a href="https://github.com/WebAssembly/wasi-sdk">github.com/WebAssembly/wasi-sdk</a>).</li>
</ul>
<h3>Written offer</h3>
<p>The offer below is section 3 of <code>SOURCE-OFFER.md</code> of the desktop SIMILERA, unchanged (approved by the author on 2026-12-16; used for
the web version by the author's decision of 2026-12-23). For this web version, "the bundle" means the program files served from this site, and
"the components in section 2" means the Icarus Verilog files listed above, whose complete corresponding source is in
<a href="sources/icarus/">sources/icarus/</a>.</p>
<blockquote>
<p>For at least <strong>three years from the date the bundle was distributed to you</strong>, SIMILERA's author will give anyone who possesses the
object code the complete corresponding source code of the components in section 2, also when the source archives are missing from the copy you
received. Requests are answered at no charge with a download link (access to the source from a network server, GPL-3.0 section 6(b)). On
request, the source is supplied on a physical medium customarily used for software interchange, for a charge no more than the cost of physically
performing the distribution (GPL-2.0 section 3(b), GPL-3.0 section 6(b)). Requests: https://sajidlab.org/similera/#contact (mailto link,
me@sajid.bd). If you received the object code with this offer from someone else, GPL-2.0 section 3(c) and GPL-3.0 section 6(c) let you pass it
on to others, non-commercially (and, under GPL-3.0, only occasionally), the same way.</p>
</blockquote>
<!-- icarus:end -->
"@
}

$celox = ""
if ($CeloxFrom) {
    $srcTxt = Join-Path $CeloxFrom "SOURCE.txt"
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $CeloxFrom "celox.wasm")).Hash.ToLower()
    if (-not (Select-String -LiteralPath $srcTxt -SimpleMatch "sha256 $sha" -Quiet)) { throw "SOURCE.txt in $CeloxFrom does not belong to its celox.wasm" }
    $cs = Join-Path $Out "sources\celox"
    New-Item -ItemType Directory -Force (Join-Path $cs "source") | Out-Null
    Copy-Item -LiteralPath (Join-Path $CeloxFrom "LICENSES.txt") (Join-Path $lic "celox-LICENSES.txt") -Force
    Copy-Item -LiteralPath $srcTxt $cs -Force
    $files = @(Get-ChildItem -LiteralPath (Join-Path $CeloxFrom "source") -File | Sort-Object Name)
    if (@($files | Where-Object Extension -eq ".crate").Count -ne 4) { throw "expected the source of four MPL-2.0 packages in $CeloxFrom\source" }
    $files | Copy-Item -Destination (Join-Path $cs "source") -Force
    $links = ($files | ForEach-Object { "<a href=""sources/celox/source/$($_.Name)"">$($_.Name)</a>" }) -join ",`n"
    $celox = @"
<!-- celox:begin -->
<h2 id="celox">Celox (a simulator of the live board runs)</h2>
<p>The file <code>flow/fast/celox.wasm</code> is <a href="https://github.com/celox-sim/celox">Celox</a> 0.19.0 (commit <code>93c36b5</code>),
<strong>modified</strong>, with a small wrapper written for SIMILERA.</p>
<ul>
<li>Licence of Celox: MIT OR Apache-2.0. All packages in the file, with their licences and notices:
<a href="licenses/celox-LICENSES.txt">licenses/celox-LICENSES.txt</a>.</li>
<li>Four packages are under the <strong>Mozilla Public License 2.0</strong> and are used unchanged: <code>imbl</code>, <code>imbl-sized-chunks</code>,
<code>indent</code> and <code>option-ext</code>. Their source is offered here as <code>.crate</code> files (each is a <code>.tar.gz</code> archive).</li>
<li>What the file was made from: <a href="sources/celox/SOURCE.txt">sources/celox/SOURCE.txt</a>. Source files:
$links.</li>
</ul>
<!-- celox:end -->
"@
}

$html = @"
<!DOCTYPE html>
<!-- Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0. -->
<!-- Generated by similera/tools/gen-web-licenses.ps1; do not edit by hand. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>SIMILERA Web $(Get-HtmlText $Version): licences</title>
<style>
  body { font: 16px/1.55 system-ui, sans-serif; max-width: 60rem; margin: 0 auto; padding: 1.5rem 1rem 3rem; color: #1b1d21; background: #fbfbfc; }
  @media (prefers-color-scheme: dark) { body { color: #dcdee3; background: #1e1f22; } a { color: #8ab4f8; } th { background: #2a2c31; } td, th { border-color: #3a3d44; } }
  h1 { font-size: 1.6rem; line-height: 1.25; } h2 { font-size: 1.25rem; margin-top: 2rem; } h3 { font-size: 1.05rem; }
  code { font-size: .92em; overflow-wrap: anywhere; }
  .scroll { overflow-x: auto; } table { border-collapse: collapse; width: 100%; font-size: .9rem; }
  td, th { border: 1px solid #d0d3da; padding: .25rem .45rem; text-align: left; vertical-align: top; overflow-wrap: anywhere; }
  th { background: #eef0f4; }
</style>
</head>
<body>
<main>
<h1>SIMILERA Web $(Get-HtmlText $Version): licences</h1>
<p><a href="./">Back to SIMILERA Web</a> &middot; <a href="https://sajidlab.org/similera/">SIMILERA project page</a></p>

<h2 id="similera">SIMILERA</h2>
<p>Copyright (c) 2026 Sajid Muhaimin Choudhury. SIMILERA's own code (the window, the project tools, the simulation driver and the JavaScript
of this page) is licensed under the <strong>Apache License, Version 2.0</strong>: <a href="licenses/LICENSE-SIMILERA.txt">licence text</a>,
<a href="licenses/NOTICE-SIMILERA.txt">NOTICE</a>. Source: <a href="https://github.com/sajidbuet/similera-lab">github.com/sajidbuet/similera-lab</a>.</p>
<p><strong>Name and logo.</strong> The SIMILERA name, wordmark, emblem, animated logo and icon are the author's artwork, all rights reserved,
and are not licensed under Apache-2.0. They may be displayed as part of an unmodified SIMILERA; the name and the logo are not licensed for any
other use.</p>
$icarus
$celox
<h2 id="crates">Rust crates compiled into the WebAssembly modules</h2>
<p>The two modules <code>similera_web_bg.wasm</code> (the window) and <code>flow/similera_webflow_bg.wasm</code> (the simulation Worker) contain
these $($crates.Count) open-source crates. Each keeps its own licence; the licence field is as the crate states it in its <code>Cargo.toml</code>.
Full licence and notice texts: <a href="licenses/third-party-licenses-rust.txt">licenses/third-party-licenses-rust.txt</a>.</p>
<div class="scroll"><table>
<thead><tr><th>Crate</th><th>Version</th><th>Licence</th><th>Repository</th></tr></thead>
<tbody>
$rows
</tbody>
</table></div>

<h2 id="fonts">Fonts</h2>
<p>The window's built-in fonts come with egui (crate <code>epaint_default_fonts</code>): Hack (MIT; Bitstream Vera licence for the Vera parts),
Ubuntu-Light (Ubuntu Font Licence 1.0), Noto Emoji (SIL Open Font License 1.1) and emoji-icon-font (MIT, Copyright (c) 2014 John Slegers).
Texts: <a href="licenses/egui-fonts/Hack-Regular.txt">Hack</a>, <a href="licenses/egui-fonts/UFL.txt">UFL</a>,
<a href="licenses/egui-fonts/OFL.txt">OFL</a>, <a href="licenses/egui-fonts/emoji-icon-font-mit-license.txt">emoji-icon-font</a>,
<a href="licenses/egui-fonts/egui-icons.txt">egui-icons</a>.</p>

<h2 id="data">Board data</h2>
<p>The Nexys A7 pin names and I/O standards in the window come from the master XDC of Digilent's
<a href="https://github.com/Digilent/digilent-xdc">digilent-xdc</a> repository (commit <code>c8644a9fe31cc803789643124545d56b3bef4600</code>).
SIMILERA is not affiliated with or endorsed by Digilent.</p>
<p>$digilent</p>
<p>The maps of the Gowin GW1N-9C, GW2A-18C, GW1NS-4 and GW1NZ-1 chips in the Device View come from the chip data of <a href="https://github.com/YosysHQ/apicula">Project Apicula</a>.
SIMILERA is not affiliated with or endorsed by Gowin Semiconductor.</p>
<p>$apicula</p>
</main>
</body>
</html>
"@
[IO.File]::WriteAllText((Join-Path $Out "web-licenses.html"), $html.Replace("`r`n", "`n"), (New-Object Text.UTF8Encoding($false)))
"web-licenses.html written to $Out ($($crates.Count) crates$(if ($WithIcarus) { ', Icarus section and sources/icarus/' })$(if ($CeloxFrom) { ', Celox section and sources/celox/' }))"
