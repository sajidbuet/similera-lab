# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of GS-1 (Check Environment) and GS-12 (verbosity level, "Explain this step").
#   GS-1: the first start shows the window by itself and saves first_run_done; Re-check, Copy report (clipboard read back), Esc; no window at the second
#         start; the Welcome card opens it again.
#   GS-12: the info icon of a flow stage opens the popover and does not run the step; Esc and a click outside close it; Settings > Flow verbosity is saved;
#          a run at "verbose" records -t in commands.jsonl and "verbose" in run.json; the Build Log header shows the level and the "Explain step" chip.
# Needs an unlocked desktop and an untouched mouse. Usage: .\verify-gs1-gs12.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 20) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'gs1-gs12' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function SF([string]$n) { State-Field $n }
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg" | Out-Null
$script:A.Shots = $Work
$cfgFile = "$Work\cfg\gui.cfg"
function Cfg-Text { if (Test-Path -LiteralPath $cfgFile) { Get-Content -LiteralPath $cfgFile -Raw } else { '' } }
$proj = "$Work\cfg\start\led4"   # the first start's example (1.0.3)
function Runs { @(Get-ChildItem -LiteralPath "$proj\runs" -Directory -ErrorAction SilentlyContinue | Sort-Object Name) }
Remove-Item Env:SIMILERA_NO_FIRST_RUN -ErrorAction SilentlyContinue; $env:SIMILERA_ALLOW_FIRST_RUN = '1'   # this script tests the first-run window itself

# ---------------------------------------------------------------- GS-1: first start
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs1-test)'
Bring-Front
$ok = Wait-For { (SF 'doc_open') -eq 'true' -and [int](SF 'doc_rows') -ge 10 -and (SF 'doc_running') -eq 'false' } 60
Row 'the first start shows Check Environment by itself and the checks finish' 'doc_open=true, >= 10 rows, not running' ("open=" + (SF 'doc_open') + " rows=" + (SF 'doc_rows') + " running=" + (SF 'doc_running')) $ok
Row 'first_run_done is saved at once' 'first_run_done=1 in gui.cfg' (((Cfg-Text) -split "`n" | Where-Object { $_ -match 'first_run_done' }) -join ' ') ((Cfg-Text) -match 'first_run_done=1')
Shot 'gs1-first-run' | Out-Null
$re = Find-ElC '^Re-check$' 'Button'; $cp = Find-ElC '^(Copy report|Copied)$' 'Button'
Row 'the window has Re-check and Copy report buttons' 'both found' ("recheck=" + [bool]$re + " copy=" + [bool]$cp) ([bool]$re -and [bool]$cp)
# Copy report: the text is on the real clipboard
Set-Clipboard -Value 'before'
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC '^(Copy report|Copied)$' 'Button')); Start-Sleep -Milliseconds 500; if ((Get-Clipboard -Raw) -match 'SIMILERA environment check') { break } }
$clip = Get-Clipboard -Raw
Row 'Copy report puts the plain-text report on the clipboard' 'text starts with "SIMILERA environment check"' (($clip -split "`n" | Select-Object -First 2) -join ' / ') ($clip -match 'SIMILERA environment check' -and $clip -match 'ok,')
# Re-check
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC '^Re-check$' 'Button')); if (Wait-For { (SF 'doc_running') -eq 'true' } 3) { break } }
$ok2 = Wait-For { (SF 'doc_running') -eq 'false' -and [int](SF 'doc_rows') -ge 10 } 60
Row 'Re-check runs the checks again' 'running, then the same number of rows' ("rows=" + (SF 'doc_rows') + " running=" + (SF 'doc_running')) $ok2
# Esc closes it
$k = Send-Key 'esc'
$closed = Wait-For { (SF 'doc_open') -eq 'false' } 6
Row "Esc closes the window ($k key)" 'doc_open=false' ("doc_open=" + (SF 'doc_open')) $closed
Stop-App
Start-Sleep -Milliseconds 800

