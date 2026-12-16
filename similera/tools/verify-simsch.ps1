# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18/GS-19 S6: real-input audit of the schematic editor in the shell (report 56 section 9). Real mouse (SetCursorPos + mouse_event) and real keys
# (SendInput, only while the app is the foreground window; a key that had to go through the inject hook is reported as such, never as real).
# Covers: File > New Schematic by its menu name, placing from the library, R while placing, Esc, ports, the wire tool (W, clicks ending on pins),
# Delete, Ctrl+Z / Ctrl+Y, dragging a part (wire ends follow), Ctrl+C / Ctrl+V through the system clipboard, the Label tool (L), Ctrl+S writing the
# Verilog, the Simulate button, the Overwrite/Keep window's buttons, a click on a rule-check message, the sheet's accessible name.
# Needs an unlocked desktop and an untouched mouse for about two minutes. The clipboard text is saved first and restored at the end.
# Usage: .\verify-simsch.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Fixtures <core\tests\fixtures\simsch> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Fixtures, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
$script:VK['delete'] = 0x2E; $script:VK['escape'] = 0x1B; $script:VK['esc'] = 0x1B
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null

function Wait-For([scriptblock]$Cond, [int]$Sec = 8) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
# a row whose input went through the hook is 'OK (hook)', not 'OK': only real input counts for this audit
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode = 'real') {
  $allReal = @($Mode.Split('/') | Where-Object { $_ -ne 'real' }).Count -eq 0
  $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'uia') { 'OK (observed)' } elseif ($allReal) { 'OK' } else { 'OK (hook)' }
  Add-Row 'simsch-real' $Item $Expected "$Observed [input: $Mode]" $st
}
function Sch([string]$Name) { $s = State-Field 'simsch'; if ($s -and $s -match "(?:^|;)$([regex]::Escape($Name))=([^;]*)") { $Matches[1] } else { $null } }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
# screen pixel of grid point (gx, gy) of the schematic sheet the user works in
function G([double]$gx, [double]$gy) {
  $o = (Sch 'org').Split(','); $px = [double](Sch 'px'); $r = Client-Origin; $k = Ppp
  [pscustomobject]@{ X = [int]($r.X + ([double]$o[0] + $gx * $px) * $k); Y = [int]($r.Y + ([double]$o[1] + $gy * $px) * $k) }
}
function Click-G([double]$gx, [double]$gy) { $q = G $gx $gy; Click-At $q.X $q.Y; Start-Sleep -Milliseconds 250 }
function Hover-G([double]$gx, [double]$gy) { $q = G $gx $gy; Bring-Front; Move-Mouse $q.X $q.Y; Start-Sleep -Milliseconds 150; Move-Mouse ($q.X + 1) ($q.Y + 1); Start-Sleep -Milliseconds 250 }
function Drag-G([double]$x1, [double]$y1, [double]$x2, [double]$y2) {
  $a = G $x1 $y1; $b = G $x2 $y2; Bring-Front; Move-Mouse $a.X $a.Y; Start-Sleep -Milliseconds 200; Move-Mouse ($a.X + 1) ($a.Y + 1); Start-Sleep -Milliseconds 150
  [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
  for ($k = 1; $k -le 12; $k++) { Move-Mouse ($a.X + ($b.X - $a.X) * $k / 12) ($a.Y + ($b.Y - $a.Y) * $k / 12); Start-Sleep -Milliseconds 50 }
  [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 500
}
function Key([string]$Combo) { $m = Send-Key $Combo; Start-Sleep -Milliseconds 300; $m }
function Click-Name([string]$Pattern) { $e = Find-El $Pattern; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 400; $true } else { $false } }
function Docs { $s = Get-State; if ($s -match 'docs=\[([^\]]*)\]') { $Matches[1] } else { '' } }

$clipSaved = $null; try { $clipSaved = Get-Clipboard -Raw -ErrorAction Stop } catch {}

$proj = Join-Path $Work 'real'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'half_adder_bad.simsch') -Destination "$proj\bad.simsch"
Set-Content -LiteralPath "$proj\top.v" -Encoding ascii -Value "module top (input wire a, output wire y);`n    assign y = ~a;`nendmodule"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=real`ntop=top`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-real)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    # ---- File > New Schematic by its menu name
    if (-not (Find-El '^File$')) { [void](Click-Name '^Menu$') }   # the File menu sits behind the Main menu button (as in gui-audit.ps1)
    $ok = (Click-Name '^File$') -and (Click-Name '^New Schematic$')
    $ok = $ok -and (Wait-For { (State-Field 'simsch') -and (State-Field 'simsch') -ne '-' } 6)
    Row 'File > New Schematic opens schematic_1.simsch' 'the file, its tab, the editor' ("menu=$ok docs=[" + (Docs) + "] simsch_org=" + (Sch 'org')) ($ok -and (Test-Path -LiteralPath "$proj\schematic_1.simsch"))
    # room to draw: maximize, hide the left, right and bottom panes with their shortcuts (the default pane is too small for the library list)
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    $m = (Key 'ctrl+b') + '/' + (Key 'ctrl+alt+b') + '/' + (Key 'ctrl+j')
    Start-Sleep -Milliseconds 800
    $el = Find-El '^Schematic sheet$'
    Row 'the sheet has an accessible name (after Maximize, Ctrl+B, Ctrl+Alt+B, Ctrl+J)' 'UI Automation finds "Schematic sheet"' $(if ($el) { "found $($el.Type) $($el.W)x$($el.H) px; keys $m" } else { 'not found' }) ([bool]$el) 'uia'

    # ---- place from the library: Inverter U1 at (10,10); R while placing turns U2
    $ok = Click-Name '^Inverter$'
    Click-G 10 10
    Row 'library click then a sheet click places an inverter on the grid point' 'pp=U1:10:10:0' ("lib=$ok pp=" + (Sch 'pp') + " tool=" + (Sch 'tool')) ((Sch 'pp') -eq 'U1:10:10:0')
    Hover-G 10 22
    $m = Key 'r'
    Click-G 10 22
    Row 'R while placing turns the next symbol' 'U2 at (10,22) turned once' ("pp=" + (Sch 'pp')) ((Sch 'pp') -match 'U2:10:22:1') $m
    $m = Key 'esc'
    Row 'Esc ends placing' 'tool=Select' ("tool=" + (Sch 'tool')) ((Sch 'tool') -eq 'Select') $m

    # ---- ports: input port at (2,11) (pin at 5,11), output port at (20,11)
    [void](Click-Name '^Input port$'); Click-G 2 11; [void](Key 'esc')
    [void](Click-Name '^Output port$'); Click-G 20 11; $m = Key 'esc'
    Row 'input and output ports placed from the library' 'ports=2' ("ports=" + (Sch 'ports')) ((Sch 'ports') -eq '2') $m

    # ---- delete U2 by click and the Delete key
    $u2 = G 10.5 23.5
    Click-G 9 24
    $m = Key 'delete'
    Row 'click a symbol and press Delete' 'U2 gone, parts=1' ("pp=" + (Sch 'pp')) ((Sch 'pp') -eq 'U1:10:10:0') $m

    # ---- wire tool: W, then port pin (5,11) -> U1.a (10,11); U1.y (14,11) -> output port (20,11)
    $m = Key 'w'
    Click-G 5 11; Click-G 10 11
    Click-G 14 11; Click-G 20 11
    $wp = Sch 'wirepts'
    Row 'W, then clicks from pin to pin draw two wires that end on the pins' 'wirepts=5:11/10:11|14:11/20:11' ("tool=" + (Sch 'tool') + " wirepts=$wp erc=" + (Sch 'erc')) ($wp -eq '5:11/10:11|14:11/20:11') $m
    Row 'the drawing is clean after wiring' 'erc=0/0' ("erc=" + (Sch 'erc')) ((Sch 'erc') -eq '0/0') 'real'
    [void](Key 'esc')

    # ---- undo and redo with real keys
    $m1 = Key 'ctrl+z'; $w1 = Sch 'wires'
    $m2 = Key 'ctrl+y'; $w2 = Sch 'wires'
    Row 'Ctrl+Z then Ctrl+Y' 'wires 1 then 2' ("after_undo=$w1 after_redo=$w2") ($w1 -eq '1' -and $w2 -eq '2') "$m1/$m2"

    # ---- drag U1 down by 3 grid units: the wire ends on its pins follow
    Drag-G 12 11 12 14
    $pp = Sch 'pp'; $wp = Sch 'wirepts'
    Row 'dragging U1 moves it by grid units and its wire ends follow' 'U1 at (10,13); wires end at 10:14 and 14:14' ("pp=$pp wirepts=$wp") ($pp -eq 'U1:10:13:0' -and $wp -match '10:14' -and $wp -match '14:14') 'real'
    $m = Key 'ctrl+z'
    Row 'Ctrl+Z puts the drag back' 'U1 at (10,10), wires as before' ("pp=" + (Sch 'pp') + " wirepts=" + (Sch 'wirepts')) ((Sch 'pp') -eq 'U1:10:10:0' -and (Sch 'wirepts') -eq '5:11/10:11|14:11/20:11') $m

    # ---- copy and paste through the system clipboard
    Click-G 12 11
    try { Set-Clipboard -Value 'audit-marker' } catch {}   # so a paste from the internal copy cannot pass for one from the system clipboard
    $mc = Key 'ctrl+c'
    $clip = ''
    [void](Wait-For { $script:clipNow = try { Get-Clipboard -Raw } catch { '' }; $script:clipNow -match 'similera-schematic' } 3)
    $clip = $script:clipNow
    Hover-G 30 20
    $mv = Key 'ctrl+v'
    Row 'Ctrl+C puts the selection on the system clipboard as .simsch text, Ctrl+V pastes it at the pointer' 'clipboard holds similera-schematic; U2 at (30,20)' ("clipboard_kind=" + ($clip -match 'similera-schematic') + " pp=" + (Sch 'pp')) (($clip -match 'similera-schematic') -and (Sch 'pp') -match 'U2:30:20:0') "$mc/$mv"
    [void](Key 'delete')

    # ---- Label tool: L, a click on the first wire
    $m = Key 'l'
    Click-G 7 11
    # the net already has the port's name in1, so a second name n1 is SCH-006: the rule check must report it
    Row 'L, then a click on a wire places label n1 on it (two names on one net are reported)' 'labels=1, one error (SCH-006)' ("tool=" + (Sch 'tool') + " labels=" + (Sch 'labels') + " erc=" + (Sch 'erc')) ((Sch 'labels') -eq '1' -and (Sch 'erc') -eq '1/1') $m
    [void](Key 'esc')
    [void](Key 'ctrl+z')

    # ---- polish round (2026-12-06): a drag down and back up leaves the wire straight, with no corner or stray node
    Drag-G 12 11 12 13
    Drag-G 12 13 12 11
    $wp = Sch 'wirepts'
    Row 'dragging U1 down and back up leaves both wires straight (no corner, no stray node)' 'wirepts=5:11/10:11|14:11/20:11' ("pp=" + (Sch 'pp') + " wirepts=$wp") ($wp -eq '5:11/10:11|14:11/20:11' -and (Sch 'pp') -eq 'U1:10:10:0')
    [void](Key 'ctrl+z'); [void](Key 'ctrl+z')
    # ---- polish round: the input-count button beside a gate, and the 4:1 multiplexer
    $n0 = [int](Sch 'npins')
    $ok = Click-Name '^AND gate with 3 inputs$'
    Click-G 30 4
    $n1 = [int](Sch 'npins')
    Row 'the 3 button beside AND gate, then a sheet click, places a 3-input AND' 'U2 at (30,4) with 4 pins' ("button=$ok pp=" + (Sch 'pp') + " pins_added=$($n1 - $n0)") ($ok -and (Sch 'pp') -match 'U2:30:4:0' -and ($n1 - $n0) -eq 4)
    [void](Key 'esc')
    $ok = Click-Name '^4:1 multiplexer$'
    Click-G 30 14
    $n2 = [int](Sch 'npins')
    Row 'the library places a 4:1 multiplexer' 'U3 at (30,14) with 7 pins' ("entry=$ok pp=" + (Sch 'pp') + " pins_added=$($n2 - $n1)") ($ok -and (Sch 'pp') -match 'U3:30:14:0' -and ($n2 - $n1) -eq 7)
    [void](Key 'esc')
    $shot0 = Shot 'real-library'
    [void](Key 'ctrl+z'); [void](Key 'ctrl+z')


    # ---- Ctrl+S writes the Verilog
    Hover-G 30 30
    $m = Key 'ctrl+s'
    $ok = Wait-For { Test-Path -LiteralPath "$proj\schematic_1.v" } 6
    $v = if ($ok) { Get-Content -LiteralPath "$proj\schematic_1.v" -Raw } else { '' }
    Row 'Ctrl+S saves the schematic and writes schematic_1.v' 'the file with "not U1"' ("exists=$ok not_U1=" + ($v -match 'not U1')) ($ok -and $v -match 'not U1') $m
    $shot1 = Shot 'real-schematic'

    # ---- the Simulate button
    $ok = Click-Name '^Simulate$'
    $sim = Wait-For { (State-Field 'vwf_dut') -eq 'schematic_1' } 8
    [void](Wait-For { (State-Field 'job') -eq 'false' } 40)
    $vcd = Get-ChildItem -LiteralPath $proj -Recurse -Filter 'vwf.vcd' -File -ErrorAction SilentlyContinue | Select-Object -First 1
    Row 'the Simulate button simulates the schematic' 'vwf_dut=schematic_1, a vwf.vcd' ("click=$ok vwf_dut=" + (State-Field 'vwf_dut') + " vcd=" + [bool]$vcd) ($ok -and $sim -and [bool]$vcd) 'real'
    $shot2 = Shot 'real-simulate'

    # ---- Overwrite/Keep window by its buttons
    $tab = Find-El '^schematic_1\.simsch' 'TabItem'; if (-not $tab) { $tab = Find-El '^schematic_1\.simsch' }
    [void](Click $tab); Start-Sleep -Milliseconds 400
    $clean = Get-Content -LiteralPath "$proj\schematic_1.v" -Raw
    Set-Content -LiteralPath "$proj\schematic_1.v" -NoNewline -Encoding ascii -Value ($clean -replace 'not U1', 'buf U1')
    Hover-G 30 30; [void](Key 'ctrl+s')
    $q = Wait-For { (State-Field 'sch_conflict') -eq 'schematic_1.v' } 5
    $k = Click-Name '^Keep$'
    $kept = (Wait-For { (State-Field 'sch_conflict') -eq '-' } 4) -and ((Get-Content -LiteralPath "$proj\schematic_1.v" -Raw) -match 'buf U1')
    Row 'the Keep button keeps the hand edit' 'question shown, then gone; buf U1 still there' ("asked=$q keep_click=$k kept=$kept") ($q -and $k -and $kept) 'real'
    Hover-G 30 30; [void](Key 'ctrl+s')
    [void](Wait-For { (State-Field 'sch_conflict') -eq 'schematic_1.v' } 5)
    $o = Click-Name '^Overwrite$'
    $back = Wait-For { ((Get-Content -LiteralPath "$proj\schematic_1.v" -Raw) -replace "`r`n", "`n") -eq ($clean -replace "`r`n", "`n") } 5
    Row 'the Overwrite button writes the schematic''s Verilog again' 'schematic_1.v equal to the generated text' ("overwrite_click=$o restored=$back") ($o -and $back) 'real'

    # ---- a click on a rule-check message selects the part
    [void](Key 'ctrl+j')   # the Output pane back
    Start-Sleep -Milliseconds 600
    $m = Key 'ctrl+shift+s'
    [void](Wait-For { (State-Field 'sch_msgs') -match 'SCH-003' } 5)
    # only errors in the list (a double-click on the Errors chip), so the SCH-003 row is on screen and not scrolled away
    $chip = Find-El '^Errors'; if ($chip) { [void](Click $chip -Double); Start-Sleep -Milliseconds 600 }
    $el = Find-El 'a net has no driver'
    if ($el) {
      [void](Click $el)
      $ok = Wait-For { (Sch 'sel') -eq '1' -and (Sch 'pp') -match 'U2' } 5
      Row 'a click on the SCH-003 message opens bad.simsch with the part selected' 'sel=1 in bad.simsch' ("msg=" + $el.Name + " sel=" + (Sch 'sel') + " pp=" + (Sch 'pp')) $ok 'real'
    } else {
      Add-Row 'simsch-real' 'a click on the SCH-003 message selects the part' 'the message row found by UI Automation' ("not found by name; sch_msgs=" + (State-Field 'sch_msgs') + " [input: $m]") 'not verified'
    }
    $shot3 = Shot 'real-message-click'
} finally {
    Stop-App
    if ($null -ne $clipSaved) { try { Set-Clipboard -Value $clipSaved } catch {} }
}
$rows = $script:A.Rows
$md = "# GS-18/GS-19 S6: real-input audit of the schematic editor in the shell`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -eq 'FAILED' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
