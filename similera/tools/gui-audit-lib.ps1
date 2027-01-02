# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Helpers for the scripted real-input GUI audit (see README-gui-audit.md). Dot-source this file.
# Real input: SetCursorPos + mouse_event (hover first, then click) on the centre of the element's UI Automation rectangle; keys with SendInput
# when the window can be brought to the foreground, else the injection file (SIMILERA_INJECT) and the row is marked 'hook'.
# UI Automation (eframe feature "accesskit") gives every widget's name and rectangle, so no pixel coordinates are hard-coded.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W32 {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int sz);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int vk);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public KEYBDINPUT ki; public long pad; }
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort vk; public ushort scan; public uint flags; public uint time; public IntPtr extra; }
  public static string[] TopWindows(uint pid) {
    var l = new System.Collections.Generic.List<string>();
    EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid && IsWindowVisible(h)) { var t = new StringBuilder(256); GetWindowText(h, t, 256); var c = new StringBuilder(128); GetClassName(h, c, 128); l.Add(h.ToInt64() + "|" + c + "|" + t); } return true; }, IntPtr.Zero);
    return l.ToArray();
  }
  public static string[] AllTopWindows() {
    var l = new System.Collections.Generic.List<string>();
    EnumWindows((h, p) => { if (IsWindowVisible(h)) { uint q; GetWindowThreadProcessId(h, out q); var t = new StringBuilder(256); GetWindowText(h, t, 256); var c = new StringBuilder(128); GetClassName(h, c, 128); if (t.Length > 0) l.Add(h.ToInt64() + "|" + q + "|" + c + "|" + t); } return true; }, IntPtr.Zero);
    return l.ToArray();
  }
}
'@
[void][W32]::SetProcessDPIAware()

$script:A = @{ Proc = $null; Hwnd = [IntPtr]::Zero; Root = $null; Work = $null; Rows = New-Object System.Collections.ArrayList; Shots = $null; KeyMode = 'unknown'; Inject = $null; State = $null }

