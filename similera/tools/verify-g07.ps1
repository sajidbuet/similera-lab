# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-07 (report 64 section 9) in the real window: a project with only add4.v (a parameterised 4-bit adder, no testbench). Sources > right-click add4.v
# > "New Testbench for add4" with the real mouse; the file tb_add4.sv appears in the project, opens, becomes sim_top; Run Simulation (F5, a real key)
# compiles and runs it and the summary says "no checks" (ICV-004 tb-summary-none), not a pass. If the row or the menu item cannot be found by its
# accessible name, the action goes through the hook (new-tb:add4) and the row says so.
# Usage: .\verify-g07.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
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
function Docs { $s = Get-State; if ($s -match 'docs=\[([^\]]*)\]') { $Matches[1] } else { '' } }

$proj = Join-Path $Work 'add'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Set-Content -LiteralPath "$proj\add4.v" -Encoding ascii -Value "module add4 #(parameter W = 4) (`n    input  wire [W-1:0] a, b,`n    input  wire cin,`n    output wire [W-1:0] s,`n    output wire cout`n);`n    assign {cout, s} = a + b + cin;`nendmodule"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=add`ntop=add4`npart=xc7a100tcsg324-1"
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g07)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (Docs) -match 'add4\.v' } 10)
    Start-Sleep -Milliseconds 800
    $mode = 'real'
    $row = Find-El '^add4\.v$' 'Button'   # the Sources row (the editor tab of the same name is a TabItem)
    if ($row) { [void](Click $row -Right); Start-Sleep -Milliseconds 600 }
    $item = if ($row) { Find-El '^New Testbench for add4$' } else { $null }
    if ($item) { [void](Click $item) } else { $mode = 'hook'; Send-Key 'escape'; Hook-Line 'new-tb:add4' }
    $ok = Wait-For { Test-Path -LiteralPath "$proj\tb_add4.sv" } 8
    Start-Sleep -Milliseconds 600
    $proj_text = Get-Content -LiteralPath "$proj\similera.proj" -Raw
    Row 'Sources > right-click add4.v > New Testbench for add4' 'tb_add4.sv written, in the project, open in the editor; sim_top=tb_add4' ("file=$ok docs=[" + (Docs) + "] active_doc=" + (State-Field 'active_doc') + " sim_top=" + ($proj_text -match 'sim_top=tb_add4')) ($ok -and (Docs) -match 'tb_add4\.sv' -and $proj_text -match 'sim_top=tb_add4') $mode
    $shot1 = Shot 'g07-new-testbench'

    $m2 = 'real'
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $m2 = 'hook'; Hook-Line 'f5' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 90
    Start-Sleep -Milliseconds 700
    $sim = State-Field 'sim_msgs'
    Row 'F5 runs the new testbench' 'it compiles and runs; summary ICV-004:tb-summary-none (no checks yet), no error' "done=$done sim_msgs=$sim errors=$(State-Field 'errors') toast=$(State-Field 'toast')" ($done -and $sim -match 'ICV-004:tb-summary-none' -and $sim -notmatch 'ICV-005') $m2
    $shot2 = Shot 'g07-after-run'
    Row 'captures' 'two PNGs' "$shot1 $shot2" ([bool]$shot1 -and [bool]$shot2) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-07: New Testbench (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
