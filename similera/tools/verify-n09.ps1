# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-09 (report 64 section 9, row W6): the Memory tab in the real window, on a copy of MINI-CPU (program: n = 5 in ram[0], the partial sums
# 5, 9, 12, 14, 15 in ram[1]; the probe of 2026-12-09 measured the 12 write times of the first run 85, 145, 235, 355, 475, 595, 715, 835, 955, 1075, 1195, 1315 ns):
#   1. Run Simulation with F5 (real key);
#   2. Flow Navigator > Memory (real click): tb_mini_cpu.dut.u_ram.mem, 16 words, at cursor A = 0;
#   3. "Next write >" (real click): cursor A at 85 ns, ram[0] = 05 highlighted;
#   4. real clicks until cursor A is at 1315 ns, the last write of the first run of the program: ram[0] = 00, ram[1] = 0F (the testbench's phase 2 runs the program again, so later writes follow);
#   5. "Dec" (real click): ram[1] = 15;
#   6. "< Previous write" (real click): 1195 ns, ram[1] highlighted;
#   7. a real click on the ram[1] cell selects it.
# The results are read from the `mem[...]` field of the app's state file and from the accessible names of the word cells (`mem[a] = text`).
# Usage: .\verify-n09.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -in 'real', 'auto') { 'OK' } else { 'OK (hook)' }
    if ($Mode -eq 'real' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Mem { if ((Get-State) -match '(mem\[n=[^\]]*\])') { $Matches[1] } else { '' } }
function Mem-Field([string]$n) { if ((Mem) -match "(?:\[|\s)$([regex]::Escape($n))=(\S*?)(?:\s|\])") { $Matches[1] } else { $null } }
function Cell([int]$a) { $e = Find-ElC "^mem\[$a\] = "; if ($e) { ($e.Name -split ' = ')[1] } else { $null } }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n09)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # 1. Run Simulation
    $mode = 'real'
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f5' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 90
    Row 'F5 Run Simulation on MINI-CPU' 'the run ends' "done=$done" $done $mode
    Start-Sleep -Milliseconds 600
    $wl = Find-ElC '^\d+ warnings$'
    Row 'status bar after the run' '0 warnings (the vvp note on each named memory word is not shown as a warning)' "label=$($wl.Name)" ($wl -and $wl.Name -eq '0 warnings') 'auto'
    Start-Sleep -Milliseconds 800

    # 2. the Memory tab
    $it = Find-ElC '^Memory$'
    if ($it) { [void](Click $it) }
    $ok2 = Wait-For { (Mem-Field 'sel') -eq 'tb_mini_cpu.dut.u_ram.mem' } 6
    $c0 = Cell 0
    Row 'Flow Navigator > Memory (real click)' 'tb_mini_cpu.dut.u_ram.mem, 16 words, t=0, ram[0] = 00' "item=$([bool]$it) $(Mem) cell0=$c0" ($it -and $ok2 -and (Mem-Field 'words') -eq '16' -and (Mem-Field 't') -eq '0' -and $c0 -eq '00') 'real'

    # 3. Next write
    $nx = Find-ElC '^Next write >$'
    if ($nx) { [void](Click $nx) }
    $ok3 = Wait-For { (Mem-Field 't') -eq '85' } 4
    $shot1 = Shot 'n09-first-write'
    Row 'Next write > (real click)' 't=85, ram[0] = 05 highlighted' "t=$(Mem-Field 't') hot=$(Mem-Field 'hot') cell0=$(Cell 0)" ($nx -and $ok3 -and (Mem-Field 'hot') -eq '0' -and (Cell 0) -eq '05') 'real'

    # 4. eleven more
    # clicks until 1315 ns (a click can be dropped while the window repaints; each one is counted)
    $clicks = 0
    while ([double](Mem-Field 't') -lt 1315 -and $clicks -lt 20) { $before = Mem-Field 't'; $nx = Find-ElC '^Next write >$'; if (-not $nx) { break }; [void](Click $nx); $clicks++; [void](Wait-For { (Mem-Field 't') -ne $before } 3) }
    $ok4 = Wait-For { (Mem-Field 't') -eq '1315' } 4
    $shot2 = Shot 'n09-last-write'
    Row 'Next write > until 1315 ns (real clicks)' 't=1315 (the last write of the first program run); ram[0] = 00, ram[1] = 0F; Next write still on (phase 2 runs the program again)' "clicks=$clicks t=$(Mem-Field 't') cell0=$(Cell 0) cell1=$(Cell 1) next_enabled=$((Find-ElC '^Next write >$').Enabled)" ($ok4 -and (Cell 0) -eq '00' -and (Cell 1) -eq '0F') 'real'

    # 5. Dec
    $dec = Find-ElC '^Dec$'
    if ($dec) { [void](Click $dec) }
    $ok5 = Wait-For { (Mem-Field 'radix') -eq 'Dec' -and (Cell 1) -eq '15' } 4
    Row 'Dec (real click)' 'ram[1] = 15' "radix=$(Mem-Field 'radix') cell1=$(Cell 1)" ($dec -and $ok5) 'real'

    # 6. Previous write
    $pv = Find-ElC '^< Previous write$'
    if ($pv) { [void](Click $pv) }
    $ok6 = Wait-For { (Mem-Field 't') -eq '1195' } 4
    Row '< Previous write (real click)' 't=1195, ram[1] highlighted, ram[1] = 15' "t=$(Mem-Field 't') hot=$(Mem-Field 'hot') cell1=$(Cell 1)" ($pv -and $ok6 -and (Mem-Field 'hot') -eq '1' -and (Cell 1) -eq '15') 'real'

    # 7. click the ram[1] cell
    $c1 = Find-ElC '^mem\[1\] = '
    if ($c1) { [void](Click $c1) }
    $ok7 = Wait-For { (Mem-Field 'word') -eq '1' } 4
    $shot3 = Shot 'n09-word'
    Row 'click on the ram[1] cell (real click)' 'word=1 (its history is listed)' "cell=$([bool]$c1) word=$(Mem-Field 'word')" ($c1 -and $ok7) 'real'
    Row 'captures' 'three PNGs' "$shot1 ; $shot2 ; $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-09: Memory tab (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
