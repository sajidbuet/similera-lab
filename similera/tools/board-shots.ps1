# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-20 acceptance 2 (report 55 slice A2): screenshots of the Board pane in the real window, for each theme and interface scale given, with the
# demo values (stamp "Demo values: no simulation, not the board") and with the pointer on LD0 (tooltip). Own window only (PrintWindow). Needs an
# unlocked desktop and an untouched mouse. Never touches a board.
# Usage: .\board-shots.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <folder> [-Themes dark,light] [-Scales 1.0,1.75] [-Width 2400 -Height 1350]
# Use a release build: the debug build stops at start on a PC whose largest texture side is 2048 (logo texture 2356 x 950, egui debug check).
# -Probe (GS-20b, report 55 slice A3): the cross-probe instead, on the example project led4 that a fresh settings folder creates: Pin Assignment
# open in the right pane, the Board pane in the centre, idle values (no demo values). Real clicks: the `led[0]` row (found by its UI Automation
# name), then Clear, then LD0 on the board, then LD5 (no port bit: "not connected"); one screenshot after each, the state line's board_sel and
# board_sel_bit recorded.
# -Sim (GS-21, report 55 slice B3): the board-level simulator in replay mode. -Project <dir> opens a copy of that project (else the example led4);
# -SimCmds are test-hook commands sent before Run (`board:<cmd>`, e.g. 'param=SLOW_BITS=8','run=2ms'); the script then sends `board:go`, waits
# for the run (state line board_sim_running=0, up to -SimTimeout s), and takes: the end of the run; the first output change where LD7..LD0 read
# -SimSeek (stepping with `board:step`); and an input set at 1 ms after the run (timeline line and the "changed since this run" note).
# -Serial (GS-21u, report 55 slice U), with -Sim: instead of the seek and the switch, the cursor at -SerialAt (part of the received text) and
# text sent after the run (`board:send=...`; the inputs line and the "changed since this run" note). The state line's board_serial_rx is kept.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work,
      [string[]]$Themes = @('dark', 'light'), [double[]]$Scales = @(1.0, 1.75), [int]$Width = 2400, [int]$Height = 1350, [bool]$Fold = $true, [switch]$Probe,
      [switch]$Sim, [string]$Project = '', [string[]]$SimCmds = @(), [int]$SimTimeout = 600, [int]$SimSeek = -1,
      [switch]$Serial, [string]$SerialAt = '200us', [string]$SerialSend = 'again@750us')
