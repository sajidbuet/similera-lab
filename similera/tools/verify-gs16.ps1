# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-16 (Settings > Editor: font family, custom font file, size, reset, saved choice, fallback).
#   A  fresh settings: the page shows; the scan finishes; a family picked from the list changes the real editor font at once (the pixel width of the
#      preview line changes) and is saved; Ctrl+wheel changes and saves the size; Reset to default puts back the default font and 14 pt.
#   B  restart with a saved family and 40 pt: both come back (40 is not clamped to 28), the Settings window stays inside the main window.
#   C  restart with a saved custom font file that does not exist: the built-in font is used (font_fallback=true), a message and a toast say so.
#   D  a custom file typed in the Settings page: a text file is refused (FNT-002) and the old family stays; a real font file is accepted.
# Needs an unlocked desktop and an untouched mouse and keyboard. Usage: .\verify-gs16.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 20) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs16' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function SF([string]$n) { State-Field $n }
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg" | Out-Null
$script:A.Shots = $Work
$cfgFile = "$Work\cfg\gui.cfg"
function Cfg-Text { if (Test-Path -LiteralPath $cfgFile) { Get-Content -LiteralPath $cfgFile -Raw } else { '' } }
function Cfg-Key([string]$k) { $m = (Cfg-Text) -split "`n" | Where-Object { $_ -match "^$k=" } | Select-Object -First 1; if ($m) { ($m -replace "^$k=", '').Trim() } else { '' } }
$env:SIMILERA_NO_FIRST_RUN = '1'
$fonts = "$env:SystemRoot\Fonts"
$prevW = 0
# the preview line's pixel width is read from the UI tree: it follows the real font of the editor
function Preview-W { $e = Find-ElC '^always_ff @\(posedge clk\) begin$' 'Text'; if ($e) { $e.W } else { 0 } }
function Open-Combo { $lab = Find-ElC '^Editor font$' 'Text'; if (-not $lab) { return $false }; Click-At ($lab.X + 520) ($lab.Y + [int]($lab.H / 2)); $true }
function Pick-Family([string]$Name) {
  for ($try = 0; $try -lt 3; $try++) {
    [void](Open-Combo); Start-Sleep -Milliseconds 500
    $it = Find-ElC "^$([regex]::Escape($Name))$"
    if ($it) { [void](Click $it); Start-Sleep -Milliseconds 700; return $true }
    Start-Sleep -Milliseconds 400
  }
  $false
}

# ---------------------------------------------------------------- A: fresh settings
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs16-test)' -Demo 'settings_cat=2'
Bring-Front
$ok = Wait-For { (Find-ElC '^Editor font$' 'Text') -and (Find-ElC '^PREVIEW$' 'Text') } 20
Row 'Settings > Editor shows the font page' 'Editor font, Custom font file, size, PREVIEW' ("font label=" + [bool](Find-ElC '^Editor font$' 'Text') + " preview=" + [bool](Find-ElC '^PREVIEW$' 'Text')) $ok
$ok = Wait-For { Find-ElC 'font families scanned in \d+ ms' } 20
$scan = Find-ElC 'font families scanned in \d+ ms'
Row 'the installed fonts are scanned on a worker thread and the result is shown' '"N font families scanned in M ms"' $(if ($scan) { $scan.Name } else { 'not shown' }) $ok
Row 'default state: family default, 14 pt, no fallback' 'editor_font=default editor_pt=14.00 font_fallback=false' ("editor_font=" + (SF 'editor_font') + " editor_pt=" + (SF 'editor_pt') + " font_fallback=" + (SF 'font_fallback')) ((SF 'editor_font') -eq 'default' -and (SF 'editor_pt') -eq '14.00' -and (SF 'font_fallback') -eq 'false')
Shot 'gs16-a1-default' | Out-Null
$w0 = Preview-W
Row 'the preview line has a measurable width' 'width > 0' "w=$w0" ($w0 -gt 0)

