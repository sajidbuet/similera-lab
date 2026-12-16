# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18 hierarchy check (real window): another schematic of the project is a block (before its Verilog exists), the drawing with it saves and
# simulates, Open module jumps to the inner schematic, and a module that contains the open schematic cannot be placed in it.
# Real mouse clicks and keys (SendInput); the input patterns and the waveform cursor go through the injection hook.
# Usage: .\verify-simsch-hier.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures\simsch> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
. (Join-Path $PSScriptRoot 'gui-audit-lib.ps1')
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode = 'real') {
  $allReal = @($Mode.Split('/') | Where-Object { $_ -ne 'real' }).Count -eq 0
  $st = if (-not $Ok) { 'FAILED' } elseif ($allReal) { 'OK' } else { 'OK (hook)' }
  Add-Row 'simsch-hier' $Item $Expected "$Observed [input: $Mode]" $st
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
function Show-Sch([string]$File) { Hook-Line "simsch-jump:$File,0"; [void](Wait-For { (Sch 'simt') } 6); Start-Sleep -Milliseconds 600 }
function Cursor([double]$Ns) { Hook-Line "wave-cursor:$Ns"; Start-Sleep -Milliseconds 500; Sch 'vals' }
function Vals-Map([string]$V) { $h = @{}; foreach ($kv in ($V -split ',')) { if ($kv -match '^(.+):(.+)$') { $h[$Matches[1]] = $Matches[2] } }; $h }

# ---- the project: the half adder (a schematic, no .v yet), two_ha (ports only: the half adder is placed in the window), outer (holds a two_ha block)
$proj = Join-Path $Work 'hier'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'half_adder.simsch') -Destination $proj
# the half_adder block is 9 x 4 grid units: a (0,1) b (0,3) s (9,1) c (9,3); the ports sit on those pins
$ports = '{"id": "P1", "name": "a", "dir": "input", "width": 1, "x": -3, "y": 1, "rot": 0},
    {"id": "P2", "name": "b", "dir": "input", "width": 1, "x": -3, "y": 3, "rot": 0},
    {"id": "P3", "name": "s", "dir": "output", "width": 1, "x": 9, "y": 1, "rot": 0},
    {"id": "P4", "name": "c", "dir": "output", "width": 1, "x": 9, "y": 3, "rot": 0}'
