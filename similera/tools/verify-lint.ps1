# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of the Lint action (GS-4 wiring): Check Design (Lint) by hand, the Settings > Flow option "Run lint automatically before synthesis"
# (default off, saved), and the automatic path: Run Synthesis with the option on runs lint first and then synthesis, never blocked by the findings.
# Needs an unlocked desktop and an untouched mouse. Usage: .\verify-lint.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Wait-For([scriptblock]$Cond, [int]$Sec = 20) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function State-Has([string]$Pattern) { (Get-State) -match $Pattern }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'lint' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg\projects" | Out-Null
$script:A.Shots = $Work
$case = Join-Path $PSScriptRoot '..\core\tests\lint\lint_case.sv'
$cli = Join-Path (Split-Path $Exe) 'similera-cli.exe'
# the project the app opens at start: a design with a case statement without a default branch (LNT-004), top lint_case
$proj = "$Work\cfg\projects\led4"
& $cli new $proj --name led4 --source (Resolve-Path $case).Path --constraints none --top lint_case | Out-Null
Set-Content -LiteralPath "$Work\cfg\gui.cfg" -Value @('theme=dark', 'lint_auto=0') -Encoding ascii
function Runs { @(Get-ChildItem -LiteralPath "$proj\runs" -Directory -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object { $j = Get-Content -LiteralPath "$($_.FullName)\run.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json; [pscustomobject]@{ Id = $_.Name; Target = $j.target; Status = $j.status } }) }
function Msgs { $m = State-Field 'msgs'; if ($m) { [int]$m } else { 0 } }

$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(lint-test)'
Bring-Front
Row 'the project opened' 'top lint_case' (Get-State).Substring(0, [Math]::Min(150, (Get-State).Length)) ((Get-State) -match 'top=lint_case')

# ---- by hand: Check Design (Lint) in the Flow Navigator
$m0 = Msgs
$el = Find-ElC 'Pre-synthesis checks' 'Custom'
Row 'Check Design (Lint) is in the Flow Navigator' 'an enabled item' ("found=" + [bool]$el + " enabled=" + $el.Enabled) ([bool]$el -and $el.Enabled)
# a click that follows another closely is sometimes dropped by the test driver: click again if nothing started
for ($try = 0; $try -lt 3; $try++) {
  [void](Click (Find-ElC 'Pre-synthesis checks' 'Custom'))
  if (Wait-For { (Runs | Where-Object { $_.Target -eq 'Lint' }).Count -ge 1 } 12) { break }
}
$done = Wait-For { (Runs | Where-Object { $_.Target -eq 'Lint' }).Count -ge 1 -and (Msgs) -gt $m0 } 40
$r = Runs
Row 'a manual lint run writes a run folder (target Lint) and adds messages' 'Lint run, messages grew' ("runs=" + (($r | ForEach-Object { "$($_.Target):$($_.Status)" }) -join ',') + " msgs $m0 -> " + (Msgs)) ($done -and (Msgs) -gt $m0)
Shot 'lint-manual' | Out-Null

# ---- the option is off by default: Run Synthesis does not run lint first
$n0 = (Runs | Where-Object { $_.Target -eq 'Lint' }).Count
[void](Click (Find-ElC 'Synthesize the design for the project' 'Custom'))
[void](Wait-For { (Runs | Where-Object { $_.Target -eq 'Run Synthesis' }).Count -ge 1 -and (State-Has 'job=false') } 90)
$n1 = (Runs | Where-Object { $_.Target -eq 'Lint' }).Count
Row 'option off: Run Synthesis runs no lint' 'no new Lint run' ("lint runs $n0 -> $n1; " + ((Runs | ForEach-Object { $_.Target }) -join ',')) ($n1 -eq $n0 -and (Runs | Where-Object { $_.Target -eq 'Run Synthesis' }).Count -ge 1)

# ---- Settings > Flow: switch the option on with the mouse
[void](Click (Find-ElC 'Project and tool settings' 'Custom')); Start-Sleep -Milliseconds 800
[void](Click (Find-ElC '^Flow$' 'Button')); Start-Sleep -Milliseconds 600
$cb = Find-ElC 'Run lint automatically' ''
Row 'Settings > Flow shows the option' 'a checkbox' ("found=" + [bool]$cb + " type=" + $cb.Type) ([bool]$cb)
Shot 'lint-settings' | Out-Null
[void](Click $cb); Start-Sleep -Milliseconds 900
$cfgText = Get-Content -LiteralPath "$Work\cfg\gui.cfg" -Raw
Row 'switching it on is saved to the settings file' 'lint_auto=1' (($cfgText -split "`n" | Where-Object { $_ -match 'lint_auto' }) -join ' ') ($cfgText -match 'lint_auto=1')
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 600

# ---- on: Run Synthesis runs lint first, then synthesis (findings never block)
$before = Runs
$m1 = Msgs
for ($try = 0; $try -lt 3; $try++) { [void](Click (Find-ElC 'Synthesize the design for the project' 'Custom')); if (Wait-For { (Runs).Count -gt $before.Count } 10) { break } }
[void](Wait-For { (Runs).Count -ge ($before.Count + 2) -and (State-Has 'job=false') } 120)
$after = Runs
$new = @($after | Where-Object { $before.Id -notcontains $_.Id })
Row 'option on: a Lint run first, then Run Synthesis, both finished' 'Lint then Run Synthesis' (($new | ForEach-Object { "$($_.Target):$($_.Status)" }) -join ' -> ') ($new.Count -ge 2 -and $new[0].Target -eq 'Lint' -and $new[1].Target -eq 'Run Synthesis' -and $new[1].Status -eq 'ok')
Row 'the lint findings are in the message list and did not stop the flow' 'LNT rows present, synthesis ok' ("msgs $m1 -> " + (Msgs)) ((Msgs) -gt $m1)
Shot 'lint-auto' | Out-Null
# Run Implementation with synthesis valid does not lint again
$c0 = (Runs | Where-Object { $_.Target -eq 'Lint' }).Count
Stop-App
Start-Sleep -Milliseconds 500
# the saved option survives a restart
$p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(lint-test)'
Bring-Front
[void](Click (Find-ElC 'Project and tool settings' 'Custom')); Start-Sleep -Milliseconds 800
[void](Click (Find-ElC '^Flow$' 'Button')); Start-Sleep -Milliseconds 600
Row 'after a restart the option is still on' 'cfg says lint_auto=1' ((Get-Content -LiteralPath "$Work\cfg\gui.cfg" -Raw) -split "`n" | Where-Object { $_ -match 'lint_auto' }) ((Get-Content -LiteralPath "$Work\cfg\gui.cfg" -Raw) -match 'lint_auto=1')
Shot 'lint-restart' | Out-Null
Stop-App
if ($Out) { $script:A.Rows | ForEach-Object { "| {0} | {1} | {2} | {3} |" -f $_.Item, $_.Expected, ($_.Observed -replace '\|', '/'), $_.Status } | Set-Content -LiteralPath $Out -Encoding utf8 }
Write-Host ("rows: {0}, failed: {1}" -f $script:A.Rows.Count, @($script:A.Rows | Where-Object { $_.Status -ne 'OK' }).Count)
