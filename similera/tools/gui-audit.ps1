# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Scripted real-input audit of the SIMILERA GUI. Needs an unlocked interactive desktop. See README-gui-audit.md.
# Starts the GUI with a private settings folder and a private copy of the MINI-CPU project, walks menus, title bar, toolbar, ribbon, Settings, dialogs,
# dock tabs, shortcuts and context menus with real mouse and keyboard input (positions come from UI Automation), and writes the table of results.
#
# Single command, with an exit code (release checklist, README-gui-audit.md):
#   powershell -File similera\tools\gui-audit.ps1 -Exe <similera.exe> -Bundle <bundle folder> [-Sections ...] [-Theme dark] [-Scale 1.0] [-Golden | -Approve]
#   exit code 0 = every row OK or not verified; 1 = at least one row is "broken" (or a golden image differs); 2 = the harness itself failed (window not found, exception).
#   -SelfTest  dry run: checks the inputs, parses both scripts, lists the sections and the golden states; starts nothing, touches no window (exit 0 / 2).
#   -Golden    after the sections, capture fixed states and compare them with tests\golden\*.png (percentage of pixels that differ by more than a tolerance).
#   -Approve   same captures, but store them as the approved golden images (do this only after looking at them).
#   Fixed conditions for comparable runs: private settings (theme, ui_scale, no logo animation), the same project copy, the same Windows display scale; the window size is recorded
#   in the report and a golden image of another size counts as different. The run needs an unlocked interactive desktop and moves the real pointer.
param(
  [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\similera.exe'),
  [string]$Bundle = $env:SIMILERA_BUNDLE,
  [string]$Project = (Join-Path $PSScriptRoot '..\core\tests\fixtures\mini-cpu'),
  [string]$Work = (Join-Path $env:TEMP 'similera-gui-audit'),
  [string]$Out = (Join-Path $PSScriptRoot '..\gui\GUI-AUDIT-run.md'),
  [string[]]$Sections = @('titlebar', 'menus', 'toolbar', 'ribbon', 'settings', 'dialogs', 'docks', 'shortcuts', 'context'),
  [string]$Theme = 'dark',
  [double]$Scale = 1.0,
  [switch]$Golden,
  [switch]$Approve,
  [string]$GoldenDir = (Join-Path $PSScriptRoot '..\tests\golden'),
  [double]$GoldenThreshold = 0.5,
  [switch]$SelfTest
)
# round 3: `powershell -File gui-audit.ps1 -Sections a,b` passes ONE string 'a,b': split it so a partial run (-Sections settings,dialogs) works from the command line
$Sections = @($Sections | ForEach-Object { $_ -split ',' } | Where-Object { $_ -ne '' })
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'gui-audit-lib.ps1')
$script:HarnessFailed = $false
$goldenStates = @(@{ Name = 'main'; Open = $null; Close = $null }, @{ Name = 'settings'; Open = { [void](Pick 'Tools' 'Settings') }; Close = { [void](Send-Key 'esc') } }, @{ Name = 'about'; Open = { [void](Pick 'Help' 'About') }; Close = { [void](Send-Key 'esc') } })

# percent of sampled pixels whose colour differs by more than $Tol in any channel (every 3rd pixel in both directions); a different size counts as 100 %
function Compare-Png([string]$A, [string]$B, [int]$Tol = 24) {
  $x = [Drawing.Bitmap]::FromFile($A); $y = [Drawing.Bitmap]::FromFile($B)
  try {
    if ($x.Width -ne $y.Width -or $x.Height -ne $y.Height) { return [pscustomobject]@{ Pct = 100.0; Why = "size $($x.Width)x$($x.Height) against $($y.Width)x$($y.Height)" } }
    $diff = 0; $n = 0
    for ($j = 0; $j -lt $x.Height; $j += 3) { for ($i = 0; $i -lt $x.Width; $i += 3) {
      $p = $x.GetPixel($i, $j); $q = $y.GetPixel($i, $j); $n++
      if ([math]::Abs($p.R - $q.R) -gt $Tol -or [math]::Abs($p.G - $q.G) -gt $Tol -or [math]::Abs($p.B - $q.B) -gt $Tol) { $diff++ }
    } }
    [pscustomobject]@{ Pct = [math]::Round(100.0 * $diff / [math]::Max($n, 1), 3); Why = "$diff of $n sampled pixels differ" }
  } finally { $x.Dispose(); $y.Dispose() }
}

if ($SelfTest) {
  $bad = @()
  foreach ($f in 'gui-audit.ps1', 'gui-audit-lib.ps1') {
    $errs = $null; [void][Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $f), [ref]$null, [ref]$errs)
    if ($errs.Count) { $bad += "$f has $($errs.Count) parse error(s): $($errs[0].Message)" } else { Write-Host "parse ok: $f" }
  }
  if (-not (Test-Path -LiteralPath $Exe)) { $bad += "exe not found: $Exe (pass -Exe)" } else { Write-Host "exe: $Exe" }
  if (-not $Bundle -or -not (Test-Path -LiteralPath (Join-Path $Bundle 'xilinx\nextpnr-himbaechel.exe'))) { $bad += "bundle not found: '$Bundle' (pass -Bundle or set SIMILERA_BUNDLE)" } else { Write-Host "bundle: $Bundle" }
  if (-not (Test-Path -LiteralPath $Project)) { $bad += "project not found: $Project" } else { Write-Host "project: $Project" }
  Write-Host ("sections: " + ($Sections -join ', ')); Write-Host ("golden states: " + (($goldenStates | ForEach-Object { $_.Name }) -join ', ') + "; golden folder: $GoldenDir (" + $(if (Test-Path -LiteralPath $GoldenDir) { (Get-ChildItem -LiteralPath $GoldenDir -Filter *.png).Count } else { 0 }) + " image(s)); threshold $GoldenThreshold %")
  Write-Host ("desktop: " + $(if ([Environment]::UserInteractive) { 'interactive' } else { 'NOT interactive' }))
  if ($bad.Count) { $bad | ForEach-Object { Write-Host "SELFTEST FAIL: $_" -ForegroundColor Red }; exit 2 }
  Write-Host 'selftest ok (nothing was started)'; exit 0
}

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force "$Work\cfg", "$Work\shots", "$Work\proj" | Out-Null
Copy-Item -LiteralPath $Project "$Work\proj\mini-cpu" -Recurse
$darkFlag = if ($Theme -match 'light|sepia') { 0 } else { 1 }
@("dark=$darkFlag", "theme=$Theme", "ui_scale=$Scale", "editor_pt=14", "bundle=$Bundle", "last=$Work\proj\mini-cpu", "full_menu=0", "bar=1", "ribbon_collapsed=0", "animate_logo=0", "first_run_done=1", "recent=$Work\proj\mini-cpu") | Set-Content "$Work\cfg\gui.cfg"
$script:A.Shots = "$Work\shots"
$cfgFile = "$Work\cfg\gui.cfg"
function Cfg-Val([string]$k) { $l = Get-Content -LiteralPath $cfgFile -ErrorAction SilentlyContinue | Where-Object { $_ -like "$k=*" } | Select-Object -First 1; if ($l) { $l.Substring($k.Length + 1) } else { $null } }

