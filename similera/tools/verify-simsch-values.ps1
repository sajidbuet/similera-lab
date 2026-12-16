# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-19 S7 check in the real window: simulated values on the drawing (spec 43 GS-19 slice b). Acceptance 3 (moving the waveform cursor changes the
# values shown on the schematic), a click on a net adds it to the waveform, the waveform's selected signal is highlighted on the drawing, an edit hides
# the values and undo brings them back. Real mouse for the Simulate and Step buttons, the clicks on nets and the edit; the drawing of input rows, the
# cursor placement, the row selection and switching tabs go through the SIMILERA_INJECT hook (each row says which).
# Usage: .\verify-simsch-values.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Fixtures <core\tests\fixtures\simsch> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Fixtures, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode = 'real') {
  $allReal = @($Mode.Split('/') | Where-Object { $_ -ne 'real' }).Count -eq 0
  $st = if (-not $Ok) { 'FAILED' } elseif ($allReal) { 'OK' } else { 'OK (hook)' }
  Add-Row 'simsch-values' $Item $Expected "$Observed [input: $Mode]" $st
}
function Sch([string]$Name) { $s = State-Field 'simsch'; if ($s -and $s -match "(?:^|;)$([regex]::Escape($Name))=([^;]*)") { $Matches[1] } else { $null } }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
function G([double]$gx, [double]$gy) {
  $o = (Sch 'org').Split(','); $px = [double](Sch 'px'); $r = Client-Origin; $k = Ppp
  [pscustomobject]@{ X = [int]($r.X + ([double]$o[0] + $gx * $px) * $k); Y = [int]($r.Y + ([double]$o[1] + $gy * $px) * $k) }
}
function Click-G([double]$gx, [double]$gy) { $q = G $gx $gy; Click-At $q.X $q.Y; Start-Sleep -Milliseconds 300 }
function Key([string]$Combo) { $m = Send-Key $Combo; Start-Sleep -Milliseconds 300; $m }
function Click-Name([string]$Pattern) { $e = Find-El $Pattern; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 400; $true } else { $false } }
function Vcd-Stamp { $f = Get-ChildItem -LiteralPath $proj -Recurse -Filter 'vwf.vcd' -File -ErrorAction SilentlyContinue | Select-Object -First 1; if ($f) { $f.LastWriteTimeUtc.Ticks } else { 0 } }
function After-Run([long]$Before) { $new = Wait-For { (Vcd-Stamp) -ne $Before } 60; [void](Wait-For { (State-Field 'job') -eq 'false' } 30); Start-Sleep -Milliseconds 800; $new }
# open (or bring forward) a schematic's tab: navigation only, through the hook
function Show-Sch([string]$File) { Hook-Line "simsch-jump:$File,0"; [void](Wait-For { (Sch 'simt') } 6); Start-Sleep -Milliseconds 600 }
function Cursor([double]$Ns) { Hook-Line "wave-cursor:$Ns"; Start-Sleep -Milliseconds 500; Sch 'vals' }
function WaveHas([string]$Name) { (Get-State) -match "(?m)^wave\[Waveform\].*\s$([regex]::Escape($Name))=" }

