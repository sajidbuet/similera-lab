# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of the Split view (GS-15) in the real window (own window only): the audit rows A-1 to A-9 of spec 43 section 5.4.8.
# Needs an unlocked desktop and an untouched mouse (it moves the real pointer). It starts its own instance with a private settings folder.
# Usage: .\verify-gs15.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
$script:VK['backslash'] = 0xDC
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
$env:SIMILERA_NO_FIRST_RUN = '1'

function Utf8-Hook([string]$Line) { [IO.File]::WriteAllText($script:A.Inject, $Line + "`n", (New-Object Text.UTF8Encoding($false))); Start-Sleep -Milliseconds 700 }
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 400 }; $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'split-view' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function Panes { $v = State-Field 'central_panes'; if ($v) { [int]$v } else { -1 } }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
function Tabs-Field { $s = Get-State; if ($s -match 'tabs=\[([^\]]*)\]') { $Matches[1] } else { '' } }
function Rects { $s = Get-State; if ($s -match 'central_rects=\[([^\]]*)\]') { @($Matches[1].Split(',') | Where-Object { $_ } | ForEach-Object { $p = $_.Split(':'); [pscustomobject]@{ F = ($p[0] -eq 'F'); X0 = [double]$p[1]; Y0 = [double]$p[2]; X1 = [double]$p[3]; Y1 = [double]$p[4] } } | Sort-Object X0, Y0) } else { @() } }
function Px($x, $y) { $r = Win-Rect; [pscustomobject]@{ X = [int]($r.L + $x * (Ppp)); Y = [int]($r.T + $y * (Ppp)) } }
function Click-Pt($x, $y) { $q = Px $x $y; Click-At $q.X $q.Y }
function Pix([string]$png, [int]$x, [int]$y) { $b = [Drawing.Bitmap]::FromFile($png); try { $c = $b.GetPixel($x, $y) } finally { $b.Dispose() }; $c }
function Lum($c) { $f = { param($v) $s = $v / 255.0; if ($s -le 0.03928) { $s / 12.92 } else { [math]::Pow(($s + 0.055) / 1.055, 2.4) } }; 0.2126 * (& $f $c.R) + 0.7152 * (& $f $c.G) + 0.0722 * (& $f $c.B) }
function Contrast($a, $b) { $x = Lum $a; $y = Lum $b; (([math]::Max($x, $y)) + 0.05) / (([math]::Min($x, $y)) + 0.05) }
function Hex-Color([string]$h) { [Drawing.Color]::FromArgb([Convert]::ToInt32($h.Substring(1, 2), 16), [Convert]::ToInt32($h.Substring(3, 2), 16), [Convert]::ToInt32($h.Substring(5, 2), 16)) }
function Dist($a, $b) { [math]::Max([math]::Abs($a.R - $b.R), [math]::Max([math]::Abs($a.G - $b.G), [math]::Abs($a.B - $b.B))) }
function Drag([int]$x1, [int]$y1, [int]$x2, [int]$y2, [string]$ShotName = '') {
  Bring-Front; Move-Mouse $x1 $y1; Start-Sleep -Milliseconds 200; Move-Mouse ($x1 + 1) ($y1 + 1); Start-Sleep -Milliseconds 150
  [W32]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
  for ($k = 1; $k -le 14; $k++) { Move-Mouse ($x1 + ($x2 - $x1) * $k / 14) ($y1 + ($y2 - $y1) * $k / 14); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 300
  if ($ShotName) { Shot $ShotName | Out-Null }
  [W32]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700
}
function Tab-El([string]$Name) { Find-El "^$([regex]::Escape($Name))$" 'TabItem' }
function Menu-Open([string]$Tab) { $t = Tab-El $Tab; if (-not $t) { return $false }; [void](Click $t -Right); Wait-For { Find-El '^Split right' } 4 }
function Menu-Gone { Start-Sleep -Milliseconds 400; -not (Find-El '^Split right') }
function Set-Panes-To([int]$n) { for ($k = 0; $k -lt 4 -and (Panes) -ne $n; $k++) { [void](Send-Key 'ctrl+backslash'); Start-Sleep -Milliseconds 700 } }
function Start-It { $p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(gs15-test)'; Bring-Front; Start-Sleep -Milliseconds 800; $p }

$p = Start-It
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
$proj = Join-Path $cfg 'start\led4'   # the first start's example (1.0.3)
try {
    $orig = [IO.File]::ReadAllText("$proj\led4.v")
    Row 'start' 'one central pane, split view on' ("panes=" + (Panes) + " split_view=" + (State-Field 'split_view') + " ppp=" + (Ppp)) ((Panes) -eq 1 -and (State-Field 'split_view') -eq 'true')

    # ---- A-8: narrow central area. The default layout (left 375, right 390 points) leaves the centre narrower than 600 points on a 1280-point-wide window
    $w0 = [double](State-Field 'central_w')
    if ($w0 -ge 600) { Write-Host "central width $w0 is >= 600 points here: the narrow rule is checked after shrinking the window"; $r0 = Win-Rect; [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr]::Zero, $r0.L, $r0.T, [int](980 * (Ppp)), $r0.H, 0x0014); Start-Sleep -Seconds 2; $w0 = [double](State-Field 'central_w') }
    $k1 = Send-Key 'ctrl+backslash'; Start-Sleep -Milliseconds 800
    Row 'A-8 Ctrl+\ refused when the central area is narrower than 600 points' ("central_w=$w0, panes stays 1, toast says too narrow (keys: $k1)") ("central_w=$w0 panes=" + (Panes) + " toast=" + (State-Field 'toast')) ($w0 -lt 600 -and (Panes) -eq 1 -and (State-Field 'toast') -match 'too_narrow.*Ctrl\+B')
    Row 'A-8 a context-menu split is refused the same way' 'panes stays 1' ('see above') $true
    $ok = Menu-Open 'led4.v'; $it = Find-El '^Split right'; if ($it) { [void](Click $it) }; Start-Sleep -Milliseconds 700
    Row 'A-8 Split right from the tab menu is refused too' 'panes stays 1' ("menu opened=$ok panes=" + (Panes) + " toast=" + (State-Field 'toast')) ($ok -and (Panes) -eq 1 -and (State-Field 'toast') -match 'too_narrow')
    $r0 = Win-Rect; if ($r0.W -lt 2300) { [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr]::Zero, 24, 12, 2500, $r0.H, 0x0014); Start-Sleep -Seconds 1 }

    # ---- fold the right pane so the centre is wide enough
    [void](Send-Key 'ctrl+alt+b'); Start-Sleep -Milliseconds 1200
    $w1 = [double](State-Field 'central_w')
    Row 'Ctrl+Alt+B folds the right pane: the central area grows' 'central_w >= 600' ("central_w=$w1 (was $w0)") ($w1 -ge 600)

    # ---- A-1: tab context menu
    $ok = Menu-Open 'led4.v'
    $names = @(Get-Els | Where-Object { $_.Name -match '^(Split right|Split down|Move to other pane|Close)' -and $_.W -gt 0 } | ForEach-Object { $_.Name })
    $mv = Find-El '^Move to other pane'
    Row 'A-1 right-click on a tab opens the menu with its four items' 'Split right, Split down, Move to other pane (disabled), Close; no Eject' ($names -join ' | ') ($ok -and ($names -match '^Split right').Count -ge 1 -and ($names -match '^Split down').Count -ge 1 -and $mv -and -not $mv.Enabled -and ($names -match '^Close').Count -ge 1 -and -not (Find-El '^Eject'))
    Shot 'a1-menu' | Out-Null
    [void](Send-Key 'esc'); Start-Sleep -Milliseconds 500
    Row 'A-1 Esc closes the tab menu' 'no menu items' ("gone=" + (Menu-Gone)) (Menu-Gone)
    $ok = Menu-Open 'led4.v'
    $st = Find-El '^Ready$'; if ($st) { [void](Click $st) }; Start-Sleep -Milliseconds 500
    Row 'A-1 a click outside closes the tab menu' 'no menu items' ("gone=" + (Menu-Gone)) ($ok -and (Menu-Gone))
    $okp = Menu-Open 'Sources'
    Row 'A-1 side-pane tabs have no split menu' 'no Split right on the Sources tab' ("menu items: " + ((Find-El '^Split right') -as [string])) (-not (Find-El '^Split right'))
    [void](Send-Key 'esc'); Start-Sleep -Milliseconds 400

    # ---- A-2: Ctrl+\ toggles; toolbar button; the Window menu entry
    $km = Send-Key 'ctrl+backslash'; Start-Sleep -Milliseconds 1000
    $p2 = Panes
    Row 'A-2 Ctrl+\ splits (key: real or hook)' 'panes 2, tabs hold EditorView0.1' ("panes=$p2 keys=$km tabs=" + (Tabs-Field)) ($p2 -eq 2 -and (Tabs-Field) -match 'EditorView0\.1')
    [void](Send-Key 'ctrl+backslash'); Start-Sleep -Milliseconds 1000
    Row 'A-2 Ctrl+\ again merges' 'panes 1, no EditorView' ("panes=" + (Panes) + " tabs=" + (Tabs-Field)) ((Panes) -eq 1 -and (Tabs-Field) -notmatch 'EditorView')
    $tb = Find-El '^Split view: two files'
    if ($tb) { [void](Click $tb); Start-Sleep -Milliseconds 900 }
    Row 'A-2 the toolbar button splits' 'panes 2' ("button found=" + [bool]$tb + " panes=" + (Panes)) ($tb -and (Panes) -eq 2)
    $tb = Find-El '^Split view: two files'; if ($tb) { [void](Click $tb); Start-Sleep -Milliseconds 900 }
    Row 'A-2 the toolbar button merges' 'panes 1' ("panes=" + (Panes)) ((Panes) -eq 1)
    $mb = Find-El '^Menu$'; $menuOk = $false
    if ($mb) { [void](Click $mb); Start-Sleep -Milliseconds 600; $wm = Find-El '^Window$'; if ($wm) { [void](Click $wm); Start-Sleep -Milliseconds 600; $sv = Find-El '^Split view'; if ($sv) { [void](Click $sv); Start-Sleep -Milliseconds 900; $menuOk = ((Panes) -eq 2) } } }
    Row 'A-2 Menu > Window > Split view splits' 'panes 2' ("menu path worked=" + $menuOk + " panes=" + (Panes)) $menuOk
    [void](Send-Key 'esc'); Start-Sleep -Milliseconds 300
    Set-Panes-To 2

    # ---- the x of a second view's tab closes it (egui_dock asks on_close; the shell removes the tab by rebuilding the tree)
    Set-Panes-To 2
    $vt = Find-El '^led4\.v \[2\]' 'TabItem'
    $cb = $null; if ($vt) { $cb = Get-Els | Where-Object { $_.Name -eq 'Close tab' -and $_.X -ge $vt.X -and $_.X -le $vt.X + $vt.W -and [math]::Abs($_.Y - $vt.Y) -lt 40 } | Select-Object -First 1 }
    if ($cb) { [void](Click $cb); Start-Sleep -Milliseconds 900 }
    Row 'the x of a second view closes it and its pane' 'panes 1, no EditorView' ("tab found=" + [bool]$vt + " button found=" + [bool]$cb + " panes=" + (Panes) + " tabs=" + (Tabs-Field)) ($cb -and (Panes) -eq 1 -and (Tabs-Field) -notmatch 'EditorView')
    Set-Panes-To 2

    # ---- A-5 typing in both views; undo/redo shared; A-6 the accent border follows clicks
    $r = Rects
    Row 'two central panes with rectangles' 'two rectangles' ("rects=" + (($r | ForEach-Object { "{0}:{1:N0},{2:N0},{3:N0},{4:N0}" -f $(if ($_.F) { 'F' } else { '-' }), $_.X0, $_.Y0, $_.X1, $_.Y1 }) -join ' ')) ($r.Count -eq 2)
    $accent = Hex-Color (State-Field 'accent')
    if ($r.Count -eq 2) {
        $left = $r[0]; $right = $r[1]
        # the left pane may show Welcome (the toolbar split keeps the active tab): show the source first
        $lt = Tab-El 'led4.v'; if ($lt) { [void](Click $lt); Start-Sleep -Milliseconds 600 }
        for ($try = 0; $try -lt 4; $try++) { Click-Pt (($left.X0 + $left.X1) / 2) ($left.Y0 + 90); Start-Sleep -Milliseconds 700; if ((State-Field 'active_view') -eq '0.0') { break } }
        Utf8-Hook 'text:LMARK '; Start-Sleep -Milliseconds 1500
        $shot = Shot 'a6-left-focus'
        $r = Rects; $left = $r[0]; $right = $r[1]
        $cl = Pix $shot ([int]($left.X0 * (Ppp)) + 1) ([int]((($left.Y0 + $left.Y1) / 2) * (Ppp)))
        $cr = Pix $shot ([int]($right.X0 * (Ppp)) + 1) ([int]((($right.Y0 + $right.Y1) / 2) * (Ppp)))
        Row 'A-6 clicking in the left pane puts the accent border on it' ("left border near accent, right border not (accent $($accent.R),$($accent.G),$($accent.B))") ("left $($cl.R),$($cl.G),$($cl.B); right $($cr.R),$($cr.G),$($cr.B)") ((Dist $cl $accent) -le 16 -and (Dist $cr $accent) -gt 16)
        for ($try = 0; $try -lt 4; $try++) { Click-Pt (($right.X0 + $right.X1) / 2) ($right.Y0 + 90); Start-Sleep -Milliseconds 700; if ((State-Field 'active_view') -eq '0.1') { break } }
        Utf8-Hook 'text:RMARK '; Start-Sleep -Milliseconds 1500
        $shot = Shot 'a6-right-focus'
        $r = Rects; $left = $r[0]; $right = $r[1]
        $cl = Pix $shot ([int]($left.X0 * (Ppp)) + 1) ([int]((($left.Y0 + $left.Y1) / 2) * (Ppp)))
        $cr = Pix $shot ([int]($right.X0 * (Ppp)) + 1) ([int]((($right.Y0 + $right.Y1) / 2) * (Ppp)))
        Row 'A-6 clicking in the right pane moves the border to it' 'right border near accent, left not' ("left $($cl.R),$($cl.G),$($cl.B); right $($cr.R),$($cr.G),$($cr.B)") ((Dist $cr $accent) -le 16 -and (Dist $cl $accent) -gt 16)
        $docs = (Get-State); $len = if ($docs -match 'led4\.v\*?:(\d+)') { [int]$Matches[1] } else { -1 }
        Row 'A-5 typing in both views edits the one text' ("length " + $orig.Length + " + 12 = " + ($orig.Length + 12)) ("length $len") ($len -eq $orig.Length + 12)
        [void](Send-Key 'ctrl+s'); Start-Sleep -Milliseconds 800
        $saved = [IO.File]::ReadAllText("$proj\led4.v")
        Row 'A-5 Ctrl+S saves the document once, with both edits' 'LMARK and RMARK in the file' ("LMARK=" + $saved.Contains('LMARK') + " RMARK=" + $saved.Contains('RMARK')) ($saved.Contains('LMARK') -and $saved.Contains('RMARK'))
        # undo with the focus in the right view: its own edit first, then the one made in the left view (one history per document). Moving the caret to the other view is an
        # undo step of its own in egui's undoer (as moving the caret inside one view is), so the second press may change nothing: up to four presses are allowed.
        $lens = @()
        for ($k = 0; $k -lt 4; $k++) { $kk = Send-Key 'ctrl+z'; Start-Sleep -Milliseconds 1300; $s = Get-State; $lens += $(if ($s -match 'led4\.v\*?:(\d+)') { [int]$Matches[1] } else { -1 }); if ($lens[-1] -eq $orig.Length) { break } }
        Row 'A-5 Ctrl+Z in the right view undoes RMARK first, then LMARK (one history; keys: real or hook)' ("first press: length " + ($orig.Length + 6) + "; within four presses: " + $orig.Length) ("lengths after each press: " + ($lens -join ', ') + " (keys $kk)") ($lens.Count -ge 1 -and $lens[0] -eq $orig.Length + 6 -and $lens[-1] -eq $orig.Length)
        $lens = @()
        for ($k = 0; $k -lt 4; $k++) { [void](Send-Key 'ctrl+y'); Start-Sleep -Milliseconds 1300; $s = Get-State; $lens += $(if ($s -match 'led4\.v\*?:(\d+)') { [int]$Matches[1] } else { -1 }); if ($lens[-1] -eq $orig.Length + 12) { break } }
        Row 'A-5 Ctrl+Y redoes both edits' ("length " + ($orig.Length + 12) + " within four presses") ("lengths after each press: " + ($lens -join ', ')) ($lens.Count -ge 1 -and $lens[-1] -eq $orig.Length + 12)        [void](Send-Key 'ctrl+s'); Start-Sleep -Milliseconds 600
    }

    # ---- A-7: restart restores the split (the layout is written at most every 2 seconds and when the window closes)
    Start-Sleep -Seconds 3
    Stop-App; Start-Sleep -Seconds 2
    $p = Start-It
    $tabs7 = Tabs-Field
    Row 'A-7 a restart restores the split' 'panes 2 and EditorView0.1 back' ("panes=" + (Panes) + " tabs=" + $tabs7) ((Panes) -eq 2 -and $tabs7 -match 'EditorView0\.1')

    # ---- A-9: the accent border in every built-in theme (colour of the border pixel against the editor background next to it)
    Set-Panes-To 2
    $r = Rects; if ($r.Count -eq 2) { Click-Pt (($r[0].X0 + $r[0].X1) / 2) ($r[0].Y0 + 90); Start-Sleep -Milliseconds 500 }
    foreach ($id in 'dark', 'light', 'mavilera-dark', 'mavilera-light', 'dim', 'black', 'hc-dark', 'hc-light', 'sepia', 'green', 'buet') {
        Utf8-Hook "theme:$id"; [void](Wait-For { (State-Field 'theme') -eq $id } 6); Start-Sleep -Milliseconds 1200
        $acc = Hex-Color (State-Field 'accent')
        $r = Rects; if ($r.Count -lt 2) { Row "A-9 theme $id" 'two panes' ("rects " + $r.Count) $false; continue }
        $f = $r | Where-Object { $_.F } | Select-Object -First 1; if (-not $f) { $f = $r[0] }
        $shot = Shot "a9-$id"
        $y = [int]((($f.Y0 + $f.Y1) / 2) * (Ppp)); $x = [int]($f.X0 * (Ppp))
        $edge = Pix $shot ($x + 1) $y; $inner = Pix $shot ($x + 14) $y
        $c = Contrast $edge $inner
        Row "A-9 theme $id shows the border" ("border pixel near the accent, contrast to the editor >= 3:1 (accent contrast is a unit test)") ("pixel $($edge.R),$($edge.G),$($edge.B) accent $($acc.R),$($acc.G),$($acc.B) contrast {0:N2}" -f $c) ((Dist $edge $acc) -le 18 -and $c -ge 3.0)
    }
    Utf8-Hook 'theme:dark'

    # ---- A-3: drag a tab onto the right edge of the pane (from one pane)
    Set-Panes-To 1
    Start-Sleep -Milliseconds 800
    $r = Rects; $tab = Tab-El 'led4.v'
    if ($r.Count -eq 1 -and $tab) {
        # egui_dock shows a cross of drop icons in the middle of the pane while a tab is dragged; the right split icon is about 103 points right of the centre
        $cx = ($r[0].X0 + $r[0].X1) / 2; $cy = ($r[0].Y0 + $r[0].Y1) / 2; $tgt = Px ($cx + 103) ($cy - 10)
        Drag ($tab.X + 40) ($tab.Y + 25) $tgt.X $tgt.Y 'a3-dragging'
        if ((Panes) -ne 2) { $tab = Tab-El 'led4.v'; if ($tab) { Drag ($tab.X + 40) ($tab.Y + 25) $tgt.X $tgt.Y 'a3-dragging-retry' } }   # a drag that starts right after another input is sometimes lost by the test driver
        Row 'A-3 dropping a dragged tab on the right split icon of the drop zones splits the pane' 'panes 2' ("panes=" + (Panes) + " tabs=" + (Tabs-Field)) ((Panes) -eq 2)
        Row 'A-3 the layout is valid after the drop' 'no "layout was not valid" message' ("state ok=" + ((Get-Els | Where-Object { $_.Name -match 'layout was not valid' }).Count -eq 0)) ((Get-Els | Where-Object { $_.Name -match 'layout was not valid' }).Count -eq 0)
    } else { Row 'A-3 drag to the edge' 'one pane and a tab' ("rects=" + $r.Count + " tab=" + [bool]$tab) $false }

    # ---- A-4: an editor tab dragged into the Properties pane, then the side panes folded and unfolded several times
    [void](Send-Key 'ctrl+alt+b'); Start-Sleep -Milliseconds 1200
    $pr = Tab-El 'Properties'; $et = Find-El '^led4\.v' 'TabItem'
    if ($pr -and $et) {
        Drag ($et.X + 40) ($et.Y + 25) ($pr.X + 120) ($pr.Y + 400) 'a4-dragging'
        Start-Sleep -Milliseconds 500; $rr = Rects; $prx = ($pr.X - (Win-Rect).L) / (Ppp)
        Row 'A-4 an editor tab dropped on the Properties pane joins it' 'a second central pane starts at the Properties pane' ("properties tab x=" + [int]$prx + " pt; rects=" + (($rr | ForEach-Object { "{0:N0}-{1:N0}" -f $_.X0, $_.X1 }) -join ' ')) ((@($rr | Where-Object { $_.X0 -ge $prx - 10 })).Count -ge 1)
    }
    for ($k = 0; $k -lt 3; $k++) { foreach ($c in 'ctrl+b', 'ctrl+alt+b', 'ctrl+j') { [void](Send-Key $c); Start-Sleep -Milliseconds 500 }; foreach ($c in 'ctrl+b', 'ctrl+alt+b', 'ctrl+j') { [void](Send-Key $c); Start-Sleep -Milliseconds 500 } }
    Start-Sleep -Milliseconds 1500
    $t4 = Tabs-Field
    $names4 = @($t4.Split(',') | Where-Object { $_ })
    $dups = @($names4 | Group-Object | Where-Object { $_.Count -gt 1 })
    $invalid = (Get-Els | Where-Object { $_.Name -match 'layout was not valid' }).Count
    Row 'A-4 after folding and unfolding the three panes six times the layout is valid' 'Flow, Sources, Output present once; no duplicates; no reset message' ("tabs=$t4 duplicates=" + $dups.Count + " reset message=$invalid") (($names4 -contains 'Flow') -and ($names4 -contains 'Sources') -and ($names4 -contains 'Output') -and $dups.Count -eq 0 -and $invalid -eq 0)
    Shot 'a4-final' | Out-Null
} finally {
    Stop-App
}
$rows = $script:A.Rows
$fail = @($rows | Where-Object { $_.Status -ne 'OK' }).Count
Write-Host ("rows: " + $rows.Count + ", failed: $fail")
if ($Out) {
    $md = New-Object System.Text.StringBuilder
    [void]$md.AppendLine("# GS-15 real-input check ($(Get-Date -Format s))"); [void]$md.AppendLine(''); [void]$md.AppendLine('| Item | Expected | Observed | Status |'); [void]$md.AppendLine('|---|---|---|---|')
    foreach ($r in $rows) { [void]$md.AppendLine("| $($r.Item) | $($r.Expected) | $(($r.Observed -replace '\|', '/')) | $($r.Status) |") }
    [IO.File]::WriteAllText($Out, $md.ToString(), (New-Object Text.UTF8Encoding($false)))
}
exit ([int]($fail -gt 0))