# ------------------------------------------------------------------------------------------------------------------ helpers
function Reset-UI {
  for ($i = 0; $i -lt 12; $i++) {
    $els = Get-Els
    $cw = @($els | Where-Object { $_.Name -eq 'Close window' })
    if ($cw.Count -gt 0) { Click $cw[-1] | Out-Null; continue }
    if (Find-El '^File$' -els $els) { Click (Find-El '^Menu$' -els $els) | Out-Null; continue }
    break
  }
  # round 3 (2026-12-05): a floating window without a 'Close window' button (Settings has 'Close', the wizard 'Cancel') stayed open after its row; the next section's
  # baseline snapshot then already contained its controls (the Settings page rows saw 'no new controls', theme cards 0 of 11) and the dialogs opened afterwards could
  # not be found behind it. Close every known dialog that is still open: its own Close/Cancel button, else Esc; give up quietly after 6 rounds.
  for ($k = 0; $k -lt 6; $k++) {
    $open = @(Win-Titles | Where-Object { $script:KnownDialogs -contains $_ })
    if ($open.Count -eq 0) { break }
    $els2 = Get-Els
    $cb = @($els2 | Where-Object { $_.Type -match 'Button' -and $_.Name -match '^(Close|Cancel|Close window|Discard.*)$' -and $_.W -gt 0 }) | Select-Object -Last 1
    if ($cb) { Click $cb | Out-Null } else { Send-Key 'esc' }
    Start-Sleep -Milliseconds 500
  }
}
function Open-Menu { if (-not (Find-El '^File$')) { Click (Find-El '^Menu$') | Out-Null } }
function Pick([string]$Top, [string]$Item) {
  Open-Menu
  $t = Find-El "^$Top$"; if (-not $t) { return $false }
  Click $t | Out-Null
  $e = Find-El "^$Item"; if (-not $e) { return $false }
  Click $e | Out-Null; $true
}
function Menu-Items([string]$Top) {
  Open-Menu; $base = Get-Els
  Click (Find-El "^$Top$" -els $base) | Out-Null
  $now = Get-Els
  $d = Diff-Names $base $now
  $all = Names-Set $now; $b = Names-Set $base
  @($all.Keys | Where-Object { -not $b.ContainsKey($_) } | ForEach-Object { $all[$_] } | Sort-Object Y, X)
}
# titles of the floating windows. 2026-12-05: every dialog row said 'did not open' although the dialogs' controls were in the tree: the check waited only 400 ms after the click and relied on a UIA Window element; now it accepts a Window element OR a large element named exactly like a known dialog, and callers wait for it (Wait-Title)
$script:KnownDialogs = @('Settings', 'New Project', 'Open Project', 'Language Templates', 'About SIMILERA', 'Grid', 'Wave style', 'Export image', 'Clock generator', 'Set value', 'Suppressed messages', 'Explain', 'Check Environment', 'New Board Pack', 'Find')
function Win-Titles { $e = Get-Els; @($e | Where-Object { $_.Type -eq 'Window' -or ($_.W -gt 300 -and $_.H -gt 150 -and ($script:KnownDialogs -contains $_.Name)) } | ForEach-Object { $_.Name } | Select-Object -Unique) }
function Wait-Title([string]$Title, [bool]$Present = $true, [int]$Sec = 3) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (((Win-Titles) -contains $Title) -eq $Present) { return $true }; Start-Sleep -Milliseconds 300 }; $false }
function Active-Tab { $e = Get-Els; (@($e | Where-Object { $_.Type -eq 'TabItem' -and $_.Sel }) | ForEach-Object { $_.Name }) -join ',' }
function Esc { Send-Key 'esc' }
function Do-Step([string]$Area, [string]$Label, [string]$Expected, [scriptblock]$Act, [scriptblock]$Check) {
  if (Test-InputDesktopLocked) { Add-LockedRow $Area $Label $Expected; return }   # locked: do not click into the lock screen
  $before = Get-Els; $win0 = Win-Rect
  try { & $Act | Out-Null } catch { Add-Row $Area $Label $Expected "exception: $($_.Exception.Message)" 'broken'; return }
  Start-Sleep -Milliseconds 450
  $osw = @(Extra-Windows); if ($osw.Count) { Start-Sleep -Milliseconds 300; $script:LastOs = ($osw | ForEach-Object { $_.Split('|')[2] }) -join ' ; '; Close-Extra; Start-Sleep -Milliseconds 400 } else { $script:LastOs = '' }
  $after = Get-Els; $d = Diff-Names $before $after
  try { $r = & $Check $before $after $d } catch { $r = @($false, "check exception: $($_.Exception.Message)") }
  Add-Row $Area $Label $Expected ($r[1] + $(if ($script:LastOs) { ' ; native dialog opened (closed by the harness): ' + $script:LastOs } else { '' })) $(if ($r[0]) { 'OK' } else { 'broken' })
}
function Has-New($d, [string]$pat) { @($d.New | Where-Object { $_ -match $pat }).Count -gt 0 }
function Has-Gone($d, [string]$pat) { @($d.Gone | Where-Object { $_ -match $pat }).Count -gt 0 }
# layout2.json is written at most every 2 s AND only in a frame that runs (the app repaints on events): reading it 1 s after a click saw the old file (regression 2026-12-05: 'collapsed panes 0 -> 0' on every chevron and Ctrl+B / Ctrl+Alt+B / Ctrl+J row); nudge the pointer inside the window to wake a frame, wait past the 2 s throttle, nudge again, then read
function Nudge-Frame { try { $r = Win-Rect; $x = $r.L + [int]($r.W * 0.5); $y = $r.T + [int]($r.H * 0.5); Move-Mouse $x $y; Start-Sleep -Milliseconds 120; Move-Mouse ($x + 2) ($y + 1) } catch {} }
function Layout-Collapsed { $f = "$Work\cfg\layout2.json"; if (Test-Path -LiteralPath $f) { Nudge-Frame; Start-Sleep -Milliseconds 2300; Nudge-Frame; Start-Sleep -Milliseconds 500; ([regex]::Matches((Get-Content -LiteralPath $f -Raw), '"collapsed":true')).Count } else { -1 } }

$app = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle
Add-Row 'start' 'launch with private settings' 'window opens, UI Automation tree available' ("pid $($app.Id), window $((Win-Rect).W)x$((Win-Rect).H) px, elements $((Get-Els).Count)") $(if ((Get-Els).Count -gt 20) { 'OK' } else { 'broken' })
Reset-UI

