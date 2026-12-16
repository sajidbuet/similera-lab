# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-08 (report 64 section 9, row W9), part A: the Coverage tab in the real window, on a copy of MINI-CPU:
#   1. F5 Run Simulation (real key);
#   2. Flow Navigator > Coverage (real click): 150 of 193 design bits toggled, 5 instances, 13 signals with gaps
#      (the figures `similera-cli coverage` gave on the same design on 2026-12-09);
#   3. "Show fully toggled signals too" (real click);
#   4. the declaration link of dut.u_alu.op (real click) opens mini_alu.sv at line 4;
#   5. part B, only with Verilator and g++ on this PC: Flow Navigator > Coverage again (the link brought the editor to the front), Run line
#      coverage (real click): 41 of 47 line points, 6 never run; the link of
#      mini_alu.sv:13 (real click) opens that line.
# Usage: .\verify-n08.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Cov { if ((Get-State) -match '(cov\[[^\]]*\])') { $Matches[1] } else { '' } }
function Cov-Field([string]$n) { if ((Cov) -match "(?:\[|\s)$([regex]::Escape($n))=(\S*?)(?:\s|\])") { $Matches[1] } else { $null } }
function Active-Doc { $s = Get-State; $i = State-Field 'active_doc'; if ($s -match 'docs=\[([^\]]*)\]' -and $i -ne $null) { $d = $Matches[1].Split(' '); if ([int]$i -lt $d.Count) { ($d[[int]$i] -split '[*]?:')[0] } } }
# Flow Navigator > Coverage (real click) until $Shown holds: up to 3 clicks, each after the window settled (800 ms) and on the element found
# anew. The Flow Navigator item is a Button; the Coverage tab of the tab bar has the same name but is half covered by the Properties panel.
function Open-Coverage([scriptblock]$Shown) {
    $it = $null
    for ($try = 0; $try -lt 3 -and -not (& $Shown); $try++) {
        Start-Sleep -Milliseconds 800
        $it = Find-ElC '^Coverage$' 'Button'
        if ($try -gt 0) { Write-Host "  Coverage: click $($try + 1)" }
        if ($it) { [void](Click $it) }
        [void](Wait-For $Shown 4)
    }
    $it
}
function Cur-Line { if ((Get-State) -match 'cur=\((\d+),') { [int]$Matches[1] } else { 0 } }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n08)'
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
    Row 'F5 Run Simulation on MINI-CPU' 'the run ends' "done=$done" $done $mode
    Start-Sleep -Milliseconds 800

    # the end of a run brings the Simulation tab to the front, sometimes after the click: Open-Coverage settles and retries
    $it = Open-Coverage { (Cov-Field 'bits') }
    $ok2 = Wait-For { (Cov-Field 'bits') } 6
    $shot1 = Shot 'n08-coverage'
    Row 'Flow Navigator > Coverage (real click)' 'bits=150/193, 5 instances, 13 signals with gaps' "item=$([bool]$it) $(Cov)" ($it -and $ok2 -and (Cov-Field 'bits') -eq '150/193' -and (Cov-Field 'instances') -eq '5' -and (Cov-Field 'gaps') -eq '13') 'real'

    $cb = Find-ElC '^Show fully toggled signals too$'
    if ($cb) { [void](Click $cb) }
    $ok3 = Wait-For { (Cov-Field 'all') -eq 'true' } 4
    Row 'Show fully toggled signals too (real click)' 'all=true' "box=$([bool]$cb) all=$(Cov-Field 'all')" ($cb -and $ok3) 'real'

    # the window is small: the filter (real keys) brings the row into view first
    $fb = Find-ElC '^Filter signals$'
    if ($fb) { [void](Click $fb); foreach ($k in 'u','_','a','l','u','.','o','p') { if ($k -eq '_') { [void](Send-Key 'shift+minus') } elseif ($k -eq '.') { Send-VK 0xBE $true; Send-VK 0xBE $false; Start-Sleep -Milliseconds 150 } else { [void](Send-Key $k) } } }
    Start-Sleep -Milliseconds 500
    $lk = Find-ElC '^dut\.u_alu\.op declared at mini_alu\.sv line 4$'
    if ($lk) { [void](Click $lk) }
    $ok4 = Wait-For { (Active-Doc) -eq 'mini_alu.sv' -and (Cur-Line) -eq 4 } 4
    Row 'filter u_alu.op (real keys), declaration link of dut.u_alu.op (real click)' 'mini_alu.sv opens at line 4' "link=$([bool]$lk) doc=$(Active-Doc) line=$(Cur-Line)" ($lk -and $ok4) 'real'
    # part B: line coverage with Verilator (installed on this PC, not in the bundle): MINI-CPU's program never runs SUB, SHL, JMP, JZ
    # the link above brought the editor to the front: back to the Coverage tab (real click) first
    [void](Open-Coverage { Find-ElC '^Run line coverage$' })
    # the run must start within 4 s (state lines=running): a click in the tab's first frames can be lost, then one more (real) click
    $lb = $null
    for ($try = 0; $try -lt 2 -and (Cov-Field 'lines') -eq '-'; $try++) {
        Start-Sleep -Milliseconds 800
        $lb = Find-ElC '^Run line coverage$'
        if ($try -gt 0) { Write-Host '  Run line coverage: click 2' }
        if ($lb) { [void](Click $lb) }
        [void](Wait-For { (Cov-Field 'lines') -ne '-' } 4)
    }
    $ok5 = Wait-For { (Cov-Field 'lines') -match '^\d+/\d+;' } 180
    $shot2 = Shot 'n08-lines'
    Row 'Run line coverage (real click; Verilator of this PC)' 'lines=41/47, 6 never run (the case items of SUB, SHL, JMP, JZ and the ALU lines of - and <<)' "button=$([bool]$lb) lines=$(Cov-Field 'lines')" ($lb -and $ok5 -and (Cov-Field 'lines') -eq '41/47;missed:6') 'real'
    $nr = Find-ElC '^never run mini_alu\.sv line 13$'
    if ($nr) { [void](Click $nr) }
    $ok6 = Wait-For { (Active-Doc) -eq 'mini_alu.sv' -and (Cur-Line) -eq 13 } 4
    Row 'never-run link mini_alu.sv:13 (real click)' 'mini_alu.sv opens at line 13 (y = a - b)' "link=$([bool]$nr) doc=$(Active-Doc) line=$(Cur-Line)" ($nr -and $ok6) 'real'
    Row 'captures' 'two PNGs' "$shot1 ; $shot2" ([bool]$shot1 -and [bool]$shot2) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-08: Coverage tab (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
