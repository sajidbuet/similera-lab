# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-11 (Consoles > Runs: run history, diff of two runs, Keep, Delete) and GS-7 (the clock-period field in Settings > Flow)
# in the real window, own window only. Needs an unlocked desktop and an untouched mouse and keyboard. It starts its own instance with a private
# settings folder and makes three real runs of led4 first (two Normal, one Verbose) through similera-cli.
#   Runs   : the list shows the three runs; two are chosen with real clicks on their check boxes; Compare opens the diff; two Normal runs are
#            identical after masking; a Normal and a Verbose run are too (Yosys -t only adds a time prefix); a click on a line opens the Build Log;
#            Keep marks a run (.keep file); Delete asks, and skips a Keep run (RUN-003); after Keep off it deletes.
#   Clock  : Settings > Flow shows the period of the project's constraints file as MHz; typing 200 and pressing Apply rewrites only the
#            create_clock line (period 5.0) and saves the file; a bad value gives CLK-002 and leaves the file alone.
# Usage: .\verify-gs11-gs7.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 15) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs11-gs7' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Utf8-Hook([string]$Line) { [IO.File]::WriteAllText($script:A.Inject, $Line + "`n", (New-Object Text.UTF8Encoding($false))); Start-Sleep -Milliseconds 700 }
function Rvf([string]$f) { if ((Get-State) -match "rv\[[^\]]*?\b$f=(\S+)") { $Matches[1] } else { $null } }
function RVdiff { if ((Get-State) -match 'diff=(.*?) pending=') { $Matches[1] } else { '' } }
function Con([string]$f) { if ((Get-State) -match "con\[[^\]]*?\b$f=(\S+)") { $Matches[1] } else { $null } }
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg\projects" | Out-Null
$script:A.Shots = $Work
$env:SIMILERA_NO_FIRST_RUN = '1'
$proj = "$Work\cfg\projects\led4"
Copy-Item -LiteralPath "$PSScriptRoot\..\core\tests\fixtures\led4" -Destination $proj -Recurse
$cli = Join-Path (Split-Path -Parent $Exe) 'similera-cli.exe'
# three real runs: Normal, Normal, Verbose
$env:TMP = $env:TEMP
foreach ($v in @('normal', 'normal', 'verbose')) { & $cli build $proj --to synth --bundle $Bundle --verbosity $v 2>&1 | Out-Null; Start-Sleep -Seconds 1 }
$runs = @(Get-ChildItem -LiteralPath "$proj\runs" -Directory | Sort-Object Name | ForEach-Object { $_.Name })
Row 'three real runs exist' '3 run folders from similera-cli build' ("runs=" + $runs.Count) ($runs.Count -eq 3)
if ($runs.Count -ne 3) { Write-Host 'could not make the runs'; exit 1 }

$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs11-gs7)' -Demo 'log'
Bring-Front
Utf8-Hook 'con:runs'
$ok = Wait-For { (Rvf 'infos') -eq '3' } 15
Row 'Consoles > Runs lists the three runs' 'rv infos=3, sub=runs, keep_n=20' ("infos=" + (Rvf 'infos') + " sub=" + (Con 'sub') + " keep_n=" + (Rvf 'keep_n')) ($ok -and (Con 'sub') -eq 'runs' -and (Rvf 'keep_n') -eq '20')
foreach ($id in $runs) { $e = Find-ElC "^$id$" 'Text'; Row "the list shows run $id" 'id text found' ("found=" + [bool]$e) ([bool]$e) }
Shot 'gs11-a1-list' | Out-Null

function Check-Run([string]$id) {
  # the check box of the row (accessible name 'Choose this run ...'): the one whose centre is level with the run id text
  $e = Find-ElC "^$id$" 'Text'
  if (-not $e) { return $false }
  $cy = $e.Y + $e.H / 2
  $box = @(Get-Els | Where-Object { $_.Type -eq 'CheckBox' -and $_.Name -match '^Choose this run' -and $_.W -gt 0 -and [math]::Abs($_.Y + $_.H / 2 - $cy) -lt 16 }) | Select-Object -First 1
  if (-not $box) { return $false }
  [void](Click $box)
  $true
}function Sel { $s = Rvf 'sel'; if ($s) { @($s.Split(',') | Where-Object { $_ }) } else { @() } }

