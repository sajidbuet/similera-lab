# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-03 (report 64 section 9, row S1): the technology map in the Schematic tab, in the real window, on a copy of MINI-CPU:
#   1. Run Synthesis with F6 (real key);
#   2. Flow Navigator > Show Schematic (real click) draws the RTL view;
#   3. the "Synthesized" switch (real click) draws the netlist of the run: Auto shows the instance paths (12 boxes);
#   4. level "Primitives" (real clicks on the level list) shows one box per primitive (288);
#   5. "RTL" (real click) goes back.
# The results are read from the `schem=` field of the app's state file (tm, boxes, detail).
# Usage: .\verify-n03.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Sch { State-Field 'schem' }
function Sch-Field([string]$n) { $s = Sch; if ($s -and $s -match "(?:^|;)$([regex]::Escape($n))=([^;]*)") { $Matches[1] } else { $null } }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n03)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # 1. Run Synthesis (F6)
    $mode = 'real'
    Send-VK 0x75 $true; Start-Sleep -Milliseconds 60; Send-VK 0x75 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f6' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 120
    $json = Test-Path -LiteralPath (Join-Path $proj 'build\mini_board_top.json')
    Row 'F6 Run Synthesis on MINI-CPU' 'the run ends; build\mini_board_top.json exists' "done=$done json=$json" ($done -and $json) $mode
    Start-Sleep -Milliseconds 600

    # 2. Show Schematic (RTL)
    $it = Find-ElC '^Show Schematic$'
    if ($it) { [void](Click $it) }
    $ok2 = Wait-For { [int](Sch-Field 'boxes') -gt 0 -and (Sch-Field 'tm') -eq 'false' } 40
    Row 'Flow Navigator > Show Schematic (real click)' 'the RTL view is drawn (tm=false, boxes > 0)' "item=$([bool]$it) tm=$(Sch-Field 'tm') boxes=$(Sch-Field 'boxes') detail=$(Sch-Field 'detail')" ($it -and $ok2) 'real'

    # 3. Synthesized
    $sw = Find-ElC '^Synthesized$'
    if ($sw) { [void](Click $sw) }
    $ok3 = Wait-For { (Sch-Field 'tm') -eq 'true' -and [int](Sch-Field 'boxes') -gt 0 } 8
    Start-Sleep -Milliseconds 600
    $shot1 = Shot 'n03-instances'
    Row 'Synthesized (real click)' 'tm=true; Auto shows the instance paths: 12 boxes, Clusters level' "button=$([bool]$sw) tm=$(Sch-Field 'tm') boxes=$(Sch-Field 'boxes') detail=$(Sch-Field 'detail')" ($sw -and $ok3 -and (Sch-Field 'boxes') -eq '12' -and (Sch-Field 'detail') -match 'Clusters') 'real'

    # 4. level Primitives
    # the level list has no accessible name (an egui ComboBox): it sits between Reload and Fit, clicked there
    $rl = Find-ElC '^Reload$'; $ft = Find-ElC '^Fit$'
    $cb = $rl -and $ft
    if ($cb) { Click-At ([int](($rl.X + $rl.W + $ft.X) / 2)) ([int]($rl.Y + $rl.H / 2)); Start-Sleep -Milliseconds 500 }
    $opt = Find-ElC '^Primitives \(one box per'
    if ($opt) { [void](Click $opt) }
    $ok4 = Wait-For { (Sch-Field 'boxes') -eq '288' } 6
    Start-Sleep -Milliseconds 600
    $shot2 = Shot 'n03-primitives'
    Row 'level list > Primitives (real clicks)' '288 boxes, Lines level' "list=$([bool]$cb) option=$([bool]$opt) boxes=$(Sch-Field 'boxes') detail=$(Sch-Field 'detail')" ($cb -and $opt -and $ok4) 'real'

    # 4b. zoom in with the real wheel over the left part of the drawing: the primitive boxes show their type and a LUT's function
    $rtl0 = Find-ElC '^RTL$'   # found now: with the zoomed canvas the element list is crowded by net-name chips
    $z0 = [double](Sch-Field 'zoom')
    $ppp = [double](State-Field 'ppp'); $o = Client-Origin
    $cv = Find-ElC '^Schematic canvas$'
    if ($cv) { Move-Mouse ([int]($cv.X + $cv.W * 0.12)) ([int]($cv.Y + $cv.H * 0.45)); Start-Sleep -Milliseconds 200; for ($k = 0; $k -lt 40; $k++) { [W32]::mouse_event(0x0800, 0, 0, 120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 } }
    Start-Sleep -Milliseconds 700
    $z1 = [double](Sch-Field 'zoom')
    $shot3 = Shot 'n03-zoom'
    Row 'wheel over the primitives (real wheel, 40 notches)' 'zoom grows (the capture shows the box texts)' "canvas=$([bool]$cv) zoom $z0 -> $z1" ($cv -and $z1 -gt $z0) 'real'

    # 5. back to RTL (the pointer leaves the canvas first: its tooltip would cover the toolbar)
    $wr = Win-Rect; Move-Mouse ($wr.L + 200) ($wr.T + 60); Start-Sleep -Milliseconds 500
    $rtl = $rtl0
    if ($rtl) { Click-At ([int]($rtl.X + $rtl.W / 2)) ([int]($rtl.Y + $rtl.H / 2)) }
    $ok5 = Wait-For { (Sch-Field 'tm') -eq 'false' } 4
    Row 'RTL (real click)' 'tm=false' "button=$([bool]$rtl) tm=$(Sch-Field 'tm')" ($rtl -and $ok5) 'real'
    Row 'captures' 'three PNGs' "$shot1 ; $shot2 ; $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-03: technology map (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