$proj = Join-Path $Work 'values'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'half_adder.simsch') -Destination "$proj\half_adder.simsch"
Copy-Item -LiteralPath (Join-Path $Fixtures 'div2.simsch') -Destination "$proj\div2.simsch"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=values`ntop=div2`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-values)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'half_adder.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    $m = (Key 'ctrl+b') + '/' + (Key 'ctrl+alt+b') + '/' + (Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$')   # Fit again after the window grew: bigger targets for the clicks on wires
    Start-Sleep -Milliseconds 800
    Row 'before any run the drawing shows no values' 'simt=none' ("simt=" + (Sch 'simt')) ((Sch 'simt') -eq 'none') 'hook'

    # ---- a run of the half adder with the truth-table inputs: Simulate (real click), draw a and b (hook), Simulate again (real click)
    $b0 = Vcd-Stamp
    $ok = Click-Name '^Simulate$'
    $r1 = After-Run $b0
    Hook-Line 'wave-pattern:a,100,0011'
    Hook-Line 'wave-pattern:b,100,0101'
    Show-Sch 'half_adder.simsch'
    $b1 = Vcd-Stamp
    $ok2 = Click-Name '^Simulate$'
    $r2 = After-Run $b1
    Show-Sch 'half_adder.simsch'
    Row 'the schematic Simulate button runs, and the run is attached to the drawing' 'two new vwf.vcd; simt is a time, not none or stale' ("click1=$ok run1=$r1 click2=$ok2 run2=$r2 simt=" + (Sch 'simt') + " vwf_dut=" + (State-Field 'vwf_dut')) ($r1 -and $r2 -and (Sch 'simt') -notin @('none', 'stale', $null)) 'real/hook'

    # ---- acceptance 3: the values follow cursor A
    $obs = @(50, 150, 250, 350 | ForEach-Object { "t$_ " + (Cursor $_) }) -join '; '
    $want = 't50 a:0,s:0,b:0,c:0; t150 a:0,s:1,b:1,c:0; t250 a:1,s:1,b:0,c:0; t350 a:1,s:0,b:1,c:1'
    Row 'acceptance 3: moving cursor A changes the values on the drawing (half-adder truth table)' $want $obs ($obs -eq $want) 'hook'
    $shot = Shot 'simsch-values-t350'
    Row 'capture of the drawing with values at 350 ns' 'a PNG' $shot ([bool]$shot) 'hook'
    [void](Cursor 150)
    $t0 = Sch 'simt'; $v0 = Sch 'vals'
    $okb = Click-Name '^Step >$'
    for ($k = 0; $k -lt 30 -and (Sch 'vals') -eq $v0; $k++) { [void](Click-Name '^Step >$') }
    $t1 = Sch 'simt'; $v1 = Sch 'vals'
    $okc = Click-Name '^< Step$'
    $t2 = Sch 'simt'
    Row 'the Step buttons move cursor A on the grid and the values change at the next input change' 'Step > from 150 ns reaches 200 ns with a:1,s:1,b:0,c:0; < Step goes back one step' ("found=$okb/$okc from t=$t0 [$v0] to t=$t1 [$v1], back to t=$t2") ($okb -and $okc -and $t1 -eq '200' -and $v1 -eq 'a:1,s:1,b:0,c:0' -and [double]$t2 -lt [double]$t1)

    # ---- waveform -> schematic: the selected signal's net is highlighted
    Hook-Line 'wave-select:c'; Start-Sleep -Milliseconds 500
    Row 'selecting the row c in the waveform highlights net c on the drawing' 'hi=c' ("hi=" + (Sch 'hi')) ((Sch 'hi') -eq 'c') 'hook'

    # ---- schematic -> waveform: a click on the wire of s (16,2)-(20,2) selects its row
    Click-G 18 2
    Row 'a click on the wire of s selects s in the waveform (and so highlights it)' 'hi=s; the wire is selected' ("hi=" + (Sch 'hi') + " sel=" + (Sch 'sel')) ((Sch 'hi') -eq 's' -and (Sch 'sel') -eq '1')

    # ---- an edit hides the values, Ctrl+Z shows them again
    Click-G 13 1
    $before = Sch 'pp'; $v2 = Sch 'vals'
    $m1 = Key 'down'
    $stale = Sch 'simt'; $moved = Sch 'pp'
    $m2 = Key 'ctrl+z'
    $back = Sch 'simt'; $vals = Sch 'vals'
    Row 'an edit hides the values (they belong to the drawing that ran); Ctrl+Z brings them back' 'simt=stale after Down; after Ctrl+Z the time and values from before the edit' ("pp $before -> $moved; simt=$stale; after undo simt=$back vals=$vals") ($moved -ne $before -and $stale -eq 'stale' -and $back -eq $t2 -and $vals -eq $v2) "real/$m1/$m2"

    # ---- an inner net: div2's n1 (inverter output to D) is not a waveform row until it is clicked
    Show-Sch 'div2.simsch'
    $b2 = Vcd-Stamp
    $ok3 = Click-Name '^Simulate$'
    $r3 = After-Run $b2
    Show-Sch 'div2.simsch'
    $had = WaveHas 'n1'
    [void](Cursor 100)
    Click-G 14 1
    Start-Sleep -Milliseconds 500
    $has = WaveHas 'n1'
    Row 'a click on the inner net n1 of div2 adds it to the waveform' 'no n1 row before, an n1 row after; hi=n1' ("click=$ok3 run=$r3 before=$had after=$has hi=" + (Sch 'hi') + " vals=" + (Sch 'vals')) ($r3 -and -not $had -and $has -and (Sch 'hi') -eq 'n1')
    $shot2 = Shot 'simsch-values-div2'
    Row 'capture of div2 with values and the n1 highlight' 'a PNG' $shot2 ([bool]$shot2) 'hook'
    Hook-Line 'theme:light'; Start-Sleep -Milliseconds 900
    $shot3 = Shot 'simsch-values-div2-light'
    Row 'capture in the light theme' 'a PNG' $shot3 ([bool]$shot3) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-19 S7: values on the drawing (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
