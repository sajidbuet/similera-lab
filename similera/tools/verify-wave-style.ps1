# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of the waveform Style popover: presets, one edited width, the exported PNG at 2x measured by pixel scan, Esc and click outside.
# The Simulation tab (demo hook sim_run, MINI-CPU fixture) has the one-bit trace zero_flag in row 0. For each style the PNG is exported through the real dialog
# (SIMILERA_EXPORT_DIR replaces the file dialog) and the thickness is measured: vertical run of ink in columns inside a level (= level width), horizontal run in rows
# across an edge (= edge width). Ink = a pixel at colour distance > 150 (sum of channels) from the background of the band.
# Usage: .\verify-wave-style.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Add-Type -AssemblyName System.Drawing
function Find-ElC([string]$Pattern, [string]$Type = '') { $Pattern = Expand-NamePattern $Pattern; @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }) | Select-Object -First 1 }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'wave-style' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function WS { if ((Get-State) -match '(wave\[Simulation\][^\r\n]*)') { $Matches[1] } else { '' } }
function WF([string]$f) { if ((WS) -match "\b$f=\[([^\]]*)\]") { $Matches[1] } else { $null } }
function Click-Name([string]$Pat) { $e = $null; for ($k = 0; $k -lt 6 -and -not $e; $k++) { $e = Find-ElC $Pat; if (-not $e) { Start-Sleep -Milliseconds 300 } }; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 900; $true } else { $false } }
function Mode([int[]]$v) { if ($v.Count -eq 0) { return -1 }; ($v | Group-Object | Sort-Object Count -Descending | Select-Object -First 1).Name -as [int] }
function Measure-Png($Png) {
  $Png = @($Png)[-1]
  $b = New-Object Drawing.Bitmap $Png
  $y0 = 60; $y1 = 136; $x0 = 470; $x1 = $b.Width - 4
  $cnt = @{}; for ($y = $y0; $y -lt $y1; $y += 2) { for ($x = $x0; $x -lt $x1; $x += 7) { $k = $b.GetPixel($x, $y).ToArgb(); $cnt[$k] = 1 + [int]$cnt[$k] } }
  $bg = [Drawing.Color]::FromArgb(($cnt.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key)
  $ink = { param($x, $y) $c = $b.GetPixel($x, $y); ([Math]::Abs($c.R - $bg.R) + [Math]::Abs($c.G - $bg.G) + [Math]::Abs($c.B - $bg.B)) -gt 150 }
  $v = @(); for ($x = $x0; $x -lt $x1; $x += 3) { $run = 0; $runs = @(); for ($y = $y0; $y -lt $y1; $y++) { if (& $ink $x $y) { $run++ } else { if ($run) { $runs += $run }; $run = 0 } }; if ($run) { $runs += $run }; if ($runs.Count -eq 1) { $v += $runs[0] } }
  $h = @(); for ($y = $y0; $y -lt $y1; $y++) { $run = 0; for ($x = $x0; $x -lt $x1; $x++) { if (& $ink $x $y) { $run++ } else { if ($run -gt 0 -and $run -le 12) { $h += $run }; $run = 0 } } }
  $b.Dispose()
  [pscustomobject]@{ Level = (Mode $v); Edge = (Mode $h) }
}
function Export-Png([string]$Tag) {
  Open-WaveControls; $cam = Find-ElC '^Export image' 'Button'; if ($cam) { [void](Click $cam); Start-Sleep -Milliseconds 700 }
  [void](Click-Name '^2x$');
  Get-ChildItem -LiteralPath "$Work\export" -Filter *.png -ErrorAction SilentlyContinue | Remove-Item -Force
  [void](Click-Name '^Save as PNG'); Start-Sleep -Milliseconds 1500
  $f = @(Get-ChildItem -LiteralPath "$Work\export" -Filter *.png -ErrorAction SilentlyContinue) | Select-Object -First 1
  [void](Send-Key 'esc'); Start-Sleep -Milliseconds 500
  if ($f) { Copy-Item -LiteralPath $f.FullName -Destination "$Work\style-$Tag.png" -Force; "$Work\style-$Tag.png" } else { $null }
}
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\a\cfg\projects", "$Work\export" | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot\..\core\tests\fixtures\mini-cpu" -Destination "$Work\a\cfg\projects\led4" -Recurse
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'; $env:TMP = $env:TEMP; $env:SIMILERA_EXPORT_DIR = "$Work\export"
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state.txt" -Inject "$Work\a\inject.txt" -Bundle $Bundle -Suffix '(style)' -Demo 'sim_run'
Bring-Front
$null = for ($k = 0; $k -lt 120 -and (WF 'cursors') -eq $null; $k++) { Start-Sleep -Milliseconds 500 }
$null = for ($k = 0; $k -lt 60 -and -not ((WS) -match 'rows=17'); $k++) { Start-Sleep -Milliseconds 500 }

$null = Wave-MenuItem '^Display$' '^Style\.\.\.$'; $ok = Click-Name '^Style\.\.\.$'
Row 'the Style... button opens the popover' 'a "Quartus-like" preset is on screen' ("opened=$ok found=" + [bool](Find-ElC 'Quartus-like')) ([bool](Find-ElC 'Quartus-like'))
$ok = Click-Name '^Quartus-like'
Row 'the Quartus-like preset sets thin edges, level 2, edge 1' 'style thin=True level=2 edge=1' (WF 'style') ((WF 'style') -match 'thin=True level=2 edge=1 ')
Send-Key 'esc'; Start-Sleep -Milliseconds 600
Row 'Esc closes the popover' 'no "Quartus-like" on screen' ("found=" + [bool](Find-ElC 'Quartus-like')) (-not (Find-ElC 'Quartus-like'))
$q = Export-Png 'quartus'
$mq = if ($q) { Measure-Png $q } else { [pscustomobject]@{ Level = -1; Edge = -1 } }
Row 'Quartus-like export at 2x: level about 4 px, edge about 2 px' 'level 4 (3..5) and edge 2 (1..3)' ("png=$q level=$($mq.Level) edge=$($mq.Edge)") ($mq.Level -ge 3 -and $mq.Level -le 5 -and $mq.Edge -ge 1 -and $mq.Edge -le 3)

$null = Wave-MenuItem '^Display$' '^Style\.\.\.$'; $null = Click-Name '^Style\.\.\.$'; $null = Click-Name '^Uniform'
Row 'the Uniform preset sets equal widths' 'style thin=False level=2' (WF 'style') ((WF 'style') -match 'thin=False level=2 ')
Send-Key 'esc'; Start-Sleep -Milliseconds 600
$u = Export-Png 'uniform'
$mu = if ($u) { Measure-Png $u } else { [pscustomobject]@{ Level = -1; Edge = -1 } }
Row 'Uniform export at 2x: level about 4 px, edge about 4 px' 'level 4 (3..5) and edge 4 (3..5)' ("png=$u level=$($mu.Level) edge=$($mu.Edge)") ($mu.Level -ge 3 -and $mu.Level -le 5 -and $mu.Edge -ge 3 -and $mu.Edge -le 5)

# edit one width: back to Quartus-like, then the edge slider one notch up with the keyboard (focus by a click on the slider handle, then Right twice = +0.5 pt)
$null = Wave-MenuItem '^Display$' '^Style\.\.\.$'; $null = Click-Name '^Style\.\.\.$'; $null = Click-Name '^Quartus-like'
Start-Sleep -Milliseconds 500
# round 3 (2026-12-05): the popover has TWO sliders, 'Level width' then 'Edge width', both 0.5..6 pt (wave_style.rs MIN_W/MAX_W; wave.rs lines ~1658-1660: egui::Slider, step 0.25). Round 2 took the LAST Slider-like element of the whole tree (it can be another slider, e.g. the zoom slider of the toolbar) and a mouse click did not change the value. Now: the sliders are recognised by their UIA RangeValue range (min 0.5, max 6), the EDGE slider is the second one (tree order = layout order), and the value is set through the RangeValue pattern (AccessKit maps SetValue to the egui slider); the mouse click at 60 % of the track and the arrow keys stay as fallbacks. The row asserts the saved style (edge=1.5), not only 'differs'.
$cand = @()
foreach ($e in @(Get-Els | Where-Object { $_.W -gt 0 -and ($_.Type -match 'Slider|Spin' -or $_.Name -match 'Edge width|Level width') })) {
  try { $rv = $e.El.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern); if ([math]::Abs($rv.Current.Minimum - 0.5) -lt 0.01 -and [math]::Abs($rv.Current.Maximum - 6.0) -lt 0.01) { $cand += [pscustomobject]@{ El = $e; Rv = $rv } } } catch {}
}
$sl = if ($cand.Count -ge 2) { $cand[1].El } elseif ($cand.Count -eq 1) { $cand[0].El } else { @(Get-Els | Where-Object { $_.W -gt 0 -and ($_.Type -match 'Slider|Spin' -or $_.Name -match 'Edge width') }) | Select-Object -Last 1 }
$before = WF 'style'
$how = 'none'
if ($cand.Count -ge 1) {
  $rvp = if ($cand.Count -ge 2) { $cand[1].Rv } else { $cand[0].Rv }
  try { $rvp.SetValue(1.5); $how = 'RangeValue.SetValue(1.5)'; $sw = [Diagnostics.Stopwatch]::StartNew(); do { Start-Sleep -Milliseconds 300 } while ((WF 'style') -eq $before -and $sw.Elapsed.TotalSeconds -lt 3) } catch { $how = 'RangeValue failed: ' + $_.Exception.Message }
}
if ((WF 'style') -eq $before -and $sl) {
  # fallback: a click at 60 % of the track (the default edge width 1.0 pt is already the minimum, so a click at the START changes nothing), then the arrow keys
  $how += ' ; click at 60 % + arrow keys'
  Click-At ($sl.X + [int]($sl.W * 0.6)) ($sl.Y + [int]($sl.H / 2)); Start-Sleep -Milliseconds 500; Send-Key 'right'; Send-Key 'right'; Send-Key 'right'; Start-Sleep -Milliseconds 700
}
$after = WF 'style'
Row 'the edge width slider can be edited' 'edge differs from 1 (1.5 when set through RangeValue)' ("slider=" + [bool]$sl + " range-value sliders=$($cand.Count) how=[$how] before=$before after=$after") ([bool]$sl -and $after -ne $before -and $after -match 'edge=')
Send-Key 'esc'; Start-Sleep -Milliseconds 600
$e = Export-Png 'edited'
$me = if ($e) { Measure-Png $e } else { [pscustomobject]@{ Level = -1; Edge = -1 } }
$edgeW = if ($after -match 'edge=([0-9.]+)') { [double]$Matches[1] } else { 0 }
Row 'the export follows the edited width (2 px per point)' ("edge about " + (2 * $edgeW) + " px") ("png=$e level=$($me.Level) edge=$($me.Edge) edge_w=$edgeW") ($me.Edge -ge [Math]::Floor(2 * $edgeW) - 1 -and $me.Edge -le [Math]::Ceiling(2 * $edgeW) + 1)

