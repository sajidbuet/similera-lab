# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-13 (device packs and board packs) in the real window, own window only (UI Automation reads, real clicks):
#   run 1: Settings > Device packs: the installed packs and boards are listed (the dummy pack, the incomplete artix7 pack, a refused pack with its
#          reason PCK-006), Rescan, the Part chooser offers the dummy part and the choice reaches similera.proj, the Board chooser sets board and part.
#   run 2: File > New Board Pack... window (opened by the demo hook with the fields filled as if typed): a real click on "Create board pack" writes the
#          board pack folder, the report says valid, Esc closes the window.
# The packs come from a scratch folder through SIMILERA_PACKS and SIMILERA_BOARDS. Usage: .\verify-gs13.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '') { $Pattern = Expand-NamePattern $Pattern; @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }) | Select-Object -First 1 }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs13' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Wait-El([string]$Pat, [string]$Type = '', [int]$Tries = 10) { $e = $null; for ($k = 0; $k -lt $Tries -and -not $e; $k++) { $e = Find-ElC $Pat $Type; if (-not $e) { Start-Sleep -Milliseconds 400 } }; $e }
function Click-Name([string]$Pat, [string]$Type = '') { $e = Wait-El $Pat $Type 6; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 900; $true } else { $false } }

$repo = (Resolve-Path "$PSScriptRoot\..").Path
$fx = "$repo\core\tests\fixtures"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\a\cfg\projects", "$Work\packs", "$Work\boards" | Out-Null
Copy-Item -LiteralPath "$fx\mini-cpu" -Destination "$Work\a\cfg\projects\led4" -Recurse
Copy-Item -LiteralPath "$repo\packs\artix7" -Destination "$Work\packs\artix7" -Recurse
Copy-Item -LiteralPath "$fx\packs-test\dummy" -Destination "$Work\packs\dummy" -Recurse
Copy-Item -LiteralPath "$fx\packs-broken\pck-006-unknown-tool" -Destination "$Work\packs\broken" -Recurse
Copy-Item -LiteralPath "$repo\boards\nexys_a7_100" -Destination "$Work\boards\nexys_a7_100" -Recurse
Copy-Item -LiteralPath "$fx\boards-test\dummy_board" -Destination "$Work\boards\dummy_board" -Recurse
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'; $env:TMP = $env:TEMP; $env:SIMILERA_PACKS = "$Work\packs"; $env:SIMILERA_BOARDS = "$Work\boards"

# ---------------------------------------------------------------- run 1: Settings > Device packs
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state.txt" -Inject "$Work\a\inject.txt" -Bundle $Bundle -Suffix '(gs13)' -Demo 'settings_cat=7'
Bring-Front
$d = Wait-El '^device dummy' '' 20
Row 'the Device packs page lists the dummy pack' 'a row "device dummy"' ("found=" + [bool]$d) ([bool]$d)
Row 'the incomplete artix7 pack is listed' 'a row "device artix7"' ("found=" + [bool](Find-ElC '^device artix7')) ([bool](Find-ElC '^device artix7'))
$ref = Find-ElC '^device mini|^device broken|^device '
$reason = Find-ElC 'PCK-006'
Row 'a refused pack is listed with its reason' 'PCK-006 unknown-tool shown' ("reason=" + $(if ($reason) { $reason.Name } else { 'none' })) ([bool]$reason)
Row 'the dummy board is listed' 'a row "board dummy_board"' ("found=" + [bool](Find-ElC '^board dummy_board')) ([bool](Find-ElC '^board dummy_board'))
$null = Click-Name '^Rescan$' 'Button'
Row 'Rescan keeps the listing' 'the dummy pack is still listed' ("found=" + [bool](Find-ElC '^device dummy')) ([bool](Find-ElC '^device dummy'))
# the choosers are egui combo boxes (no UI Automation node of their own): a real click at the right of the label opens one; its entries are labels
function Open-Chooser([string]$Label) { $lab = Find-ElC "^$Label`$" 'Text'; if (-not $lab) { return $false }; Click-At ($lab.X + 400) ($lab.Y + [int]($lab.H / 2)); Start-Sleep -Milliseconds 700; $true }
function Pick-Entry([string]$Pat) {
  # the popup lies below the combo box: of several matches (the page lists the same names) the lowest one is the popup entry
  for ($k = 0; $k -lt 5; $k++) {
    $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pat -and $_.W -gt 0 -and -not $_.Off }) | Sort-Object Y -Descending
    if ($m.Count -gt 0) { [void](Click $m[0]); Start-Sleep -Milliseconds 900; return $true }
    Start-Sleep -Milliseconds 400
  }
  $false
}
$o1 = Open-Chooser 'Part'
$pp = Pick-Entry '^dummy-1'
Row 'the Part chooser offers the dummy part and it can be chosen' 'chooser opened and dummy-1 clicked' ("opened=$o1 clicked=$pp") ($o1 -and $pp)
$o2 = Open-Chooser 'Board'
$pb = Pick-Entry '^Nexys A7-100T  \(xc7a100tcsg324-1\)$|^Test board dummy_board'
Row 'the Board chooser offers boards and one can be chosen' 'chooser opened and an entry clicked' ("opened=$o2 clicked=$pb") ($o2 -and $pb)
Stop-App
$proj = Get-Content -LiteralPath "$Work\a\cfg\projects\led4\similera.proj" -Raw -ErrorAction SilentlyContinue
Row 'similera.proj has the chosen part and a board' 'part=... and board=... written' (($proj -split "`n" | Where-Object { $_ -match '^(board|part|pack)=' }) -join ' ') ($proj -match '(?m)^board=' -and $proj -match '(?m)^part=')