. "$PSScriptRoot\gui-audit-lib.ps1"
if (-not ('BoardShotNative' -as [type])) {
  Add-Type @'
using System; using System.Runtime.InteropServices;
public static class BoardShotNative {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
}
'@
}
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$rows = @()
foreach ($theme in $Themes) {
  foreach ($scale in $Scales) {
    $tag = "$theme-$([int]($scale * 100))"
    $w = Join-Path $Work $tag
    Remove-Item -LiteralPath $w -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path "$w\cfg" | Out-Null
    $script:A.Shots = $Work
    $cfgLines = @("theme=$theme", "dark=$(if ($theme -eq 'light') { 'false' } else { 'true' })", "ui_scale=$scale")
    if ($Project) {
      # a copy of the project's files (no build or run folders), opened as the last project
      New-Item -ItemType Directory -Force -Path "$w\proj" | Out-Null
      Get-ChildItem -LiteralPath $Project -File | Copy-Item -Destination "$w\proj"
      $cfgLines += "last=$w\proj"
    }
    Set-Content -LiteralPath "$w\cfg\gui.cfg" -Value $cfgLines -Encoding ascii
    $demo = if ($Probe) { 'pins,board' } elseif ($Sim) { 'board' } else { 'board_demo' }
    $null = Start-App -Exe $Exe -Cfg "$w\cfg" -State "$w\state.txt" -Inject "$w\inject.txt" -Bundle $Bundle -Suffix '(board shots)' -Demo $demo
    [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr]::Zero, 20, 10, $Width, $Height, 0x0004); Start-Sleep -Seconds 2
    Bring-Front
    if ($Sim) {
      foreach ($k in @('ctrl+b', 'ctrl+alt+b', 'ctrl+j')) { [void](Send-Key $k); Start-Sleep -Milliseconds 500 }
      Move-Mouse 5 5; Start-Sleep -Milliseconds 900
      $simState = { "t=$(State-Field 'board_sim_t') end=$(State-Field 'board_sim_end') leds=$(State-Field 'board_sim_leds') stamp=$(State-Field 'board_sim_stamp') inputs=$(State-Field 'board_sim_inputs') serial_rx=$(State-Field 'board_serial_rx') sends=$(State-Field 'board_serial_sends')" }
      $f0 = Shot "board-$tag-sim-before"
      $rows += [pscustomobject]@{ Tag = $tag; Step = 'before Run'; Shot = (Split-Path $f0 -Leaf); Sel = (& $simState) }
      foreach ($c in $SimCmds) { Hook-Line "board:$c" }
      Hook-Line 'board:go'
      $sw = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Seconds 1
      while ($sw.Elapsed.TotalSeconds -lt $SimTimeout) { if ((State-Field 'board_sim_running') -eq '0' -and [int64](State-Field 'board_sim_end') -gt 0) { break }; Start-Sleep -Milliseconds 500 }
      $rows += [pscustomobject]@{ Tag = $tag; Step = "Run ($($SimCmds -join ' ')): wall $([math]::Round($sw.Elapsed.TotalSeconds, 1)) s"; Shot = '-'; Sel = (& $simState) }
      Hook-Line 'board:end'; Start-Sleep -Milliseconds 600
      $f1 = Shot "board-$tag-sim-end"
      $rows += [pscustomobject]@{ Tag = $tag; Step = 'cursor at the end'; Shot = (Split-Path $f1 -Leaf); Sel = (& $simState) }
      if ($Serial) {
        Hook-Line "board:cursor=$SerialAt"; Start-Sleep -Milliseconds 500
        $f2 = Shot "board-$tag-sim-serial-part"
        $rows += [pscustomobject]@{ Tag = $tag; Step = "cursor at $SerialAt"; Shot = (Split-Path $f2 -Leaf); Sel = (& $simState) }
        Hook-Line "board:send=$SerialSend"; Start-Sleep -Milliseconds 500
        $f3 = Shot "board-$tag-sim-serial-send"
        $rows += [pscustomobject]@{ Tag = $tag; Step = "send $SerialSend (after the run)"; Shot = (Split-Path $f3 -Leaf); Sel = (& $simState) }
        Stop-App
        Start-Sleep -Seconds 1
        continue
      }
      if ($SimSeek -ge 0) {
        Hook-Line 'board:cursor=0'
        for ($i = 0; $i -lt 300; $i++) { Hook-Line 'board:step'; $l = State-Field 'board_sim_leds'; if ($l -and (([Convert]::ToInt32($l, 16) -band 0xff) -eq $SimSeek)) { break } }
        Start-Sleep -Milliseconds 400
        $f2 = Shot "board-$tag-sim-out$SimSeek"
        $rows += [pscustomobject]@{ Tag = $tag; Step = "Step until LD7..LD0 = $SimSeek ($($i + 1) steps)"; Shot = (Split-Path $f2 -Leaf); Sel = (& $simState) }
      }
      Hook-Line 'board:inputs=on'; Hook-Line 'board:set=sw1=1@1ms'; Start-Sleep -Milliseconds 400
      $f3 = Shot "board-$tag-sim-inputs"
      $rows += [pscustomobject]@{ Tag = $tag; Step = 'set SW1 = 1 at 1 ms (after the run)'; Shot = (Split-Path $f3 -Leaf); Sel = (& $simState) }
      Stop-App
      Start-Sleep -Seconds 1
      continue
    }
    if ($Probe) {
      # fold the left and Output panes only: Pin Assignment stays in the right pane
      foreach ($k in @('ctrl+b', 'ctrl+j')) { [void](Send-Key $k); Start-Sleep -Milliseconds 500 }
      Move-Mouse 5 5; Start-Sleep -Milliseconds 900
      $sel = { "board_sel=$(State-Field 'board_sel') board_sel_bit=$(State-Field 'board_sel_bit')" }
      $row = Find-El '^led\[0\]$'
      $ok = Click $row; Move-Mouse 5 5; Start-Sleep -Milliseconds 900
      $f1 = Shot "board-$tag-probe-row-led0"
      $rows += [pscustomobject]@{ Tag = $tag; Step = "click row led[0] (found: $([bool]$row))"; Shot = (Split-Path $f1 -Leaf); Sel = (& $sel) }
      [void](Click (Find-El '^Clear$')); Move-Mouse 5 5; Start-Sleep -Milliseconds 900
      $rows += [pscustomobject]@{ Tag = $tag; Step = 'click Clear'; Shot = '-'; Sel = (& $sel) }
      $st = Get-State
      $ppp = if ($st -match '(?:^|\s)ppp=([0-9.]+)') { [double]$Matches[1] } else { $scale }
      if ($st -match 'board_view=([-0-9.]+),([-0-9.]+),([0-9.]+)') {
        $ox = [double]$Matches[1]; $oy = [double]$Matches[2]; $s = [double]$Matches[3]
        $pt = New-Object BoardShotNative+POINT; [void][BoardShotNative]::ClientToScreen($script:A.Hwnd, [ref]$pt)
        # LD0 at board units (1203.5, 1012), LD5 at (843, 1012) (boards/nexys_a7_100/layout.json)
        foreach ($t in @(@('ld0', 1203.5), @('ld5', 843.0))) {
          $x = $pt.X + ($ox + ($t[1] + 150) * $s) * $ppp; $y = $pt.Y + ($oy + (1012 + 150) * $s) * $ppp
          Click-At $x $y; Move-Mouse 5 5; Start-Sleep -Milliseconds 900
          $f = Shot "board-$tag-probe-board-$($t[0])"
          $rows += [pscustomobject]@{ Tag = $tag; Step = "click $($t[0].ToUpper()) on the board"; Shot = (Split-Path $f -Leaf); Sel = (& $sel) }
        }
      }
      Stop-App
      Start-Sleep -Seconds 1
      continue
    }
    # fold the left, right and Output panes so the Board pane has the central area (Window menu shortcuts)
    if ($Fold) { foreach ($k in @('ctrl+b', 'ctrl+alt+b', 'ctrl+j')) { [void](Send-Key $k); Start-Sleep -Milliseconds 500 } }
    Move-Mouse 5 5; Start-Sleep -Milliseconds 900
    $f1 = Shot "board-$tag"
    # LD0: board units (1203.5, 1012) -> points via board_view, -> pixels via ppp, -> screen via the client origin
    $st = Get-State
    $ppp = if ($st -match '(?:^|\s)ppp=([0-9.]+)') { [double]$Matches[1] } else { $scale }
    $hov = '-'; $f2 = $null
    if ($st -match 'board_view=([-0-9.]+),([-0-9.]+),([0-9.]+)') {
      $ox = [double]$Matches[1]; $oy = [double]$Matches[2]; $s = [double]$Matches[3]
      $pt = New-Object BoardShotNative+POINT; [void][BoardShotNative]::ClientToScreen($script:A.Hwnd, [ref]$pt)
      $x = $pt.X + ($ox + (1203.5 + 150) * $s) * $ppp; $y = $pt.Y + ($oy + (1012 + 150) * $s) * $ppp
      Move-Mouse $x $y; Start-Sleep -Milliseconds 200; Move-Mouse ($x + 1) ($y + 1); Start-Sleep -Milliseconds 900
      $f2 = Shot "board-$tag-hover-ld0"
      $hov = State-Field 'board_hover'
      # zoomed in about the display and the LED row (wheel through the test hook; the pointer stays on the board), to read the small silk
      $zx = $pt.X + ($ox + (600 + 150) * $s) * $ppp; $zy = $pt.Y + ($oy + (960 + 150) * $s) * $ppp
      Move-Mouse $zx $zy; Start-Sleep -Milliseconds 200; Move-Mouse ($zx + 1) ($zy + 1); Start-Sleep -Milliseconds 300
      Hook-Line 'wheel:none,320'; Start-Sleep -Milliseconds 1200; Move-Mouse 5 5; Start-Sleep -Milliseconds 900
      $null = Shot "board-$tag-zoom"
    }
    $line = (Get-State) -split '\s+' | Where-Object { $_ -match '^board_(static|text|text_hidden|dynamic|build_us|frame_us)=' }
    $rows += [pscustomobject]@{ Tag = $tag; Ppp = $ppp; Shot = (Split-Path $f1 -Leaf); Hover = $hov; HoverShot = $(if ($f2) { Split-Path $f2 -Leaf } else { '-' }); State = ($line -join ' ') }
    Stop-App
    Start-Sleep -Seconds 1
  }
}
$rows | Format-Table -AutoSize | Out-String -Width 300 | Tee-Object -FilePath (Join-Path $Work 'board-shots.txt')
