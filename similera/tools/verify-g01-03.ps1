# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-01..G-03 (report 64 section 9) in the real window: Run Simulation (F5 as a real key) on (1) a failing testbench whose memory file is in a
# subfolder: the memory-file check ICV-006 before the run, the runtime errors ICV-005 and the summary ICV-004 tb-summary-fail with a toast that says
# FAILED; (2) a testbench without $finish under the project key sim_timeout_s=5: stopped by ICV-003 after about 5 s; (3) MINI-CPU: ICV-004
# tb-summary-pass and a toast that says PASSED. Keys go to the window with SendInput; the hook is used only if the window is not in front.
# Usage: .\verify-g01-03.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
$script:Mine = [System.Collections.ArrayList]::new()   # own list: Start-App resets the library's row list at each start
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    if ($st -eq 'OK' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}

$design = "module cnt(input logic clk, output logic [7:0] q); initial q = 0; always_ff @(posedge clk) q <= q + 1; endmodule"
function New-Proj([string]$Name, [string]$Extra) {
    $d = Join-Path $Work $Name; New-Item -ItemType Directory -Force -Path $d | Out-Null
    Set-Content -LiteralPath "$d\similera.proj" -Encoding ascii -Value "format=1`nname=$Name`ntop=cnt`npart=xc7a100tcsg324-1`nsim_top=tb_cnt$Extra"
    $d
}
$fail = New-Proj 'failing' ''
Set-Content -LiteralPath "$fail\cnt.sv" -Encoding ascii -Value "module cnt(input logic clk, output logic [7:0] q); logic [7:0] rom [0:3]; initial `$readmemh(`"prog.hex`", rom); initial q = 0; always_ff @(posedge clk) q <= q + 2; endmodule"
New-Item -ItemType Directory -Force -Path "$fail\mem" | Out-Null
Set-Content -LiteralPath "$fail\mem\prog.hex" -Encoding ascii -Value "00`n01"
Set-Content -LiteralPath "$fail\tb_cnt.sv" -Encoding ascii -Value "``timescale 1ns/1ps`nmodule tb_cnt; logic clk = 0; logic [7:0] q; cnt u(.clk(clk), .q(q)); always #5 clk = ~clk;`ninitial begin`n  repeat (3) @(posedge clk); #1;`n  if (q !== 8'd3) `$error(`"q is %0d, expected 3`", q);`n  #20 `$finish;`nend`nendmodule"
$run = New-Proj 'runaway' "`nsim_timeout_s=5"
Set-Content -LiteralPath "$run\cnt.sv" -Encoding ascii -Value $design
Set-Content -LiteralPath "$run\tb_cnt.sv" -Encoding ascii -Value "``timescale 1ns/1ps`nmodule tb_cnt; logic clk = 0; logic [7:0] q; cnt u(.clk(clk), .q(q)); always #5 clk = ~clk; endmodule"
$mini = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $mini -Recurse

function Run-Case([string]$Proj, [string]$Tag, [int]$Wait) {
    # the result goes to $script:R (a function's pipeline output would also carry what the helpers print)
    $cfg = Join-Path $Work "cfg-$Tag"; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
    Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$Proj`nfirst_run_done=1" -Encoding ascii
    $null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state-$Tag.txt" -Inject "$Work\inject-$Tag.txt" -Bundle $Bundle -Suffix "(g01-03 $Tag)"
    if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { $script:R = @{ ok = $false; mode = 'none'; sim = ''; toast = ''; secs = 0; shot = '' }; return }
    $script:A.Shots = $Work   # Start-App starts a fresh state
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    $mode = 'real'
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f5'; $sw.Restart(); [void](Wait-For { (State-Field 'job') -eq 'true' } 6) }
    $done = Wait-For { (State-Field 'job') -eq 'false' } $Wait
    $secs = [math]::Round($sw.Elapsed.TotalSeconds, 1)
    Start-Sleep -Milliseconds 700
    $shot = Shot "g0103-$Tag"
    $script:R = @{ ok = $done; mode = $mode; sim = (State-Field 'sim_msgs'); toast = (State-Field 'toast'); secs = $secs; shot = $shot }
    $null = Stop-App
}

$null = Run-Case $fail 'failing' 60; $a = $script:R
Row 'F5 on a failing testbench with its memory file in mem/' 'ICV-006 (memory file check), ICV-005 (runtime error), ICV-004:tb-summary-fail; toast says FAILED' "sim_msgs=$($a.sim) toast=$($a.toast)" ($a.ok -and $a.sim -match 'ICV-006' -and $a.sim -match 'ICV-005' -and $a.sim -match 'ICV-004:tb-summary-fail' -and $a.toast -match 'FAILED') $a.mode
$null = Run-Case $run 'runaway' 40; $b = $script:R
Row 'F5 on a testbench without $finish, sim_timeout_s=5' 'ICV-003 after about 5 s; no summary' "sim_msgs=$($b.sim) secs=$($b.secs) toast=$($b.toast)" ($b.ok -and $b.sim -match 'ICV-003' -and $b.sim -notmatch 'ICV-004' -and $b.secs -lt 20) $b.mode
$null = Run-Case $mini 'minicpu' 90; $c = $script:R
Row 'F5 on MINI-CPU' 'ICV-004:tb-summary-pass; toast says PASSED' "sim_msgs=$($c.sim) toast=$($c.toast)" ($c.ok -and $c.sim -match 'ICV-004:tb-summary-pass' -and $c.toast -match 'PASSED') $c.mode
Row 'captures' 'three PNGs' "$($a.shot) $($b.shot) $($c.shot)" ([bool]$a.shot -and [bool]$b.shot -and [bool]$c.shot) 'real'

$rows = $script:Mine
$md = "# G-01..G-03: simulation limit, testbench summary, memory-file check (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
