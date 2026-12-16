# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-13 (report 64 section 9) in the real window: Board Simulation > Compare with netlist. On a copy of core/tests/fixtures/board-netlist
# (`always @(sw[0]) led = sw;`, an incomplete sensitivity list): the run length and the switch changes by the hook (run=300us, SW0 on at 50 us,
# SW1 on at 100 us, SW0 off at 200 us); Compare with netlist and Simulate (real clicks): Messages has SIM-002 "led is 11 instead of 1 at
# 100004 ns". On a copy of led4 (no such bug) the same clicks give no SIM-002 and no error. Never touches a board.
# Usage: .\verify-g13.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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

function Compare-Run([string]$Fixture, [string]$Tag, [string[]]$Cmds) {
    $proj = Join-Path $Work $Tag
    New-Item -ItemType Directory -Force -Path $proj | Out-Null
    Get-ChildItem -LiteralPath (Join-Path $Fixtures $Fixture) -File | Copy-Item -Destination $proj
    $cfg = Join-Path $Work "cfg-$Tag"; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
    Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
    $null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state-$Tag.txt" -Inject "$Work\inject-$Tag.txt" -Bundle $Bundle -Suffix "(g13$Tag)"
    $script:A.Shots = $Work
    if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    try {
        $bs = Find-El '^Board Simulation$'
        if ($bs) { [void](Click $bs) }
        $cb = $null; [void](Wait-For { $script:cb = Find-El '^Compare with netlist$'; [bool]$script:cb } 10); $cb = $script:cb
        foreach ($c in $Cmds) { Hook-Line "board:$c" }
        if ($cb) { [void](Click $cb) }
        $sim = Find-El '^Simulate$'
        if ($sim) { [void](Click $sim) }
        [void](Wait-For { (State-Field 'board_sim_running') -eq '1' } 10)
        $done = Wait-For { (State-Field 'board_sim_running') -eq '0' -and [int64](State-Field 'board_sim_end') -gt 0 } 180
        Start-Sleep -Milliseconds 800
        $els = Get-Els
        $sim2 = @($els | Where-Object { $_.Name -match 'SIM-002' })
        $hit = @($els | Where-Object { $_.Name -match 'led is 11 instead of 1 at 100004 ns' })
        $shot = Shot "g13-$Tag"
        return [pscustomobject]@{ Board = [bool]$bs; Box = [bool]$cb; Sim = [bool]$sim; Done = $done; End = (State-Field 'board_sim_end'); Errors = (State-Field 'errors'); Sim002 = $sim2.Count; Hit = $hit.Count; Shot = $shot }
    } finally { $null = Stop-App }
}

$r = Compare-Run 'board-netlist' 'bug' @('run=300us', 'set=sw0=1@50us', 'set=sw1=1@100us', 'set=sw0=0@200us')
Row 'board-netlist: Board Simulation, Compare with netlist, Simulate (real clicks)' 'the run ends; Messages has SIM-002 "led is 11 instead of 1 at 100004 ns"' ("board=$($r.Board) box=$($r.Box) simulate=$($r.Sim) done=$($r.Done) end=$($r.End) SIM-002 rows=$($r.Sim002) text=$($r.Hit) errors=$($r.Errors)") ($r.Board -and $r.Box -and $r.Sim -and $r.Done -and $r.Hit -ge 1) 'real'
Row 'capture (board-netlist)' 'a PNG' $r.Shot ([bool]$r.Shot) 'real'
$r = Compare-Run 'led4' 'clean' @('run=200us')
Row 'led4: the same clicks' 'the run ends; no SIM-002; errors=0' ("board=$($r.Board) box=$($r.Box) simulate=$($r.Sim) done=$($r.Done) end=$($r.End) SIM-002 rows=$($r.Sim002) errors=$($r.Errors)") ($r.Board -and $r.Box -and $r.Sim -and $r.Done -and $r.Sim002 -eq 0 -and $r.Errors -eq '0') 'real'
Row 'capture (led4)' 'a PNG' $r.Shot ([bool]$r.Shot) 'real'

$rows = $script:Mine
$md = "# G-13: the mapped netlist in the board simulator (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
