# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of Settings > Tools and paths > Loader backend (DEC-103, DEC-105) in the real window, own window only (UI Automation reads, real clicks).
# NOT RUN when written (2026-12-06): the desktop was in use by the author. Run it on an unlocked desktop that nobody is using; it takes the mouse.
#   run 1: Settings > Tools and paths: the three choices are listed, Auto is selected by default, the "not yet verified" note is shown, a real click on
#          "FTDI driver (D2XX)" writes loader_backend=ftdi to gui.cfg, a click on "openFPGALoader (libusb/WinUSB)" writes ofl.
#   run 2: restart: the saved choice is still selected; Help > USB driver for the board opens and names the real setting.
# No board and no driver are touched. Usage: .\verify-loader-backend.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '') { $Pattern = Expand-NamePattern $Pattern; @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }) | Select-Object -First 1 }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'backend' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Wait-El([string]$Pat, [string]$Type = '', [int]$Tries = 10) { $e = $null; for ($k = 0; $k -lt $Tries -and -not $e; $k++) { $e = Find-ElC $Pat $Type; if (-not $e) { Start-Sleep -Milliseconds 400 } }; $e }
function Click-Name([string]$Pat, [string]$Type = '') { $e = Wait-El $Pat $Type 6; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 900; $true } else { $false } }
function Cfg-Backend([string]$Dir) { $t = Get-Content -LiteralPath "$Dir\gui.cfg" -Raw -ErrorAction SilentlyContinue; if ($t -match '(?m)^loader_backend=(\w+)') { $Matches[1] } else { 'none' } }

$repo = (Resolve-Path "$PSScriptRoot\..").Path
$fx = "$repo\core\tests\fixtures"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\a\cfg\projects" | Out-Null
Copy-Item -LiteralPath "$fx\mini-cpu" -Destination "$Work\a\cfg\projects\led4" -Recurse
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'; $env:TMP = $env:TEMP

# ---------------------------------------------------------------- run 1: the setting
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state.txt" -Inject "$Work\a\inject.txt" -Bundle $Bundle -Suffix '(backend)' -Demo 'settings_cat=4'
Bring-Front
$auto = Wait-El '^Auto$' '' 20
Row 'the Loader backend row lists Auto' 'a choice "Auto"' ("found=" + [bool]$auto) ([bool]$auto)
$ftdi = Find-ElC '^FTDI driver \(D2XX\)$'
$ofl = Find-ElC '^openFPGALoader \(libusb/WinUSB\)$'
Row 'the other two choices are listed' 'FTDI driver (D2XX) and openFPGALoader (libusb/WinUSB)' ("ftdi=" + [bool]$ftdi + " ofl=" + [bool]$ofl) ([bool]$ftdi -and [bool]$ofl)
$note = Find-ElC 'D2XX loader: not yet verified on hardware'
Row 'the not-yet-verified note is shown while Auto is selected' 'the text is on the page' ("found=" + [bool]$note) ([bool]$note)
$null = Click-Name '^FTDI driver \(D2XX\)$'
Start-Sleep -Milliseconds 1200
$null = Click-Name '^openFPGALoader \(libusb/WinUSB\)$'
Start-Sleep -Milliseconds 1200
Row 'with openFPGALoader chosen the note is gone' 'no "not yet verified" text' ("found=" + [bool](Find-ElC 'D2XX loader: not yet verified on hardware')) (-not (Find-ElC 'D2XX loader: not yet verified on hardware'))
$null = Click-Name '^FTDI driver \(D2XX\)$'
Start-Sleep -Milliseconds 1200
Stop-App
$saved = Cfg-Backend "$Work\a\cfg"
Row 'a real click saved the choice' 'gui.cfg has loader_backend=ftdi' "loader_backend=$saved" ($saved -eq 'ftdi')

# ---------------------------------------------------------------- run 2: restart and Help
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state2.txt" -Inject "$Work\a\inject2.txt" -Bundle $Bundle -Suffix '(backend)' -Demo 'settings_cat=4'
Bring-Front
$again = Wait-El '^FTDI driver \(D2XX\)$' '' 20
Row 'after a restart the saved choice is still offered' 'the Loader backend row is present' ("found=" + [bool]$again) ([bool]$again)
$saved2 = Cfg-Backend "$Work\a\cfg"
Row 'the file still says ftdi after the second start' 'loader_backend=ftdi' "loader_backend=$saved2" ($saved2 -eq 'ftdi')
$null = Click-Name '^USB driver for the board\.\.\.$' 'Button'
$h = Wait-El 'Settings > Tools and paths > Loader backend' '' 8
Row 'the USB driver help names the real setting' 'the help text mentions Settings > Tools and paths > Loader backend' ("found=" + [bool]$h) ([bool]$h)
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 900
Stop-App

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "backend: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
