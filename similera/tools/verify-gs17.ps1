# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-17 (Settings > Device data: import of data packs, the confirmation, the trust log, verify, remove).
#   A  the page shows the default set as installed and the buttons; a pack copied into data\packs-import is found after Refresh.
#   B  Install... opens the confirmation (unverified pack: warning, SHA-256, "I trust this pack: Install", Cancel); Enter does not install (Cancel has the
#      focus: it cancels and the trust log records `declined`); Esc cancels too.
#   C  "I trust this pack: Install" installs it (files on disk, status "unverified (trusted by you)", log `trusted-by-user`); Verify installed data reports
#      the pack ok; Remove deletes only the pack's files and the default data stays.
# The fixture is a small fake bundle (only a data folder: the page needs nothing else) and a pack built with `similera-cli data build`.
# Needs an unlocked desktop and an untouched mouse and keyboard. Usage: .\verify-gs17.ps1 -Exe <similera.exe> -Cli <similera-cli.exe> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Cli, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 20) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs17' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function SF([string]$n) { State-Field $n }
# the page is longer than the Settings window: scroll it with the real wheel until the element is inside the visible body
function View([string]$Pattern, [string]$Type = '') {
  for ($i = 0; $i -lt 14; $i++) {
    $e = Find-ElC $Pattern $Type
    # the bounds are those of the SETTINGS window, not of the app window (regression 2026-12-05: on a big app window an element below the Settings window's bottom edge counted as visible and the click went to the main window behind it)
    $sw = Get-Els | Where-Object { $_.Type -eq 'Window' -and $_.Name -eq 'Settings' -and $_.W -gt 0 } | Select-Object -First 1
    if ($sw) { $top = $sw.Y + 110; $bot = $sw.Y + $sw.H - 80; $cx = $sw.X + [int]($sw.W * 0.62); $cy = $sw.Y + [int]($sw.H * 0.55) }
    else { $r = Win-Rect; $top = $r.T + 150; $bot = $r.B - 90; $cx = $r.L + [int]($r.W * 0.55); $cy = $r.T + [int]($r.H * 0.55) }
    if ($e -and $e.Y -gt $top -and ($e.Y + $e.H) -lt $bot) { return $e }
    Bring-Front; Move-Mouse $cx $cy; Start-Sleep -Milliseconds 150
    [W32]::mouse_event(0x800, 0, 0, $(if ($e -and $e.Y -lt $top) { 240 } else { -240 }), [UIntPtr]::Zero); Start-Sleep -Milliseconds 450
  }
  Find-ElC $Pattern $Type
}
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg", "$Work\bundle\data\chipdb", "$Work\bundle\data\prjxray-db\artix7\xc7a100t", "$Work\db\xc7a200t", "$Work\db\xc7a200tfbg484-1", "$Work\bundle\data\packs-import" | Out-Null
$script:A.Shots = $Work
Set-Content "$Work\bundle\data\prjxray-db\artix7\xc7a100t\tilegrid.json" '{}'
Set-Content "$Work\bundle\data\chipdb\chipdb-xc7a100t.bin" 'stand-in default chip database'
foreach ($f in 'tilegrid.json', 'tileconn.json', 'node_wires.json') { Set-Content "$Work\db\xc7a200t\$f" '{}' }
foreach ($f in 'package_pins.csv', 'part.json') { Set-Content "$Work\db\xc7a200tfbg484-1\$f" 'x' }
$rnd = New-Object byte[] 200000; (New-Object Random 7).NextBytes($rnd); [IO.File]::WriteAllBytes("$Work\chipdb-xc7a200t.bin", $rnd)
& $Cli data build --db "$Work\db" --fabric xc7a200t --parts xc7a200tfbg484-1 --chipdb "$Work\chipdb-xc7a200t.bin" --id artix7-xc7a200t --title "GS-17 test pack" --out "$Work\bundle\data\packs-import\gs17test.zip" | Out-Null
$data = "$Work\bundle\data"
$trust = "$Work\cfg\datapack-trust.jsonl"
function Verdicts { if (Test-Path -LiteralPath $trust) { @(Get-Content -LiteralPath $trust | ForEach-Object { ($_ | ConvertFrom-Json).verdict }) } else { @() } }
$env:SIMILERA_NO_FIRST_RUN = '1'

