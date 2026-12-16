# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18 bus check in the real window: the Bus tool, a tap of one line (D[1]) and two branches of four lines (D[0:3] typed low bit first, and D[7:4])
# taken off an 8-bit input bus, label names typed in the properties strip, Save, and a simulation whose values are read off the drawing. Real mouse
# and keys for the tools, the drawing, the typing, Save and Simulate; the bus input row, the cursor and switching tabs go through the SIMILERA_INJECT hook.
# Usage: .\verify-simsch-bus.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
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
  Add-Row 'simsch-bus' $Item $Expected "$Observed [input: $Mode]" $st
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
function Vals-Map([string]$V) { $h = @{}; foreach ($kv in ($V -split ',')) { if ($kv -match '^(.+):([^:]+)$') { $h[$Matches[1]] = $Matches[2] } }; $h }
# real typing of a net name: letters, digits, [ ] and : (with Shift) by their keys
function Type-Text([string]$Text) {
  Bring-Front
  foreach ($ch in $Text.ToCharArray()) {
    $shift = $false
    $vk = switch -CaseSensitive ($ch) { '[' { 0xDB } ']' { 0xDD } ':' { $shift = $true; 0xBA } default { if ($ch -cmatch '[A-Z]') { $shift = $true }; [int][char]([string]$ch).ToUpper() } }
    if ($shift) { Send-VK 0x10 $true }
    Send-VK $vk $true; Send-VK $vk $false
    if ($shift) { Send-VK 0x10 $false }
    Start-Sleep -Milliseconds 60
  }
  Start-Sleep -Milliseconds 300
}
# the selected label's name: click its field in the properties strip, replace the text, Enter
function Rename-Label([string]$Name) {
  $f = Find-El '^Net label$' 'Edit'
  if (-not $f) { return 'no field' }
  [void](Click $f); [void](Key 'ctrl+a'); Type-Text $Name; [void](Key 'enter'); Start-Sleep -Milliseconds 300
  'real'
}