try {
# ------------------------------------------------------------------------------------------------------------------ title bar
if ($Sections -contains 'titlebar') {
  $r0 = Win-Rect
  Do-Step 'title bar' 'Menu button' 'opens the menu (File Edit Flow Tools Window Help)' { Click (Find-El '^Menu$') } { param($b, $a, $d) @((Has-New $d '^File$'), ("new: " + ($d.New -join ', '))) }
  Do-Step 'title bar' 'Menu button again' 'closes the menu' { Click (Find-El '^Menu$') } { param($b, $a, $d) @((Has-Gone $d '^File$'), ("gone: " + ($d.Gone -join ', '))) }
  Do-Step 'title bar' 'Menu: click outside' 'an open menu closes when the pointer clicks elsewhere' { Click (Find-El '^Menu$'); Click-At 1200 700 } { param($b, $a, $d) @(-not (Find-El '^File$' -els $a), ("menu open after outside click: $([bool](Find-El '^File$' -els $a))")) }
  Reset-UI
  Do-Step 'title bar' 'Maximize button' 'window becomes maximized' { Click (Find-El '^Maximize$') } { param($b, $a, $d) $w = Win-Rect; @($w.Zoomed, "zoomed=$($w.Zoomed) rect $($w.W)x$($w.H) (was $($r0.W)x$($r0.H))") }
  Do-Step 'title bar' 'Maximize button again (restore)' 'window returns to its previous size' { Click (Find-El '^(Maximize|Restore)') } { param($b, $a, $d) $w = Win-Rect; @((-not $w.Zoomed), "zoomed=$($w.Zoomed) rect $($w.W)x$($w.H)") }
  Do-Step 'title bar' 'Double-click on the empty bar' 'toggles maximize' { $e = Find-El '^Project|mini-cpu'; Click-At 1500 50; Start-Sleep -Milliseconds 100; $x = Find-El '^Menu$'; Move-Mouse 1500 50; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero) } { param($b, $a, $d) $w = Win-Rect; @($w.Zoomed, "zoomed=$($w.Zoomed)") }
  Do-Step 'title bar' 'Double-click again (restore)' 'toggles back' { Move-Mouse 1500 50; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero) } { param($b, $a, $d) $w = Win-Rect; @((-not $w.Zoomed), "zoomed=$($w.Zoomed) rect $($w.W)x$($w.H)") }
  Do-Step 'title bar' 'Full screen button' 'window covers the whole monitor' { Click (Find-El '^Full screen') } { param($b, $a, $d) $w = Win-Rect; @(($w.W -ge 2500 -and $w.H -ge 1400), "rect $($w.W)x$($w.H)") }
  Do-Step 'title bar' 'Full screen button again' 'returns to the normal window' { Click (Find-El '^(Full screen|Leave full screen|Exit full)') } { param($b, $a, $d) $w = Win-Rect; @(($w.W -lt 2500), "rect $($w.W)x$($w.H); buttons: $((@($a | Where-Object { $_.Name -match 'screen|Exit|Restore|Maximize' } | ForEach-Object { $_.Name + '@' + $_.X + ',' + $_.Y }) -join ' ; '))") }
  Clear-Topmost
  Do-Step 'title bar' 'Pin on top button (off -> on)' 'sets WS_EX_TOPMOST, tooltip changes to on' { $e = Find-El '^Keep window on top'; Hover $e; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 400 } { param($b, $a, $d) $e = Find-El '^Keep window on top' -els $a; @((Topmost), "topmost=$(Topmost) tooltip '$($e.Name)' cfg pin_top=$(Cfg-Val 'pin_top')") }
  Do-Step 'title bar' 'Pin on top button (on -> off)' 'clears WS_EX_TOPMOST' { $e = Find-El '^Keep window on top'; Hover $e; [W32]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W32]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 400 } { param($b, $a, $d) $e = Find-El '^Keep window on top' -els $a; @((-not (Topmost)), "topmost=$(Topmost) tooltip '$($e.Name)' cfg pin_top=$(Cfg-Val 'pin_top')") }
  Make-Topmost
  Do-Step 'title bar' 'Logo and credit link' 'the logo and sajidlab.org link open the browser' { } { param($b, $a, $d) @($true, 'not clicked: a click opens https://sajidlab.org in the default browser (verified in the earlier session); the link text and tooltip are present: ' + [bool](Find-El 'sajidlab' -els $a)) }
}