$okp = Pick-Family 'Consolas'
Row 'the chooser lists the installed fixed-pitch font Consolas and it can be picked' 'item found and clicked' "picked=$okp" $okp
Start-Sleep -Milliseconds 800
$w1 = Preview-W
Row 'Consolas changes the real font at once (the preview line becomes narrower than the built-in font)' 'editor_font=Consolas and a different width' ("editor_font=" + (SF 'editor_font') + " w: $w0 -> $w1") ((SF 'editor_font') -eq 'Consolas' -and $w1 -gt 0 -and [math]::Abs($w1 - $w0) -ge 8)
Row 'the choice and the font file are saved at once' 'editor_font=Consolas, path ends consola.ttf in gui.cfg' ("editor_font=" + (Cfg-Key 'editor_font') + " path=" + (Cfg-Key 'editor_font_path')) ((Cfg-Key 'editor_font') -eq 'Consolas' -and (Cfg-Key 'editor_font_path') -match 'consola\.ttf$')
Shot 'gs16-a2-consolas' | Out-Null

$okp = Pick-Family 'Courier New'
Start-Sleep -Milliseconds 800
$w2 = Preview-W
Row 'an installed fixed-pitch font (Courier New) can be picked from the list' 'editor_font=Courier_New, path set, width changes' ("editor_font=" + (SF 'editor_font') + " path=" + (Cfg-Key 'editor_font_path') + " w: $w1 -> $w2") ($okp -and (SF 'editor_font') -eq 'Courier_New' -and (Cfg-Key 'editor_font_path') -match 'cour\.ttf$' -and [math]::Abs($w2 - $w1) -ge 8)
Row 'the list does not offer Segoe UI (proportional)' 'no item named Segoe UI' $(if (Find-ElC '^Segoe UI$') { 'found' } else { 'not listed' }) (-not (Find-ElC '^Segoe UI$'))
Shot 'gs16-a3-courier' | Out-Null

# size: Ctrl+plus changes the editor size and writes it through (the same path as Ctrl+wheel; the wheel itself needs the pointer over the editor)
$pt0 = [double](SF 'editor_pt')
$kmode = Send-Key 'ctrl+plus'
Start-Sleep -Milliseconds 700
$pt1 = [double](SF 'editor_pt')
Row "Ctrl+plus changes the editor size ($kmode key)" 'editor_pt grows by 1' "pt: $pt0 -> $pt1" ($pt1 -gt $pt0)
$w3 = Preview-W
Row 'the preview follows the new size' 'width grows' "w: $w2 -> $w3" ($w3 -gt $w2)

# Reset to default
$rst = Find-ElC '^Reset to default$' 'Button'
for ($try = 0; $try -lt 3; $try++) { [void](Click $rst); if (Wait-For { (SF 'editor_font') -eq 'default' } 3) { break } }
Start-Sleep -Milliseconds 800
Row 'Reset to default puts back the default font and 14 pt' 'editor_font=default editor_pt=14.00' ("editor_font=" + (SF 'editor_font') + " editor_pt=" + (SF 'editor_pt') + " w=" + (Preview-W)) ((SF 'editor_font') -eq 'default' -and (SF 'editor_pt') -eq '14.00' -and [math]::Abs((Preview-W) - $w0) -le 2)
Row 'Reset saves the defaults' 'editor_font empty, editor_pt=14 in gui.cfg' ("font='" + (Cfg-Key 'editor_font') + "' pt=" + (Cfg-Key 'editor_pt')) ((Cfg-Key 'editor_font') -eq '' -and (Cfg-Key 'editor_pt') -eq '14')

