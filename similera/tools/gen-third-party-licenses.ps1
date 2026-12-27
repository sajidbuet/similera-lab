# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Collects the licence, copying and notice files of every Rust crate that is LINKED into similera.exe into one file, THIRD_PARTY_LICENSES.txt.
# Usage (from anywhere):  powershell -File similera\tools\gen-third-party-licenses.ps1 [-Out <file>]
# Method: `cargo metadata --offline --filter-platform x86_64-pc-windows-gnu` (no build, no network); start at the packages "similera" and
# "similera-core", follow NORMAL dependency edges only (dev and build edges are not followed), skip proc-macro crates (they run in the compiler
# and are not part of the program). Each crate's LICENSE*, COPYING*, NOTICE*, UNLICENSE* and LICENCE* files are read from the crate's folder in the
# Cargo registry source (next to its Cargo.toml). Identical texts (SHA-256 of the bytes) are printed once and referenced afterwards.
# Crates without any such file are listed at the end for manual handling; no text is invented. NOTICE files (Apache-2.0 section 4(d)) are always reproduced.
# Override table (added 2026-12-06, author's decision on docs/research/58 item 7a, options 1, 1a, 2 and 3): for crates whose published package
# has no licence file, the upstream texts are stored in licenses\crates\ and listed below with the URL at the commit the crate was published from
# (its .cargo_vcs_info.json) and the SHA-256 of the stored file. A row applies only to the exact crate version; the stored file must have the
# listed SHA-256 (checked on every run, exit 4 otherwise). For these crates the distinct "Copyright" lines of their .rs sources are also printed.
# Not a legal review. Exit code 2 when some crate has no licence file and no override row; exit 4 when an override file is missing or its hash differs.
# -Platform/-RootPackages/-Label (added 2026-12-23 for SIMILERA Web): another target and other root packages; the defaults give the desktop file unchanged.
#   powershell -File similera\tools\gen-third-party-licenses.ps1 -Platform wasm32-unknown-unknown -RootPackages similera-web -Label 'the SIMILERA Web WebAssembly module (similera_web_bg.wasm)' -Out <file>
param([string]$Out, [string]$Platform = 'x86_64-pc-windows-gnu', [string[]]$RootPackages = @('similera', 'similera-core'), [string]$Label = 'similera.exe')
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
# crate@version[,crate@version...] | file under licenses\crates\ | upstream URL at the commit (read 2026-12-06) | SHA-256 of the stored file
$overrideTable = @'
accesskit@0.25.2,accesskit_consumer@0.39.2,accesskit_windows@0.35.2 | accesskit\LICENSE-MIT | https://raw.githubusercontent.com/AccessKit/accesskit/f3026222559c7f5f46d8f25cb7404de68eb149f0/LICENSE-MIT | 23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3
accesskit@0.25.2,accesskit_consumer@0.39.2,accesskit_windows@0.35.2,accesskit_winit@0.34.2 | accesskit\LICENSE-APACHE | https://raw.githubusercontent.com/AccessKit/accesskit/f3026222559c7f5f46d8f25cb7404de68eb149f0/LICENSE-APACHE | 62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a
accesskit@0.25.2,accesskit_consumer@0.39.2,accesskit_windows@0.35.2 | accesskit\LICENSE.chromium | https://raw.githubusercontent.com/AccessKit/accesskit/f3026222559c7f5f46d8f25cb7404de68eb149f0/LICENSE.chromium | 845022e0c1db1abb41a6ba4cd3c4b674ec290f3359d9d3c78ae558d4c0ed9308
accesskit@0.25.2,accesskit_consumer@0.39.2,accesskit_windows@0.35.2 | accesskit\AUTHORS | https://raw.githubusercontent.com/AccessKit/accesskit/f3026222559c7f5f46d8f25cb7404de68eb149f0/AUTHORS | 3bab8c36f6a85657504aaefb37c7ff34e29b8c917290f3d28a1f0920c992e502
ecolor@0.38.0,eframe@0.38.0,egui@0.38.0,egui_glow@0.38.0,egui-winit@0.38.0,emath@0.38.0,epaint@0.38.0,epaint_default_fonts@0.38.0,egui_extras@0.38.0 | egui\LICENSE-MIT | https://raw.githubusercontent.com/emilk/egui/21a8dcf42b84f2e8cbdcfd8b2b414488535d0d67/LICENSE-MIT | 95ca92f5f8ea5231f1580b3a2a799e8260af3114b900e1def5355a7f44bcf60c
ecolor@0.38.0,eframe@0.38.0,egui@0.38.0,egui_glow@0.38.0,egui-winit@0.38.0,emath@0.38.0,epaint@0.38.0,epaint_default_fonts@0.38.0,egui_extras@0.38.0 | egui\LICENSE-APACHE | https://raw.githubusercontent.com/emilk/egui/21a8dcf42b84f2e8cbdcfd8b2b414488535d0d67/LICENSE-APACHE | 8173d5c29b4f956d532781d2b86e4e30f83e6b7878dce18c919451d6ba707c90
epaint@0.38.0 | lyon\LICENSE-MIT | https://raw.githubusercontent.com/nical/lyon/2b484f04b017caaba7a3a6c00f523bc5237330a2/LICENSE-MIT | 80f275e90d799911ed3830a7f242a2ef5a4ade2092fe0aa07bfb2d2cf2f2b95e
profiling@1.0.18 | profiling\LICENSE-MIT | https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT | c8167fdeeed46d3f244d3f85c5bf998ce889343691c32be2c61a8bc4b5c08333
qrcodegen@1.8.0 | qrcodegen\LICENSE-MIT-from-lib.rs.txt | the published crate's own src/lib.rs, lines 1-21 (crates.io qrcodegen 1.8.0; .cargo_vcs_info.json commit 720f62bddb7226106071d4728c292cb1df519ceb of nayuki/QR-Code-generator; copied 2026-12-13) | da62c878236cbd7c8c5806035718250aec77fab91ecedd1ff6f78d8f90f0ee98
enum-map@3.1.0 | enum-map\MIT.txt | the published crate's own LICENSES/MIT.txt (REUSE layout, not found by the generic search; crates.io enum-map 3.1.0, .cargo_vcs_info.json commit a09d924a4afde4e2864a1df7b1438a5e6cdf3e7e of codeberg.org/sugar700/enum-map; copied 2026-12-13) | b85dcd3e453d05982552c52b5fc9e0bdd6d23c6f8e844b984a88af32570b0cc0
enum-map@3.1.0 | enum-map\Apache-2.0.txt | the published crate's own LICENSES/Apache-2.0.txt (as above) | 074e6e32c86a4c0ef8b3ed25b721ca23aca83df277cd88106ef7177c354615ff
profiling@1.0.18 | profiling\LICENSE-APACHE | https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-APACHE | 10d30a673cd5e9349bdc02aeb48f14b3386d27d0da32df8f0a555d4aa16aa551
'@
$overrideNotes = @{
  'epaint@0.38.0'               = 'src/shapes/bezier_shape.rs contains code copied from lyon_geom (its comments point to docs.rs/lyon_geom/latest; the copied lyon_geom version is not identified). The lyon LICENSE-MIT below is the file at nical/lyon commit 2b484f04b017 (branch main on 2026-12-06), not a file pinned to the copied version.'
  'epaint_default_fonts@0.38.0' = 'The licence texts of the embedded fonts are in the crate''s fonts/ folder and ship as LICENSES/egui-fonts/ (repository: licenses/egui-fonts/; NOTICES.md section 3). The egui texts below cover the crate''s code.'
}
$overrides = @{}
foreach ($line in ($overrideTable -split "`r?`n")) {
  if ([string]::IsNullOrWhiteSpace($line)) { continue }
  $c = @($line -split '\s*\|\s*'); if ($c.Count -ne 4) { [Console]::Error.WriteLine("ERROR: bad override row: $line"); exit 4 }
  foreach ($cv in ($c[0] -split ',')) { if (-not $overrides.ContainsKey($cv)) { $overrides[$cv] = @() }; $overrides[$cv] += , @{ File = $c[1]; Url = $c[2]; Sha = $c[3].ToLower() } }
}
$usedOverride = New-Object 'System.Collections.Generic.HashSet[string]'
if (-not $Out) { $Out = Join-Path $repo 'THIRD_PARTY_LICENSES.txt' }
Push-Location (Join-Path $repo 'similera')
try { $json = cargo metadata --format-version 1 --offline --filter-platform $Platform 2>$null | Out-String | ConvertFrom-Json } finally { Pop-Location }
$byId = @{}; foreach ($p in $json.packages) { $byId[$p.id] = $p }
$node = @{}; foreach ($n in $json.resolve.nodes) { $node[$n.id] = $n }
$roots = @($json.packages | Where-Object { $_.name -in $RootPackages -and $json.workspace_members -contains $_.id } | ForEach-Object { $_.id })
if ($roots.Count -ne $RootPackages.Count) { Write-Error "expected the packages $($RootPackages -join ', '), found $($roots.Count)"; exit 3 }
$seen = New-Object 'System.Collections.Generic.HashSet[string]'; $stack = New-Object System.Collections.Stack
foreach ($r in $roots) { [void]$seen.Add($r); $stack.Push($r) }
while ($stack.Count) {
  $id = $stack.Pop()
  foreach ($d in $node[$id].deps) {
    $normal = @($d.dep_kinds | Where-Object { $null -eq $_.kind }).Count -gt 0
    if ($normal -and $seen.Add($d.pkg)) { $stack.Push($d.pkg) }
  }
}
$procMacro = @(); $crates = @()
foreach ($id in $seen) {
  if ($roots -contains $id -or $json.workspace_members -contains $id) { continue }   # workspace crates are SIMILERA's own (Apache-2.0)
  $p = $byId[$id]
  if (@($p.targets | Where-Object { $_.kind -contains 'proc-macro' }).Count) { $procMacro += $p; continue }
  $crates += $p
}
$crates = $crates | Sort-Object name, version
$rx = '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)'
$texts = @{}; $order = 0
$sb = New-Object Text.StringBuilder
$missing = @(); $noticeCount = 0; $nFiles = 0; $handAdded = @()
$body = New-Object Text.StringBuilder
foreach ($p in $crates) {
  $dir = Split-Path -Parent $p.manifest_path
  # ordinal sort: Sort-Object's culture-aware order of "LICENSE-APACHE.md" and "LICENSE.md" differs between hosts, which renumbered the texts (found 2026-12-06)
  $found = [string[]]@(Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $rx } | ForEach-Object { $_.Name })
  [Array]::Sort($found, [StringComparer]::Ordinal)
  $files = @($found | Where-Object { $_ } | ForEach-Object { @{ Path = (Join-Path $dir $_); Label = $_ } })
  $key = "$($p.name)@$($p.version)"
  if ($overrides.ContainsKey($key)) {
    [void]$usedOverride.Add($key)
    foreach ($o in $overrides[$key]) {
      $op = Join-Path $repo ('licenses\crates\' + $o.File)
      if (-not (Test-Path -LiteralPath $op)) { [Console]::Error.WriteLine("ERROR: override file missing: $op ($key)"); exit 4 }
      $oh = ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($op))) -replace '-', '').ToLower()
      if ($oh -ne $o.Sha) { [Console]::Error.WriteLine("ERROR: override file $op has SHA-256 $oh, the table says $($o.Sha) ($key)"); exit 4 }
      $files += , @{ Path = $op; Label = "$(Split-Path -Leaf $o.File) (added by hand: repository file licenses/crates/$($o.File -replace '\\', '/'); upstream $($o.Url))" }
    }
  }
  $lic = if ([string]::IsNullOrWhiteSpace($p.license)) { '(licence field empty; see licence file)' } else { $p.license }
  [void]$body.AppendLine('=' * 100)
  [void]$body.AppendLine("Crate: $($p.name) $($p.version)")
  [void]$body.AppendLine("Licence field (Cargo.toml): $lic")
  [void]$body.AppendLine("Source folder: $(($dir -replace [regex]::Escape($env:USERPROFILE), '~') -replace '^.*[\\/](?=registry[\\/]src[\\/])', '~\.cargo\')")
  if ($p.repository) { [void]$body.AppendLine("Repository (Cargo.toml): $($p.repository)") }
  if ($overrides.ContainsKey($key)) {
    $handAdded += $p
    [void]$body.AppendLine('The published crate has no licence file; the texts below were added by hand from the upstream repository at the commit the crate was published from (override table in gen-third-party-licenses.ps1; SHA-256 checked).')
    $cl = @(Get-ChildItem -LiteralPath $dir -Recurse -File -Filter *.rs -ErrorAction SilentlyContinue | Select-String -Pattern '^\s*//+!?\s*(Copyright\b.*)$' | ForEach-Object { $_.Matches[0].Groups[1].Value.Trim() } | Sort-Object -Unique)
    if ($cl.Count) { [void]$body.AppendLine('Copyright lines in the crate''s .rs source headers: ' + ($cl -join ' | ')) }
    if ($overrideNotes.ContainsKey($key)) { [void]$body.AppendLine('Note: ' + $overrideNotes[$key]) }
  } elseif (@($overrides.Keys | Where-Object { $_ -like "$($p.name)@*" }).Count) {
    [void]$body.AppendLine("The override table has rows for another version of this crate ($((@($overrides.Keys | Where-Object { $_ -like "$($p.name)@*" })) -join ', ')): update the table for $($p.version).")
  }
  if ($files.Count -eq 0) { $missing += $p; [void]$body.AppendLine('NO LICENCE, COPYING OR NOTICE FILE in the crate folder: to be handled by hand (the licence field above is the only statement found).'); [void]$body.AppendLine(''); continue }
  foreach ($f in $files) {
    $bytes = [IO.File]::ReadAllBytes($f.Path); $nFiles++
    $sha = ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($bytes)) -replace '-', '').ToLower()
    $isNotice = (Split-Path -Leaf $f.Path) -match '^NOTICE'
    if ($isNotice) { $noticeCount++ }
    [void]$body.AppendLine('-' * 100)
    [void]$body.AppendLine("File: $($f.Label)  ($($bytes.Length) bytes, SHA-256 $($sha.Substring(0, 16))...)")
    if ($texts.ContainsKey($sha) -and -not $isNotice) {
      [void]$body.AppendLine("(same text as text T$($texts[$sha]), printed in full at its first use)")
    } else {
      if (-not $isNotice) { $order++; $texts[$sha] = $order; [void]$body.AppendLine("[text T$order, SHA-256 $sha]") }
      else { [void]$body.AppendLine('[NOTICE file, reproduced in full as Apache-2.0 section 4(d) requires]') }
      $t = [Text.Encoding]::UTF8.GetString($bytes).TrimStart([char]0xFEFF) -replace "`r`n", "`n"
      [void]$body.AppendLine($t.TrimEnd())
    }
  }
  [void]$body.AppendLine('')
}
[void]$sb.AppendLine("SIMILERA: licences of the Rust crates linked into $Label")
[void]$sb.AppendLine('Copyright (c) 2026 Sajid Muhaimin Choudhury (this compilation only; each crate keeps its own licence and copyright).')
[void]$sb.AppendLine('Generated by similera/tools/gen-third-party-licenses.ps1 from the Cargo registry sources named below (offline). Not a legal review.')
[void]$sb.AppendLine("Crates (normal dependencies of $($RootPackages -join ' and '), $(if ($Platform -eq 'x86_64-pc-windows-gnu') { 'windows-gnu target' } else { "target $Platform" })): $($crates.Count). Proc-macro crates not listed (compile-time only): $($procMacro.Count). Licence/notice files read: $nFiles. Distinct licence texts: $($texts.Count). NOTICE files: $noticeCount. Crates with texts added by hand from upstream (override table): $($handAdded.Count). Crates without any licence text: $($missing.Count).")
[void]$sb.AppendLine('Identical texts are printed once (T1, T2, ...) and referenced afterwards. Crate list with licence fields: THIRD_PARTY.md.')
if ($handAdded.Count) { [void]$sb.AppendLine('Crates whose published package has no licence file; texts added by hand from the upstream repository at the published commit (licenses/crates/, provenance in licenses/SOURCES.txt): ' + (($handAdded | ForEach-Object { "$($_.name) $($_.version)" }) -join ', ')) }
if ($missing.Count) { [void]$sb.AppendLine('Crates without a licence file (manual handling): ' + (($missing | ForEach-Object { "$($_.name) $($_.version) [$($_.license)]" }) -join '; ')) }
[void]$sb.AppendLine('')
[void]$sb.Append($body.ToString())
[IO.File]::WriteAllText($Out, $sb.ToString().Replace("`r`n", "`n"), (New-Object Text.UTF8Encoding($false)))
"$Out written: crates=$($crates.Count) procmacro-skipped=$($procMacro.Count) files=$nFiles distinct-texts=$($texts.Count) notice-files=$noticeCount hand-added=$($handAdded.Count) without-files=$($missing.Count)"
$unused = @($overrides.Keys | Where-Object { -not $usedOverride.Contains($_) } | Sort-Object)
if ($unused.Count) { 'OVERRIDE ROWS NOT USED (crate or version no longer linked): ' + ($unused -join ', ') }
if ($missing.Count) { 'WITHOUT FILES: ' + (($missing | ForEach-Object { "$($_.name) $($_.version)" }) -join ', '); exit 2 }
exit 0