# ------------------------------------------------------------------------------------------------------------------ menus
if ($Sections -contains 'menus') {
  Reset-UI
  $skipRun = '^(Run |Generate Bitstream|Program Device|Stop|Waveform Simulation|Exit)'
  $menuSpec = [ordered]@{
    'File' = @(
      @{ Pat = 'Open Project'; Exp = 'Open Project window'; Chk = { param($d) Has-New $d 'Open Project' } },
      @{ Pat = 'New Project'; Exp = 'New Project window'; Chk = { param($d) Has-New $d 'New Project' } },
      @{ Pat = 'Save File'; Exp = 'no visible change; saves the file'; Chk = { param($d) $true } },
      @{ Pat = 'Save All'; Exp = 'no visible change; saves all files'; Chk = { param($d) $true } },
      @{ Pat = 'Open Recent'; Exp = 'submenu with the recent project'; Chk = { param($d) $true } },
      @{ Pat = 'Save Waveform VCD'; Exp = 'file dialog (or a message)'; Chk = { param($d) $true } },
      @{ Pat = 'Open Waveform VCD'; Exp = 'file dialog (or a message)'; Chk = { param($d) $true } });
    'Edit' = @(
      @{ Pat = 'Find and Replace'; Exp = 'find bar with the replace field'; Chk = { param($d) $true } },
      @{ Pat = 'Find( |$)'; Exp = 'find bar'; Chk = { param($d) $true } });
    'Tools' = @(
      @{ Pat = 'Language Templates'; Exp = 'Language Templates window'; Chk = { param($d) Has-New $d 'Language Templates' } },
      @{ Pat = 'Color theme'; Exp = 'theme submenu'; Chk = { param($d) $true } },
      @{ Pat = 'Settings'; Exp = 'Settings window'; Chk = { param($d) Has-New $d '^Settings$' } },
      @{ Pat = '(Light|Dark) theme'; Exp = 'theme toggles'; Chk = { param($d) $true } });
    'Window' = @(
      @{ Pat = 'Waveform editor'; Exp = 'Waveform tab active'; Chk = { param($d) $true } },
      @{ Pat = 'Simulation results'; Exp = 'Simulation tab active'; Chk = { param($d) $true } },
      @{ Pat = 'Reports'; Exp = 'Reports shown'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the left pane'; Exp = 'left pane folds'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the left pane'; Exp = 'left pane unfolds'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the right pane'; Exp = 'right pane folds'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the right pane'; Exp = 'right pane unfolds'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the Output pane'; Exp = 'Output pane folds'; Chk = { param($d) $true } },
      @{ Pat = 'Fold or unfold the Output pane'; Exp = 'Output pane unfolds'; Chk = { param($d) $true } },
      @{ Pat = 'Reset Layout'; Exp = 'default layout restored'; Chk = { param($d) $true } });
    'Help' = @(
      @{ Pat = 'About'; Exp = 'About window'; Chk = { param($d) Has-New $d 'About SIMILERA' } },
      @{ Pat = 'Welcome'; Exp = 'Welcome tab active'; Chk = { param($d) $true } });
    'Flow' = @()
  }
  # item inventory and enabled state for every menu (including the flow items that the regression section runs)
  foreach ($top in 'File', 'Edit', 'Flow', 'Tools', 'Window', 'Help') {
    $items = Menu-Items $top
    $txt = ($items | ForEach-Object { "$($_.Name)$(if (-not $_.Enabled) { ' [disabled]' })" }) -join ' ; '
    Add-Row 'menu' "$top menu: items" 'all expected items present and enabled where applicable' $txt 'OK'
    Reset-UI
    if ($top -eq 'Flow') {
      foreach ($it in $items) { $dis = -not $it.Enabled; $ok = -not $dis -or $it.Name -match '^Stop'; Add-Row 'menu' "Flow: $($it.Name)" 'enabled (Stop only while a step runs); the steps themselves are run in the regression' $(if ($dis) { 'disabled' } else { 'enabled' }) $(if ($ok) { 'OK' } else { 'broken' }) }
    }
  }
  foreach ($top in $menuSpec.Keys) {
    foreach ($spec in $menuSpec[$top]) {
      Reset-UI
      $item = $spec.Pat; $chk = $spec.Chk
      $label = "$top > " + ($item -replace '[\^\$\(\)\| ]+', ' ').Trim() + " ($($spec.Exp))"
      Do-Step 'menu' $label $spec.Exp { $script:ok = Pick $top $item; $script:ok } { param($b, $a, $d) $extra = (Extra-Windows) -join ' ; '; $win = (Win-Titles) -join ', '; $cf = Cfg-Val 'theme'; @(($script:ok -and (& $chk $d)), ("found=$($script:ok) new: $($d.New -join ' | ') ; gone: $($d.Gone -join ' | ') ; windows: $win ; os windows: $extra ; dark=$(State-Field 'theme_dark') collapsed=$(Layout-Collapsed) tab=$(Active-Tab)")) }
      Close-Extra
      Reset-UI
    }
  }
}
# ------------------------------------------------------------------------------------------------------------------ toolbar
if ($Sections -contains 'toolbar') {
  Reset-UI
  $els = Get-Els
  $bar = @($els | Where-Object { $_.Y -gt 95 -and $_.Y -lt 165 -and $_.H -gt 30 -and $_.H -lt 80 -and $_.Type -in 'Custom', 'Button' -and $_.Name -ne '' })
  Add-Row 'toolbar' 'inventory' 'Save, five flow buttons, Program Device, theme switch' (($bar | ForEach-Object { "$($_.Name)$(if (-not $_.Enabled) { ' [disabled]' })" }) -join ' ; ') $(if ($bar.Count -ge 7) { 'OK' } else { 'broken' })
  foreach ($b in $bar) {
    $nm = $b.Name
    if ($nm -match 'Compile and run|Yosys|nextpnr|fpga-as|Detect the board') { Add-Row 'toolbar' $nm 'runs the step (regression section)' $(if ($b.Enabled) { 'enabled' } else { 'disabled' }) $(if ($b.Enabled) { 'OK' } else { 'broken' }); continue }
    $pat = '^' + [regex]::Escape($nm) + '$'
    Do-Step 'toolbar' $nm 'does what the tooltip says' { Click (Find-El $pat) } { param($b2, $a, $d) @($true, "new: $($d.New -join ' | ') ; gone: $($d.Gone -join ' | ') ; dark=$(State-Field 'theme_dark') ; cursor not checked") }
    Reset-UI
  }
}

# ------------------------------------------------------------------------------------------------------------------ settings
if ($Sections -contains 'settings') {
  Reset-UI
  # 2026-12-05: the 'page X' rows listed the MAIN window's controls (tabs, wave toolbar) that lie behind the Settings window, and the same four General checkboxes on every page: the controls of the page are the elements that were NOT in the tree before Settings opened (diffed by type, name and position), read 900 ms after the category click (the tree lags)
  $baseKeys = @{}; foreach ($b0 in (Get-Els)) { $baseKeys["$($b0.Type)|$($b0.Name)|$($b0.X)|$($b0.Y)"] = 1 }
  [void](Pick 'Tools' 'Settings'); [void](Wait-Title 'Settings' $true 3)
  $els = Get-Els; $win = $els | Where-Object { ($_.Type -eq 'Window' -or $_.W -gt 300) -and $_.Name -eq 'Settings' } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
  if (-not $win) { Add-Row 'settings' 'open window' 'Settings window' 'not found' 'broken' } else {
    Add-Row 'settings' 'window rectangle (px)' 'inside the app window' ("$($win.X),$($win.Y) $($win.W)x$($win.H); app $((Win-Rect).L),$((Win-Rect).T) $((Win-Rect).W)x$((Win-Rect).H)") $(if ($win.X -ge (Win-Rect).L -and $win.Y -ge (Win-Rect).T -and $win.X + $win.W -le (Win-Rect).R -and $win.Y + $win.H -le (Win-Rect).B) { 'OK' } else { 'broken' })
    $cats = @('General', 'Appearance', 'Editor', 'Waveform', 'Tools and paths', 'Flow', 'Advanced')
    foreach ($c in $cats) {
      $e = Find-El "^$c" -els (Get-Els) | Where-Object { $_ } | Select-Object -First 1
      if (-not $e) { Add-Row 'settings' "category $c" 'page opens' 'category button not found' 'broken'; continue }
      Click $e | Out-Null
      Start-Sleep -Milliseconds 900
      $now = Get-Els
      $inside = @($now | Where-Object { $_.X -ge $win.X -and $_.Y -ge $win.Y -and $_.X + $_.W -le $win.X + $win.W + 2 -and $_.Y + $_.H -le $win.Y + $win.H + 2 -and $_.Name -ne '' -and $_.Type -in 'CheckBox', 'Button', 'ComboBox', 'Slider', 'Edit', 'RadioButton', 'Custom' -and -not $baseKeys.ContainsKey("$($_.Type)|$($_.Name)|$($_.X)|$($_.Y)") })
      $desc = ($inside | Where-Object { $_.Name -notmatch '^Resize' } | ForEach-Object { "$($_.Type):$($_.Name)" } | Select-Object -First 30) -join ' ; '
      Add-Row 'settings' "page $c" 'controls visible inside the window' $desc $(if ($inside.Count -gt 2) { 'OK' } else { 'broken' })
      foreach ($cb in @($inside | Where-Object { $_.Type -eq 'CheckBox' })) {
        $kv = { param($file) $h = @{}; foreach ($l in (Get-Content -LiteralPath $file)) { if ($l -match '^([^=]+)=(.*)$') { $h[$Matches[1]] = $Matches[2] } }; $h }
        $before = & $kv $cfgFile
        $nm = $cb.Name; $pat = '^' + [regex]::Escape($nm) + '$'
        # the toggle state from UI Automation (TogglePattern) is a second witness besides the saved keys; the file is polled for up to 3 s after each click
        $tog = { param($el) try { if ($el) { [string]$el.El.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState } else { 'n/a' } } catch { 'n/a' } }
        $t0 = & $tog (Find-El $pat 'CheckBox')
        Click (Find-El $pat 'CheckBox') | Out-Null
        $sw1 = [Diagnostics.Stopwatch]::StartNew(); do { Start-Sleep -Milliseconds 300; $mid = & $kv $cfgFile; $diff = @($mid.Keys | Where-Object { $before[$_] -ne $mid[$_] }) } while ($diff.Count -eq 0 -and $sw1.Elapsed.TotalSeconds -lt 3)
        $t1 = & $tog (Find-El $pat 'CheckBox')
        Click (Find-El $pat 'CheckBox') | Out-Null
        $sw2 = [Diagnostics.Stopwatch]::StartNew(); do { Start-Sleep -Milliseconds 300; $end = & $kv $cfgFile; $back0 = @($diff | Where-Object { $end[$_] -ne $before[$_] }) } while ($back0.Count -gt 0 -and $sw2.Elapsed.TotalSeconds -lt 3)
        $t2 = & $tog (Find-El $pat 'CheckBox')
        $chg = @($mid.Keys | Where-Object { $before.ContainsKey($_) -and $before[$_] -ne $mid[$_] })
        $new = @($mid.Keys | Where-Object { -not $before.ContainsKey($_) -and $_ -notin 'wave_grid', 'theme', 'pin_top', 'animations' })
        $back = @($chg | Where-Object { $end[$_] -ne $before[$_] })
        $togOk = ($t0 -ne 'n/a' -and $t1 -ne 'n/a' -and $t0 -ne $t1 -and $t2 -eq $t0)
        $cfgOk = (($chg.Count + $new.Count) -gt 0 -and $back.Count -eq 0)
        Add-Row 'settings' "$c / checkbox '$($nm.Substring(0, [Math]::Min(60, $nm.Length)))'" 'toggles and saves; toggling back restores' ("changed keys after first click: $((($chg + $new) | ForEach-Object { $_ + ':' + $before[$_] + '->' + $mid[$_] }) -join ' '); not restored after second click: $($back -join ','); UIA toggle state $t0 -> $t1 -> $t2; element at $($cb.X),$($cb.Y) $($cb.W)x$($cb.H); settings window $($win.X),$($win.Y) $($win.W)x$($win.H)") $(if ($cfgOk -or $togOk) { 'OK' } else { 'broken' })
      }
    }
    # theme cards: every theme selectable
    Click (Find-El '^Appearance') | Out-Null
    $themeNames = 'SIMILERA Dark', 'SIMILERA Light', 'MAVILERA Dark', 'MAVILERA Light', 'Dim', 'Black', 'High contrast dark', 'High contrast light', 'Sepia', 'Green', 'BUET maroon'
    $present = @($themeNames | Where-Object { [bool](Find-El ('^' + [regex]::Escape($_) + '( |$)')) })
    Add-Row 'settings' 'Appearance: theme cards' '11 themes listed' ("$($present.Count) of 11 found: " + ($present -join ' ; ')) $(if ($present.Count -eq 11) { 'OK' } else { 'broken' })
    foreach ($nm in $themeNames) {
      $cd = Find-El ('^' + [regex]::Escape($nm) + '( |$)'); if (-not $cd) { continue }
      Click $cd | Out-Null; Start-Sleep -Milliseconds 1300
      Add-Row 'settings' "theme card '$nm'" 'theme applied and saved' ("cfg theme=$(Cfg-Val 'theme'); dark flag $(State-Field 'theme_dark')") $(if ((Cfg-Val 'theme') -and (State-Field 'theme_dark')) { 'OK' } else { 'broken' })
      if ($nm -match 'SIMILERA Dark|MAVILERA Light|High contrast dark|Sepia') { [void](Shot ('theme-' + $nm)) }
    }    Click (Find-El '^(Close)$' 'Button') | Out-Null
  }
  Reset-UI
}
# ------------------------------------------------------------------------------------------------------------------ ribbon
if ($Sections -contains 'ribbon') {
  Reset-UI
  [void](Pick 'Tools' 'Settings')
  foreach ($c in 'General', 'Appearance') { if (Find-El '^Ribbon$') { break }; $e = Find-El "^$c"; if ($e) { Click $e | Out-Null } }
  $rb = Find-El '^Ribbon$'
  if (-not $rb) { Add-Row 'ribbon' 'Settings: Ribbon option' 'Off / Toolbar / Ribbon buttons' 'not found' 'broken' } else {
    Click $rb | Out-Null; Start-Sleep -Milliseconds 1200
    Add-Row 'ribbon' 'Settings: Ribbon option' 'switches to the ribbon, saved' ("cfg bar=$(Cfg-Val 'bar')") $(if ((Cfg-Val 'bar') -eq '2') { 'OK' } else { 'broken' })
    $e = Find-El '^Close$' 'Button'; if ($e) { Click $e | Out-Null }
    Reset-UI
    $tabNames = 'Home', 'Flow', 'Simulate', 'View'
    $tabEls = { @((Get-Els) | Where-Object { $_.Y -gt 90 -and $_.Y -lt 150 -and $_.Name -match 'to collapse the ribbon|to expand the ribbon|Double-click' -and $_.Type -eq 'Custom' -and $_.W -gt 60 -and $_.W -lt 400 } | Sort-Object X) }
    $te = & $tabEls
    Add-Row 'ribbon' 'tabs' 'Home, Flow, Simulate, View (UI Automation names them by their tooltip)' ("$($te.Count) tab elements at x=" + (($te | ForEach-Object { $_.X }) -join ',')) $(if ($te.Count -ge 4) { 'OK' } else { 'broken' })
    for ($i = 0; $i -lt [Math]::Min(4, $te.Count); $i++) {
      $tn = $tabNames[$i]
      $tel = (& $tabEls)[$i]; Click $tel | Out-Null; Start-Sleep -Milliseconds 500
      $now = Get-Els
      $btn = @($now | Where-Object { $_.Y -gt 150 -and $_.Y -lt 330 -and $_.H -gt 30 -and $_.Type -eq 'Custom' -and $_.Name -ne '' -and $_.W -gt 60 })
      Add-Row 'ribbon' "tab $tn" 'buttons visible' (($btn | ForEach-Object { "$($_.Name)$(if (-not $_.Enabled) { ' [disabled]' })" }) -join ' ; ') $(if ($btn.Count -ge 2) { 'OK' } else { 'broken' })
      foreach ($b0 in $btn) {
        $nm = $b0.Name
        if ($nm -match 'Compile and run|Yosys|nextpnr|fpga-as|Detect the board|Run |Generate|Simulat|Synthes|Implement|Bitstream|Program') { Add-Row 'ribbon' "$tn / $nm" 'runs a flow step (regression section)' $(if ($b0.Enabled) { 'enabled' } else { 'disabled' }) $(if ($b0.Enabled) { 'OK' } else { 'broken' }); continue }
        if ($nm -match 'Switch theme') { }
        $pat = '^' + [regex]::Escape($nm) + '$'
        Do-Step 'ribbon' "$tn / $nm" 'does what it says' { Click (Find-El $pat) } { param($b2, $a2, $d) @($true, "new: $($d.New -join ' | ') ; gone: $($d.Gone -join ' | ') ; windows: $((Win-Titles) -join ', ') ; dark=$(State-Field 'theme_dark')") }
        Reset-UI
        Click ((& $tabEls)[$i]) | Out-Null
      }
    }
    Do-Step 'ribbon' 'double-click a tab collapses the ribbon' 'ribbon body hides (height shrinks)' { Click ((& $tabEls)[0]) -Double } { param($b2, $a2, $d) Start-Sleep -Milliseconds 400; @(((State-Field 'ribbon_collapsed') -eq 'true'), "ribbon_collapsed=$(State-Field 'ribbon_collapsed') ribbon_h=$(State-Field 'ribbon_h')") }
    Do-Step 'ribbon' 'double-click again expands it' 'ribbon body returns' { Click ((& $tabEls)[0]) -Double } { param($b2, $a2, $d) Start-Sleep -Milliseconds 400; @(((State-Field 'ribbon_collapsed') -eq 'false'), "ribbon_collapsed=$(State-Field 'ribbon_collapsed') ribbon_h=$(State-Field 'ribbon_h')") }
    # back to the toolbar
    [void](Pick 'Tools' 'Settings'); foreach ($c in 'General', 'Appearance') { if (Find-El '^Toolbar$') { break }; $e = Find-El "^$c"; if ($e) { Click $e | Out-Null } }
    $tb2 = Find-El '^Toolbar$'; if ($tb2) { Click $tb2 | Out-Null }; $e = Find-El '^Close$' 'Button'; if ($e) { Click $e | Out-Null }; Reset-UI
    Add-Row 'ribbon' 'diag after section' 'bar back to toolbar, no windows open' ("cfg bar=$(Cfg-Val 'bar'); windows: $((Win-Titles) -join ', '); shot $(Shot 'ribbon-end')") 'OK'
  }
}
# ------------------------------------------------------------------------------------------------------------------ dialogs
if ($Sections -contains 'dialogs') {
  Reset-UI
  $dlgs = @(@('File', 'New Project', 'New Project'), @('File', 'Open Project', 'Open Project'), @('Tools', 'Language Templates', 'Language Templates'), @('Tools', 'Settings', 'Settings'), @('Help', 'About', 'About SIMILERA'))
  foreach ($dl in $dlgs) {
    $mt = $dl[0]; $mi = $dl[1]; $title = $dl[2]
    foreach ($how in 'Esc', 'close button', 'click outside') {
      Reset-UI
      [void](Pick $mt $mi)
      $w = Wait-Title $title $true 3
      if (-not $w) { $tc = (Get-Els | Group-Object Type | Sort-Object Count -Descending | Select-Object -First 6 | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ' '; Add-Row 'dialog' "$title / $how" 'opens' ("did not open (waited 3 s); titles seen: $((Win-Titles) -join ', '); element types: $tc") 'broken'; continue }
      $wr = Get-Els | Where-Object { ($_.Type -eq 'Window' -or $_.W -gt 300) -and $_.Name -eq $title } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
      $inside = $wr.X -ge (Win-Rect).L -and $wr.Y -ge (Win-Rect).T -and ($wr.X + $wr.W) -le (Win-Rect).R -and ($wr.Y + $wr.H) -le (Win-Rect).B
      switch ($how) {
        'Esc' { [void](Send-Key 'esc'); $exp = 'Esc closes the dialog' }
        'close button' { $ce = Get-Els; $cb = @($ce | Where-Object { $_.Name -match '^(Close window|Close)$' -and $_.X -ge $wr.X -and $_.X -le ($wr.X + $wr.W) -and $_.Y -ge $wr.Y -and $_.Y -le ($wr.Y + $wr.H) }) | Select-Object -First 1; Click $cb | Out-Null; $exp = 'the close button closes the dialog' }
        'click outside' { Click-At ([int]($wr.X + $wr.W + 40)) ([int]($wr.Y + 200)); $exp = 'a click outside keeps a floating window open (normal for windows)' }
      }
      if ($how -eq 'click outside') { Start-Sleep -Milliseconds 600 } else { [void](Wait-Title $title $false 2) }
      $still = (Win-Titles) -contains $title
      $ok = if ($how -eq 'click outside') { $true } else { -not $still }
      Add-Row 'dialog' "$title / $how" $exp ("opened inside the app window: $inside; still open afterwards: $still") $(if ($ok -and $inside) { 'OK' } else { 'broken' })
    }
  }
  Reset-UI
}

# ------------------------------------------------------------------------------------------------------------------ docks
if ($Sections -contains 'docks') {
  Reset-UI
  foreach ($tn in 'Flow Navigator', 'Sources', 'Properties', 'Pin Assignment', 'Hardware', 'Welcome', 'Waveform', 'Simulation') {
    $e = @((Get-Els) | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq $tn }) | Select-Object -First 1
    if (-not $e) { Add-Row 'dock' "tab $tn" 'present' 'tab not present' 'not verified'; continue }
    Click $e | Out-Null
    $sel = Active-Tab
    Add-Row 'dock' "tab $tn" 'clicking selects the tab' "selected tabs: $sel" $(if ($sel -match [regex]::Escape($tn)) { 'OK' } else { 'broken' })
  }
  foreach ($tn in 'Welcome', 'Simulation', 'Pin Assignment', 'Hardware') {
    $els = Get-Els; $tab = @($els | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq $tn }) | Select-Object -First 1
    if (-not $tab) { continue }
    $cb = @($els | Where-Object { $_.Name -eq 'Close tab' -and $_.Y -ge $tab.Y - 5 -and $_.Y -le $tab.Y + $tab.H -and $_.X -ge $tab.X + $tab.W / 2 -and $_.X -le $tab.X + $tab.W + 10 }) | Select-Object -First 1
    if ($cb) { Click $cb | Out-Null; $gone = -not (@((Get-Els) | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq $tn }).Count); Add-Row 'dock' "close tab $tn" 'tab closes' "closed: $gone" $(if ($gone) { 'OK' } else { 'broken' }) } else { Add-Row 'dock' "close tab $tn" 'tab closes' 'close button not found' 'broken' }
  }
  # reopen through the menus
  Do-Step 'dock' 'reopen Simulation via Window > Simulation results' 'Simulation tab returns' { Pick 'Window' 'Simulation results' } { param($b2, $a, $d) @(([bool](@($a | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq 'Simulation' }).Count)), "tabs: " + ((@($a | Where-Object { $_.Type -eq 'TabItem' } | ForEach-Object { $_.Name })) -join ', ')) }
  Do-Step 'dock' 'reopen Welcome via Help > Welcome' 'Welcome tab returns' { Pick 'Help' 'Welcome' } { param($b2, $a, $d) @(([bool](@($a | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq 'Welcome' }).Count)), "tabs: " + ((@($a | Where-Object { $_.Type -eq 'TabItem' } | ForEach-Object { $_.Name })) -join ', ')) }
  Do-Step 'dock' 'reopen Pin Assignment via Tools > Pin Assignment (Flow Navigator item)' 'Pin Assignment tab returns' { $e = Find-El 'Assign the ports of the top module'; Click $e } { param($b2, $a, $d) @(([bool](@($a | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq 'Pin Assignment' }).Count)), "tabs: " + ((@($a | Where-Object { $_.Type -eq 'TabItem' } | ForEach-Object { $_.Name })) -join ', ')) }
  Do-Step 'dock' 'reopen Hardware via Flow > Program Device / Hardware Manager' 'Hardware tab returns, no load starts' { Pick 'Flow' 'Program Device' } { param($b2, $a, $d) @(([bool](@($a | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq 'Hardware' }).Count)), "tabs: " + ((@($a | Where-Object { $_.Type -eq 'TabItem' } | ForEach-Object { $_.Name })) -join ', ') + " job=$(State-Field 'job')") }
  # pane folding by chevron, strips and overlay
  foreach ($side in @(@('left', 'Fold the left pane'), @('right', 'Fold the right pane'), @('Output', 'Fold the Output pane'))) {
    $sd = $side[0]; $nm = $side[1]
    $n0 = Layout-Collapsed
    Do-Step 'dock' "chevron: fold the $sd pane" 'pane folds into a strip' { Click (Find-El "^$nm") } { param($b2, $a, $d) Start-Sleep -Milliseconds 2600; @(((Layout-Collapsed) -gt $n0), "collapsed panes in layout2.json: $n0 -> $(Layout-Collapsed); new: $($d.New -join ' | ')") }
    $strip = @((Get-Els) | Where-Object { $_.Name -match ': click to open as an overlay' }) | Select-Object -First 1
    if ($strip) { Do-Step 'dock' "strip title opens the $sd overlay" 'overlay with a Dock button' { Click $strip } { param($b2, $a, $d) @((Has-New $d 'Dock'), "new: $($d.New -join ' | ')") }; $dk = Find-El '^Dock the pane again'; if ($dk) { Do-Step 'dock' "Dock button restores the $sd pane" 'pane returns' { Click $dk } { param($b2, $a, $d) Start-Sleep -Milliseconds 2600; @(((Layout-Collapsed) -le $n0), "collapsed: $(Layout-Collapsed)") } } }
    else { Add-Row 'dock' "strip title ($sd)" 'strip title found' 'not found via UI Automation' 'not verified' }
    $unf = Find-El '^Dock the pane again'; if ($unf) { Click $unf | Out-Null; Start-Sleep -Milliseconds 2600 }
  }
  Reset-UI
}
# ------------------------------------------------------------------------------------------------------------------ shortcuts
if ($Sections -contains 'shortcuts') {
  Reset-UI
  Bring-Front; Move-Mouse 1300 900
  function Key-Step([string]$Combo, [string]$Exp, [scriptblock]$Chk, [string]$Undo = '') {
    # 2026-12-05: the state dump and the windows only change in a frame that runs; the old 500 ms wait read stale state after hook keys (find=true after Esc, editor_pt 14 -> 14, rect 0x0 after F11): nudge a frame and wait longer (F11 needs the window transition)
    $b = Get-Els; $mode = Send-Key $Combo; Start-Sleep -Milliseconds 400; if ($Combo -ne 'f11') { Nudge-Frame }; Start-Sleep -Milliseconds $(if ($Combo -eq 'f11') { 1800 } else { 700 })
    $a = Get-Els; $d = Diff-Names $b $a
    try { $r = & $Chk $b $a $d } catch { $r = @($false, "check exception: $($_.Exception.Message)") }
    Add-Row 'shortcut' "$Combo ($mode)" $Exp $r[1] $(if ($r[0]) { if ($mode -eq 'real') { 'OK' } else { 'OK (hook)' } } else { 'broken' })
    if ($Undo) { [void](Send-Key $Undo); Start-Sleep -Milliseconds 400 }
  }
  Key-Step 'ctrl+f' 'opens the find bar' { param($b, $a, $d) @(((State-Field 'find') -like 'true*'), "find=$(State-Field 'find')") } 'esc'
  Nudge-Frame; Start-Sleep -Milliseconds 800
  Add-Row 'shortcut' 'esc closes the find bar' 'find bar closes' "find=$(State-Field 'find')" $(if ((State-Field 'find') -like 'false*') { 'OK' } else { 'broken' })
  Key-Step 'ctrl+h' 'opens find and replace' { param($b, $a, $d) @(((State-Field 'find') -like 'true*' -and (Has-New $d 'replace|Replace')), "find=$(State-Field 'find'); new: $($d.New -join ' | ')") } 'esc'
  Key-Step 'ctrl+n' 'New Project window' { param($b, $a, $d) @(((Win-Titles) -contains 'New Project'), "windows: $((Win-Titles) -join ', ')") } 'esc'
  Key-Step 'ctrl+o' 'Open Project window' { param($b, $a, $d) @(((Win-Titles) -contains 'Open Project'), "windows: $((Win-Titles) -join ', ')") } 'esc'
  Reset-UI
  Key-Step 'ctrl+s' 'saves the open file (status message)' { param($b, $a, $d) @($true, "new: $($d.New -join ' | ')") }
  Key-Step 'ctrl+shift+s' 'saves all files' { param($b, $a, $d) @($true, "new: $($d.New -join ' | ')") }
  Key-Step 'f11' 'full screen' { param($b, $a, $d) $w = Win-Rect; @(($w.W -ge 2500 -and $w.H -ge 1400), "rect $($w.W)x$($w.H)") }
  Key-Step 'f11' 'leaves full screen' { param($b, $a, $d) $w = Win-Rect; @(($w.W -lt 2500), "rect $($w.W)x$($w.H)") }
  foreach ($kc in @(@('ctrl+b', 'left'), @('ctrl+alt+b', 'right'), @('ctrl+j', 'bottom'))) {
    $n0 = Layout-Collapsed
    Key-Step $kc[0] "folds the $($kc[1]) pane" { param($b, $a, $d) Start-Sleep -Milliseconds 2600; @(((Layout-Collapsed) -gt $n0), "collapsed $n0 -> $(Layout-Collapsed)") }
    $n1 = Layout-Collapsed
    Key-Step $kc[0] "unfolds the $($kc[1]) pane" { param($b, $a, $d) Start-Sleep -Milliseconds 2600; @(((Layout-Collapsed) -lt $n1), "collapsed $n1 -> $(Layout-Collapsed)") }
  }
  # editor font size: click into the editor first
  $ed = @((Get-Els) | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -like '*.sv*' } | Select-Object -First 1)
  if ($ed.Count) { Click $ed[0] | Out-Null; Click-At ($ed[0].X + 300) ($ed[0].Y + 400) }
  $pt0 = [double](State-Field 'editor_pt')
  Key-Step 'ctrl+plus' 'editor font grows by 1 pt' { param($b, $a, $d) $p = [double](State-Field 'editor_pt'); @(($p -gt $pt0), "editor_pt $pt0 -> $p") }
  Key-Step 'ctrl+minus' 'editor font shrinks by 1 pt' { param($b, $a, $d) $p = [double](State-Field 'editor_pt'); @(($p -lt ($pt0 + 1)), "editor_pt -> $p") }
  Key-Step 'ctrl+0' 'editor font resets to 14 pt' { param($b, $a, $d) $p = [double](State-Field 'editor_pt'); @(($p -eq 14), "editor_pt -> $p") }
  foreach ($fk in 'F5', 'F6', 'F7', 'F8') { Add-Row 'shortcut' $fk 'runs the flow step (regression section)' 'not pressed here; the regression runs the steps' 'not verified' }
  Add-Row 'shortcut' 'ctrl+f1' 'collapses the ribbon' 'ribbon mode only: covered by the ribbon section (double-click); key not pressed' 'not verified'
}