# ---------------------------------------------------------------- GS-1: second start, Welcome card
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs1-test)'
Bring-Front
Start-Sleep -Seconds 3
Row 'the second start does not show the window again' 'doc_open=false' ("doc_open=" + (SF 'doc_open')) ((SF 'doc_open') -eq 'false')
[void](Click (Find-ElC '^Welcome$' 'TabItem')); Start-Sleep -Milliseconds 900   # the saved layout may show another tab
$card = Find-ElC 'Check the tools, the chip databases'
Row 'the Welcome page has a Check Environment card' 'found' ("found=" + [bool]$card) ([bool]$card)
for ($try = 0; $try -lt 3 -and $card; $try++) { [void](Click (Find-ElC 'Check the tools, the chip databases')); if (Wait-For { (SF 'doc_open') -eq 'true' } 4) { break } }
$ok3 = Wait-For { (SF 'doc_open') -eq 'true' -and (SF 'doc_running') -eq 'false' -and [int](SF 'doc_rows') -ge 10 } 60
Row 'the Welcome card opens Check Environment and the checks finish' 'doc_open=true, rows >= 10' ("open=" + (SF 'doc_open') + " rows=" + (SF 'doc_rows')) $ok3
[void](Send-Key 'esc'); [void](Wait-For { (SF 'doc_open') -eq 'false' } 5)

# ---------------------------------------------------------------- GS-12: info icon of a stage
$icons = @(Get-Els | Where-Object { $_.Name -cmatch '^Explain this step' -and $_.W -gt 0 -and -not $_.Off })
Row 'the Flow Navigator has an info icon on each of the 7 stages' '7 icons' ("found=" + $icons.Count) ($icons.Count -eq 7)
$runs0 = (Runs).Count
if ($icons.Count -ge 4) {
  # index 3 = Run Synthesis (simulate, waveform, lint, synthesize, implement, bitstream, program)
  for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC '^Explain this step' '' 3)); if (Wait-For { (SF 'step_help') -eq 'synthesize' } 4) { break } }
}
Row 'the info icon of Run Synthesis opens its popover' 'step_help=synthesize' ("step_help=" + (SF 'step_help')) ((SF 'step_help') -eq 'synthesize')
Start-Sleep -Milliseconds 500
Row 'the popover shows the text of the step' 'window named Explain this step with the Yosys text' ("found=" + [bool](Find-ElC 'Explain this step' 'Window')) ([bool](Find-ElC 'Explain this step' 'Window') -or [bool](Find-ElC 'turns your design into the parts' ''))
Shot 'gs12-step-help' | Out-Null
Start-Sleep -Milliseconds 500
Row 'clicking the info icon did not run the step' 'no new run folder' ("runs $runs0 -> " + (Runs).Count) ((Runs).Count -eq $runs0)
$k = Send-Key 'esc'
Row "Esc closes the popover ($k key)" 'step_help=-' ("step_help=" + (SF 'step_help')) (Wait-For { (SF 'step_help') -eq '-' } 5)
# click outside closes it: the info icon of Run Implementation, then a click on the status bar at the bottom left
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC '^Explain this step' '' 4)); if (Wait-For { (SF 'step_help') -eq 'implement' } 4) { break } }
Row 'the info icon of Run Implementation opens its popover' 'step_help=implement' ("step_help=" + (SF 'step_help')) ((SF 'step_help') -eq 'implement')
$wr = Win-Rect
Click-At ($wr.L + 90) ($wr.B - 12)
Row 'a click outside closes the popover' 'step_help=-' ("step_help=" + (SF 'step_help')) (Wait-For { (SF 'step_help') -eq '-' } 5)