$proj = Join-Path $Work 'bus'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Set-Content -LiteralPath "$proj\add4.v" -Encoding ascii -Value "module add4 #(parameter W = 4) (`n    input  wire [W-1:0] a, b,`n    input  wire cin,`n    output wire [W-1:0] s,`n    output wire cout`n);`n    assign {cout, s} = a + b + cin;`nendmodule"
# rips: an 8-bit input D, an inverter U1 (a at (6,4)), an add4 block U2 (a (8,10), b (8,12), cin (8,14), s (20,10)), outputs y and S[3:0]; no lines yet
$pins = '[{"name": "a", "dir": "input", "width": 4}, {"name": "b", "dir": "input", "width": 4}, {"name": "cin", "dir": "input", "width": 1}, {"name": "s", "dir": "output", "width": 4}, {"name": "cout", "dir": "output", "width": 1}]'
Set-Content -LiteralPath "$proj\rips.simsch" -Encoding ascii -Value @"
{
  "format": 1,
  "kind": "similera-schematic",
  "module": "rips",
  "grid": 10,
  "parts": [
    {"id": "U1", "prim": "not", "x": 6, "y": 3, "rot": 0, "flip": false},
    {"id": "U2", "prim": "inst", "module": "add4", "pins": $pins, "x": 8, "y": 9, "rot": 0, "flip": false}
  ],
  "ports": [
    {"id": "P1", "name": "D", "dir": "input", "width": 8, "x": -3, "y": 0, "rot": 0},
    {"id": "P2", "name": "y", "dir": "output", "width": 1, "x": 10, "y": 4, "rot": 0},
    {"id": "P3", "name": "S", "dir": "output", "width": 4, "x": 20, "y": 10, "rot": 0}
  ],
  "wires": [],
  "labels": [],
  "notes": []
}
"@
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=bus`ntop=rips`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-bus)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'rips.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    $m = (Key 'ctrl+b') + '/' + (Key 'ctrl+alt+b') + '/' + (Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800

    # ---- the Bus button, then a bus line from the port D down
    $okb = Click-Name '^Bus$'
    $tool = Sch 'tool'
    Click-G 0 0; Click-G 0 16; Click-G 0 16; $me = 'real'
    Row 'the Bus button, a click on the port pin, a click below and a second click there draw a bus line from the 8-bit port D' 'tool=Bus; buses=1 wires=1' ("click=$okb tool=$tool buses=" + (Sch 'buses') + " wires=" + (Sch 'wires') + " wirepts=" + (Sch 'wirepts')) ($okb -and $tool -eq 'Bus' -and (Sch 'buses') -eq '1' -and (Sch 'wires') -eq '1') "real/$me"

    # ---- a wire from the bus to the inverter: a tap, labelled D[0] by itself; renamed D[1] by typing
    $mw = Key 'w'
    Click-G 0 4; Click-G 6 4
    $auto = Sch 'lnames'; $sel = Sch 'sel'
    $mr = Rename-Label 'D[1]'
    Row 'W, a wire from the bus to U1 gets the tap label D[0], selected; typing D[1] in Net label renames it' 'lnames D[0], sel=1, then D[1]' ("auto=$auto sel=$sel; after typing lnames=" + (Sch 'lnames')) ($auto -eq 'D[0]' -and $sel -eq '1' -and (Sch 'lnames') -eq 'D[1]') "real/$mw/$mr"

    # ---- the carry in: a second tap, renamed D[1] too (the same line)
    [void](Click-Name '^Wire$')
    Click-G 0 14; Click-G 8 14
    $auto2 = (Sch 'lnames')
    $mr2 = Rename-Label 'D[1]'
    # ---- two bus branches to the adder: auto names, then D[0:3] (low bit first) and D[7:4]
    $mb = if (Click-Name '^Bus$') { 'real' } else { 'none' }
    Click-G 0 10; Click-G 8 10
    $auto3 = (Sch 'lnames')
    $mr3 = Rename-Label 'D[0:3]'
    [void](Click-Name '^Bus$')
    Click-G 0 12; Click-G 8 12
    $auto4 = (Sch 'lnames')
    $mr4 = Rename-Label 'D[7:4]'
    [void](Key 'esc')
    Row 'two more taps and branches: the next free lines are offered, then typed names; the drawing passes the rule check' 'auto D[0] for the second tap, D[3:2] and D[5:4] for the branches (D[0..1] taken); final D[1]/D[1]/D[0:3]/D[7:4]; erc=0/0' ("auto: $auto2 | $auto3 | $auto4; final lnames=" + (Sch 'lnames') + " buses=" + (Sch 'buses') + " erc=" + (Sch 'erc')) ($auto2 -eq 'D[1]/D[0]' -and $auto3 -eq 'D[1]/D[1]/D[3:2]' -and $auto4 -eq 'D[1]/D[1]/D[0:3]/D[5:4]' -and (Sch 'lnames') -eq 'D[1]/D[1]/D[0:3]/D[7:4]' -and (Sch 'erc') -eq '0/0') "real/$mr2/$mb/$mr3/$mr4"
    $shot1 = Shot 'bus-drawn'

    # ---- Save writes the tap and the branches as D[1], D[3:0] (high bit first) and D[7:4]
    $mk = Key 'ctrl+s'
    [void](Wait-For { Test-Path "$proj\rips.v" } 8)
    $v = if (Test-Path "$proj\rips.v") { Get-Content -LiteralPath "$proj\rips.v" -Raw } else { '' }
    $w1 = 'not U1 (y, D[1]);'; $w2 = 'add4 U2 (.a(D[3:0]), .b(D[7:4]), .cin(D[1]), .s(S));'
    Row 'Ctrl+S writes rips.v with the tap and the two branches' "$w1 / $w2" (($v -split "`n" | Where-Object { $_ -match '^\s+(not|add4) U' } | ForEach-Object { $_.Trim() }) -join ' / ') ($v.Contains($w1) -and $v.Contains($w2)) "real/$mk"

    # ---- Simulate (real), D = 00, 12, 37, F1 (hook), Simulate again; the values on the drawing at each step
    $b0 = Vcd-Stamp
    $okS = Click-Name '^Simulate$'
    $r1 = After-Run $b0
    Hook-Line 'wave-bus:D,100,00/12/37/F1'
    Show-Sch 'rips.simsch'
    $b1 = Vcd-Stamp
    $okS2 = Click-Name '^Simulate$'
    $r2 = After-Run $b1
    Show-Sch 'rips.simsch'
    $want = @(@('h0', '0', 'h0', 'h0', '1', 'h0'), @('h12', '1', 'h2', 'h1', '0', 'h4'), @('h37', '1', 'h7', 'h3', '0', 'hB'), @('hF1', '0', 'h1', 'hF', '1', 'h0'))
    $seen = @(); $bad = @()
    for ($k = 0; $k -lt 4; $k++) {
        $h = Vals-Map (Cursor (50 + 100 * $k))
        $got = @($h['D'], $h['D[1]'], $h['D[3:0]'], $h['D[7:4]'], $h['y'], $h['S']) -join ','
        $exp = $want[$k] -join ','
        $seen += "t$(50 + 100 * $k) $got"; if ($got -ne $exp) { $bad += "t$(50 + 100 * $k): want $exp" }
    }
    Row 'Simulate runs the bus drawing; the drawing shows D, the tap D[1], the branches D[3:0] and D[7:4], y and S at each step' 'D,D[1],D[3:0],D[7:4],y,S = h0,0,h0,h0,1,h0 / h12,1,h2,h1,0,h4 / h37,1,h7,h3,0,hB / hF1,0,h1,hF,1,h0' ("click=$okS/$okS2 run=$r1/$r2; " + ($seen -join '; ') + $(if ($bad) { ' BAD: ' + ($bad -join '; ') } else { '' })) ($r1 -and $r2 -and $bad.Count -eq 0) 'real/hook'
    $shot2 = Shot 'bus-values'

    # ---- a wire moved onto the bus is not joined to it: Ctrl+Z history intact, rule check unchanged
    Click-G 24 2
    $u = Sch 'undo'
    $mz = Key 'ctrl+z'
    Row 'Ctrl+Z after the drawing undoes the last label rename (the history holds every step)' 'undo count one less; lnames back to the auto name D[5:4] for the last branch' ("undo $u -> " + (Sch 'undo') + " lnames=" + (Sch 'lnames')) ([int](Sch 'undo') -eq [int]$u - 1 -and (Sch 'lnames') -eq 'D[1]/D[1]/D[0:3]/D[5:4]') "real/$mz"
    Row 'captures of the drawing' 'two PNGs' "$shot1 $shot2" ([bool]$shot1 -and [bool]$shot2) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-18 buses: taps and branches (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
