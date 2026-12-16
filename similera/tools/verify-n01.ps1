# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-01 (report 64 section 9; probe and answers in docs/research/measurements/v2-next/n01-probe.md): debug backwards in the real window, on a copy
# of MINI-CPU:
#   1. F5 Run Simulation (real key);
#   2. the dut.u_ctrl.state row of the Simulation view (one of the rows in view): a real click on its name, Find value "2" + Enter (real keys):
#      cursor A at the first time the state is 2 (S_EXEC);
#   3. right-click on it > "Why this value?" (real clicks): the Cause panel shows mini_ctrl.sv:29 (state <= next), its input u_ctrl.next, and
#      the editor shows mini_ctrl.sv at line 29;
#   4. "Why?" next to u_ctrl.next (real click): step 2 is the next-state case in mini_ctrl.sv, the editor follows;
#   5. Back and Forward (real clicks) move between the two steps.
# Usage: .\verify-n01.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Cause { if ((Get-State) -match '(cause\[[^\]]*\])') { $Matches[1] } else { '' } }
function Cause-Field([string]$n) { if ((Cause) -match "(?:\[|\s)$([regex]::Escape($n))=(\S*?)(?:\s|\])") { $Matches[1] } else { $null } }
function Active-Doc { $s = Get-State; $i = State-Field 'active_doc'; if ($s -match 'docs=\[([^\]]*)\]' -and $i -ne $null) { $d = $Matches[1].Split(' '); if ([int]$i -lt $d.Count) { ($d[[int]$i] -split '[*]?:')[0] } } }
function Cur-Line { if ((Get-State) -match 'cur=\((\d+),') { [int]$Matches[1] } else { 0 } }
# the Simulation view's line of the state file, one field of it, and the displayed row of a signal (as verify-g11.ps1)
function Sim-Line { ((Get-State) -split "`n" | Where-Object { $_ -match 'wave\[Simulation\]' } | Select-Object -First 1) }
function Sim-Field([string]$Name) { $l = Sim-Line; if ($l -match "(?:^|\s)$([regex]::Escape($Name))=(\S+)") { $Matches[1] } else { $null } }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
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
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n01)'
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
    Start-Sleep -Milliseconds 1200
    $ri = Row-Of 'dut.u_ctrl.state'
    Row 'F5 Run Simulation on MINI-CPU' 'the run ends; the Simulation view has the dut.u_ctrl.state row' "done=$done state_row=$ri" ($done -and $ri -ge 0) $mode

    # cursor A at the first S_EXEC: select the row (real click on its name), Find value 2 + Enter (real keys)
    $names = Find-El '^Waveform signal names$'
    $k = Ppp
    $x = 0; $y = 0
    if ($names -and $ri -ge 0) { $x = $names.X + 60 * $k; $y = $names.Y + (30 + 38 * $ri + 19) * $k; Click-At $x $y; [void](Wait-For { (Sim-Field 'sel') -match "^Some\($ri\)" } 3) }
    $a0 = Sim-Field 'A'
    $fv = Find-El '^Find value$'
    if ($fv) { [void](Click $fv); Start-Sleep -Milliseconds 300; [void](Send-Key '2'); [void](Send-Key 'enter') }
    [void](Wait-For { (Sim-Field 'A') -ne $a0 } 4)
    $a1 = Sim-Field 'A'
    Row 'dut.u_ctrl.state: click the name, Find value 2 + Enter (real click and keys)' 'the row is selected; cursor A moves to the first time the state is 2' "sel=$(Sim-Field 'sel') A $a0 -> $a1" ($fv -and (Sim-Field 'sel') -match "^Some\($ri\)" -and $a1 -ne $a0 -and $a1 -match '^Some\(\d') 'real'

    # right-click on the state row > Why this value?
    $item = $null
    if ($names -and $ri -ge 0) { Click-At $x $y -Right; Start-Sleep -Milliseconds 600; $item = Find-ElC '^Why this value\?$' }
    if ($item) { [void](Click $item) }
    $ok3 = Wait-For { (Cause-Field 'steps') -eq '1' -and (Cause-Field 'running') -eq 'false' } 60
    $ed3 = Wait-For { (Active-Doc) -eq 'mini_ctrl.sv' -and (Cur-Line) -eq 29 } 5
    $shot1 = Shot 'n01-step1'
    Row 'right-click dut.u_ctrl.state > Why this value? (real clicks)' 'Cause: mini_ctrl.sv:29, input u_ctrl.next; the editor at mini_ctrl.sv line 29' "item=$([bool]$item) $(Cause) doc=$(Active-Doc) line=$(Cur-Line)" ($item -and $ok3 -and (Cause-Field 'at') -eq 'mini_ctrl.sv:29' -and (Cause-Field 'inputs') -eq 'u_ctrl.next' -and $ed3) 'real'

    # Why? next to u_ctrl.next: one step further back, into the next-state case
    $wb = Find-ElC '^Why u_ctrl\.next$'
    if ($wb) { [void](Click $wb) }
    $ok4 = Wait-For { (Cause-Field 'steps') -eq '2' -and (Cause-Field 'running') -eq 'false' } 30
    $at4 = Cause-Field 'at'
    $ed4 = Wait-For { (Active-Doc) -eq 'mini_ctrl.sv' -and ("mini_ctrl.sv:$(Cur-Line)" -eq $at4) } 5
    $shot2 = Shot 'n01-step2'
    Row 'Why? next to u_ctrl.next (real click)' 'step 2 of 2 in mini_ctrl.sv (a case item of the next-state logic); the editor follows' "button=$([bool]$wb) $(Cause) doc=$(Active-Doc) line=$(Cur-Line)" ($wb -and $ok4 -and $at4 -match '^mini_ctrl\.sv:3[4-9]$' -and [int](Cause-Field 'decisions') -ge 1 -and $ed4) 'real'

    # Back and Forward
    $bk = Find-ElC '^Back$'
    if ($bk) { [void](Click $bk) }
    $ok5 = Wait-For { (Cause-Field 'pos') -eq '1' } 4
    $fw = Find-ElC '^Forward$'
    if ($fw) { [void](Click $fw) }
    $ok6 = Wait-For { (Cause-Field 'pos') -eq '2' } 4
    Row 'Back, then Forward (real clicks)' 'pos 2 -> 1 -> 2' "back=$([bool]$bk) forward=$([bool]$fw) pos=$(Cause-Field 'pos') back_ok=$ok5 forward_ok=$ok6" ($bk -and $fw -and $ok5 -and $ok6) 'real'
    Row 'captures' 'two PNGs' "$shot1 ; $shot2" ([bool]$shot1 -and [bool]$shot2) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-01: Cause panel (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