$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle "$Work\bundle" -Suffix '(gs17-test)' -Demo 'settings_cat=8'
Bring-Front
# ---------------------------------------------------------------- A: the page
$ok = Wait-For { (Find-ElC '^Import zip\.\.\.$' 'Button') -and (Find-ElC 'Installed \(default set\)') } 25
Row 'Settings > Device data shows the default set as installed and the import buttons' 'Import zip..., Import folder..., Verify installed data, "Installed (default set)"' ("import=" + [bool](Find-ElC '^Import zip\.\.\.$' 'Button') + " default=" + [bool](Find-ElC 'Installed \(default set\)')) $ok
Row 'the state line of the page is in the state dump' 'data_rows=3 data_installed=1 data_found=1' ("rows=" + (SF 'data_rows') + " installed=" + (SF 'data_installed') + " found=" + (SF 'data_found')) ((SF 'data_rows') -eq '3' -and (SF 'data_found') -eq '1')
Shot 'gs17-a1-page' | Out-Null
$rf = View '^Refresh$' 'Button'; if ($rf) { [void](Click $rf); Start-Sleep -Milliseconds 800 }
Row 'a pack copied into data\packs-import is listed under "Found in packs-import (1)"' '"Found in packs-import (1)", gs17test.zip, Install button' ("found=" + [bool](Find-ElC 'Found in packs-import \(1\)') + " name=" + [bool](Find-ElC 'gs17test\.zip') + " install=" + [bool](Find-ElC '^Install gs17test\.zip$')) ((Find-ElC 'Found in packs-import \(1\)') -and (Find-ElC 'gs17test\.zip') -and (Find-ElC '^Install gs17test\.zip$'))
Row 'nothing is installed by merely finding the pack' 'no chipdb-xc7a200t.bin in the data folder' ("exists=" + (Test-Path "$data\chipdb\chipdb-xc7a200t.bin")) (-not (Test-Path "$data\chipdb\chipdb-xc7a200t.bin"))

# ---------------------------------------------------------------- B: the confirmation
$inst = View '^Install gs17test\.zip$' 'Button'; if ($inst) { [void](Click $inst) }
$ok = Wait-For { Find-ElC '^I trust this pack: Install$' } 25
Row 'Install... checks the pack and opens the confirmation (unverified: "I trust this pack: Install" and Cancel)' 'window "Install data pack?" with both buttons' ("trust button=" + [bool](Find-ElC '^I trust this pack: Install$') + " title=" + [bool](Find-ElC '^Install data pack\?$') + " confirm=" + (SF 'data_confirm')) $ok
Row 'the window says the pack is unverified third-party data and shows the full SHA-256' 'warning text and a 64-digit hash' ("warning=" + [bool](Find-ElC 'not in the list of packs known to SIMILERA') + " sha=" + [bool](Find-ElC '^[0-9a-f]{64}$')) ((Find-ElC 'not in the list of packs known to SIMILERA') -and (Find-ElC '^[0-9a-f]{64}$'))
Shot 'gs17-b1-confirm' | Out-Null
[void](Send-Key 'enter'); Start-Sleep -Milliseconds 1200
Row 'Enter does not install: Cancel has the focus, the window closes and the log records `declined`' 'no chipdb on disk, verdicts = declined' ("chipdb=" + (Test-Path "$data\chipdb\chipdb-xc7a200t.bin") + " verdicts=" + ((Verdicts) -join ',') + " window=" + [bool](Find-ElC '^I trust this pack: Install$')) ((-not (Test-Path "$data\chipdb\chipdb-xc7a200t.bin")) -and ((Verdicts) -join ',') -eq 'declined' -and -not (Find-ElC '^I trust this pack: Install$'))
$inst = View '^Install gs17test\.zip$' 'Button'; if ($inst) { [void](Click $inst) }
$ok = Wait-For { Find-ElC '^I trust this pack: Install$' } 25
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 1200
Row 'Esc cancels the confirmation as well (a second `declined`, nothing installed)' 'verdicts = declined,declined' ("opened=$ok verdicts=" + ((Verdicts) -join ',') + " chipdb=" + (Test-Path "$data\chipdb\chipdb-xc7a200t.bin")) ($ok -and ((Verdicts) -join ',') -eq 'declined,declined' -and -not (Test-Path "$data\chipdb\chipdb-xc7a200t.bin"))

