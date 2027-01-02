# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-11 (report 64 section 9, rows W1 and W4) in the real window, on a copy of MINI-CPU after Run Simulation (F5):
#   W4: the FSM state row dut.u_ctrl.state (2 bits, the second row: the rows below it are hidden by the Output panel at this window size)
#       selected by a real click on its name, right-click > Analog (unsigned): the row is drawn as an analog trace;
#   W1: Find with real keys ("2", Enter) moves cursor A to the first time the state is 2 (S_EXEC); "+ Marker" (real click) adds a marker there;
#       Link (real click) is switched on.
# The row index and the results are read from the Simulation line of the app's state file (wave[Simulation] ...).
# Usage: .\verify-g11.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    if ($Mode -eq 'real' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}
# the Simulation view's line of the state file, and one field of it
function Sim-Line { ((Get-State) -split "`n" | Where-Object { $_ -match 'wave\[Simulation\]' } | Select-Object -First 1) }
function Sim-Field([string]$Name) { $l = Sim-Line; if ($l -match "(?:^|\s)$([regex]::Escape($Name))=(\S+)") { $Matches[1] } else { $null } }
# a click with Ctrl held (Click-At brings the window to the front first, which releases the modifier keys)
function Ctrl-Click-At($x, $y) { Bring-Front; Move-Mouse $x $y; Start-Sleep -Milliseconds 120; Send-VK 0x11 $true; Start-Sleep -Milliseconds 80; [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80; Send-VK 0x11 $false; Start-Sleep -Milliseconds 300 }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
# the displayed row of the signal `name` (rows in sigs order after `]`, the order list gives s<i> per row)
function Row-Of([string]$Name) {
    $l = Sim-Line
    if (-not ($l -match 'order=\[([^\]]*)\]')) { return -1 }
    $order = $Matches[1].Split(',')
    $tail = $l.Substring($l.IndexOf('order=['))
    $tail = $tail.Substring($tail.IndexOf(']') + 1).Trim()
    $names = @($tail.Split(' ') | Where-Object { $_ -match '=' } | ForEach-Object { ($_ -split '=')[0] -replace '(\+)?(/\w+)?$', '' })
    $si = [array]::IndexOf($names, $Name)
    if ($si -lt 0) { return -1 }
    [array]::IndexOf($order, "s$si")
}

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$other = Join-Path $Work 'other.vcd'
$env:SIMILERA_CMP_VCD = $other
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g11)'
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
    Start-Sleep -Milliseconds 800
    # the file Compare with VCD reads: the run's VCD with one value of acc changed to FF (the first change after a fifth of the file)
    $src = Get-ChildItem -LiteralPath $proj -Recurse -Filter *.vcd | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($src) {
        $lines = [IO.File]::ReadAllLines($src.FullName)
        $id = ($lines | Where-Object { $_ -match '^\$var\s+\S+\s+8\s+(\S+)\s+acc\s' } | Select-Object -First 1) -replace '^\$var\s+\S+\s+8\s+(\S+)\s+acc\s.*$', '$1'
        $from = [int]($lines.Count / 5)
        for ($i = $from; $i -lt $lines.Count; $i++) { if ($id -and $lines[$i] -match '^b[01xz]+\s+(\S+)$' -and $Matches[1] -eq $id) { $lines[$i] = "b11111111 $id"; break } }
        [IO.File]::WriteAllLines($other, $lines)
    }
    $ri = Row-Of 'dut.u_ctrl.state'
    Row 'F5 on MINI-CPU' 'the run ends; the Simulation view has the dut.u_ctrl.state row' "done=$done state_row=$ri" ($done -and $ri -ge 0) $mode

    # W4: select the state row by a real click on its name, then right-click > Analog (unsigned)
    $names = Find-El '^Waveform signal names$'
    $k = Ppp
    $sel = $null; $an = $null; $item = $null
    if ($names -and $ri -ge 0) {
        $x = $names.X + 60 * $k; $y = $names.Y + (30 + 38 * $ri + 19) * $k
        Click-At $x $y
        [void](Wait-For { (Sim-Field 'sel') -match "^Some\($ri\)" } 3)
        $sel = Sim-Field 'sel'
        Click-At $x $y -Right
        Start-Sleep -Milliseconds 600
        $item = Find-El '^Analog \(unsigned\)$'
        if ($item) { [void](Click $item) }
        [void](Wait-For { (Sim-Field 'analog') -eq '1' } 3)
        $an = Sim-Field 'analog'
    }
    Row 'dut.u_ctrl.state: click the name, right-click > Analog (unsigned) (real clicks)' 'sel=Some(row); analog=1' "names=$([bool]$names) sel=$sel menu_item=$([bool]$item) analog=$an" ($names -and $sel -match "^Some\($ri\)" -and $item -and $an -eq '1') 'real'
    $shot1 = Shot 'g11-analog'

    # W1: Find "2" + Enter (real keys) moves cursor A to the first time the state is 2 (S_EXEC)
    $a0 = Sim-Field 'A'
    $fv = Wave-MenuItem '^Find$' '^Find value$'
    $how = 'real'
    if ($fv) { [void](Click $fv); Start-Sleep -Milliseconds 300; $how = Send-Key '2'; [void](Send-Key 'enter') }
    [void](Wait-For { (Sim-Field 'A') -ne $a0 } 4)
    $a1 = Sim-Field 'A'
    Row 'Find value: 2, Enter (real keys)' 'cursor A moves from Some(0.0) to a later time' "field=$([bool]$fv) A $a0 -> $a1" ($fv -and $a1 -ne $a0 -and $a1 -match '^Some\(\d') $how
    [void](Send-Key 'esc'); $mk = Wave-MenuItem '^Markers$' '^\+ Marker$'
    if ($mk) { [void](Click $mk) }
    [void](Wait-For { (Sim-Field 'markers') -eq '1' } 3)
    Row '+ Marker (real click)' 'markers=1' "button=$([bool]$mk) markers=$(Sim-Field 'markers')" ($mk -and (Sim-Field 'markers') -eq '1') 'real'
    [void](Send-Key 'esc'); $ln = Wave-Control '^Link$'
    if ($ln) { [void](Click $ln) }
    [void](Wait-For { (Sim-Field 'link') -eq '1' } 3)
    Row 'Link (real click)' 'link=1' "button=$([bool]$ln) link=$(Sim-Field 'link')" ($ln -and (Sim-Field 'link') -eq '1') 'real'
    Start-Sleep -Milliseconds 400
    $shot2 = Shot 'g11-find-marker'

    # W2 (part 2): the state row (1) and zero_flag (2) selected with click and Ctrl+click, right-click > Combine 2 selected into a bus
    $cmb = $null; $d0 = Sim-Field 'derived'
    if ($names) {
        $x = $names.X + 60 * $k; $y1 = $names.Y + (30 + 38 * 1 + 19) * $k; $y2 = $names.Y + (30 + 38 * 2 + 19) * $k
        Click-At $x $y1
        Ctrl-Click-At $x $y2
        $selr = if ((Sim-Line) -match 'sel_rows=\[([^\]]*)\]') { "[$($Matches[1])]" } else { '' }
        Click-At $x $y2 -Right
        Start-Sleep -Milliseconds 600
        $cmb = Find-El '^Combine 2 selected into a bus$'
        if ($cmb) { [void](Click $cmb) }
        [void](Wait-For { (Sim-Field 'derived') -eq '1' } 3)
    }
    $l = Sim-Line
    $vb = $l -match '(?:^|\s)vbus1/hex='
    Row 'state row + zero_flag: click, Ctrl+click, right-click > Combine 2 selected into a bus (real clicks)' 'derived=1; a 3-bit row vbus1 (hex)' "sel_rows=$selr menu_item=$([bool]$cmb) derived $d0 -> $(Sim-Field 'derived') vbus1_row=$vb" ($cmb -and (Sim-Field 'derived') -eq '1' -and $vb) 'real'

    # W2: Expression... (real click), "pc + 1" typed with real keys, Add row (real click)
    $ex = Wave-MenuItem '^Add signals$' '^Expression\.\.\.$'
    $how = 'real'; $txt = $null; $add = $null
    if ($ex) { [void](Click $ex); Start-Sleep -Milliseconds 600; $txt = Find-El '^Expression text$' }
    if ($txt) {
        [void](Click $txt); Start-Sleep -Milliseconds 200
        $r = Send-Key 'ctrl+a'; if ($r -eq 'hook') { $how = 'hook' }
        foreach ($kk in @('p', 'c', 'space', 'shift+plus', 'space', '1')) { $r = Send-Key $kk; if ($r -eq 'hook') { $how = 'hook' } }
        $add = Find-El '^Add row$'
        if ($add) { [void](Click $add) }
        [void](Wait-For { (Sim-Field 'derived') -eq '2' } 3)
    }
    $l = Sim-Line
    $e1 = $l -match '(?:^|\s)expr1/hex='
    Row 'Expression... > "pc + 1" (real keys) > Add row (real clicks)' 'derived=2; a 4-bit row expr1 (hex)' "chip=$([bool]$ex) field=$([bool]$txt) add=$([bool]$add) derived=$(Sim-Field 'derived') expr1_row=$e1" ($ex -and $txt -and $add -and (Sim-Field 'derived') -eq '2' -and $e1) $how
    Start-Sleep -Milliseconds 400
    $shot3 = Shot 'g11-expr'

    # W5 (part 3): Hierarchy... (real click), filter "u_alu" (real keys), click y [7:0] (real click): the row dut.u_alu.y is added
    $hb = Wave-MenuItem '^Add signals$' '^Hierarchy\.\.\.$'
    $how = 'real'; $hf = $null; $yi = $null
    if ($hb) { [void](Click $hb); Start-Sleep -Milliseconds 700; $hf = Find-El '^Hierarchy filter$' }
    if ($hf) {
        [void](Click $hf); Start-Sleep -Milliseconds 200
        foreach ($kk in @('u', 'shift+minus', 'a', 'l', 'u')) { $r = Send-Key $kk; if ($r -eq 'hook') { $how = 'hook' } }
        Start-Sleep -Milliseconds 600
        $yi = Find-El '^y \[7:0\]$'
        if ($yi) { [void](Click $yi) }
        [void](Wait-For { (Sim-Line) -match '(?:^|\s)dut\.u_alu\.y/hex=' } 3)
    }
    $hrow = (Sim-Line) -match '(?:^|\s)dut\.u_alu\.y/hex='
    $shot4 = Shot 'g11-hier'
    Row 'Hierarchy... > filter u_alu (real keys) > y [7:0] (real clicks)' 'a row dut.u_alu.y (8 bits, hex) is added and selected' "chip=$([bool]$hb) filter=$([bool]$hf) item=$([bool]$yi) row=$hrow sel=$(Sim-Field 'sel')" ($hb -and $hf -and $yi -and $hrow) $how
    $cl = Find-El '^Design hierarchy \(Simulation\)$'
    if (-not $cl) { [void](Send-Key 'esc') } else { [void](Send-Key 'esc') }
    Start-Sleep -Milliseconds 400

    # W3 (part 4): Compare with VCD... (real click) on a copy of the run's VCD with one value of acc changed (the file is named by SIMILERA_CMP_VCD)
    $cmpb = Wave-Control '^Compare with VCD\.\.\.$'
    if ($cmpb) { [void](Click $cmpb) }
    [void](Wait-For { (Sim-Line) -match '(?:^|\s)acc \(compared\)' -or (Sim-Line) -match 'acc_\(compared\)' } 5)
    Start-Sleep -Milliseconds 600
    $l = Sim-Line
    $crow = ($l -split ' ' | Where-Object { $_ -match '^\(compared\)' }).Count
    $cm = Sim-Field 'cmp_marks'
    $acc = $l -match '(?:^|\s)acc\s\(compared\)/hex='
    $shot5 = Shot 'g11-compare'
    Row 'Compare with VCD... (real click; the file by SIMILERA_CMP_VCD)' 'compared rows (acc (compared) among them); at least one difference marker (cmp_marks)' "chip=$([bool]$cmpb) compared_rows=$crow acc_compared=$acc cmp_marks=$cm" ($cmpb -and $crow -gt 0 -and $acc -and [int]$cm -ge 1) 'real'
    $clr = Wave-MenuItem '^Comparison$' '^Clear comparison$'
    if ($clr) { [void](Click $clr) }
    Start-Sleep -Milliseconds 500
    $after = ((Sim-Line) -split ' ' | Where-Object { $_ -match '^\(compared\)' }).Count
    Row 'Clear comparison (real click)' 'the compared rows are gone' "button=$([bool]$clr) compared_rows $crow -> $after" ($clr -and $crow -gt 0 -and $after -eq 0) 'real'
    Row 'captures' 'five PNGs' "$shot1 ; $shot2 ; $shot3 ; $shot4 ; $shot5" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3 -and [bool]$shot4 -and [bool]$shot5) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-11: waveform additions (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