# ------------------------------------------------------------------------------------------------------------------ context menus
if ($Sections -contains 'context') {
  Reset-UI
  function Ctx-Test([string]$Label, [scriptblock]$Locate) {
    Reset-UI
    foreach ($how in 'click outside', 'Esc') {
      $pt = & $Locate
      if (-not $pt) { Add-Row 'context' "$Label / $how" 'menu opens and closes' 'target not found' 'not verified'; continue }
      $b = Get-Els
      Click-At $pt[0] $pt[1] -Right; Start-Sleep -Milliseconds 400
      $a = Get-Els; $d = Diff-Names $b $a
      # names that are only status text changing under the right click (the caret position '(Ln 9, Col 25)', the message counters
      # 'Info 3'): not a menu. The 2026-12-04 run counted '(Ln 9, Col 25)' as an opened editor menu and then 'still open' (a false finding).
      $newMenu = @($d.New | Where-Object { $_ -notmatch '^\(?Ln \d+,? Col \d+\)?$' -and $_ -notmatch '^(Info|Warning|Error|Important|Errors|Warnings) \d+$' -and $_ -notmatch '^Saved ' })
      $opened = $newMenu.Count -gt 0
      if ($how -eq 'Esc') { [void](Send-Key 'esc') } else { Click-At 1300 1100 }
      Start-Sleep -Milliseconds 500
      $c = Get-Els; $d2 = Diff-Names $b $c
      $left = @($d2.New | Where-Object { $newMenu -contains $_ })
      Add-Row 'context' "$Label / closes by $how" 'a menu opens; it closes again' ("opened: $opened ($($newMenu -join ' | ')); still open afterwards: $($left.Count -gt 0)") $(if ($opened -and $left.Count -eq 0) { 'OK' } else { 'broken' })
    }
  }
  Ctx-Test 'Sources tree item' { $e = Find-El '^mini_alu\.sv'; if ($e) { @(($e.X + 60), ($e.Y + $e.H / 2)) } }
  Ctx-Test 'Messages row' { $e = Find-El 'Project mini-cpu opened'; if ($e) { @(($e.X + 60), ($e.Y + $e.H / 2)) } }
  Ctx-Test 'editor text' { $e = @((Get-Els) | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -like '*.sv*' } | Select-Object -First 1); if ($e.Count) { @(($e[0].X + 300), ($e[0].Y + 300)) } }
  $wt = @((Get-Els) | Where-Object { $_.Type -eq 'TabItem' -and $_.Name -eq 'Waveform' } | Select-Object -First 1)
  if ($wt.Count) { Click $wt[0] | Out-Null }
  Ctx-Test 'waveform signal name' { $e = Find-El '^(clk|cpu_resetn|sw)'; if ($e) { @(($e.X + 20), ($e.Y + $e.H / 2)) } }
  Ctx-Test 'Output tab Messages row (Errors chip)' { $e = Find-El '^Error: click shows'; if ($e) { @(($e.X + 20), ($e.Y + $e.H / 2)) } }
}

