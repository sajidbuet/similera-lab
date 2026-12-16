# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-04 (report 64 section 9, row S2): the State Machines tab in the real window, on a copy of MINI-CPU (no synthesis needed):
#   1. Flow Navigator > State Machines (real click): one machine, mini_ctrl.state, 4 states, 5 transitions, reset state S_FETCH;
#   2. a real click on the S_EXEC circle selects it;
#   3. a real double click on S_EXEC opens mini_ctrl.sv at the line of its case item;
#   4. the table link of S_FETCH -> S_DECODE (real click; another line than step 3) opens the line of its assignment.
# The results are read from the `fsm[...]` field and the `active_doc` / `cur` fields of the app's state file.
# Usage: .\verify-n04.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
function Fsm { if ((Get-State) -match '(fsm\[[^\]]*\])') { $Matches[1] } else { '' } }
function Fsm-Field([string]$n) { if ((Fsm) -match "(?:\[|\s)$([regex]::Escape($n))=(\S*?)(?:\s|\])") { $Matches[1] } else { $null } }
function Probe([string]$st) { $p = Fsm-Field 'probe'; if ($p -and $p -match "(?:^|,)$([regex]::Escape($st))@(\d+):(\d+)") { $ppp = [double](State-Field 'ppp'); $o = Client-Origin; @(($o.X + [int]([double]$Matches[1] * $ppp)), ($o.Y + [int]([double]$Matches[2] * $ppp))) } else { $null } }
function Active-Doc { $s = Get-State; $i = State-Field 'active_doc'; if ($s -match 'docs=\[([^\]]*)\]' -and $i -ne $null) { $d = $Matches[1].Split(' '); if ([int]$i -lt $d.Count) { ($d[[int]$i] -split '[*]?:')[0] } } }
function Cur-Line { if ((Get-State) -match 'cur=\((\d+),') { [int]$Matches[1] } else { 0 } }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$ctrl = Get-Content -LiteralPath (Join-Path $proj 'mini_ctrl.sv')
$exec_line = 1 + [array]::FindIndex($ctrl, [Predicate[string]] { param($l) $l -match '^\s*S_EXEC:' })
$fetch_line = 1 + [array]::FindIndex($ctrl, [Predicate[string]] { param($l) $l -match '^\s*S_FETCH:\s+next = S_DECODE' })
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n04)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # 1. open the tab
    $it = Find-ElC '^State Machines$'
    if ($it) { [void](Click $it) }
    $ok1 = Wait-For { (Fsm-Field 'n') -eq '1' -and (Fsm-Field 'probe') } 6
    Start-Sleep -Milliseconds 500
    $shot1 = Shot 'n04-diagram'
    Row 'Flow Navigator > State Machines (real click)' 'one machine mini_ctrl.state: 4 states, 5 transitions, reset S_FETCH' "item=$([bool]$it) $(Fsm)" ($it -and $ok1 -and (Fsm-Field 'sel') -eq 'mini_ctrl.state' -and (Fsm-Field 'states') -eq '4' -and (Fsm-Field 'edges') -eq '5' -and (Fsm-Field 'reset') -eq 'S_FETCH') 'real'

    # 2. click S_EXEC
    $pt = Probe 'S_EXEC'
    if ($pt) { Click-At $pt[0] $pt[1] }
    $ok2 = Wait-For { (Fsm-Field 'sel_state') -eq 'S_EXEC' } 4
    $shot2 = Shot 'n04-select'
    Row 'click on the S_EXEC circle (real click)' 'sel_state=S_EXEC' "point=$($pt -join ',') sel_state=$(Fsm-Field 'sel_state')" ($pt -and $ok2) 'real'

    # 3. double click S_EXEC: the editor opens mini_ctrl.sv at the S_EXEC case item
    $pt = Probe 'S_EXEC'
    if ($pt) { Bring-Front; Move-Mouse $pt[0] $pt[1]; Start-Sleep -Milliseconds 150; foreach ($k in 1..2) { [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 } }
    $ok3 = Wait-For { (Active-Doc) -eq 'mini_ctrl.sv' -and (Cur-Line) -eq $exec_line } 4
    Row 'double click on S_EXEC (real)' "mini_ctrl.sv opens at line $exec_line (the S_EXEC case item)" "doc=$(Active-Doc) line=$(Cur-Line)" $ok3 'real'

    # 4. back to the tab, a table link
    $tab = Find-ElC '^State Machines$' '' 1
    if (-not $tab) { $tab = Find-ElC '^State Machines$' }
    [void](Click $tab); Start-Sleep -Milliseconds 600
    $ln = Find-ElC "^S_FETCH to S_DECODE at line $fetch_line$"
    if ($ln) { [void](Click $ln) }
    $ok4 = Wait-For { (Active-Doc) -eq 'mini_ctrl.sv' -and (Cur-Line) -eq $fetch_line } 4
    Row 'table link S_FETCH -> S_DECODE (real click)' "mini_ctrl.sv at line $fetch_line (next = S_DECODE), not line $exec_line" "link=$([bool]$ln) doc=$(Active-Doc) line=$(Cur-Line)" ($ln -and $ok4) 'real'
    Row 'captures' 'two PNGs' "$shot1 ; $shot2" ([bool]$shot1 -and [bool]$shot2) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-04: State Machines tab (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