# ---- two real clicks on the check boxes, then Compare (two Normal runs)
[void](Check-Run $runs[0]); Start-Sleep -Milliseconds 500
[void](Check-Run $runs[1]); Start-Sleep -Milliseconds 500
Row 'two real clicks on the check boxes choose two runs' ("sel = " + $runs[0] + ", " + $runs[1]) ("sel=" + ((Sel) -join ',')) ((Sel).Count -eq 2 -and (Sel) -contains $runs[0] -and (Sel) -contains $runs[1])
$cmp = Find-ElC '^Compare$' 'Button'
Row 'Compare is enabled with two runs chosen' 'Compare enabled' ("found=" + [bool]$cmp + " enabled=" + $(if ($cmp) { $cmp.Enabled } else { $false })) ($cmp -and $cmp.Enabled)
[void](Click $cmp)
$ok = Wait-For { (RVdiff) -ne 'none' -and (RVdiff) -ne '' } 20
Row 'Compare opens the diff of the two Normal runs' 'diff A..B with steps=1' ("diff=" + (RVdiff)) ($ok -and (RVdiff) -match "$($runs[0])\.\.$($runs[1])")
Row 'two Normal runs of the same project are identical after masking' '+0 -0' ("diff=" + (RVdiff)) ((RVdiff) -match '\+0 -0')
Row 'the diff view says so' '"identical after masking" shown' ("found=" + [bool](Find-ElC 'identical after masking')) ([bool](Find-ElC 'identical after masking'))
Shot 'gs11-a2-identical' | Out-Null
$back = Find-ElC '^< Runs$' 'Button'; [void](Click $back); Start-Sleep -Milliseconds 600
Row 'the < Runs button goes back to the list' 'diff=none' ("diff=" + (RVdiff)) ((RVdiff) -match '^none')

# ---- Normal against Verbose
[void](Check-Run $runs[2]); Start-Sleep -Milliseconds 500   # a third choice drops the oldest one
Row 'choosing a third run drops the oldest choice' 'sel = run 2 and run 3 (run 1 dropped)' ("sel=" + ((Sel) -join ',')) ((Sel).Count -eq 2 -and (Sel) -contains $runs[1] -and (Sel) -contains $runs[2] -and -not ((Sel) -contains $runs[0]))
Utf8-Hook ('con:rsel=' + $runs[1] + ',' + $runs[2])
Row 'the chosen pair is the second Normal and the Verbose run' 'sel = run 2 and run 3' ("sel=" + ((Sel) -join ',')) ((Sel).Count -eq 2 -and (Sel) -contains $runs[2])
[void](Click (Find-ElC '^Compare$' 'Button'))
$ok = Wait-For { (RVdiff) -match 'step=' } 20
Row 'a Normal and a Verbose run of led4 differ only by the Yosys -t time prefix, which is masked' '+0 -0' ("diff=" + (RVdiff)) ($ok -and (RVdiff) -match '\+0 -0')
[void](Click (Find-ElC '^< Runs$' 'Button')); Start-Sleep -Milliseconds 500

# ---- a real difference: put one extra line into the newest run's Yosys log, then compare it with the one before
$log = "$proj\runs\$($runs[2])\01-yosys.log"
$txt = [IO.File]::ReadAllText($log)
$i = $txt.IndexOf("1. Executing")
[IO.File]::WriteAllText($log, $txt.Insert($i, "Warning: injected line for the diff test`n"))
Remove-Item -LiteralPath ($log -replace '\.log$', '.idx') -Force -ErrorAction SilentlyContinue   # the index is a cache: it is rebuilt
Start-Sleep -Milliseconds 400
Utf8-Hook ('con:rsel=' + $runs[1] + ',' + $runs[2]); Start-Sleep -Milliseconds 300
[void](Click (Find-ElC '^Compare$' 'Button'))
$ok = Wait-For { (RVdiff) -match 'step=' } 20
Row 'one injected line is reported as exactly one added line' '+1 -0' ("diff=" + (RVdiff)) ($ok -and (RVdiff) -match '\+1 -0')
Shot 'gs11-a3-injected' | Out-Null
# a click on the first row below the step tabs opens that line in the Build Log
$hdr = Find-ElC 'against' 'Text'
$jumped = $false
if ($hdr) { for ($k = 0; $k -lt 8 -and -not $jumped; $k++) { Click-At ($hdr.X + 400) ($hdr.Y + 62 + 17 * $k); Start-Sleep -Milliseconds 500; if ((Con 'sub') -eq 'build') { $jumped = $true } } }
Row 'a click on a diff line opens it in the Build Log' 'con sub=build, a line selected' ("sub=" + (Con 'sub') + " sel=" + (Con 'sel')) $jumped
Shot 'gs11-a4-buildlog' | Out-Null
Utf8-Hook 'con:runs'; Utf8-Hook 'con:rback'; Start-Sleep -Milliseconds 500

