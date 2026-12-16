# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-04 (report 64 section 9) in the real window: Run Simulation (F5 as a real key) on a copy of MINI-CPU; the waveform gets the FSM state from inside
# the design (dut.u_ctrl.state, declared `state_t` in mini_ctrl.sv) as a row that shows S_FETCH, S_DECODE, S_EXEC and S_HALT instead of 0..3, and
# Messages says which enum signals were named. The values are read from the app's state file (`enum_rows=`), the picture from a capture.
# Usage: .\verify-g04.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    if ($st -eq 'OK' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g04)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    $mode = 'real'
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f5' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 90
    [void](Wait-For { (State-Field 'enum_rows') } 6)
    $en = State-Field 'enum_rows'
    Row 'F5 on MINI-CPU: the FSM state inside the design is added with its names' 'enum_rows lists for dut.u_ctrl.state (X before reset), S_FETCH, S_DECODE, S_EXEC, S_HALT' "done=$done enum_rows=$en" ($done -and $en -match 'dut\.u_ctrl\.state:(X,)?S_FETCH,S_DECODE,S_EXEC,S_HALT') $mode
    $st = Get-State
    $row = if ($st -match '(?:^|\s)(dut\.u_ctrl\.state/\w+)=') { $Matches[1] } else { '' }
    Row 'the row''s radix is Enum names' 'dut.u_ctrl.state/enum' "row=$row" ($row -eq 'dut.u_ctrl.state/enum') $mode
    Start-Sleep -Milliseconds 500
    $shot = Shot 'g04-minicpu-state'
    Row 'capture' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-04: enum names in the waveform (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