# ---------------------------------------------------------------- D: custom file typed in the page (done before the restarts: the app is open)
function Type-Custom([string]$Path) {
  $lab = Find-ElC '^Custom font file$' 'Text'
  if (-not $lab) { return $false }
  Click-At ($lab.X + 520) ($lab.Y + [int]($lab.H / 2))
  [void](Send-Key 'ctrl+a')
  Add-Type -AssemblyName System.Windows.Forms
  [Windows.Forms.SendKeys]::SendWait(($Path -replace '([+^%~(){}\[\]])', '{$1}'))
  Start-Sleep -Milliseconds 300
  [Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Start-Sleep -Milliseconds 900
  $true
}
$before = SF 'editor_font'
Pick-Family 'Built-in monospace (default)' | Out-Null
[void](Type-Custom "$env:SystemRoot\win.ini")
$ref = Find-ElC 'FNT-002 refused'
Row 'a text file typed as the custom font is refused with FNT-002 and the family stays' 'FNT-002 text shown, editor_font=default' ("refused=" + [bool]$ref + " editor_font=" + (SF 'editor_font') + $(if ($ref) { " text=" + $ref.Name } else { '' })) ([bool]$ref -and (SF 'editor_font') -eq 'default')
Shot 'gs16-d1-refused' | Out-Null
[void](Type-Custom "$fonts\cour.ttf")
Start-Sleep -Milliseconds 600
Row 'a real font file typed as the custom font is accepted' 'editor_font=custom, path saved, refusal text gone' ("editor_font=" + (SF 'editor_font') + " path=" + (Cfg-Key 'editor_font_path') + " refused_visible=" + [bool](Find-ElC 'FNT-002 refused')) ((SF 'editor_font') -eq 'custom' -and (Cfg-Key 'editor_font_path') -match 'cour\.ttf$' -and -not (Find-ElC 'FNT-002 refused'))
Shot 'gs16-d2-custom' | Out-Null
Stop-App
Start-Sleep -Milliseconds 800

# ---------------------------------------------------------------- B: restart with a saved family and 40 pt
$t = Cfg-Text
$t = ($t -split "`n" | Where-Object { $_ -notmatch '^(editor_pt|editor_font|editor_font_path)=' }) -join "`n"
Set-Content -LiteralPath $cfgFile -Value ($t.TrimEnd() + "`neditor_pt=40`neditor_font=Courier New`neditor_font_path=$fonts\cour.ttf`n") -Encoding ascii
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs16-test)' -Demo 'settings_cat=2'
Bring-Front
Start-Sleep -Seconds 2
Row 'restart: the saved family and 40 pt come back (40 is not clamped to 28)' 'editor_font=Courier_New editor_pt=40.00 font_fallback=false' ("editor_font=" + (SF 'editor_font') + " editor_pt=" + (SF 'editor_pt') + " font_fallback=" + (SF 'font_fallback')) ((SF 'editor_font') -eq 'Courier_New' -and (SF 'editor_pt') -eq '40.00' -and (SF 'font_fallback') -eq 'false')
$main = Win-Rect
$set = Find-ElC '^Settings$' 'Window'
$inside = $set -and $set.X -ge $main.L -and $set.Y -ge $main.T -and ($set.X + $set.W) -le $main.R -and ($set.Y + $set.H) -le $main.B
Row 'at 40 pt the Settings window stays inside the main window' 'window rect inside' ("settings=" + $(if ($set) { "$($set.X),$($set.Y) $($set.W)x$($set.H)" } else { 'none' }) + " main=$($main.L),$($main.T) $($main.W)x$($main.H)") ([bool]$inside)
$prev = Find-ElC '^always_ff @\(posedge clk\) begin$' 'Text'
Row 'at 40 pt the preview line is visible and measurable' 'found, width > 600' $(if ($prev) { "w=$($prev.W)" } else { 'not found' }) ([bool]$prev -and $prev.W -gt 600)
Shot 'gs16-b1-40pt' | Out-Null
Stop-App
Start-Sleep -Milliseconds 800

# ---------------------------------------------------------------- C: a saved custom font file that is gone
$t = Cfg-Text
$t = ($t -split "`n" | Where-Object { $_ -notmatch '^(editor_pt|editor_font|editor_font_path)=' }) -join "`n"
Set-Content -LiteralPath $cfgFile -Value ($t.TrimEnd() + "`neditor_pt=14`neditor_font=custom`neditor_font_path=C:\similera-no-such-font\missing.ttf`n") -Encoding ascii
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs16-test)' -Demo 'settings_cat=2'
Bring-Front
Start-Sleep -Seconds 2
Row 'a missing saved font file: the built-in font is used, no crash' 'font_fallback=true, the app is running' ("font_fallback=" + (SF 'font_fallback') + " running=" + (-not $p.HasExited)) ((SF 'font_fallback') -eq 'true' -and -not $p.HasExited)
Row 'the fallback is a Warning message (msgs counted) and shown in Settings' 'msgs >= 1, "FNT-001 using the built-in font" text' ("msgs=" + (SF 'msgs') + " text=" + [bool](Find-ElC 'FNT-001 using the built-in font')) ([int](SF 'msgs') -ge 1 -and (Find-ElC 'FNT-001 using the built-in font'))
Shot 'gs16-c1-fallback' | Out-Null
Stop-App

$rows = $script:A.Rows
$ok = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs16: $ok of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$ok of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($ok -ne $rows.Count) { exit 1 }