# ---------------------------------------------------------------- GS-12: verbosity in Settings > Flow, then a run
[void](Click (Find-ElC 'Project and tool settings' 'Custom')); Start-Sleep -Milliseconds 800
[void](Click (Find-ElC '^Flow$' 'Button')); Start-Sleep -Milliseconds 600
$vb = Find-ElC '^Verbose$'
Row 'Settings > Flow has the three verbosity choices' 'Normal, Verbose, Debug' ("verbose=" + [bool]$vb + " normal=" + [bool](Find-ElC '^Normal$') + " debug=" + [bool](Find-ElC '^Debug$')) ([bool]$vb -and [bool](Find-ElC '^Normal$') -and [bool](Find-ElC '^Debug$'))
Shot 'gs12-settings-flow' | Out-Null
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC '^Verbose$')); if (Wait-For { (SF 'verbosity') -eq 'verbose' } 3) { break } }
Start-Sleep -Milliseconds 900
Row 'choosing Verbose is saved' 'verbosity=verbose in gui.cfg and in the state' (((Cfg-Text) -split "`n" | Where-Object { $_ -match '^verbosity' }) -join ' ') ((Cfg-Text) -match 'verbosity=verbose' -and (SF 'verbosity') -eq 'verbose')
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 600
$before = @(Runs | ForEach-Object { $_.Name })
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC 'Synthesize the design for the project' 'Custom')); if (Wait-For { (Runs).Count -gt $before.Count } 10) { break } }
[void](Wait-For { (SF 'job') -eq 'false' -and (Runs).Count -gt $before.Count } 120)
$new = @(Runs | Where-Object { $before -notcontains $_.Name } | Select-Object -Last 1)
$rj = if ($new) { Get-Content -LiteralPath "$($new[0].FullName)\run.json" -Raw | ConvertFrom-Json } else { $null }
$cmds = if ($new) { @(Get-Content -LiteralPath "$($new[0].FullName)\commands.jsonl" | ForEach-Object { $_ | ConvertFrom-Json }) } else { @() }
$yo = $cmds | Where-Object { $_.tool -eq 'yosys' } | Select-Object -First 1
Row 'a run at verbose: run.json says verbose, status ok' 'verbosity=verbose, ok' ("verbosity=" + $rj.verbosity + " status=" + $rj.status + " pack=" + $rj.pack.id) ($rj -and $rj.verbosity -eq 'verbose' -and $rj.status -eq 'ok')
Row 'the recorded Yosys command starts with -t' 'args[0] = -t' ("args=" + (($yo.args | Select-Object -First 3) -join ' ')) ($yo -and $yo.args[0] -eq '-t')
# Build Log header: the level and the Explain step chip (the Output pane starts on Consoles through the demo hook "log")
Stop-App
Start-Sleep -Milliseconds 800
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs1-test)' -Demo 'log'
Bring-Front
Start-Sleep -Seconds 2
$chip = Find-ElC '^Explain step$'
Row 'the Build Log header has the Explain step chip' 'found' ("found=" + [bool]$chip) ([bool]$chip)
Row 'the Build Log header shows the verbosity of the run' 'verbosity: verbose' ("found=" + [bool](Find-ElC 'verbosity: verbose')) ([bool](Find-ElC 'verbosity: verbose'))
Shot 'gs12-build-log-header' | Out-Null
for ($try = 0; $try -lt 3 -and $chip; $try++) { [void](Click (Find-ElC '^Explain step$')); if (Wait-For { (SF 'step_help') -eq 'synthesize' } 4) { break } }
Row 'the chip opens the popover of the selected step' 'step_help=synthesize' ("step_help=" + (SF 'step_help')) ((SF 'step_help') -eq 'synthesize')
[void](Send-Key 'esc')
Stop-App
if ($Out) { $script:A.Rows | ForEach-Object { "| {0} | {1} | {2} | {3} |" -f $_.Item, $_.Expected, ($_.Observed -replace '\|', '/'), $_.Status } | Set-Content -LiteralPath $Out -Encoding utf8 }
Write-Host ("rows: {0}, failed: {1}" -f $script:A.Rows.Count, @($script:A.Rows | Where-Object { $_.Status -ne 'OK' }).Count)
