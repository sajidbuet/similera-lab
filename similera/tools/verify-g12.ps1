# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-12 (report 64 section 9) in the real window: force a signal while a live board simulation runs. On a copy of the led4 fixture (LD3..LD0 show
# cnt[27:24] of a free-running counter): Check Design (real click) so the Force row lists the design's signals; Board Simulation, Force, Signals >
# cnt [28] (real clicks) adds the counter; its value is set by the hook (`board:force=cnt=0x5000000`, then `board:release=cnt`: a text box has no
# reliable name for typing). Live (real click); the cnt [28] check box (real click) forces it: LD3..LD0 show 5 and the control file has the line;
# a new value by the hook shows 7; the check box again releases it: LD3..LD0 stay 7 (the register counts on from the forced value). Stop.
# Never touches a board.
# Usage: .\verify-g12.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    if ($Mode -eq 'real' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}
function Leds { $l = State-Field 'board_sim_leds'; if ($l) { [Convert]::ToInt32($l, 16) -band 0xf } else { -1 } }

$proj = Join-Path $Work 'p'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Get-ChildItem -LiteralPath (Join-Path $Fixtures 'led4') -File | Copy-Item -Destination $proj
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$ff = Join-Path $proj 'build\board_force.txt'

$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g12)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
$null = Bring-Front
[void](Wait-For { (State-Field 'project') } 10)
Start-Sleep -Milliseconds 800
try {
    $btn = Find-El '^Check Design \(Lint\)'
    if ($btn) { [void](Click $btn) }
    $lint = Wait-For { ((Names (Get-Els)) -join "`n") -match 'lint finished' } 40
    $nl = Test-Path -LiteralPath (Join-Path $proj 'build\lint_netlist.json')
    Row 'Check Design (Lint) (real click)' 'lint finished; build\lint_netlist.json written' ("button=$([bool]$btn) finished=$lint netlist=$nl") ($btn -and $lint -and $nl) 'real'

    $bs = Find-El '^Board Simulation$'
    if ($bs) { [void](Click $bs) }
    $fb = $null; [void](Wait-For { $script:fb = Find-El '^Force( \(\d+\))?$'; [bool]$script:fb } 10); $fb = $script:fb
    if ($fb) { [void](Click $fb) }
    $sig = $null; [void](Wait-For { $script:sig = Find-El '^Signals$'; [bool]$script:sig } 5); $sig = $script:sig
    $item = $null
    if ($sig) { [void](Click $sig); Start-Sleep -Milliseconds 600; $item = Find-El '^cnt \[28\]$' }
    if ($item) { [void](Click $item); Start-Sleep -Milliseconds 600 }
    $box = Find-El '^cnt \[28\]$'
    Row 'Board Simulation > Force > Signals > cnt [28] (real clicks)' 'the Force row has the cnt [28] check box' ("board=$([bool]$bs) force=$([bool]$fb) signals=$([bool]$sig) item=$([bool]$item) checkbox=$([bool]$box)") ($bs -and $fb -and $sig -and $item -and $box) 'real'

    Hook-Line 'board:force=cnt=0x5000000'; Hook-Line 'board:release=cnt'
    $live = Find-El '^Live$'
    if ($live) { [void](Click $live) }
    $running = Wait-For { (State-Field 'board_live') -eq '1' -and [int64](State-Field 'board_sim_end') -gt 1000000 } 60
    $l0 = Leds
    Row 'Live (real click), value set by the hook, released' 'the run goes; LD3..LD0 = 0 (the counter needs 168 ms to reach LD0)' ("live=$(State-Field 'board_live') end=$(State-Field 'board_sim_end') leds=$l0") ($live -and $running -and $l0 -eq 0) 'real'

    $box = Find-El '^cnt \[28\]$'
    if ($box) { [void](Click $box) }
    $five = Wait-For { (Leds) -eq 5 } 30
    $line = if (Test-Path -LiteralPath $ff) { (Get-Content -LiteralPath $ff -Raw).Trim() } else { '' }
    Row 'the cnt [28] check box (real click) forces it' 'LD3..LD0 = 5; board_force.txt "<n> 1 5000000 <n>"' ("leds=$(Leds) file='$line'") ($five -and $line -match '^(\d+) 1 5000000 \1$') 'real'
    $shot1 = Shot 'g12-forced'

    Hook-Line 'board:force=cnt=0x7000000'
    $seven = Wait-For { (Leds) -eq 7 } 30
    Row 'a new value while forced (hook)' 'LD3..LD0 = 7' ("leds=$(Leds)") $seven 'hook'

    $box = Find-El '^cnt \[28\]$'
    if ($box) { [void](Click $box) }
    [void](Wait-For { $t = if (Test-Path -LiteralPath $ff) { Get-Content -LiteralPath $ff -Raw } else { '' }; $t -match '^\d+ 0 ' } 10)
    $end0 = [int64](State-Field 'board_sim_end')
    [void](Wait-For { [int64](State-Field 'board_sim_end') -gt $end0 + 2000000 } 60)
    $line = if (Test-Path -LiteralPath $ff) { (Get-Content -LiteralPath $ff -Raw).Trim() } else { '' }
    Row 'the check box again (real click) releases it' 'board_force.txt "<n> 0 7000000 <n>"; 2 ms later LD3..LD0 still 7 (counting on from 0x7000000)' ("file='$line' end $end0 -> $(State-Field 'board_sim_end') leds=$(Leds)") ($line -match '^(\d+) 0 7000000 \1$' -and (Leds) -eq 7) 'real'

    $stop = Find-El '^Stop$'
    if ($stop) { [void](Click $stop) }
    $stopped = Wait-For { (State-Field 'board_live') -eq '0' -and (State-Field 'board_sim_running') -eq '0' } 20
    Row 'Stop (real click)' 'the live run ends' ("live=$(State-Field 'board_live') running=$(State-Field 'board_sim_running')") ($stop -and $stopped) 'real'
    $shot2 = Shot 'g12-stopped'
    Row 'captures' 'two PNGs' "$shot1 ; $shot2" ([bool]$shot1 -and [bool]$shot2) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-12: force signals while running (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
