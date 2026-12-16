# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of the Schematic tab (GS-6p wired into the shell) in the real window (own window only).
# Needs an unlocked desktop and an untouched mouse (it moves the real pointer). It starts its own instance with a private settings folder and a MINI-CPU project
# made by `similera-cli new`. Usage: .\verify-schematic.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
$script:VK['backslash'] = 0xDC; $script:VK['slash'] = 0xBF; $script:VK['back'] = 0x08
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null
$env:SIMILERA_NO_FIRST_RUN = '1'
$cli = Join-Path (Split-Path -Parent $Exe) 'similera-cli.exe'

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 300 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'schematic' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
function Schem-Field([string]$Name) { $s = State-Field 'schem'; if ($s -and $s -match "(?:^|;)$([regex]::Escape($Name))=([^;]*)") { $Matches[1] } else { $null } }
function Boxes { $b = Schem-Field 'boxes'; if ($null -ne $b -and $b -match '^\d+$') { [int]$b } else { -1 } }
function Tabs-Field { $s = Get-State; if ($s -match 'tabs=\[([^\]]*)\]') { $Matches[1] } else { '' } }
function Focus-Rect { $s = Get-State; if ($s -match 'central_rects=\[([^\]]*)\]') { foreach ($q in $Matches[1].Split(',')) { $p = $q.Split(':'); if ($p.Count -ge 5 -and $p[0] -eq 'F') { return [pscustomobject]@{ L = [double]$p[1]; T = [double]$p[2]; R = [double]$p[3]; B = [double]$p[4] } } }; $p = $Matches[1].Split(',')[0].Split(':'); if ($p.Count -ge 5) { return [pscustomobject]@{ L = [double]$p[1]; T = [double]$p[2]; R = [double]$p[3]; B = [double]$p[4] } } }; $null }
function Px($x, $y) { $r = Win-Rect; [pscustomobject]@{ X = [int]($r.L + $x * (Ppp)); Y = [int]($r.T + $y * (Ppp)) } }
function Wheel-At([int]$x, [int]$y, [int]$notches) { Bring-Front; Move-Mouse $x $y; Start-Sleep -Milliseconds 200; Move-Mouse ($x + 1) ($y + 1); Start-Sleep -Milliseconds 150; for ($k = 0; $k -lt [math]::Abs($notches); $k++) { [W32]::mouse_event(0x0800, 0, 0, $(if ($notches -gt 0) { 120 } else { -120 }), [UIntPtr]::Zero); Start-Sleep -Milliseconds 150 }; Start-Sleep -Milliseconds 500 }
function Drag([int]$x1, [int]$y1, [int]$x2, [int]$y2) {
  Bring-Front; Move-Mouse $x1 $y1; Start-Sleep -Milliseconds 200; Move-Mouse ($x1 + 1) ($y1 + 1); Start-Sleep -Milliseconds 150
  [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
  for ($k = 1; $k -le 10; $k++) { Move-Mouse ($x1 + ($x2 - $x1) * $k / 10) ($y1 + ($y2 - $y1) * $k / 10); Start-Sleep -Milliseconds 50 }
  [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 500
}
function Dbl-At([int]$x, [int]$y) { Bring-Front; Move-Mouse $x $y; Start-Sleep -Milliseconds 200; Move-Mouse ($x + 1) ($y + 1); Start-Sleep -Milliseconds 150; [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 900 }
# a grid of points over a rectangle (points -> pixels), inner 80 percent
function Grid-Pts($r, [int]$nx, [int]$ny) { $w = $r.R - $r.L; $h = $r.B - $r.T; foreach ($j in 0..($ny - 1)) { foreach ($i in 0..($nx - 1)) { Px ($r.L + $w * (0.1 + 0.8 * $i / [math]::Max(1, $nx - 1))) ($r.T + $h * (0.15 + 0.7 * $j / [math]::Max(1, $ny - 1))) } } }
function Active-Doc { $v = State-Field 'active_doc'; if ($v) { [int]$v } else { -1 } }
function Cur { $s = Get-State; if ($s -match 'cur=\((\d+), (\d+)\)') { "$($Matches[1]):$($Matches[2])" } else { '' } }
function Colours([string]$png) { if (-not $png -or -not (Test-Path -LiteralPath $png)) { return -1 }; $b = [Drawing.Bitmap]::FromFile($png); try { $h = @{}; for ($y = 0; $y -lt $b.Height; $y += 9) { for ($x = 0; $x -lt $b.Width; $x += 9) { $h[$b.GetPixel($x, $y).ToArgb()] = 1 } } } finally { $b.Dispose() }; $h.Count }
function Start-It([string]$Demo = '') { $p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(schematic-test)' -Demo $Demo; Bring-Front; Start-Sleep -Milliseconds 800; $p }

# the project: MINI-CPU, made by the command line (also checks `new --example mini-cpu`)
$pdir = Join-Path $Work 'p'
& $cli new mini --dir $pdir --example mini-cpu --board nexys_a7_100 2>&1 | Out-Null
$proj = Join-Path $pdir 'mini'
Row 'MINI-CPU project made by similera-cli new' 'similera.proj exists' ("exists=" + (Test-Path -LiteralPath "$proj\similera.proj")) (Test-Path -LiteralPath "$proj\similera.proj")
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-It
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $t0 = Tabs-Field
    Row 'start: no schematic tab yet' 'tabs lack Schematic, boxes=0' ("tabs=[$t0] schem=" + (State-Field 'schem')) ($t0 -notmatch 'Schematic')
    # the entry in the Flow Navigator (real click); the Flow menu has the same item
    $it = Find-El '^Show Schematic'
    $via = 'Flow Navigator click'
    if ($it) { [void](Click $it); if (-not (Wait-For { (Tabs-Field) -match 'Schematic' } 3)) { $it = Find-El '^Show Schematic'; if ($it) { [void](Click $it) } } } else { $via = 'not found by name: started with the demo hook instead'; Stop-App; $p = Start-It 'schematic' }
    Row 'the Show Schematic item is reachable by its name' 'found by UI Automation' $via ($via -eq 'Flow Navigator click')
    $t1 = [Diagnostics.Stopwatch]::StartNew()
    $ok = Wait-For { (Tabs-Field) -match 'Schematic' } 8
    Row 'Show Schematic opens the Schematic tab' 'tabs contain Schematic' ("tabs=[" + (Tabs-Field) + "]") $ok
    $ok2 = Wait-For { (Boxes) -gt 0 } 60
    Row 'the Yosys step finishes and the graph appears' 'boxes > 0 (MINI-CPU: 11 at module level)' ("boxes=" + (Boxes) + " after " + [math]::Round($t1.Elapsed.TotalSeconds, 1) + " s") $ok2
    $shot = Shot 'schematic-opened'
    $cols = Colours $shot
    Row 'the capture shows the diagram (not blank)' 'more than 12 distinct colours sampled' ("colours=$cols (a blank capture has 1)") ($cols -gt 12)
    $fr = Focus-Rect
    if ($fr) {
        # find the boxes by hovering: the debug state shows hover=(Some(n), ..) while the pointer is over box n
        function Over-Box { $h = Schem-Field 'hover'; [bool]($h -and $h -match '^\(Some') }
        function Box-Points($r) { $out = @(); foreach ($q in @(Grid-Pts $r 21 13)) { Move-Mouse $q.X $q.Y; Start-Sleep -Milliseconds 120; Move-Mouse ($q.X + 1) ($q.Y + 1); Start-Sleep -Milliseconds 200; if (Over-Box) { $out += $q } }; $out }
        $bp = @(Box-Points $fr)
        Row 'hovering finds boxes (hover state)' 'at least one point over a box' ("points over a box: " + $bp.Count) ($bp.Count -gt 0)
        $sel = $null; $selpt = $null
        foreach ($q in $bp) { Click-At $q.X $q.Y; Start-Sleep -Milliseconds 250; $s = Schem-Field 'sel'; if ($s -and $s -ne 'None') { $sel = $s; $selpt = $q; break } }
        Row 'click on a box selects it (details strip)' 'sel becomes Some(..)' ("sel=$sel") ($null -ne $sel)
        Shot 'schematic-selected' | Out-Null
        # zoom with the wheel (plain wheel zooms around the pointer in this view)
        $c = Px (($fr.L + $fr.R) / 2) (($fr.T + $fr.B) / 2)
        $z0 = [double](Schem-Field 'zoom'); Wheel-At $c.X $c.Y 5; $z1 = [double](Schem-Field 'zoom')
        Row 'wheel zoom' 'zoom changes' ("zoom $z0 -> $z1") ($z1 -ne $z0)
        # double-click the selected box: a file box expands (the box count grows) or an instance opens
        $b0 = Boxes; $changed = $false; $again = @(Box-Points $fr); if ($again.Count -gt 0) { $selpt = $again[0] }
        if ($selpt) { Dbl-At $selpt.X $selpt.Y; $changed = ((Boxes) -ne $b0) }
        Row 'double-click on a box expands it or opens an instance' 'the box count changes' ("boxes $b0 -> " + (Boxes)) $changed
        Shot 'schematic-expanded' | Out-Null
        # after the expansion: double-click boxes (found by hovering) until the editor shows a source line
        $c1 = Cur; $d1 = Active-Doc; $jumped = $false; $tries = 0
        foreach ($q in @(Box-Points $fr)) { $tries++; Dbl-At $q.X $q.Y; if ((Cur) -ne $c1 -or (Active-Doc) -ne $d1) { $jumped = $true; break }; if ($tries -ge 25) { break } }
        Row 'double-click on a line box jumps to the source line in the editor' 'the editor cursor or the active document changes' ("doc $d1 -> " + (Active-Doc) + ", cursor $c1 -> " + (Cur) + " after $tries double-click(s)") $jumped
    } else { Row 'central pane rectangle' 'found' 'central_rects missing' $false }
    # split view: the schematic beside a source (fold the right pane for width first)
    [void](Send-Key 'ctrl+alt+b'); Start-Sleep -Milliseconds 1000
    $tab = Find-El '^Schematic' 'TabItem'; $sr = $null
    if ($tab) { [void](Click $tab -Right); Start-Sleep -Milliseconds 700; $sr = Find-El '^Split right'; if ($sr) { [void](Click $sr); Start-Sleep -Milliseconds 1200 } }
    $diag = "tab found=" + [bool]$tab + ", menu item found=" + [bool]$sr + ", central_w=" + (State-Field 'central_w') + ", toast=" + (State-Field 'toast')
    $panes = State-Field 'central_panes'
    Row 'Split right on the Schematic tab shows it beside a source' 'two central panes, Schematic still open' ("central_panes=$panes ($diag) tabs=[" + (Tabs-Field) + "]") ($panes -eq '2' -and (Tabs-Field) -match 'Schematic')
    Shot 'schematic-split' | Out-Null
    # the layout is saved: restart and look for the tab (the graph is empty until it is generated again)
    Start-Sleep -Milliseconds 2500
    Stop-App; Start-Sleep -Seconds 2
    $p = Start-It
    $t2 = Tabs-Field
    Row 'restart: the Schematic tab comes back from layout2.json' 'tabs contain Schematic, boxes=0 until generated' ("tabs=[$t2] boxes=" + (Boxes)) ($t2 -match 'Schematic' -and (Boxes) -le 0)
    # ---- GS-6v, the full viewer: a second session whose settings file asks for the clusters level (the Settings key schem_detail) and a simulation for the cross-probing
    Stop-App; Start-Sleep -Seconds 2; Remove-Item -LiteralPath "$cfg\layout2.json" -ErrorAction SilentlyContinue   # the saved split would leave the editor as the focused pane
    Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nschem_detail=clusters" -Encoding ascii
    $p = Start-It
    function Pt([string]$f) { $v = Schem-Field $f; if ($v -and $v -match '^\(?(-?\d+),(-?\d+)\)?$') { [pscustomobject]@{ X = [int]$Matches[1]; Y = [int]$Matches[2] } } else { $null } }
    function Over-Box2 { $h = Schem-Field 'hover'; [bool]($h -and $h -match '^\(Some') }
    function Box-Pts2($r) { $out = @(); foreach ($q in @(Grid-Pts $r 21 13)) { Move-Mouse $q.X $q.Y; Start-Sleep -Milliseconds 120; Move-Mouse ($q.X + 1) ($q.Y + 1); Start-Sleep -Milliseconds 140; if (Over-Box2) { $out += $q; if ($out.Count -ge 3) { break } } }; $out }
    function Empty-Pts($r) { $m = Schem-Field 'mm'; $mr = $null; if ($m -match '^(-?\d+):(-?\d+):(-?\d+):(-?\d+)$') { $a = Px ([int]$Matches[1] - 6) ([int]$Matches[2] - 6); $b = Px ([int]$Matches[3] + 6) ([int]$Matches[4] + 6); $mr = @($a.X, $a.Y, $b.X, $b.Y) }; $y0 = (Px 0 ($r.T + 0.3 * ($r.B - $r.T))).Y; $pts = @(Grid-Pts $r 11 7 | Where-Object { $_.Y -ge $y0 -and -not ($mr -and $_.X -ge $mr[0] -and $_.X -le $mr[2] -and $_.Y -ge $mr[1] -and $_.Y -le $mr[3]) }); [array]::Reverse($pts); foreach ($q in $pts) { Move-Mouse $q.X $q.Y; Start-Sleep -Milliseconds 100; Move-Mouse ($q.X + 1) ($q.Y + 1); Start-Sleep -Milliseconds 140; $h = Schem-Field 'hover'; if ($h -match '^\(None,') { return $q } }; $null }
    $it = Find-El '^Show Schematic'; if ($it) { [void](Click $it) }
    $okb = Wait-For { (Boxes) -gt 0 } 60
    Row 'GS-6v: the Settings key schem_detail=clusters starts the schematic at the clusters level' 'detail=Some(Clusters)' ("detail=" + (Schem-Field 'detail') + " boxes=" + (Boxes)) ($okb -and (Schem-Field 'detail') -eq 'Some(Clusters)')
    $fr = Focus-Rect
    if ($fr) {
        $bg = Empty-Pts $fr
        if ($bg) { Click-At $bg.X $bg.Y }
        # keyboard: the canvas has the keyboard (Tab, arrows, +/-, ? and / reach it)
        $s0 = Schem-Field 'sel'; $via = Send-Key 'tab'; Start-Sleep -Milliseconds 300; $s1 = Schem-Field 'sel'
        Row 'GS-6v keyboard: Tab selects the first box' 'sel None -> Some(..)' ("sel $s0 -> $s1 (keys: $via)") ($s0 -eq 'None' -and $s1 -match '^Some')
        [void](Send-Key 'tab'); Start-Sleep -Milliseconds 300; $s2 = Schem-Field 'sel'; [void](Send-Key 'shift+tab'); Start-Sleep -Milliseconds 300; $s3 = Schem-Field 'sel'
        # NOTE 2026-12-04: on the real window this row was not confirmed (Shift+Tab went forward) and the rows after the help row did not run (null window handle in Win-Rect); see gs6v/GS6V-FINAL.md. Headless tests cover them.
        Row 'GS-6v keyboard: Tab moves on, Shift+Tab comes back' 'sel changes with Tab and returns with Shift+Tab' ("$s1 -> $s2 -> $s3") ($s2 -ne $s1 -and $s3 -eq $s1)
        $pn0 = Pt 'pan'; [void](Send-Key 'right'); Start-Sleep -Milliseconds 300; $pn1 = Pt 'pan'
        Row 'GS-6v keyboard: the right arrow pans' 'pan x gets smaller' ("pan " + $pn0.X + " -> " + $pn1.X) ($pn0 -and $pn1 -and $pn1.X -lt $pn0.X)
        $z0 = [double](Schem-Field 'zoom'); [void](Send-Key 'plus'); Start-Sleep -Milliseconds 300; $z1 = [double](Schem-Field 'zoom')
        Row 'GS-6v keyboard: + zooms in' 'zoom grows' ("zoom $z0 -> $z1") ($z1 -gt $z0)
        $v = Send-Key 'shift+slash'; Start-Sleep -Milliseconds 300; $h1 = Schem-Field 'help'; [void](Send-Key 'esc'); Start-Sleep -Milliseconds 300; $h2 = Schem-Field 'help'
        Row 'GS-6v keyboard: ? opens the keys window and Esc closes it' 'help true then false' ("help $h1 then $h2 (keys: $v)") ($h1 -eq 'true' -and $h2 -eq 'false')
        # minimap: a click at its left end and at its right end moves the view
        $mm = Schem-Field 'mm'
        if ($mm -and $mm -match '^(-?\d+):(-?\d+):(-?\d+):(-?\d+)$') {
            $x0 = [int]$Matches[1]; $y0 = [int]$Matches[2]; $x1 = [int]$Matches[3]; $y1 = [int]$Matches[4]
            $a = Px ($x0 + 10) (($y0 + $y1) / 2); $b = Px ($x1 - 10) (($y0 + $y1) / 2)
            Click-At $a.X $a.Y; Start-Sleep -Milliseconds 300; $pa = Pt 'pan'; Click-At $b.X $b.Y; Start-Sleep -Milliseconds 300; $pb = Pt 'pan'
            Row 'GS-6v minimap: a click at its left end and one at its right end move the view' 'the pan differs (left end shows the left of the graph)' ("pan at the left end " + $pa.X + ", at the right end " + $pb.X + " (minimap $mm)") ($pa -and $pb -and $pa.X -gt $pb.X)
        } else { Row 'GS-6v minimap: click moves the view' 'minimap rectangle in the state' "mm=$mm" $false }
        # the net name chips of long wires
        $nchips = Schem-Field 'chips'; $chip = Schem-Field 'chip'
        if ($chip -and $chip -match '^(\d+):(\d+)$') {
            $c = Px ([int]$Matches[1]) ([int]$Matches[2]); $s4 = Schem-Field 'sel'; Click-At $c.X $c.Y; Start-Sleep -Milliseconds 400; $pin = Schem-Field 'pin'; $s5 = Schem-Field 'sel'
            Row 'GS-6v net name chip: a click goes to the other end of the wire and pins the net' 'pin set (not -) and sel changes' ("chips=$nchips pin=$pin sel $s4 -> $s5") ($pin -and $pin -ne '-' -and $s5 -match '^Some')
        } else { Row 'GS-6v net name chip: a click goes to the other end of the wire' 'a chip is drawn at this level' ("chips=$nchips chip=$chip (no long wire in the drawn module at this level: not verified)") $false }
        Shot 'schematic-gs6v' | Out-Null
        # a box that is dragged keeps its place: drag, restart, generate again
        $bp = @(Box-Pts2 $fr)
        if ($bp.Count -gt 0) {
            Drag $bp[0].X $bp[0].Y ($bp[0].X + 60) ($bp[0].Y + 40); $m0 = Schem-Field 'moved'
            Row 'GS-6v drag: dragging a box moves it and notes the place' 'moved=1' ("moved=$m0") ($m0 -eq '1')
            $files = @(Get-ChildItem -LiteralPath "$proj\.similera" -Filter 'schem-*.json' -ErrorAction SilentlyContinue)
            Row 'GS-6v drag: the place is saved in the project folder' '.similera\schem-<module>-clusters.json exists' ("files=" + (($files | ForEach-Object { $_.Name }) -join ',')) ($files.Count -ge 1)
            Stop-App; Start-Sleep -Seconds 2; $p = Start-It
            $it = Find-El '^Show Schematic'; if ($it) { [void](Click $it) }
            [void](Wait-For { (Boxes) -gt 0 } 60); Start-Sleep -Milliseconds 500
            Row 'GS-6v drag: after a restart the place is applied to the new graph' 'moved=1' ("moved=" + (Schem-Field 'moved')) ((Schem-Field 'moved') -eq '1')
            $rl = Find-El '^Reset layout'
            if ($rl) { [void](Click $rl); Start-Sleep -Milliseconds 800 }
            $files2 = @(Get-ChildItem -LiteralPath "$proj\.similera" -Filter 'schem-*.json' -ErrorAction SilentlyContinue)
            Row 'GS-6v Reset layout: the boxes go back and the file is removed' 'moved=0 and no file' ("moved=" + (Schem-Field 'moved') + " files=" + $files2.Count + " (button found: " + [bool]$rl + ")") ((Schem-Field 'moved') -eq '0' -and $files2.Count -eq 0)
        } else { Row 'GS-6v drag: a box can be found by hovering' 'a point over a box' 'none found' $false }
        # cross-probing: a simulation gives the waveform a VCD with the inner scopes; then both directions (the acts of the buttons, through the test hook)
        $fr = Focus-Rect
        $sim = Find-El '^Run Simulation'; if ($sim) { [void](Click $sim) } else { [void](Send-Key 'f5') }
        [void](Wait-For { (State-Field 'running') -eq 'none' -or -not (State-Field 'running') } 3)
        Start-Sleep -Seconds 6
        $found = $false; $names = @()
        foreach ($n in @('out_reg', 'pc', 'acc', 'halted', 'state', 'zero_flag')) {
            Hook-Line "schem-select:$n"; Start-Sleep -Milliseconds 500
            $sl = Schem-Field 'sel'; if ($sl -match '^Some') { $found = $true; $names += $n; break }
        }
        Row 'GS-6v cross-probe: a signal name of the waveform selects its net in the schematic' 'sel becomes Some(..) for one of the MINI-CPU signal names' ("selected via schem-select: " + ($names -join ',') + "; pin=" + (Schem-Field 'pin') + "; toast=" + (State-Field 'toast')) $found
        Hook-Line 'schem-probe-sel'; Start-Sleep -Milliseconds 800
        $toast = (Get-State); $tm = if ($toast -match 'toast=(.*?)(?= theme=)') { $Matches[1] } else { '' }
        Row 'GS-6v cross-probe: the selected box goes to the waveform' 'a toast that starts with Waveform: (signals selected or added)' ("toast=$tm") ($tm -match '^Waveform:')
    } else { Row 'GS-6v central pane rectangle' 'found' 'central_rects missing' $false }
} finally { Stop-App }
$rows = $script:A.Rows
$bad = @($rows | Where-Object { $_.Status -ne 'OK' }).Count
Write-Host ("rows=" + @($rows).Count + " failed=$bad")
$md = @("# Schematic tab, real-input verification ($(Get-Date -Format 'yyyy-MM-dd HH:mm'))", '', '| Item | Expected | Observed | Status |', '|---|---|---|---|') + ($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" })
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 } else { $md | ForEach-Object { Write-Host $_ } }
exit $(if ($bad -gt 0) { 1 } else { 0 })