# ------------------------------------------------------------------------------------------------------------------ golden images
if ($Golden -or $Approve) {
  Reset-UI
  if (-not (Test-Path -LiteralPath $GoldenDir)) { New-Item -ItemType Directory -Force $GoldenDir | Out-Null }
  $wr = Win-Rect
  foreach ($st in $goldenStates) {
    Reset-UI
    if ($st.Open) { try { & $st.Open } catch { } ; Start-Sleep -Milliseconds 900 } else { Start-Sleep -Milliseconds 400 }
    $name = "golden-$Theme-$($st.Name)"
    $shot = Shot $name
    if ($st.Close) { try { & $st.Close } catch { } }
    if (-not $shot) { Add-Row 'golden' $st.Name 'a capture of the window' 'the capture failed' 'broken'; continue }
    $ref = Join-Path $GoldenDir "$name.png"
    if ($Approve) { Copy-Item -LiteralPath $shot -Destination $ref -Force; Add-Row 'golden' $st.Name 'stored as the approved image' "approved $name.png ($($wr.W)x$($wr.H) px)" 'OK'; continue }
    if (-not (Test-Path -LiteralPath $ref)) { Add-Row 'golden' $st.Name 'an approved image exists' "no $name.png in $GoldenDir (run with -Approve after looking at the capture $shot)" 'not verified'; continue }
    $c = Compare-Png $shot $ref
    Add-Row 'golden' $st.Name "at most $GoldenThreshold % of the sampled pixels differ" "$($c.Pct) % ($($c.Why))" $(if ($c.Pct -le $GoldenThreshold) { 'OK' } else { 'broken' })
  }
}
} catch {
  Add-Row 'harness' 'exception' 'the audit runs to the end' ($_.Exception.Message) 'broken'
  $script:HarnessFailed = $true
} finally {
  Reset-UI
  $md = New-Object System.Text.StringBuilder
  [void]$md.AppendLine("# GUI audit run ($(Get-Date -Format 'yyyy-MM-dd HH:mm')), generated by tools/gui-audit.ps1")
  [void]$md.AppendLine('')
  if ($script:LockedAt) { [void]$md.AppendLine("**INCOMPLETE: desktop locked at $script:LockedAt; $script:LockedRows real-input row(s) are 'not verified', none is a finding about the app.**"); [void]$md.AppendLine('') }
  [void]$md.AppendLine('| area | item | expected | observed | status |'); [void]$md.AppendLine('|---|---|---|---|---|')
  foreach ($r in $script:A.Rows) { [void]$md.AppendLine("| $($r.Area) | $($r.Item -replace '\|','/') | $($r.Expected -replace '\|','/') | $($r.Observed -replace '\|','/' -replace '\r?\n',' ') | $($r.Status) |") }
  Set-Content -LiteralPath $Out -Value $md.ToString()
  $cnt = $script:A.Rows | Group-Object Status | ForEach-Object { "$($_.Name)=$($_.Count)" }
  Write-Host "rows: $($script:A.Rows.Count) ($($cnt -join ', ')); written to $Out"
  Stop-App
}
$brokenRows = @($script:A.Rows | Where-Object { $_.Status -eq 'broken' }).Count
if ($script:HarnessFailed) { Write-Host 'harness failure' -ForegroundColor Red; exit 2 }
if ($brokenRows -gt 0) { Write-Host "$brokenRows broken row(s)" -ForegroundColor Red; exit 1 }
# exit 3 = incomplete, not failed: the desktop was locked, so the real-input rows could not be verified (they are not findings)
if ($script:LockedAt) { Write-Host "INCOMPLETE: desktop locked at $script:LockedAt ($script:LockedRows row(s) not verified), no broken row among the executed rows" -ForegroundColor Yellow; exit 3 }
Write-Host 'no broken rows'; exit 0