# 2026-12-06 (GS-18 polish round): a right Shift left down at the OS level turned every key into Shift+key and every click into a Shift+click
# (Ctrl+Z became redo, wire clicks toggled the selection) and made S6 and S7 fail; scripts now release any Shift, Ctrl or Alt that is down before
# they start and before each key they send, and count how often they had to ($script:StuckMods).
$script:StuckMods = 0
function Release-Modifiers {
  foreach ($vk in 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5) { if ([W32]::GetAsyncKeyState($vk) -band 0x8000) { [W32]::keybd_event([byte]$vk, 0, 2, [UIntPtr]::Zero); $script:StuckMods++ } }
}
function Start-App([string]$Exe, [string]$Cfg, [string]$State, [string]$Inject, [string]$Bundle, [string]$Suffix = '(audit)', [string]$Demo = '') {
  Release-Modifiers
  $env:SIMILERA_CONFIG_DIR = $Cfg; $env:SIMILERA_STATE = $State; $env:SIMILERA_INJECT = $Inject; $env:SIMILERA_BUNDLE = $Bundle; $env:SIMILERA_TITLE_SUFFIX = $Suffix
  # the first-run Check Environment window (GS-1) opens on a settings folder without first_run_done and takes the first clicks: every script starts with it OFF unless it sets SIMILERA_ALLOW_FIRST_RUN (verify-gs1-gs12 tests that window itself)
  if ($env:SIMILERA_ALLOW_FIRST_RUN) { Remove-Item Env:SIMILERA_NO_FIRST_RUN -ErrorAction SilentlyContinue } else { $env:SIMILERA_NO_FIRST_RUN = '1' }
  if ($Demo) { $env:SIMILERA_DEMO = $Demo } else { Remove-Item Env:SIMILERA_DEMO -ErrorAction SilentlyContinue }
  $p = Start-Process $Exe -PassThru
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $h = [IntPtr]::Zero
  while ($sw.Elapsed.TotalSeconds -lt 40) { $h = Main-Hwnd $p.Id; if ($h -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds 4
  $script:A.Proc = $p; $script:A.Hwnd = $h; $script:A.Inject = $Inject; $script:A.State = $State
  $script:A.Root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $p
}
# the largest visible top-level window of the process (winit also creates tiny helper windows, so MainWindowHandle can be the wrong one)
function Main-Hwnd([int]$ProcId) {
  $best = [IntPtr]::Zero; $area = 0
  foreach ($w in [W32]::TopWindows([uint32]$ProcId)) { $h = [IntPtr][int64]($w.Split('|')[0]); $r = New-Object W32+RECT; [void][W32]::GetWindowRect($h, [ref]$r); $a = ($r.R - $r.L) * ($r.B - $r.T); if ($a -gt $area) { $area = $a; $best = $h } }
  if ($area -gt 40000) { $best } else { [IntPtr]::Zero }
}
# attach to an already running instance started with the title suffix (development convenience)
function Attach-App([string]$Suffix = '(audit)', [string]$State, [string]$Inject) {
  $p = Get-Process similera -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like "*$Suffix*" } | Select-Object -First 1
  if (-not $p) { return $null }
  $h = Main-Hwnd $p.Id
  $script:A.Proc = $p; $script:A.Hwnd = $h; $script:A.Inject = $Inject; $script:A.State = $State
  $script:A.Root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $p
}
function Stop-App { if ($script:A.Proc -and -not $script:A.Proc.HasExited) { [void]$script:A.Proc.CloseMainWindow(); Start-Sleep 1; if (-not $script:A.Proc.HasExited) { $script:A.Proc.Kill() } } }

# all UI Automation elements of the app's windows (main window plus any popup windows of the same process)
function Get-Els {
  $res = New-Object System.Collections.ArrayList
  $cond = [Windows.Automation.Condition]::TrueCondition
  $col = $script:A.Root.FindAll([Windows.Automation.TreeScope]::Descendants, $cond)
  foreach ($e in $col) {
    try { $c = $e.Current; if ($c.Name -ne '' ) { [void]$res.Add([pscustomobject]@{ Sel = $(if ($c.ControlType.ProgrammaticName -eq 'ControlType.TabItem') { try { [bool]$e.GetCurrentPropertyValue([Windows.Automation.SelectionItemPattern]::IsSelectedProperty) } catch { $null } } else { $null }); Name = $c.Name; Type = $c.ControlType.ProgrammaticName.Replace('ControlType.',''); X = [int]$c.BoundingRectangle.X; Y = [int]$c.BoundingRectangle.Y; W = [int]$c.BoundingRectangle.Width; H = [int]$c.BoundingRectangle.Height; Enabled = $c.IsEnabled; Off = $c.IsOffscreen; El = $e }) } } catch {}
  }
  $res.ToArray()
}
function Names { param($els) ($els | ForEach-Object { $_.Name }) }
# ---- name drift (2026-12-04): the painted widgets got accessible names in the known-issue pass. A flow item or big button used to be found by its TOOLTIP text
# (the only text it had); its accessible name is now its LABEL, and its UIA type is a Button/RadioButton instead of Custom. Scripts keep their old patterns:
# Expand-NamePattern adds the label as an alternative, Type-Match treats Custom/Button/RadioButton as one family. Pairs generated from gui/src/main.rs
# (flow_item and big_button calls); the hamburger button is named 'Main menu' (main.rs: a11y::name(&hresp, "Main menu", true)), the tooltip says 'Menu'.
$script:NameAlias = @(
  @('Settings', 'Project and tool settings'),
  @('Add Sources', 'Create a new design source in the project folder'),
  @('Language Templates', 'Insert a code template into the open file'),
  @('Pin Assignment', 'Assign the ports of the top module to the pins of the board and write the constraints file'),
  @('Run Simulation', 'Compile and run the testbench with the bundled simulator (F5)'),
  @('Waveform Simulation', 'Drive the design from the drawn waveform and fill the output traces'),
  @('Check Design (Lint)', 'Pre-synthesis checks: latches, logic loops, multiple drivers, width and case warnings; the findings appear in Messages'),
  @('Show Schematic', 'Block diagram of the RTL design from Yosys: modules and the connections between them; click a box for its source line'),
  @('Simulate Mapped Netlist', 'Post-synthesis functional simulation: the testbench on the RTL and on the netlist Yosys makes from it, compared at the clock edges (no delays)'),
  @('Run Synthesis', 'Synthesize the design for the project''s part (F6)'),
  @('Run Implementation', 'Place and route; runs synthesis first if needed (F7)'),
  @('Reports', 'Utilization and timing of the last implementation'),
  @('Generate Bitstream', 'Write the bitstream; runs earlier steps first if needed (F8)'),
  @('Program Device', 'Detect the board and load the bitstream into its SRAM (Hardware Manager)'),
  @('New Project...', 'Create a project folder with a starter design (Ctrl+N)'),
  @('Open Project...', 'Open a folder of Verilog/SystemVerilog sources (Ctrl+O)'),
  @('Check Environment', 'Check the tools, the chip databases and the board: what is missing and what to do (Tools menu)')
)
function Expand-NamePattern([string]$Pattern) {
  if ($Pattern -eq '^Menu$') { return '^(?:Main menu|Menu)$' }
  $p = $Pattern.TrimStart('^').TrimEnd('$')
  if ($p.Length -ge 10) {
    foreach ($a in $script:NameAlias) { if ($a[1].Contains($p)) { return '(?:' + $Pattern + '|^' + [regex]::Escape($a[0]) + '$)' } }
  }
  $Pattern
}
function Type-Match([string]$Have, [string]$Want) {
  if ($Want -eq '' -or $Have -eq $Want) { return $true }
  $fam = @('Custom', 'Button', 'RadioButton')
  ($fam -contains $Want) -and ($fam -contains $Have)
}
function Find-El([string]$Pattern, [string]$Type = '', $els = $null, [int]$Index = 0) {
  $Pattern = Expand-NamePattern $Pattern
  if (-not $els) { $els = Get-Els }
  $m = @($els | Where-Object { $_.Name -match $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 })
  if ($m.Count -gt $Index) { $m[$Index] } else { $null }
}

function Move-Mouse($x, $y) { [void][W32]::SetCursorPos([int]$x, [int]$y) }
function Hover($el) { if (-not $el) { return }; Move-Mouse ($el.X + $el.W / 2) ($el.Y + $el.H / 2); Start-Sleep -Milliseconds 120; Move-Mouse ($el.X + $el.W / 2 + 1) ($el.Y + $el.H / 2 + 1); Start-Sleep -Milliseconds 150 }
function Click($el, [switch]$Right, [switch]$Double) {
  if (-not $el) { return $false }
  Bring-Front
  Hover $el
  $d = if ($Right) { 0x8 } else { 0x2 }; $u = if ($Right) { 0x10 } else { 0x4 }
  $n = if ($Double) { 2 } else { 1 }
  for ($i = 0; $i -lt $n; $i++) { [W32]::mouse_event($d, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W32]::mouse_event($u, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90 }
  Start-Sleep -Milliseconds 350
  $true
}
function Click-At($x, $y, [switch]$Right) { Bring-Front; Move-Mouse $x $y; Start-Sleep -Milliseconds 120; Move-Mouse ($x + 1) ($y + 1); Start-Sleep -Milliseconds 120; $d = if ($Right) { 0x8 } else { 0x2 }; $u = if ($Right) { 0x10 } else { 0x4 }; [W32]::mouse_event($d, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W32]::mouse_event($u, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 350 }
# put the app window above every other window without stealing activation (clicks are dropped when another window covers it); undone by Stop-App
function Make-Topmost { [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr](-1), 0, 0, 0, 0, 0x0013) }
function Clear-Topmost { [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr](-2), 0, 0, 0, 0, 0x0013) }
function Bring-Front {
  Release-Modifiers
  Make-Topmost
  $h = $script:A.Hwnd
  if ([W32]::GetForegroundWindow() -ne $h) {
    $fg = [W32]::GetForegroundWindow(); $pid2 = 0; $t1 = [W32]::GetWindowThreadProcessId($fg, [ref]$pid2); $t2 = [W32]::GetCurrentThreadId()
    Send-VK 0x12 $true; Send-VK 0x12 $false   # a lone Alt press lifts the foreground lock so SetForegroundWindow succeeds from a script
    [void][W32]::AttachThreadInput($t2, $t1, $true); [void][W32]::SetForegroundWindow($h); [void][W32]::AttachThreadInput($t2, $t1, $false)
    Start-Sleep -Milliseconds 150
  }
}
# keys: real SendInput when the window really is the foreground window (virtual-key codes); else the injection hook
$script:VK = @{ ctrl = 0x11; shift = 0x10; alt = 0x12; esc = 0x1B; enter = 0x0D; tab = 0x09; f1 = 0x70; f5 = 0x74; f6 = 0x75; f7 = 0x76; f8 = 0x77; f11 = 0x7A; up = 0x26; down = 0x28; left = 0x25; right = 0x27; space = 0x20; delete = 0x2E; '0' = 0x30; minus = 0xBD; plus = 0xBB }
function Send-VK([int]$vk, [bool]$down) { $sc = [byte][W32]::MapVirtualKey([uint32]$vk, 0); $fl = [uint32]$(if ($down) { 0 } else { 2 }); if ($vk -in 0x25,0x26,0x27,0x28,0x2E) { $fl = $fl -bor 1 }; [W32]::keybd_event([byte]$vk, $sc, $fl, [UIntPtr]::Zero) }
function Send-Key([string]$Combo) {
  # returns 'real' or 'hook'
  Bring-Front
  $parts = $Combo.ToLower().Split('+'); $mods = @(); $key = $parts[-1]; if ($parts.Count -gt 1) { $mods = $parts[0..($parts.Count - 2)] }
  $vk = $null; if ($script:VK.ContainsKey($key)) { $vk = $script:VK[$key] } elseif ($key.Length -eq 1) { $vk = [int][char]$key.ToUpper() }
  if ([W32]::GetForegroundWindow() -eq $script:A.Hwnd -and $vk) {
    foreach ($m in $mods) { Send-VK $script:VK[$m] $true }
    Send-VK $vk $true; Send-VK $vk $false
    foreach ($m in $mods) { Send-VK $script:VK[$m] $false }
    Start-Sleep -Milliseconds 400
    return 'real'
  }
  Set-Content -LiteralPath $script:A.Inject -Value $Combo -Encoding ascii; Start-Sleep -Milliseconds 600
  'hook'
}
function Hook-Line([string]$Line) { Set-Content -LiteralPath $script:A.Inject -Value $Line -Encoding ascii; Start-Sleep -Milliseconds 600 }

function Get-State { if (Test-Path -LiteralPath $script:A.State) { Get-Content -LiteralPath $script:A.State -Raw } else { '' } }
function State-Field([string]$Name) { $s = Get-State; if ($s -match "(?:^|\s)$([regex]::Escape($Name))=(\S+)") { $Matches[1] } else { $null } }
function Win-Rect { $r = New-Object W32+RECT; [void][W32]::GetWindowRect($script:A.Hwnd, [ref]$r); [pscustomobject]@{ L = $r.L; T = $r.T; R = $r.R; B = $r.B; W = $r.R - $r.L; H = $r.B - $r.T; Zoomed = [W32]::IsZoomed($script:A.Hwnd); Iconic = [W32]::IsIconic($script:A.Hwnd) } }
# screen pixel of the top-left of the client area: egui's window points start there (the window rectangle also holds the invisible resize borders, 12 px off
# screen on a maximized window; S7 found clicks 10 px too high when grid points were mapped from the window rectangle)
function Client-Origin { $q = New-Object W32+POINT; [void][W32]::ClientToScreen($script:A.Hwnd, [ref]$q); [pscustomobject]@{ X = $q.X; Y = $q.Y } }
function Topmost { (([int64][W32]::GetWindowLongPtr($script:A.Hwnd, -20)) -band 0x8) -ne 0 }

# round 3 (2026-12-05): verify-schematic was SKIPPED in two regression runs ('captures came out blank'): the window had not painted a frame that PrintWindow could read
# (an egui window repaints only on input/animation; in a Remote Desktop session the first PrintWindow after a view change can return a flat bitmap). Shot now checks the
# bitmap itself (distinct colours on a 20 x 20 grid of sample points; a blank capture has 1) and retries up to 4 times: restore the window if it is minimised, bring it
# to the front, move the mouse inside the window (one repaint), wait for the frame, and use PrintWindow flag 2 (PW_RENDERFULLCONTENT) then flag 0 as an alternative.
# NEVER CopyFromScreen (it would capture other windows). The last attempt is saved even when it is still blank, so the caller's own blank check keeps working.
function Bmp-Colours($bmp) {
  $set = New-Object 'System.Collections.Generic.HashSet[int]'
  for ($i = 0; $i -lt 20; $i++) { for ($j = 0; $j -lt 20; $j++) { $x = [int](($bmp.Width - 1) * ($i + 0.5) / 20); $y = [int](($bmp.Height - 1) * ($j + 0.5) / 20); [void]$set.Add($bmp.GetPixel($x, $y).ToArgb()) } }
  $set.Count
}
function Shot([string]$Name) {
  $bmp = $null
  foreach ($attempt in 1..4) {
    if ($bmp) { $bmp.Dispose(); $bmp = $null }
    if ($attempt -gt 1) {
      if ([W32]::IsIconic($script:A.Hwnd)) { [void][W32]::ShowWindow($script:A.Hwnd, 9) }
      try { Bring-Front } catch {}
      $wr = New-Object W32+RECT; [void][W32]::GetWindowRect($script:A.Hwnd, [ref]$wr)
      try { Move-Mouse ($wr.L + 200) ($wr.T + 200); Start-Sleep -Milliseconds 150; Move-Mouse ($wr.L + 203) ($wr.T + 203) } catch {}
      Start-Sleep -Milliseconds 800
    }
    $r = New-Object W32+RECT; [void][W32]::GetWindowRect($script:A.Hwnd, [ref]$r)
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp)
    $flag = if ($attempt -eq 3) { 0 } else { 2 }
    $dc = $g.GetHdc(); [void][W32]::PrintWindow($script:A.Hwnd, $dc, $flag); $g.ReleaseHdc($dc); $g.Dispose()
    if ((Bmp-Colours $bmp) -gt 12) { break }
  }
  $f = Join-Path $script:A.Shots (($Name -replace '[^A-Za-z0-9_.-]+', '-') + ".png"); try { $bmp.Save($f) } catch { $f = $null }; $bmp.Dispose(); $f
}
# windows owned by the app process other than the main one (native dialogs, popups): their titles
function Extra-Windows { $m = $script:A.Hwnd.ToInt64(); @([W32]::TopWindows([uint32]$script:A.Proc.Id) | Where-Object { $h = [IntPtr][int64]($_.Split('|')[0]); $r = New-Object W32+RECT; [void][W32]::GetWindowRect($h, [ref]$r); (-not $_.StartsWith("$m|")) -and (($r.R - $r.L) * ($r.B - $r.T)) -gt 2000 }) }
function Close-Extra { foreach ($w in Extra-Windows) { $h = [IntPtr][int64]($w.Split('|')[0]); [void][W32]::PostMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }; Start-Sleep -Milliseconds 300 }