# ---------------------------------------------------------------- C: trust, verify, remove
$inst = View '^Install gs17test\.zip$' 'Button'; if ($inst) { [void](Click $inst) }
[void](Wait-For { Find-ElC '^I trust this pack: Install$' } 25)
$tb = Find-ElC '^I trust this pack: Install$'; if ($tb) { [void](Click $tb) }
$ok = Wait-For { Test-Path "$data\chipdb\chipdb-xc7a200t.bin" } 30
Row '"I trust this pack: Install" installs: the files are in the data folder, the record is written' 'chipdb and tilegrid on disk, installed\artix7-xc7a200t.json' ("chipdb=" + (Test-Path "$data\chipdb\chipdb-xc7a200t.bin") + " tilegrid=" + (Test-Path "$data\prjxray-db\artix7\xc7a200t\tilegrid.json") + " record=" + (Test-Path "$data\installed\artix7-xc7a200t.json")) ($ok -and (Test-Path "$data\prjxray-db\artix7\xc7a200t\tilegrid.json") -and (Test-Path "$data\installed\artix7-xc7a200t.json"))
Start-Sleep -Milliseconds 1200
Row 'the log has declined, declined, trusted-by-user; the page shows the pack as trusted by you' 'verdicts and a status text' ("verdicts=" + ((Verdicts) -join ',') + " status=" + [bool](Find-ElC 'Installed, unverified \(trusted by you\)')) (((Verdicts) -join ',') -eq 'declined,declined,trusted-by-user' -and (Find-ElC 'Installed, unverified \(trusted by you\)'))
Row 'no staging folder is left behind' 'no data\.tmp' ("tmp=" + (Test-Path "$data\.tmp")) (-not (Test-Path "$data\.tmp"))
Shot 'gs17-c1-installed' | Out-Null
$vb = View '^Verify installed data$' 'Button'; if ($vb) { [void](Click $vb) }
$ok = Wait-For { Find-ElC 'match their recorded hashes' } 20
if (-not $ok) { $vc = Find-ElC '^Verification result$'; if ($vc) { [void](Click $vc); Start-Sleep -Milliseconds 600; $ok = [bool](Find-ElC 'match their recorded hashes') } }
Row 'Verify installed data reports the pack ok' '"artix7-xc7a200t ... match their recorded hashes"' ("shown=" + [bool](Find-ElC 'match their recorded hashes')) $ok
$rm = View '^Remove artix7-xc7a200t$' 'Button'; if ($rm) { [void](Click $rm) }
$ok = Wait-For { -not (Test-Path "$data\chipdb\chipdb-xc7a200t.bin") } 20
Row 'Remove deletes the pack''s files and its record' 'no chipdb-xc7a200t.bin, no record, no xc7a200t folder' ("chipdb=" + (Test-Path "$data\chipdb\chipdb-xc7a200t.bin") + " record=" + (Test-Path "$data\installed\artix7-xc7a200t.json") + " fabric=" + (Test-Path "$data\prjxray-db\artix7\xc7a200t")) ($ok -and -not (Test-Path "$data\installed\artix7-xc7a200t.json") -and -not (Test-Path "$data\prjxray-db\artix7\xc7a200t"))
Row 'the default data is untouched by the remove' 'xc7a100t tilegrid and chipdb still there' ("tilegrid=" + (Test-Path "$data\prjxray-db\artix7\xc7a100t\tilegrid.json") + " chipdb=" + (Test-Path "$data\chipdb\chipdb-xc7a100t.bin")) ((Test-Path "$data\prjxray-db\artix7\xc7a100t\tilegrid.json") -and (Test-Path "$data\chipdb\chipdb-xc7a100t.bin"))
Shot 'gs17-c2-removed' | Out-Null
Row 'the application is still running' 'process alive' ("alive=" + (-not $p.HasExited)) (-not $p.HasExited)
Stop-App

$rows = $script:A.Rows
$ok = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs17: $ok of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$ok of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($ok -ne $rows.Count) { exit 1 }