Set-Content -LiteralPath "$proj\two_ha.simsch" -Encoding ascii -Value "{`n  `"format`": 1,`n  `"kind`": `"similera-schematic`",`n  `"module`": `"two_ha`",`n  `"grid`": 10,`n  `"parts`": [],`n  `"ports`": [`n    $ports`n  ],`n  `"wires`": [],`n  `"labels`": [],`n  `"notes`": []`n}"
$blk = '{"id": "U1", "prim": "inst", "module": "two_ha", "pins": [{"name": "a", "dir": "input", "width": 1}, {"name": "b", "dir": "input", "width": 1}, {"name": "s", "dir": "output", "width": 1}, {"name": "c", "dir": "output", "width": 1}], "x": 0, "y": 0, "rot": 0, "flip": false}'
$oports = $ports.Replace('"x": 9', '"x": 6')
Set-Content -LiteralPath "$proj\outer.simsch" -Encoding ascii -Value "{`n  `"format`": 1,`n  `"kind`": `"similera-schematic`",`n  `"module`": `"outer`",`n  `"grid`": 10,`n  `"parts`": [`n    $blk`n  ],`n  `"ports`": [`n    $oports`n  ],`n  `"wires`": [],`n  `"labels`": [],`n  `"notes`": []`n}"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=hier`ntop=two_ha`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-hier)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'two_ha.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    [void](Key 'ctrl+b'); [void](Key 'ctrl+alt+b'); [void](Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800

    # ---- the other schematics are in the Modules list before any Verilog of them exists
    $nov = -not (Test-Path "$proj\half_adder.v")
    $okm = Click-Name '^Modules \(2\)$'
    $ha = [bool](Find-El '^Module half_adder$'); $ou = [bool](Find-El '^Module outer$')
    $oko = Click-Name '^Module outer$'; $to = Sch 'tool'
    Row 'on two_ha the Modules (2) page lists the schematics half_adder and outer; outer (it holds two_ha) cannot be picked' 'no half_adder.v yet; both entries; tool stays Select after the outer click' ("no .v=$nov click=$okm half_adder=$ha outer=$ou; after the outer click=$oko tool=$to") ($nov -and $okm -and $ha -and $ou -and $to -eq 'Select')

    # ---- place the half adder: its pins land on the four ports
    $okh = Click-Name '^Module half_adder$'; $tool = Sch 'tool'
    Click-G 0 0
    [void](Key 'esc')
    Row 'a click on Module half_adder, then one on the sheet, places the schematic as a block; its pins meet the ports' 'tool=Module; pp=U1:0:0:0; npins=4; erc=0/0' ("click=$okh tool=$tool pp=" + (Sch 'pp') + " npins=" + (Sch 'npins') + " erc=" + (Sch 'erc')) ($okh -and $tool -like 'Module*' -and (Sch 'pp') -eq 'U1:0:0:0' -and (Sch 'npins') -eq '4' -and (Sch 'erc') -eq '0/0')
    $shot1 = Shot 'hier-two-ha'

    # ---- Save writes both modules' Verilog
    $mk = Key 'ctrl+s'
    $okv = Wait-For { (Test-Path "$proj\two_ha.v") -and (Test-Path "$proj\half_adder.v") } 8
    $v = if ($okv) { Get-Content -LiteralPath "$proj\two_ha.v" -Raw } else { '' }
    $want = 'half_adder U1 (.a(a), .b(b), .s(s), .c(c));'
    Row 'Ctrl+S writes two_ha.v with the half_adder instance, and half_adder.v' $want ("files=$okv; " + (($v -split "`n" | Where-Object { $_ -match '^\s+half_adder U' } | ForEach-Object { $_.Trim() }) -join ' / ')) ($v.Contains($want)) "real/$mk"

    # ---- Simulate: the four input combinations give the half-adder values on the drawing
    $b0 = Vcd-Stamp
    $okS = Click-Name '^Simulate$'
    $r1 = After-Run $b0
    Hook-Line 'wave-pattern:a,100,0011'; Hook-Line 'wave-pattern:b,100,0101'
    Show-Sch 'two_ha.simsch'
    $b1 = Vcd-Stamp
    $okS2 = Click-Name '^Simulate$'
    $r2 = After-Run $b1
    Show-Sch 'two_ha.simsch'
    $bad = @(); $seen = @()
    for ($k = 0; $k -lt 4; $k++) {
        $ia = ($k -shr 1) -band 1; $ib = $k -band 1
        $h = Vals-Map (Cursor (50 + 100 * $k))
        $got = "$($h['a'])$($h['b'])>$($h['s'])$($h['c'])"; $exp = "$ia$ib>$($ia -bxor $ib)$($ia -band $ib)"
        $seen += "$exp=$got"; if ($got -ne $exp) { $bad += "t$(50 + 100 * $k): want $exp got $got" }
    }
    Row 'Simulate runs two_ha with the half_adder schematic inside it; the values on the drawing are the half adder''s' 'ab>sc for all 4 combinations' ("click=$okS/$okS2 run=$r1/$r2; " + ($seen -join ' ') + $(if ($bad) { ' BAD: ' + ($bad -join '; ') } else { '' })) ($r1 -and $r2 -and $bad.Count -eq 0) 'real/hook'
    $shot2 = Shot 'hier-two-ha-values'

    # ---- Open module (properties of the selected block) opens the half adder's schematic
    Click-G 4.5 2
    $sel = Sch 'sel'
    $oo = Click-Name '^Open module$'
    $okmod = Wait-For { (Sch 'mod') -eq 'half_adder' } 6
    Row 'with the block selected, Open module opens the half_adder schematic' 'sel=1; mod=half_adder' ("sel=$sel click=$oo mod=" + (Sch 'mod')) ($sel -eq '1' -and $oo -and $okmod)

    # ---- in the half adder, two_ha (holds it) and outer (holds two_ha) cannot be placed
    $okm2 = Click-Name '^Modules \(2\)$'
    $c1 = Click-Name '^Module two_ha$'; $t1 = Sch 'tool'
    $c2 = Click-Name '^Module outer$'; $t2 = Sch 'tool'
    Row 'on half_adder, two_ha and outer are listed but cannot be picked (each contains half_adder)' 'tool stays Select after both clicks; parts unchanged' ("page=$okm2 two_ha=$c1 tool=$t1; outer=$c2 tool=$t2; parts=" + (Sch 'parts')) ($okm2 -and $c1 -and $c2 -and $t1 -eq 'Select' -and $t2 -eq 'Select')
    $shot3 = Shot 'hier-half-adder-modules'
    Row 'captures' 'three PNGs' "$shot1 $shot2 $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-18 hierarchy: schematics as blocks (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
