# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-14 (b2), the "Compare RTL vs netlist" view of the post-synthesis functional simulation, in the real window, own window only.
# Needs an unlocked desktop and an untouched mouse and keyboard. Each part starts its own instance with a private settings folder and a copy of the MINI-CPU fixture
# as the project (the app opens the folder `projects\led4` of its settings folder first, whatever the project inside is called).
#   A  as it is      : a real click on the Flow Navigator row "Simulate Mapped Netlist" runs the flow on a worker thread; the tab "Compare RTL vs netlist" shows two rows
#                      per compared signal (14), no marker, the note N-1 and "no difference" (515 samples, 7 signals); the camera button saves the SVG with the note.
#   B  flipped LUT   : the demo hook simnet_mut=_087_ flips the INIT of that LUT cell in a copy of the netlist first: the view marks the first differing clock edge
#                      (pc at 44,999 ps), the list names it, a real click on a difference moves cursor A to its clock edge and selects the netlist row, SIM-002 is in Messages.
#   C  hierarchical  : the project key netlist_tb=tb_mini_cpu.sv (reaches into the design by name) gives SIM-001 in Messages, nothing compared, no traces.
# Usage: .\verify-gs14b.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 15) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs14b' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Net { if ((Get-State) -match '(net\[[^\]]*\])') { $Matches[1] } else { 'net[none]' } }
function NetF([string]$f) { if ((Net) -match "\b$f=(\S+?)(\s|\])") { $Matches[1] } else { $null } }
function Not-Blank([string]$Png) {
  if (-not $Png -or -not (Test-Path -LiteralPath $Png)) { return $false }
  $b = New-Object Drawing.Bitmap $Png; $seen = @{}
  for ($y = 0; $y -lt $b.Height; $y += 9) { for ($x = 0; $x -lt $b.Width; $x += 9) { $seen[$b.GetPixel($x, $y).ToArgb()] = 1 } }
  $b.Dispose(); $seen.Count -gt 24
}
function New-Cfg([string]$Dir, [string]$ExtraKey = '') {
  Remove-Item -LiteralPath $Dir -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path "$Dir\cfg\projects" | Out-Null
  Copy-Item -LiteralPath "$PSScriptRoot\..\core\tests\fixtures\mini-cpu" -Destination "$Dir\cfg\projects\led4" -Recurse
  if ($ExtraKey) { Add-Content -LiteralPath "$Dir\cfg\projects\led4\similera.proj" -Value $ExtraKey -Encoding ascii }
}
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'
$env:TMP = $env:TEMP
$exp = "$Work\export"; New-Item -ItemType Directory -Force -Path $exp | Out-Null
$env:SIMILERA_EXPORT_DIR = $exp