# ---------------------------------------------------------------- run 2: File > New Board Pack...
$nbOut = "$Work\newboard"
$demo = "newboard=$fx\mini-cpu\mini_cpu.xdc|rowboard|MIT (Digilent digilent-xdc)|$nbOut"
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state2.txt" -Inject "$Work\a\inject2.txt" -Bundle $Bundle -Suffix '(gs13)' -Demo $demo
Bring-Front
$w = Wait-El '^New Board Pack' '' 20
Row 'the New Board Pack window opens' 'a window titled New Board Pack' ("found=" + [bool]$w) ([bool]$w)
$btn = Wait-El '^Create board pack' 'Button' 8
Row 'Create board pack is enabled with the fields filled' 'the button is enabled' ("found=" + [bool]$btn + " enabled=" + $(if ($btn) { $btn.Enabled } else { 'n/a' })) ($btn -and $btn.Enabled)
if ($btn) { [void](Click $btn); Start-Sleep -Milliseconds 1500 }
$files = @('board.json', 'default.xdc', 'NOTICES.md') | Where-Object { Test-Path -LiteralPath "$nbOut\$_" }
Row 'a real click writes the board pack folder' 'board.json, default.xdc and NOTICES.md exist' ("written: " + ($files -join ', ')) ($files.Count -eq 3)
$res = Find-ElC 'result: valid'
if (-not $res) { $res = Find-ElC '^wrote ' }
Row 'the report is shown in the window' 'the text has "result: valid"' ("found=" + [bool]$res + " " + $(if ($res) { $res.Name.Substring(0, [Math]::Min(80, $res.Name.Length)) } else { '' })) ([bool]$res -and $res.Name -match 'result: valid')
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 900
Row 'Esc closes the window' 'no New Board Pack window' ("found=" + [bool](Find-ElC '^New Board Pack')) (-not (Find-ElC '^New Board Pack'))
Stop-App
$bj = if (Test-Path -LiteralPath "$nbOut\board.json") { Get-Content -LiteralPath "$nbOut\board.json" -Raw | ConvertFrom-Json } else { $null }
Row 'the written pack has the grouped resources and the clock' 'leds, switches, clock E3' ("resources=" + $(if ($bj) { $bj.resources.Count } else { 'n/a' }) + " clock=" + $(if ($bj) { $bj.clock.pin } else { 'n/a' })) ($bj -and $bj.resources.Count -gt 10 -and $bj.clock.pin -eq 'E3')

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs13: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