# ---- lock awareness (2026-12-05): while the Windows desktop is locked (or the RDP session is disconnected) SendInput clicks and
# keys do not reach the app, so every row that needs real input would be recorded as 'broken' (or as a vacuous 'OK'): that is not
# a finding about the app. The input desktop must be 'Default' for a real-input row to count.
if (-not ('AuditLockNative' -as [type])) {
  Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class AuditLockNative {
  [DllImport("user32.dll", SetLastError = true)] public static extern IntPtr OpenInputDesktop(uint dwFlags, bool fInherit, uint dwDesiredAccess);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool CloseDesktop(IntPtr hDesktop);
  [DllImport("user32.dll", EntryPoint = "GetUserObjectInformationW", SetLastError = true)] public static extern bool GetUserObjectInformation(IntPtr h, int nIndex, byte[] pv, uint nLength, out uint lpnLengthNeeded);
  public static string InputDesktopName() {
    IntPtr h = OpenInputDesktop(0, false, 0x0100);
    if (h == IntPtr.Zero) return "";
    try { uint need; byte[] buf = new byte[256]; if (!GetUserObjectInformation(h, 2, buf, (uint)buf.Length, out need)) return "?"; return Encoding.Unicode.GetString(buf, 0, (int)Math.Max(0, (int)need - 2)); }
    finally { CloseDesktop(h); }
  }
}
'@
}
$script:LockedAt = $null
$script:LockedRows = 0
# $true when real input cannot reach the app right now (the input desktop is not 'Default')
function Test-InputDesktopLocked {
  try { $n = [AuditLockNative]::InputDesktopName() } catch { $n = 'Default' }
  if ($n -ne 'Default') { if (-not $script:LockedAt) { $script:LockedAt = Get-Date -Format 'HH:mm' }; return $true }
  # measured 2026-12-08: with the lock screen up the input desktop can still be named Default; the window under the screen centre is then the
  # lock screen's LockScreenBackstopFrame (explorer), and real clicks never reach the app
  try {
    if (-not ('AuditLockFrame' -as [type])) { Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; using System.Text; public static class AuditLockFrame { public struct P { public int X; public int Y; } [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll")] static extern int GetSystemMetrics(int i); public static string AtCentre() { P p; p.X = GetSystemMetrics(0) / 2; p.Y = GetSystemMetrics(1) / 2; var sb = new StringBuilder(256); GetClassName(WindowFromPoint(p), sb, 256); return sb.ToString(); } }' }
    if ([AuditLockFrame]::AtCentre() -eq 'LockScreenBackstopFrame') { if (-not $script:LockedAt) { $script:LockedAt = Get-Date -Format 'HH:mm' }; return $true }
  } catch {}
  return $false
}
function Add-Row([string]$Area, [string]$Item, [string]$Expected, [string]$Observed, [string]$Status) {
  # a row that needs real input is 'not verified' (never 'broken' or a vacuous 'OK') while the desktop is locked;
  # hook rows ('OK (hook)': the app's own test hook) and the harness rows are unaffected
  if (($Status -eq 'OK' -or $Status -eq 'broken') -and $Area -ne 'harness' -and $Area -ne 'start' -and (Test-InputDesktopLocked)) {
    $Observed = "not verified: desktop locked at $script:LockedAt (the row would have been '$Status'; observed: $Observed)"
    $Status = 'not verified'; $script:LockedRows++
  }
  [void]$script:A.Rows.Add([pscustomobject]@{ Area = $Area; Item = $Item; Expected = $Expected; Observed = $Observed; Status = $Status })
  Write-Host ("[{0}] {1} | {2} -> {3}" -f $Status, $Area, $Item, $Observed)
}
# a real-input step that is not even attempted while the desktop is locked (fast path: no sleeps, no clicks)
function Add-LockedRow([string]$Area, [string]$Item, [string]$Expected) {
  [void](Test-InputDesktopLocked)
  $script:LockedRows++
  Add-Row $Area $Item $Expected "not verified: desktop locked at $script:LockedAt (step not attempted)" 'not verified'
}
function Names-Set($els) { $h = @{}; foreach ($e in $els) { $h["$($e.Type)|$($e.Name)"] = $e }; $h }
# what changed in the UI tree between two snapshots (names that appeared / disappeared), short
function Diff-Names($before, $after) {
  $b = Names-Set $before; $a = Names-Set $after
  $new = @($a.Keys | Where-Object { -not $b.ContainsKey($_) } | ForEach-Object { $_.Split('|', 2)[1] } | Select-Object -First 8)
  $gone = @($b.Keys | Where-Object { -not $a.ContainsKey($_) } | ForEach-Object { $_.Split('|', 2)[1] } | Select-Object -First 8)
  [pscustomobject]@{ New = $new; Gone = $gone }
}

# DEC-135: the controls of a waveform pane are behind its "..." button (Waveform controls). Opens the panel when it is closed; nothing to do in a
# maximized pane, where the controls are always shown.
function Open-WaveControls {
    if (Find-El '^Zoom in$') { return }
    $b = Find-El '^(Waveform controls|More waveform controls)$'
    if ($b) { [void](Click $b); Start-Sleep -Milliseconds 600 }
}
# A control of the panel, for example Wave-Control '^Export image'
function Wave-Control([string]$Pattern) { Open-WaveControls; Find-El $Pattern }
# Opens one of its menus (Display, Markers, Find, Add signals, Radix) and returns the item, for example Wave-MenuItem '^Display$' '^Style\.\.\.$'
function Wave-MenuItem([string]$Menu, [string]$Item) {
    Open-WaveControls
    $i = Find-El $Item; if ($i) { return $i }
    $m = Find-El $Menu; if ($m) { [void](Click $m); Start-Sleep -Milliseconds 500 }
    Find-El $Item
}