# ---------------------------------------------------------------- A: as it is
New-Cfg "$Work\a"
$p = Start-App -Exe $Exe -Cfg "$Work\a\cfg" -State "$Work\a\state.txt" -Inject "$Work\a\inject.txt" -Bundle $Bundle -Suffix '(gs14b)'
Bring-Front
$row = Find-ElC '^Simulate Mapped Netlist$'
Row 'the Flow Navigator has the row "Simulate Mapped Netlist"' 'row found' ("found=" + [bool]$row) ([bool]$row)
if ($row) { [void](Click $row) }
$ok = Wait-For { (NetF 'run') -eq 'true' -or (NetF 'samples') } 20
Row 'the click starts the run on a worker thread (or it is already done)' 'net run=true or samples set' (Net) $ok
$ok = Wait-For { (NetF 'samples') -ne $null -and (NetF 'run') -eq 'false' } 150
Row 'the run finishes: 515 samples, 7 signals, no difference' 'samples=515 signals=7 mism=0 ok=true compared=true' (Net) ($ok -and (NetF 'samples') -eq '515' -and (NetF 'signals') -eq '7' -and (NetF 'mism') -eq '0' -and (NetF 'ok') -eq 'true' -and (NetF 'compared') -eq 'true')
Row 'two rows per compared signal, no marker, the note is set' 'rows=14 marks=0 note=true' (Net) ((NetF 'rows') -eq '14' -and (NetF 'marks') -eq '0' -and (NetF 'note') -eq 'true')
Row 'the tab "Compare RTL vs netlist" is open' 'NetCompare in the tab list' ("tabs=" + [bool]((Get-State) -match 'NetCompare')) ([bool]((Get-State) -match 'NetCompare'))
Row 'the toast says the traces agree' 'RTL_and_mapped_netlist_agree' ("toast=" + (State-Field 'toast')) ((State-Field 'toast') -match 'RTL_and_mapped_netlist_agree|netlist_agree')
Row 'the note N-1 is on screen' 'text "Real delays belong to the vendor" found' ("found=" + [bool](Find-ElC 'Real delays belong to the vendor')) ([bool](Find-ElC 'Real delays belong to the vendor'))
Row 'the list says the traces are equal' '"equal at every sampled clock edge"' ("found=" + [bool](Find-ElC 'equal at every sampled clock edge')) ([bool](Find-ElC 'equal at every sampled clock edge'))
Row 'the strip has the button to run again' 'Simulate mapped netlist button' ("found=" + [bool](Find-ElC '^Simulate mapped netlist$' 'Button')) ([bool](Find-ElC '^Simulate mapped netlist$' 'Button'))
$png = Shot 'gs14b-a1-equal'
Row 'the window capture of the compare view is not blank' 'many colours' ("png=" + $png) (Not-Blank $png)
# export as SVG with the camera button (the environment variable replaces the file dialog)
Open-WaveControls; $cam = Find-ElC '^Export image' 'Button'
if ($cam) { [void](Click $cam); Start-Sleep -Milliseconds 600 }
$svgB = Find-ElC '^Save as SVG' 'Button'
Row 'the camera button opens the export dialog' '"Save as SVG..." found' ("cam=" + [bool]$cam + " svg=" + [bool]$svgB) ([bool]$svgB)
if ($svgB) { [void](Click $svgB); Start-Sleep -Milliseconds 900 }
$svg = @(Get-ChildItem -LiteralPath $exp -Filter *.svg -ErrorAction SilentlyContinue) | Select-Object -First 1
$txt = if ($svg) { [IO.File]::ReadAllText($svg.FullName) } else { '' }
Row 'the SVG export has both traces of a signal and the exact note as text' 'pc (RTL), pc (netlist) and the note N-1' ("file=" + [bool]$svg + " rtl=" + ($txt -match 'pc \(RTL\)') + " net=" + ($txt -match 'pc \(netlist\)') + " note=" + ($txt -match 'Real delays belong to the vendor')) ($svg -and $txt -match 'pc \(RTL\)' -and $txt -match 'pc \(netlist\)' -and $txt -match 'Functional behaviour of the mapped design, without delays\. Real delays belong to the vendor')
Stop-App

