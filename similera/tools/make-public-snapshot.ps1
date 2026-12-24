# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# Writes the public source snapshot of SIMILERA (repository similera-lab, author's decision 2026-12-16) from a COMMITTED revision of this
# repository into an empty folder: the similera/ workspace, the licence files, CHANGELOG, user docs and the public README, and (author's
# decision 2026-12-16 to publish the licence evidence) the licence evidence and build recipes that NOTICES.md, SOURCE-OFFER.md, THIRD_PARTY.md
# and licenses/ refer to. No other research documents and no history. The folder is then a fresh git repository with one commit; nothing is
# pushed (the author pushes).
# Usage: pwsh -File similera\tools\make-public-snapshot.ps1 -Out C:\Research\similera-lab [-Rev HEAD]
param(
  [Parameter(Mandatory = $true)][string]$Out,
  [string]$Rev = 'HEAD'
)
$ErrorActionPreference = 'Stop'
$repo = (git -C $PSScriptRoot rev-parse --show-toplevel); if ($LASTEXITCODE -ne 0) { throw 'not in a git repository' }
if (Test-Path $Out) { if (Get-ChildItem -Force $Out | Select-Object -First 1) { throw "$Out is not empty: refusing to overwrite" } } else { New-Item -ItemType Directory $Out | Out-Null }
$paths = @('similera', 'licenses', 'docs/user', 'LICENSE', 'NOTICE', 'NOTICES.md', 'SOURCE-OFFER.md', 'THIRD_PARTY.md', 'THIRD_PARTY_LICENSES.txt', 'CHANGELOG.md', '.gitattributes', 'CITATION.cff')
# the logo files that tools/build-web.ps1 reads (the web edition's loading screen)
$paths += @('assets/logo/README.md', 'assets/logo/similera-logo-animated-dark.svg', 'assets/logo/tools')
# the licence evidence and the build recipes referred to by the licence files (published, author's decision 2026-12-16)
$evidence = @(
  'docs/research/measurements/web-plan/s1-icarus',
  'docs/research/measurements/licence',
  'docs/research/measurements/v2-toolchain/nextpnr-xadc',
  'docs/research/measurements/v2-toolchain/README.txt',
  'docs/research/measurements/v2-toolchain/trim-mingw.ps1',
  'docs/research/measurements/v2-toolchain/build-verilator.sh',
  'docs/research/measurements/k2/fpga-as-win',
  'docs/research/measurements/k2/nextpnr-win',
  'docs/research/measurements/k2/nextpnr-build.log',
  'docs/research/measurements/gui-specs/chipdb-regeneration.md',
  'docs/research/measurements/gui-specs/r6-licence-check.md',
  'docs/research/measurements/gui-specs/r6-provenance.md',
  'docs/research/measurements/gui-specs/r6-gowin-licences.md',
  'docs/research/57-licence-texts-check.md',
  'docs/research/58-licence-gaps.md'
)
$paths += $evidence
# files that must never be in the public copy (the internal licence tracking stays private)
$exclude = @('docs/release/licence-tracking.md')
$sha = (git -C $repo rev-parse $Rev); if ($LASTEXITCODE -ne 0) { throw "unknown revision $Rev" }
foreach ($p in $evidence) { git -C $repo cat-file -e "${sha}:$p" 2>$null; if ($LASTEXITCODE -ne 0) { throw "evidence path $p is not in $sha" } }
$tar = Join-Path ([IO.Path]::GetTempPath()) "similera-snapshot-$sha.tar"
git -C $repo archive --format=tar -o $tar $sha -- @paths; if ($LASTEXITCODE -ne 0) { throw "git archive exited $LASTEXITCODE" }
tar -xf $tar -C $Out; if ($LASTEXITCODE -ne 0) { throw "tar exited $LASTEXITCODE" }
Remove-Item $tar
foreach ($e in $exclude) { $p = Join-Path $Out $e; if (Test-Path $p) { Remove-Item -Recurse -Force $p } }
git -C $repo show "${sha}:docs/release/public-README.md" | Set-Content -Encoding utf8NoBOM (Join-Path $Out 'README.md'); if ($LASTEXITCODE -ne 0) { throw 'no docs/release/public-README.md at that revision' }
# a last check over every file of the snapshot (the evidence files included): nothing that looks like a key or token, a student's e-mail or ID
# (7-digit roll numbers; the placeholders 2006001..2006009 are allowed), or a BUET e-mail address (placeholders 200600x@ and teacher@ allowed)
$files = Get-ChildItem -Recurse -File $Out
$badPattern = '\b(?!200600\d)\d{7}@|(?<![\w.%+-])(?!(200600\d|teacher)@)[A-Za-z0-9._%+-]+@([A-Za-z0-9-]+\.)*buet\.ac\.bd\b|BEGIN ([A-Z]+ )?PRIVATE KEY|\bghp_[A-Za-z0-9]{20,}|\bgithub_pat_[A-Za-z0-9_]{20,}|\bAKIA[0-9A-Z]{16}\b|\bxox[abprs]-[A-Za-z0-9-]{10,}'
$bad = $files | Select-String -Pattern $badPattern
if ($bad) { $bad | ForEach-Object { Write-Host "CHECK: $($_.Path):$($_.LineNumber)" }; throw 'possible private data: see CHECK lines' }
# reported, not fatal: e-mail addresses and user-profile paths in the published research files (upstream authors' addresses and the
# author's own build paths are expected; anything else must be redacted before a push)
$research = $files | Where-Object { $_.FullName -match '[\\/]docs[\\/]research[\\/]' }
$mails = $research | Select-String -Pattern '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' -AllMatches | ForEach-Object { $_.Matches.Value } | Where-Object { $_ -ne 'me@sajid.bd' } | Sort-Object -Unique
if ($mails) { Write-Host "review: e-mail addresses in docs/research files: $($mails -join ', ')" }
$homes = $research | Select-String -Pattern 'C:\\Users\\([^\\\s`"'']+)|/home/([^/\s`"'']+)|/mnt/c/Users/([^/\s`"'']+)' -AllMatches | ForEach-Object { $_.Matches | ForEach-Object { $_.Value } } | Sort-Object -Unique
if ($homes) { Write-Host "review: user-profile paths in docs/research files: $($homes -join ', ')" }
# references to docs/research/ paths that the snapshot does not contain (the private research folder is not published)
$dangling = @{}
foreach ($m in ($files | Select-String -Pattern 'docs[/\\]research[/\\][A-Za-z0-9_./\\-]*' -AllMatches)) {
  foreach ($v in $m.Matches.Value) {
    $rel = ($v -replace '\\', '/').TrimEnd('.', '/', ',')
    if ($rel -eq 'docs/research') { continue }
    $hit = Test-Path (Join-Path $Out $rel)
    if (-not $hit) { $hit = [bool](Get-ChildItem -Path (Join-Path $Out (Split-Path $rel)) -Filter "$(Split-Path $rel -Leaf)*" -ErrorAction SilentlyContinue) }
    if (-not $hit) { $f = $m.Path.Substring($Out.Length).TrimStart('\', '/'); if (-not $dangling[$rel]) { $dangling[$rel] = @() }; if ($dangling[$rel] -notcontains $f) { $dangling[$rel] += $f } }
  }
}
Write-Host "note: $($dangling.Count) docs/research path(s) referred to but not in the snapshot"
foreach ($k in ($dangling.Keys | Sort-Object)) { Write-Host "  dangling: $k  <- $($dangling[$k] -join ', ')" }
git -C $Out init -q -b main; if ($LASTEXITCODE -ne 0) { throw 'git init failed' }
git -C $Out add -A; git -C $Out commit -q -m "SIMILERA source snapshot of $sha"; if ($LASTEXITCODE -ne 0) { throw 'commit failed' }
Write-Host "snapshot of $sha in $Out ($((Get-ChildItem -Recurse -File $Out -Exclude .git | Where-Object { $_.FullName -notmatch '\\\.git\\' }).Count) files); nothing pushed"