# ---- Keep and Delete
Utf8-Hook ('con:rsel=' + $runs[0])
$keepB = Find-ElC '^Keep$' 'Button'; [void](Click $keepB); Start-Sleep -Milliseconds 700
Row 'Keep marks the chosen run (the .keep marker file)' '.keep exists in the run folder' ("keep file=" + (Test-Path "$proj\runs\$($runs[0])\.keep")) (Test-Path "$proj\runs\$($runs[0])\.keep")
$del = Find-ElC '^Delete$' 'Button'; [void](Click $del); Start-Sleep -Milliseconds 500
$yes = Find-ElC '^Yes, delete$' 'Button'
Row 'Delete asks first' '"Yes, delete" and Cancel appear, nothing deleted yet' ("yes=" + [bool]$yes + " folder=" + (Test-Path "$proj\runs\$($runs[0])")) ($yes -and (Test-Path "$proj\runs\$($runs[0])"))
[void](Click $yes); Start-Sleep -Milliseconds 800
Row 'a Keep run is not deleted (RUN-003)' 'folder still there, toast says RUN-003' ("folder=" + (Test-Path "$proj\runs\$($runs[0])") + " toast=" + (State-Field 'toast')) ((Test-Path "$proj\runs\$($runs[0])") -and (Get-State) -match 'RUN-003')
Utf8-Hook ('con:rsel=' + $runs[0])
$off = Find-ElC '^Keep off$' 'Button'; [void](Click $off); Start-Sleep -Milliseconds 700
Row 'Keep off removes the marker' '.keep gone' ("keep file=" + (Test-Path "$proj\runs\$($runs[0])\.keep")) (-not (Test-Path "$proj\runs\$($runs[0])\.keep"))
Utf8-Hook ('con:rsel=' + $runs[0])
[void](Click (Find-ElC '^Delete$' 'Button')); Start-Sleep -Milliseconds 400
[void](Click (Find-ElC '^Yes, delete$' 'Button')); Start-Sleep -Milliseconds 900
Row 'after Keep off the run is deleted' 'folder gone, 2 runs left' ("folder=" + (Test-Path "$proj\runs\$($runs[0])") + " infos=" + (Rvf 'infos')) (-not (Test-Path "$proj\runs\$($runs[0])") -and (Rvf 'infos') -eq '2')
Shot 'gs11-a5-after-delete' | Out-Null

# ---- GS-7: the clock-period field
Stop-App
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs11-gs7)' -Demo 'settings_cat=5'
Bring-Front
$ok = Wait-For { Find-ElC '^Clock period$' 'Text' } 15
Row 'Settings > Flow shows the Clock period field' 'label found' ("found=" + [bool](Find-ElC '^Clock period$' 'Text')) $ok
$lab = Find-ElC '^Clock period$' 'Text'
Row 'the field is filled from the constraints file (10 ns shown as MHz)' 'clock value 100.0, unit mhz' ((Get-State) -replace '(?s).*(clock\[[^\]]*\]).*', '$1') ((Get-State) -match 'clock\[value="100\.0" unit=mhz')
Row 'the target line says what nextpnr will use' '200.00 MHz not yet: 100.00 MHz target shown' ("found=" + [bool](Find-ElC 'nextpnr target: 100\.00 MHz')) ([bool](Find-ElC 'nextpnr target: 100\.00 MHz'))
Shot 'gs11-b1-clock' | Out-Null
$xdc0 = [IO.File]::ReadAllText("$proj\led4.xdc")
if ($lab) { Click-At ($lab.X + $lab.W + 60) ($lab.Y + [int]($lab.H / 2)); [void](Send-Key 'ctrl+a'); Utf8-Hook 'text:200' }
[void](Click (Find-ElC '^Apply$' 'Button')); Start-Sleep -Milliseconds 900
$xdc1 = [IO.File]::ReadAllText("$proj\led4.xdc")
Row 'typing 200 (MHz) and Apply rewrites the create_clock period to 5.0 ns and saves the file' 'create_clock -period 5.0 [get_ports clk] on disk' (($xdc1 -split "`n" | Where-Object { $_ -match 'create_clock' }) -join ' ') ($xdc1 -match 'create_clock -period 5\.0 \[get_ports clk\]')
$other0 = @($xdc0 -split "`n" | Where-Object { $_ -notmatch 'create_clock' }); $other1 = @($xdc1 -split "`n" | Where-Object { $_ -notmatch 'create_clock' })
Row 'every other line of the constraints file is unchanged' 'same lines' ("lines " + $other0.Count + " / " + $other1.Count) ((($other0 -join "`n") -eq ($other1 -join "`n")))
Row 'the target line follows the file' '200.00 MHz' ("found=" + [bool](Find-ElC 'nextpnr target: 200\.00 MHz')) ([bool](Find-ElC 'nextpnr target: 200\.00 MHz'))
# a bad value
$lab = Find-ElC '^Clock period$' 'Text'
if ($lab) { Click-At ($lab.X + $lab.W + 60) ($lab.Y + [int]($lab.H / 2)); [void](Send-Key 'ctrl+a'); Utf8-Hook 'text:abc' }
[void](Click (Find-ElC '^Apply$' 'Button')); Start-Sleep -Milliseconds 700
$xdc2 = [IO.File]::ReadAllText("$proj\led4.xdc")
Row 'a bad value is refused with CLK-002 and the file is not touched' 'file unchanged, message CLK-002' ("unchanged=" + ($xdc2 -eq $xdc1) + " msg=" + [bool](Find-ElC 'CLK-002')) (($xdc2 -eq $xdc1) -and (Find-ElC 'CLK-002'))
Shot 'gs11-b2-bad' | Out-Null
Stop-App

$rows = $script:A.Rows
$okc = @($rows | Where-Object { $_.Status -eq 'OK' }).Count
Write-Host "gs11-gs7: $okc of $($rows.Count) rows OK"
if ($Out) {
  $md = "| Item | Expected | Observed | Status |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$okc of $($rows.Count) rows OK`n"
  Set-Content -LiteralPath $Out -Value $md -Encoding utf8
}
if ($okc -ne $rows.Count) { exit 1 }