# ---------------------------------------------------------------- B: flipped LUT
New-Cfg "$Work\b"
$p = Start-App -Exe $Exe -Cfg "$Work\b\cfg" -State "$Work\b\state.txt" -Inject "$Work\b\inject.txt" -Bundle $Bundle -Suffix '(gs14b)' -Demo 'simnet_mut=_087_'
Bring-Front
$ok = Wait-For { (NetF 'samples') -ne $null -and (NetF 'run') -eq 'false' } 240
Row 'the run with the flipped LUT _087_ finishes with differences' 'ok=false compared=true, first=pc@44999' (Net) ($ok -and (NetF 'ok') -eq 'false' -and (NetF 'compared') -eq 'true' -and (NetF 'first') -eq 'pc@44999')
Row 'markers are drawn (the first 100 differences)' 'marks=100' (Net) ((NetF 'marks') -eq '100')
Row 'the toast names the first difference' 'differ ... pc at 44,999 ps' ("toast=" + (State-Field 'toast')) ((State-Field 'toast') -match 'differ' -and (State-Field 'toast') -match 'pc_at_44')
Row 'SIM-002 is in the Messages list of the shell' 'sim_msgs contains SIM-002' ("sim_msgs=" + (State-Field 'sim_msgs')) ((State-Field 'sim_msgs') -match 'SIM-002')
$png = Shot 'gs14b-b1-mismatch'
Row 'the window capture of the marked view is not blank' 'many colours' ("png=" + $png) (Not-Blank $png)
Row 'the list says how many differences there are' '"Differences (" text' ("found=" + [bool](Find-ElC '^Differences \(')) ([bool](Find-ElC '^Differences \('))
# a real click on the first difference of the list: cursor A moves to the clock edge (45 ns) and the netlist row of pc is selected
$item = Find-ElC '^\s*45 ns\s+pc\s+RTL'
if (-not $item) { $item = Find-ElC 'pc\s+RTL\s+\S+\s+netlist' }
Row 'the list has the first difference as a row' 'row "45 ns  pc  RTL .. netlist .."' ("found=" + [bool]$item + $(if ($item) { " name=" + $item.Name } else { '' })) ([bool]$item)
if ($item) { [void](Click $item); Start-Sleep -Milliseconds 700 }
Row 'a click on a difference moves cursor A to its clock edge' 'a=45.000' (Net) ((NetF 'a') -eq '45.000')
Row 'a click on a difference selects the netlist row of that signal' 'sel=pc_(netlist)' (Net) ((NetF 'sel') -eq 'pc_(netlist)')
$png = Shot 'gs14b-b2-clicked'
Row 'the capture after the click is not blank' 'many colours' ("png=" + $png) (Not-Blank $png)
# PNG export of the marked view
Open-WaveControls; $cam = Find-ElC '^Export image' 'Button'
if ($cam) { [void](Click $cam); Start-Sleep -Milliseconds 600 }
$pngB = Find-ElC '^Save as PNG' 'Button'
if ($pngB) { [void](Click $pngB); Start-Sleep -Milliseconds 1200 }
$pf = @(Get-ChildItem -LiteralPath $exp -Filter *.png -ErrorAction SilentlyContinue) | Select-Object -First 1
Row 'the PNG export of the compare view is written' 'a .png file' ("file=" + $(if ($pf) { $pf.Name + " " + $pf.Length + " bytes" } else { 'none' })) ([bool]$pf -and $pf.Length -gt 2000)
Stop-App

# ---------------------------------------------------------------- C: a testbench that reaches into the design by name
New-Cfg "$Work\c" 'netlist_tb=tb_mini_cpu.sv'
$p = Start-App -Exe $Exe -Cfg "$Work\c\cfg" -State "$Work\c\state.txt" -Inject "$Work\c\inject.txt" -Bundle $Bundle -Suffix '(gs14b)' -Demo 'simnet'
Bring-Front
$ok = Wait-For { (NetF 'samples') -ne $null -and (NetF 'run') -eq 'false' } 60
Row 'the hierarchical testbench is refused: nothing compared, no traces' 'compared=false rows=0' (Net) ($ok -and (NetF 'compared') -eq 'false' -and (NetF 'rows') -eq '0')
Row 'SIM-001 is in the Messages list of the shell' 'sim_msgs contains SIM-001' ("sim_msgs=" + (State-Field 'sim_msgs')) ((State-Field 'sim_msgs') -match 'SIM-001')
Row 'the view says why' 'text "SIM-001" in the bottom panel (hierarchical name)' ("found=" + [bool](Find-ElC 'hierarchical name')) ([bool](Find-ElC 'hierarchical name'))
Shot 'gs14b-c1-refused' | Out-Null
Stop-App

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs14b: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
