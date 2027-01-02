# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-9 (waveform extras: groups, dividers, a colour per signal, reverse bit order, saved view) in the real window, own window only.
# Needs an unlocked desktop and an untouched mouse. The MINI-CPU fixture is the project; "Run Simulation" (demo hook sim_run) fills the Simulation tab with 17 signals.
# The rows of the names column are clicked by position (row 0 is the first signal; four rows are visible without scrolling at the default panel sizes), the
# right-click menu and the rename window by their accessible names. Everything else is read back from the state dump (wave[Simulation] ... groups= order=[...]).
#   A  select by Ctrl+click, group, collapse and expand, rename, undo and redo
#   B  divider add, rename, remove; colour; reverse bit order; drag a row to the front and into a group
#   C  SVG export has the group and divider names and is well-formed XML; Save VCD writes the .simwave with layout, color, reversed
#   D  a second instance opens the VCD: groups, dividers, colour and reverse order come back
# Usage: .\verify-gs9.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 15) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs9' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function WS { if ((Get-State) -match '(wave\[Simulation\][^\r\n]*)') { $Matches[1] } else { '' } }
function WF([string]$f) { $s = WS; if ($s -match "\b$f=\[([^\]]*)\]") { $Matches[1] } elseif ($s -match "\b$f=(\S+)") { $Matches[1] } else { $null } }
function Short([string]$s) { $s -replace '^wave\[Simulation\].*?(groups=)', '$1' -replace ' (zero_flag|state)=.*$', '' }
# geometry of the names column, measured on the default layout (window at its start size): row pitch 66.5 px, first row centre 532 px below the window top
function RowY([int]$i) { $r = Win-Rect; [int]($r.T + 532 + 66.5 * $i) }
function NameX { $r = Win-Rect; [int]($r.L + 900) }
function Hold([string]$m) { Hook-Line "hold:$m" }
function Row-Click([int]$i, [switch]$Right, [string]$Mod = 'none') { if ($Mod -ne 'none') { Hold $Mod }; if ($Right) { Click-At (NameX) (RowY $i) -Right } else { Click-At (NameX) (RowY $i) }; if ($Mod -ne 'none') { Hold 'none' } }
function Row-Dbl([int]$i) { Bring-Front; $x = NameX; $y = RowY $i; Move-Mouse $x $y; Start-Sleep -Milliseconds 150; Move-Mouse ($x + 1) $y; Start-Sleep -Milliseconds 150; foreach ($k in 1, 2) { [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 70 }; Start-Sleep -Milliseconds 500 }
# drag from the middle of row $a to the point `frac` (0..1) of the height of row $b (frac 0.1 = in front of it, 0.5 = on it), or to y below the last row when $b is -1
function Row-Drag([int]$a, [double]$b, [double]$frac) {
  Bring-Front; $x = NameX; $y0 = RowY $a; $y1 = if ($b -lt 0) { [int]((Win-Rect).T + 532 + 66.5 * 16.9) } else { [int]((RowY ([int]$b)) - 33.25 + 66.5 * $frac) }
  Move-Mouse $x $y0; Start-Sleep -Milliseconds 150; Move-Mouse ($x + 1) $y0; Start-Sleep -Milliseconds 120
  [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
  for ($k = 1; $k -le 10; $k++) { Move-Mouse $x ([int]($y0 + ($y1 - $y0) * $k / 10)); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 200; [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 500
}
function Menu([string]$Pat) { $b = $null; for ($k = 0; $k -lt 6 -and -not $b; $k++) { $b = Find-ElC $Pat 'Button'; if (-not $b) { Start-Sleep -Milliseconds 250 } }; if ($b) { [void](Click $b); Start-Sleep -Milliseconds 1000; $true } else { $false } }
function Start-One([string]$Dir, [string]$Demo = 'sim_run') {
  $p = Start-App -Exe $Exe -Cfg "$Dir\cfg" -State "$Dir\state.txt" -Inject "$Dir\inject.txt" -Bundle $Bundle -Suffix '(gs9)' -Demo $Demo
  Bring-Front
  [void](Wait-For { (WF 'rows') -eq '17' } 60)
}

Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\a\cfg\projects", "$Work\export" | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot\..\core\tests\fixtures\mini-cpu" -Destination "$Work\a\cfg\projects\led4" -Recurse
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'
$env:TMP = $env:TEMP
$env:SIMILERA_EXPORT_DIR = "$Work\export"
$env:SIMILERA_VCD = "$Work\saved.vcd"

Start-One "$Work\a"
Row 'the Simulation tab shows 17 signals, no group, no divider' 'rows=17 groups=0 dividers=0' (Short (WS)) ((WF 'rows') -eq '17' -and (WF 'groups') -eq '0' -and (WF 'dividers') -eq '0')

# ---------------------------------------------------------------- A: select, group, collapse, rename, undo
Row-Click 0
Row-Click 2 -Mod ctrl
Row 'Ctrl+click adds a second row to the selection' 'sel_rows=[0, 2]' ("sel_rows=" + (WF 'sel_rows')) ((WF 'sel_rows') -eq '0, 2')
Row-Click 2 -Right
$ok = Menu '^Group 2 selected signals$'
Row 'the right-click menu has "Group 2 selected signals" and it works' 'groups=1, the group is first with 2 signals' ("menu=$ok " + (Short (WS))) ($ok -and (WF 'groups') -eq '1' -and (WF 'order') -match '^G0,s0,s2,s1' -and (WF 'gnames') -match ':2$')
$png = Shot 'gs9-a1-grouped'
Row-Dbl 0
Row 'a double click on the group header closes the group' 'rows=16 gnames ends with (closed)' (Short (WS)) ((WF 'rows') -eq '16' -and (WF 'gnames') -match '\(closed\)')
Row-Dbl 0
Row 'a second double click opens it again' 'rows=18' (Short (WS)) ((WF 'rows') -eq '18' -and (WF 'gnames') -notmatch 'closed')
Row-Click 0 -Right
$ok = Menu '^Rename group'
Start-Sleep -Milliseconds 500
Hook-Line 'ctrl+a'; Hook-Line 'text:Control'
$okb = Menu '^OK$'
Row 'rename: the window opens, the name is typed, OK applies' 'gnames=[Control:2]' ("menu=$ok ok=$okb gnames=" + (WF 'gnames')) ($ok -and $okb -and (WF 'gnames') -eq 'Control:2')
Hook-Line 'ctrl+z'
Row 'undo takes the rename back' 'gnames is not Control' ("gnames=" + (WF 'gnames')) ((WF 'gnames') -notmatch 'Control')
Hook-Line 'ctrl+shift+z'
Row 'redo brings it back' 'gnames=[Control:2]' ("gnames=" + (WF 'gnames')) ((WF 'gnames') -eq 'Control:2')

# ---------------------------------------------------------------- B: divider, colour, reverse, drag
Row-Click 3 -Right
$ok = Menu '^Add divider above$'
Row 'Add divider above puts a divider in front of the row' 'dividers=1, D0 in the order' (Short (WS)) ($ok -and (WF 'dividers') -eq '1' -and (WF 'order') -match 'D0')
$ix = @((WF 'order') -split ',').IndexOf('D0')
Row-Click $ix -Right
$ok = Menu '^Rename divider'
Start-Sleep -Milliseconds 400
Hook-Line 'ctrl+a'; Hook-Line 'text:Datapath'
$okb = Menu '^OK$'
Row 'a divider is renamed' 'dnames=[Datapath]' ("menu=$ok ok=$okb dnames=" + (WF 'dnames')) ($ok -and $okb -and (WF 'dnames') -eq 'Datapath')
Row-Click $ix -Right
$ok = Menu '^Remove divider$'
Row 'Remove divider takes it away' 'dividers=0' (Short (WS)) ($ok -and (WF 'dividers') -eq '0')
$sy = @((WF 'order') -split ',').IndexOf('s1')
Row-Click $sy -Right
$ok = Menu '^Colour Red$'
Row 'a colour swatch of the menu sets the colour of the signal' 'colors=1' ("menu=$ok " + (Short (WS))) ($ok -and (WF 'colors') -eq '1')
Row-Click $sy -Right
$ok = Menu '^Reverse bit order$'
Row 'Reverse bit order on a bus' 'reversed=1' ("menu=$ok " + (Short (WS))) ($ok -and (WF 'reversed') -eq '1')
$png = Shot 'gs9-b1-extras'
# drag: the last visible signal row to the front of the first row, then undo
$before = WF 'order'
Row-Drag 1 0 0.1
$after = WF 'order'
Row 'a drag moves a row in front of the row it is dropped on' 'order changes: s0 (row 1) is now first' ("before=$before after=$after") ($after -ne $before -and $after -match '^s0,G0')
Hook-Line 'ctrl+z'
Row 'undo puts the row back' 'order as before' ("order=" + (WF 'order')) ((WF 'order') -eq $before)

# drag into the group: a signal row onto the middle of the group header
$gi = 0; $pre = WF 'gnames'
$sig = @((WF 'order') -split ',')
$out = ($sig | Where-Object { $_ -match '^s\d+$' } | Select-Object -Last 1)
$vis = [Math]::Min(3, $sig.Count - 1)
Row-Drag $vis $gi 0.5
Row 'a drag onto the middle of a group header moves the row into the group' 'the group has 3 signals' ("before=$pre after=" + (WF 'gnames')) ((WF 'gnames') -match 'Control:3')
Hook-Line 'ctrl+z'
Row 'undo takes it out of the group again' 'the group has 2 signals' ("gnames=" + (WF 'gnames')) ((WF 'gnames') -match 'Control:2')
Row-Click 3 -Right
$ok = Menu '^Add divider above$'
$ix = @((WF 'order') -split ',').IndexOf('D0')
Row-Click $ix -Right
[void](Menu '^Rename divider'); Start-Sleep -Milliseconds 400; Hook-Line 'ctrl+a'; Hook-Line 'text:Datapath'; [void](Menu '^OK$')
Row 'the divider is added again and named for the export' 'dnames=[Datapath]' (WF 'dnames') ((WF 'dnames') -eq 'Datapath')

# ---------------------------------------------------------------- B2: cursors A and B can be hidden and shown (position kept)
Hook-Line 'hold:none'
$cb = Find-ElC '^Cursors \[K\]' 'Button'
Row 'the toolbar has the Cursors button; both cursors are shown by default' 'cursors=[AB]' ("found=" + [bool]$cb + " cursors=" + (WF 'cursors')) ([bool]$cb -and (WF 'cursors') -eq 'AB')
$posA = (WS) -replace '.*\bA=(Some\([^)]*\)|None).*', '$1'
if ($cb) { [void](Click $cb); Start-Sleep -Milliseconds 900 }
Row 'a click on Cursors hides both and keeps cursor A where it was' 'cursors=[] and A unchanged' ("cursors=" + (WF 'cursors') + " A=" + ((WS) -replace '.*\bA=(Some\([^)]*\)|None).*', '$1') + " before=$posA") ((WF 'cursors') -eq '' -and ((WS) -replace '.*\bA=(Some\([^)]*\)|None).*', '$1') -eq $posA)
$cb = Find-ElC '^Cursors \[K\]' 'Button'
if ($cb) { [void](Click $cb -Right); Start-Sleep -Milliseconds 700 }
$ca = Find-ElC '^Cursor A$'
if ($ca) { [void](Click $ca); Start-Sleep -Milliseconds 900 }
Row 'the right-click menu shows only cursor A' 'cursors=[A]' ("found=" + [bool]$ca + " cursors=" + (WF 'cursors')) ((WF 'cursors') -eq 'A')
Click-At 1500 1000; Hook-Line 'ctrl+a'
$cb = Find-ElC '^Cursors \[K\]' 'Button'
if ($cb) { [void](Click $cb); Start-Sleep -Milliseconds 900 }
Row 'Cursors with one shown hides it; again shows both, A is back at its place' 'cursors=[] then [AB], A unchanged' ("cursors=" + (WF 'cursors')) ((WF 'cursors') -eq '')
$cb = Find-ElC '^Cursors \[K\]' 'Button'
if ($cb) { [void](Click $cb); Start-Sleep -Milliseconds 900 }
Row 'shown again: both, position kept' 'cursors=[AB]' ("cursors=" + (WF 'cursors') + " A=" + ((WS) -replace '.*\bA=(Some\([^)]*\)|None).*', '$1')) ((WF 'cursors') -eq 'AB' -and ((WS) -replace '.*\bA=(Some\([^)]*\)|None).*', '$1') -eq $posA)
# ---------------------------------------------------------------- C: export and save
Open-WaveControls; $cam = Find-ElC '^Export image' 'Button'
if ($cam) { [void](Click $cam); Start-Sleep -Milliseconds 600 }
$svgB = Find-ElC '^Save as SVG' 'Button'
if ($svgB) { [void](Click $svgB); Start-Sleep -Milliseconds 1000 }
$svg = @(Get-ChildItem -LiteralPath "$Work\export" -Filter *.svg -ErrorAction SilentlyContinue) | Select-Object -First 1
$txt = if ($svg) { [IO.File]::ReadAllText($svg.FullName) } else { '' }
$wf = $false; try { $x = New-Object Xml.XmlDocument; $x.LoadXml($txt); $wf = $true } catch {}
Row 'the SVG export is well-formed XML and shows the group and the divider' 'XML parses; texts Control and Datapath' ("file=" + [bool]$svg + " xml=$wf group=" + ($txt -match '>Control\s+\(\d+\)<') + " divider=" + ($txt -match '>Datapath<')) ($svg -and $wf -and $txt -match '>Control\s+\(\d+\)<' -and $txt -match '>Datapath<')
Open-WaveControls; $sv = Find-ElC '^Save VCD' 'Button'
Row 'the Simulation tab has the Save VCD button' 'found' ("found=" + [bool]$sv) ([bool]$sv)
if ($sv) { [void](Click $sv); Start-Sleep -Milliseconds 900 }
$sw = "$Work\saved.simwave"
$j = if (Test-Path -LiteralPath $sw) { [IO.File]::ReadAllText($sw) } else { '' }
Row 'the .simwave file has layout, color and reversed' 'keys layout, color, reversed; the names Control and Datapath' ("file=" + (Test-Path -LiteralPath $sw) + " layout=" + ($j -match '"layout"') + " color=" + ($j -match '"color"') + " reversed=" + ($j -match '"reversed"')) ($j -match '"layout"' -and $j -match '"color"' -and $j -match '"reversed"' -and $j -match 'Control' -and $j -match 'Datapath')
$keep = @{ order = WF 'order'; g = WF 'gnames'; d = WF 'dnames' }
Stop-App

# ---------------------------------------------------------------- D: a second instance opens the file
Remove-Item -LiteralPath "$Work\a\state.txt" -Force -ErrorAction SilentlyContinue
Start-One "$Work\a"
Row 'the new instance starts with a plain list' 'groups=0' (Short (WS)) ((WF 'groups') -eq '0')
Open-WaveControls; $ov = Find-ElC '^Open VCD' 'Button'
if ($ov) { [void](Click $ov) }
$ok = Wait-For { (WF 'groups') -eq '1' } 15
Row 'Open VCD restores the group, the divider, the colour and the reverse order' 'groups=1 dividers=1 colors=1 reversed=1 and the same names' ("old order=" + $keep.order + " | " + (Short (WS))) ($ok -and (WF 'dividers') -eq '1' -and (WF 'colors') -eq '1' -and (WF 'reversed') -eq '1' -and (WF 'gnames') -eq $keep.g -and (WF 'dnames') -eq $keep.d)
Row 'the order of the rows is the saved one' ("order=" + $keep.order) ("order=" + (WF 'order')) ((WF 'order') -eq $keep.order)
$png = Shot 'gs9-d1-reopened'
Stop-App

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs9: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
