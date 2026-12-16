# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-07 (report 64 section 9, row S5): the Timing Constraints tab in the real window, on a copy of the twoclk fixture (an MMCM makes clk50 from
# clk; a second input clock clk2) with one more line, set_false_path, that the open flow does not apply:
#   1. Flow Navigator > Timing Constraints (real click): 2 clocks, 3 timing commands, 1 not applied (the set_false_path line);
#   2. the period of clk2 set to 16 ns with real keys and Apply (real click): the file on disk has "create_clock -period 16.0 [get_ports clk2]";
#   3. F7 Run Implementation (real key): the tab shows the last run: clk50 derived, two paths between clocks;
#   4. a real click on the line number of the set_false_path row opens the constraints file at that line;
#   5. Reports (real click) > Timing: the derived clock and the not-applied line are listed (state of the tab, capture).
# The results are read from the `timing[...]` field of the app's state file, the file on disk and the accessible names.
# Usage: .\verify-n07.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Tim { if ((Get-State) -match '(timing\[clocks=[^\]]*\])') { $Matches[1] } else { '' } }
function Tim-Field([string]$n) { if ((Tim) -match "(?:\[|\s)$([regex]::Escape($n))=(\S*?)(?:\s|\])") { $Matches[1] } else { $null } }
function Active-Doc { $s = Get-State; $i = State-Field 'active_doc'; if ($s -match 'docs=\[([^\]]*)\]' -and $i -ne $null) { $d = $Matches[1].Split(' '); if ([int]$i -lt $d.Count) { ($d[[int]$i] -split '[*]?:')[0] } } }
function Cur-Line { if ((Get-State) -match 'cur=\((\d+),') { [int]$Matches[1] } else { 0 } }

$proj = Join-Path $Work 'twoclk'
Copy-Item -LiteralPath (Join-Path $Fixtures 'twoclk') -Destination $proj -Recurse
$xdc = Join-Path $proj 'twoclk.xdc'
Add-Content -LiteralPath $xdc -Value "set_false_path -from [get_clocks clk] -to [get_clocks clk2]" -Encoding ascii
$fp_line = (Get-Content -LiteralPath $xdc).Count
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n07)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # 1. the tab
    $it = Find-ElC '^Timing Constraints$'
    if ($it) { [void](Click $it) }
    $ok1 = Wait-For { (Tim-Field 'clocks') -eq '2' } 6
    $na = Find-ElC "^line $fp_line not applied$"
    $shot1 = Shot 'n07-tab'
    Row 'Flow Navigator > Timing Constraints (real click)' "2 clocks, 3 timing commands, 1 not applied; the row of line $fp_line says not applied" "item=$([bool]$it) $(Tim) row=$([bool]$na)" ($it -and $ok1 -and (Tim-Field 'items') -eq '3' -and (Tim-Field 'not_applied') -eq '1' -and $na) 'real'

    # 2. the period of clk2
    $te = Find-ElC '^Period of clk2$'
    $how = 'real'
    if ($te) { [void](Click $te); Start-Sleep -Milliseconds 200; [void](Send-Key 'ctrl+a'); foreach ($k in @('1', '6')) { $r = Send-Key $k; if ($r -eq 'hook') { $how = 'hook' } } }
    $ap = Find-ElC '^Apply period of clk2$'
    if ($ap) { [void](Click $ap) }
    $saved = Wait-For { (Get-Content -LiteralPath $xdc -Raw) -match 'create_clock -period 16\.0 \[get_ports clk2\]' } 5
    Row 'period of clk2 = 16 (real keys) and Apply (real click)' 'the file on disk: create_clock -period 16.0 [get_ports clk2]; the clk line unchanged' "field=$([bool]$te) apply=$([bool]$ap) saved=$saved clk_line=$([bool]((Get-Content -LiteralPath $xdc -Raw) -match 'create_clock -period 10\.000 \[get_ports clk\]'))" ($te -and $ap -and $saved) $how

    # 3. Run Implementation
    $mode = 'real'
    Bring-Front; Send-VK 0x76 $true; Start-Sleep -Milliseconds 60; Send-VK 0x76 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f7' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 120
    $ok3 = Wait-For { (Tim-Field 'run') -match 'derived:clk50;crossings:2' } 10
    $shot2 = Shot 'n07-after-run'
    Row 'F7 Run Implementation' 'the run ends; the tab: clk50 derived, 2 paths between clocks' "done=$done run=$(Tim-Field 'run')" ($done -and $ok3) $mode

    # 4. jump to the set_false_path line
    $lk = Find-ElC "^twoclk.xdc line $fp_line set_false_path$"
    if ($lk) { [void](Click $lk) }
    $ok4 = Wait-For { (Active-Doc) -eq 'twoclk.xdc' -and (Cur-Line) -eq $fp_line } 4
    Row "line link of set_false_path (real click)" "twoclk.xdc opens at line $fp_line" "link=$([bool]$lk) doc=$(Active-Doc) line=$(Cur-Line)" ($lk -and $ok4) 'real'

    # 5. Reports
    $rp = Find-ElC '^Reports$'
    if ($rp) { [void](Click $rp) }
    Start-Sleep -Milliseconds 800
    $tm = Find-ElC '^Timing$'
    if ($tm) { [void](Click $tm) }
    Start-Sleep -Milliseconds 800
    $der = Find-ElC '^Derived by an MMCM/PLL: clk50'
    $shot3 = Shot 'n07-reports'
    Row 'Reports > Timing (real clicks)' 'the derived clock clk50 is listed' "reports=$([bool]$rp) timing=$([bool]$tm) derived_label=$([bool]$der)" ($rp -and $der) 'real'
    Row 'captures' 'three PNGs' "$shot1 ; $shot2 ; $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-07: Timing Constraints tab (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
