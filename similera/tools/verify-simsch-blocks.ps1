# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18 polish check in the real window: modules of the project as blocks, the T flip-flop, the tristate buffer, the two port shapes and the Rotate
# and Flip icon buttons. Real mouse and keys for the library clicks, the placing, the wire, Rotate, Undo, Save and Simulate; the drawing of the input
# rows, the cursor and switching tabs go through the SIMILERA_INJECT hook (each row says which).
# Usage: .\verify-simsch-blocks.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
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
  Add-Row 'simsch-blocks' $Item $Expected "$Observed [input: $Mode]" $st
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
# a library entry as a user reaches one below the visible part of the list: type in the search box (real keys), click the entry, empty the box again
function Search-Box([string]$Text) {
  $box = Find-El '^Find$' 'Edit'
  if (-not $box) { return 'no box' }
  [void](Click $box); [void](Key 'ctrl+a'); [void](Key 'delete')
  foreach ($ch in $Text.ToCharArray()) { [void](Key ([string]$ch)) }
  Start-Sleep -Milliseconds 400; 'real'
}
function Pick([string]$Search, [string]$Pattern) {
  $m = Search-Box $Search
  $ok = Click-Name $Pattern
  $t = Sch 'tool'
  [void](Search-Box '')
  "$m/$ok/$t"
}
function Vals-Map([string]$V) { $h = @{}; foreach ($kv in ($V -split ',')) { if ($kv -match '^(.+):(.+)$') { $h[$Matches[1]] = $Matches[2] } }; $h }

# ---- the project: a one-bit full adder, a 4-bit adder (bus pins), a module with an inout (not a block), and two schematics
$proj = Join-Path $Work 'blocks'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Set-Content -LiteralPath "$proj\fa.v" -Encoding ascii -Value "module fa (`n    input  wire a, b, cin,`n    output wire s, cout`n);`n    assign s = a ^ b ^ cin;`n    assign cout = (a & b) | (cin & (a ^ b));`nendmodule"
Set-Content -LiteralPath "$proj\add4.v" -Encoding ascii -Value "module add4 #(parameter W = 4) (`n    input  wire [W-1:0] a, b,`n    input  wire cin,`n    output wire [W-1:0] s,`n    output wire cout`n);`n    assign {cout, s} = a + b + cin;`nendmodule"
Set-Content -LiteralPath "$proj\pad.v" -Encoding ascii -Value "module pad (inout wire x);`nendmodule"
# two_fa: ports only; the blocks and the carry wire are placed in the window. fa is 9 x 6 grid units: a (0,1) b (0,3) cin (0,5) s (9,1) cout (9,3)
$ports = '{"id": "P1", "name": "a", "dir": "input", "width": 1, "x": -3, "y": 1, "rot": 0},
    {"id": "P2", "name": "b", "dir": "input", "width": 1, "x": -3, "y": 3, "rot": 0},
    {"id": "P3", "name": "cin", "dir": "input", "width": 1, "x": -3, "y": 5, "rot": 0},
    {"id": "P4", "name": "s1", "dir": "output", "width": 1, "x": 9, "y": 1, "rot": 0},
    {"id": "P5", "name": "s2", "dir": "output", "width": 1, "x": 25, "y": 1, "rot": 0},
    {"id": "P6", "name": "co", "dir": "output", "width": 1, "x": 25, "y": 3, "rot": 0}'
