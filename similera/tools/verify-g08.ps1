# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-08 (report 64 section 9) in the real window: Run Simulation (F5, a real key) on a project with two common mistakes (a testbench that connects a port
# the module does not have, and a wire assigned in an always block). Messages get ICV-012 and ICV-013 (their own explanations and hints), each once,
# and no generic GEN-001 line for the note Icarus prints after the l-value error.
# Usage: .\verify-g08.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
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

$proj = Join-Path $Work 'p'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Set-Content -LiteralPath "$proj\cnt.v" -Encoding ascii -Value "module cnt(input wire clk, output wire [3:0] q);`n  always @(posedge clk) q <= q + 1;`nendmodule"
Set-Content -LiteralPath "$proj\tb_cnt.sv" -Encoding ascii -Value "``timescale 1ns/1ps`nmodule tb_cnt; logic clk = 0; wire [3:0] q; cnt dut (.clk(clk), .count(q)); always #5 clk = ~clk; initial #50 `$finish; endmodule"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=p`ntop=cnt`npart=xc7a100tcsg324-1`nsim_top=tb_cnt"
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g08)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    $mode = 'real'
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f5' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 60
    Start-Sleep -Milliseconds 700
    $sim = State-Field 'sim_msgs'
    $ids = @($sim -split ',')
    Row 'F5 on a project with a wrong port name and a wire assigned in always' 'sim_msgs ICV-012 once and ICV-013 once' "done=$done sim_msgs=$sim errors=$(State-Field 'errors')" ($done -and @($ids | Where-Object { $_ -eq 'ICV-012' }).Count -eq 1 -and @($ids | Where-Object { $_ -eq 'ICV-013' }).Count -eq 1) $mode
    $els = Get-Els
    $gen = @($els | Where-Object { $_.Name -match 'GEN-001' -and $_.Name -match 'declared here' })
    Row 'the note after the l-value error is not a separate error' 'no GEN-001 row for "declared here as a wire"' "gen_rows=$($gen.Count) errors=$(State-Field 'errors')" ($gen.Count -eq 0) 'real'
    $shot = Shot 'g08-messages'
    Row 'capture' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-08: explanations for common Icarus errors (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