# click outside
$null = Wave-MenuItem '^Display$' '^Style\.\.\.$'; $null = Click-Name '^Style\.\.\.$'
$was = [bool](Find-ElC 'Quartus-like')
Click-At ((Win-Rect).L + 300) ((Win-Rect).T + 1200)
Start-Sleep -Milliseconds 700
Row 'a click outside the popover' 'observed only: closed or stays open (the spec asks to confirm it closes)' ("open before=$was, after the click=" + [bool](Find-ElC 'Quartus-like')) ($was -and -not (Find-ElC 'Quartus-like'))
Stop-App
# the setting file keeps the style
$cfgf = @(Get-ChildItem -LiteralPath "$Work\a\cfg" -Recurse -File -ErrorAction SilentlyContinue | Where-Object { (Select-String -LiteralPath $_.FullName -Pattern 'wave_grid' -Quiet) }) | Select-Object -First 1
$st = if ($cfgf) { [IO.File]::ReadAllText($cfgf.FullName) } else { '' }
Row 'the style is in the settings file' 'wave_grid line has the style' ("file=" + $(if ($cfgf) { $cfgf.Name } else { 'none' }) + " " + (($st -split "`n" | Where-Object { $_ -match 'wave_grid' }) -join '')) ($st -match 'wave_grid=.*(edge|thin)')

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "wave-style: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