Set-Content -LiteralPath "$proj\two_fa.simsch" -Encoding ascii -Value "{`n  `"format`": 1,`n  `"kind`": `"similera-schematic`",`n  `"module`": `"two_fa`",`n  `"grid`": 10,`n  `"parts`": [],`n  `"ports`": [`n    $ports`n  ],`n  `"wires`": [],`n  `"labels`": [{`"net`": `"b`", `"x`": 16, `"y`": 3}, {`"net`": `"cin`", `"x`": 16, `"y`": 5}],`n  `"notes`": []`n}"
Set-Content -LiteralPath "$proj\parts_view.simsch" -Encoding ascii -Value "{`n  `"format`": 1,`n  `"kind`": `"similera-schematic`",`n  `"module`": `"parts_view`",`n  `"grid`": 10,`n  `"parts`": [],`n  `"ports`": [],`n  `"wires`": [],`n  `"labels`": [],`n  `"notes`": []`n}"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=blocks`ntop=two_fa`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-blocks)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'two_fa.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    $m = (Key 'ctrl+b') + '/' + (Key 'ctrl+alt+b') + '/' + (Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800

    # ---- the library lists the project's modules; the inout one is shown but cannot be picked
    $before = [bool](Find-El '^Module fa$')
    # (since the hierarchy step the other schematic, parts_view, is listed too: it has no ports yet, so it is dim and cannot be picked)
    $okm = Click-Name '^Modules \(4\)$'
    $fa = Find-El '^Module fa$'; $a4 = [bool](Find-El '^Module add4$'); $pd = [bool](Find-El '^Module pad$'); $pv = [bool](Find-El '^Module parts_view$'); $wr = Win-Rect
    $okp = Click-Name '^Module pad$'; $tp = Sch 'tool'
    [void](Click-Name '^Module parts_view$'); $tv = Sch 'tool'
    Row 'the Modules (4) button shows the modules of the project as blocks, inside the window; pad (inout port) and parts_view (a schematic with no ports) cannot be picked' 'no module entries on the Symbols page; Module fa, add4, pad, parts_view after the click, fa above the window bottom; tool stays Select after the pad and parts_view clicks' ("before=$before click=$okm fa=$([bool]$fa) at y=$($fa.Y) (window bottom $($wr.B)) add4=$a4 pad=$pd parts_view=$pv; tool after pad=$tp, after parts_view=$tv") (-not $before -and $okm -and $fa -and ($fa.Y + $fa.H) -lt $wr.B -and $a4 -and $pd -and $pv -and $tp -eq 'Select' -and $tv -eq 'Select')

    # ---- place two fa blocks with real clicks
    $ok1 = Click-Name '^Module fa$'; $tool = Sch 'tool'
    Click-G 0 0; Click-G 16 0
    [void](Key 'esc')
    Row 'a click on Module fa, then two clicks on the sheet place two blocks' 'tool=Module block (the dump shows the first word); pp=U1:0:0:0/U2:16:0:0' ("click=$ok1 tool=$tool pp=" + (Sch 'pp') + " npins=" + (Sch 'npins')) ($ok1 -and $tool -like 'Module*' -and (Sch 'pp') -eq 'U1:0:0:0/U2:16:0:0' -and (Sch 'npins') -eq '10')

    # ---- the carry wire from U1.cout (9,3) over (13,3) and (13,1) to U2.a (16,1): W, two clicks, Space (vertical first), the end click
    $mw = Key 'w'
    Click-G 9 3; Click-G 13 3; $ms = Key 'space'; Click-G 16 1
    [void](Key 'esc')
    Row 'the carry wire drawn with the wire tool joins U1.cout to U2.a; the drawing passes the rule check' 'wirepts=9:3/13:3/13:1/16:1; erc=0/0' ("wirepts=" + (Sch 'wirepts') + " erc=" + (Sch 'erc')) ((Sch 'wirepts') -eq '9:3/13:3/13:1/16:1' -and (Sch 'erc') -eq '0/0') "real/$mw/$ms"
    $shot1 = Shot 'blocks-two-fa'

    # ---- Save writes the instances with named connections
    $mk = Key 'ctrl+s'
    $okv = Wait-For { Test-Path "$proj\two_fa.v" } 8
    $v = if ($okv) { Get-Content -LiteralPath "$proj\two_fa.v" -Raw } else { '' }
    $want1 = 'fa U1 (.a(a), .b(b), .cin(cin), .s(s1), .cout(n1));'; $want2 = 'fa U2 (.a(n1), .b(b), .cin(cin), .s(s2), .cout(co));'
    Row 'Ctrl+S writes two_fa.v with the two fa instances' "$want1 / $want2" (($v -split "`n" | Where-Object { $_ -match '^\s+fa U' } | ForEach-Object { $_.Trim() }) -join ' / ') ($v.Contains($want1) -and $v.Contains($want2)) "real/$mk"

    # ---- Simulate (real click), the eight input combinations (hook), Simulate again; the values at each step
    $b0 = Vcd-Stamp
    $okS = Click-Name '^Simulate$'
    $r1 = After-Run $b0
    Hook-Line 'wave-pattern:a,100,00001111'; Hook-Line 'wave-pattern:b,100,00110011'; Hook-Line 'wave-pattern:cin,100,01010101'
    Show-Sch 'two_fa.simsch'
    $b1 = Vcd-Stamp
    $okS2 = Click-Name '^Simulate$'
    $r2 = After-Run $b1
    Show-Sch 'two_fa.simsch'
    $bad = @(); $seen = @()
    for ($k = 0; $k -lt 8; $k++) {
        # (not $a: PowerShell names ignore case, and $A is the audit library's state)
        $ia = ($k -shr 2) -band 1; $ib = ($k -shr 1) -band 1; $ic = $k -band 1
        $c1 = [int](($ia + $ib + $ic) -ge 2); $s1 = ($ia + $ib + $ic) % 2; $s2 = ($c1 + $ib + $ic) % 2; $co = [int](($c1 + $ib + $ic) -ge 2)
        $h = Vals-Map (Cursor (50 + 100 * $k))
        $got = "$($h['a'])$($h['b'])$($h['cin'])>$($h['s1'])$($h['n1'])$($h['s2'])$($h['co'])"; $exp = "$ia$ib$ic>$s1$c1$s2$co"
        $seen += "$exp=$got"; if ($got -ne $exp) { $bad += "t$(50 + 100 * $k): want $exp got $got" }
    }
    Row 'Simulate runs the drawing with its two blocks; every input combination gives the full-adder values on the drawing' 'abc>s1 n1 s2 co as computed for all 8 combinations' ("click=$okS/$okS2 run=$r1/$r2; " + ($seen -join ' ') + $(if ($bad) { ' BAD: ' + ($bad -join '; ') } else { '' })) ($r1 -and $r2 -and $bad.Count -eq 0) 'real/hook'
    $shot2 = Shot 'blocks-two-fa-values'

    # ---- Rotate (icon button, real) turns a block; Undo (real) brings it back
    Click-G 4.5 2
    $okr = Click-Name '^Rotate$'
    $rot = Sch 'pp'
    $mu = Key 'ctrl+z'
    Row 'with U1 selected the Rotate button turns it a quarter; Ctrl+Z undoes it' 'pp starts U1:0:0:1, then U1:0:0:0' ("sel=" + (Sch 'sel') + " after Rotate pp=$rot; after undo pp=" + (Sch 'pp')) ($okr -and $rot -like 'U1:0:0:1/*' -and (Sch 'pp') -like 'U1:0:0:0/*') "real/$mu"

    # ---- a second sheet: the 4-bit adder (bus pins), a T flip-flop, a tristate buffer and both ports, for the drawing check
    Show-Sch 'parts_view.simsch'
    $picks = @()
    $picks += Pick 'add4' '^Module add4$'; Click-G 0 0
    $picks += Pick 'flip' '^T flip-flop'; Click-G 20 0
    $picks += Pick 'tristate' '^Tristate buffer'; Click-G 20 10
    $picks += Pick 'port' '^Input port$'; Click-G 0 12
    $picks += Pick 'port' '^Output port$'; Click-G 6 12
    [void](Key 'esc')
    $pp = Sch 'pp'
    Row 'add4, T flip-flop and tristate buffer placed from the library with real clicks, and two ports' 'parts=3 ports=2' ("picks=" + ($picks -join ',') + " parts=" + (Sch 'parts') + " ports=" + (Sch 'ports') + " pp=$pp erc=" + (Sch 'erc')) ((Sch 'parts') -eq '3' -and (Sch 'ports') -eq '2')
    [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 600
    $shot3 = Shot 'blocks-parts-view'
    Row 'captures of the drawings' 'three PNGs' "$shot1 $shot2 $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-18 polish: module blocks, T flip-flop, tristate buffer (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
