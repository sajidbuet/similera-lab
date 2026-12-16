# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-10 (report 64 section 9) in the real window: Flow Navigator > Check Design (Lint), clicked with the real mouse, on a project with a divided clock
# (clk_div.v of core/tests/fixtures/lint-clk) and a button used directly in a counter. The Messages panel must list LNT-009 and LNT-010.
# Usage: .\verify-g10.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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

$proj = Join-Path $Work 'p'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'lint-clk\clk_div.v') -Destination $proj
Set-Content -LiteralPath "$proj\btn_cnt.v" -Encoding ascii -Value "module btn_cnt(input wire clk, input wire btnc, output reg [7:0] n);`n    always @(posedge clk) if (btnc) n <= n + 1'b1;`nendmodule"
Set-Content -LiteralPath "$proj\top.v" -Encoding ascii -Value "module top(input wire clk, input wire btnc, output wire [3:0] led, output wire [7:0] n);`n    clk_div u_d(.clk(clk), .led(led));`n    btn_cnt u_b(.clk(clk), .btnc(btnc), .n(n));`nendmodule"
Set-Content -LiteralPath "$proj\pins.xdc" -Encoding ascii -Value "create_clock -period 10.000 [get_ports clk]"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=p`ntop=top`npart=xc7a100tcsg324-1`nconstraints=pins.xdc"
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g10)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    $btn = Find-El '^Check Design \(Lint\)'
    if ($btn) { [void](Click $btn) }
    $got = Wait-For { $n = (Names (Get-Els)) -join "`n"; $n -match 'LNT-009' -and $n -match 'LNT-010' } 40
    $names = (Names (Get-Els)) -join "`n"
    $l9 = @($names -split "`n" | Where-Object { $_ -match 'LNT-009' } | Select-Object -First 1)
    $l10 = @($names -split "`n" | Where-Object { $_ -match 'LNT-010' } | Select-Object -First 1)
    Row 'Flow Navigator > Check Design (Lint) (real click)' 'Messages list LNT-009 (slow, divided clock, clk_div.v) and LNT-010 (btnc, btn_cnt.v)' ("button=" + [bool]$btn + " LNT-009: " + ($l9 -join '') + " / LNT-010: " + ($l10 -join '')) ($btn -and $got -and ($l9 -join '') -match 'slow' -and ($l10 -join '') -match 'btnc') 'real'
    Row 'no LNT-008 when create_clock is present' 'no LNT-008 row' ("lnt008=" + ($names -match 'LNT-008')) (-not ($names -match 'LNT-008')) 'real'
    $shot = Shot 'g10-lint'
    Row 'capture' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-10: clock and input rules in Check Design (Lint) (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
