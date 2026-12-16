# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-05 (report 64 section 9, row S3): the Device view in the real window, on a copy of MINI-CPU:
#   1. Run Implementation with F7 (real key);
#   2. Flow Navigator > Device View (real click): the view loads the placed design (with the rc.3 bundle by a rerun of nextpnr with --write,
#      because its device pack does not write it) and the tile grid; every cell lands on a tile; logic, I/O and clock tiles are used;
#   3. Colour by > Design file (real click);
#   4. a real click on a used logic tile selects it (its cells are listed);
#   5. the wheel over the canvas zooms (real wheel).
# The results are read from the `device[...]` field of the app's state file.
# Usage: .\verify-n05.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Dev { if ((Get-State) -match '(device\[[^\]]*\])') { $Matches[1] } else { '' } }
function Dev-Field([string]$n) { if ((Dev) -match "(?:\[|\s)$([regex]::Escape($n))=(\S+?)(?:\s|\])") { $Matches[1] } else { $null } }
function UsedOf([string]$n) { $v = Dev-Field $n; if ($v -and $v.Contains('/')) { [int]$v.Split('/')[0] } elseif ($v) { [int]$v } else { 0 } }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n05)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # 1. Run Implementation (F7)
    $mode = 'real'
    Send-VK 0x76 $true; Start-Sleep -Milliseconds 60; Send-VK 0x76 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f7' }
    $done = Wait-For { (State-Field 'job') -eq 'false' } 120
    $fasm = Test-Path -LiteralPath (Join-Path $proj 'build\mini_board_top.fasm')
    Row 'F7 Run Implementation on MINI-CPU' 'the run ends; build\mini_board_top.fasm exists' "done=$done fasm=$fasm" ($done -and $fasm) $mode
    Start-Sleep -Milliseconds 800

    # 2. Flow Navigator > Device View
    $dv = Find-ElC '^Device View$'
    if ($dv) { [void](Click $dv) }
    $loaded = Wait-For { (Dev-Field 'cells') -and (Dev-Field 'running') -eq 'false' } 40
    Start-Sleep -Milliseconds 700
    $d = Dev
    $placed = Test-Path -LiteralPath (Join-Path $proj 'build\mini_board_top_placed.json')
    $ok2 = $dv -and $loaded -and $placed -and (Dev-Field 'unplaced') -eq '0' -and (UsedOf 'clb') -gt 10 -and (UsedOf 'io') -ge 16 -and (UsedOf 'clock') -ge 1
    $shot1 = Shot 'n05-type'
    Row 'Flow Navigator > Device View (real click)' 'placed design made (rerun with --write on rc.3), 0 cells outside the grid; logic, I/O and clock tiles used' "item=$([bool]$dv) placed_json=$placed $d" $ok2 'real'

    # 3. Colour by > Design file
    $fb = Find-ElC '^Design file$'
    if ($fb) { [void](Click $fb) }
    $c = Wait-For { (Dev-Field 'color') -eq 'file' } 4
    Start-Sleep -Milliseconds 500
    $shot2 = Shot 'n05-file'
    Row 'Colour by > Design file (real click)' 'color=file' "button=$([bool]$fb) color=$(Dev-Field 'color')" ($fb -and $c) 'real'

    # 4. click a used logic tile
    $pr = Dev-Field 'probe'
    $sel = $null
    if ($pr -and $pr -ne '-') {
        $ppp = [double](State-Field 'ppp'); $o = Client-Origin; $v = $pr.Split(':')
        Click-At ($o.X + [int]([double]$v[0] * $ppp)) ($o.Y + [int]([double]$v[1] * $ppp))
        [void](Wait-For { (Dev-Field 'sel') -and (Dev-Field 'sel') -ne '-' } 4)
        $sel = Dev-Field 'sel'
    }
    Start-Sleep -Milliseconds 400
    $shot3 = Shot 'n05-select'
    Row 'click on a used logic tile (real click)' 'the tile is selected (a CLB tile name)' "probe=$pr sel=$sel" ($sel -match '^CLBL') 'real'

    # 5. wheel zoom over the canvas
    $z0 = [double](Dev-Field 'zoom')
    if ($pr -and $pr -ne '-') {
        $ppp = [double](State-Field 'ppp'); $o = Client-Origin; $v = $pr.Split(':')
        Move-Mouse ($o.X + [int]([double]$v[0] * $ppp)) ($o.Y + [int]([double]$v[1] * $ppp)); Start-Sleep -Milliseconds 200
        for ($k = 0; $k -lt 3; $k++) { [W32]::mouse_event(0x0800, 0, 0, 120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }
    }
    [void](Wait-For { [double](Dev-Field 'zoom') -gt $z0 } 4)
    $z1 = [double](Dev-Field 'zoom')
    $shot4 = Shot 'n05-zoom'
    Row 'wheel over the canvas (real wheel, 3 notches)' 'zoom grows' "zoom $z0 -> $z1" ($z1 -gt $z0) 'real'
    Row 'captures' 'four PNGs' "$shot1 ; $shot2 ; $shot3 ; $shot4" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3 -and [bool]$shot4) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-05: Device view (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
