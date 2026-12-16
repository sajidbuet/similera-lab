# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Helpers of the scheduled regression (scheduled-regression.ps1, regression-status.ps1, setup-scheduled-regression.ps1).
# Compatible with Windows PowerShell 5.1 and PowerShell 7 (no ternary, no ??, no &&). Dot-source it: . .\regression-lib.ps1
# The regression is REPORT ONLY: nothing here edits code, commits, pushes or touches `main`; it writes only inside the folders named below.

$script:RegRoot   = 'C:\Research'
$script:LogsRoot  = 'C:\Research\regression-logs'      # one folder per run + latest.txt + history.csv + run.lock
$script:ToolsDir  = 'C:\Research\regression-tools'     # stable copies of the scheduler scripts (the task points here)
$script:SrcRepo   = 'C:\Research\similera-p1'          # the repository that owns the dedicated worktree (shared object store)
$script:Wt        = 'C:\Research\similera-reg'         # the dedicated worktree, detached at origin/feature/p1-core
$script:TargetDir = 'C:\Research\similera-reg-target'  # its own cargo target folder (development sessions are not disturbed)
$script:BundleDir = 'C:\Research\regression-bundle'    # stable copy of the tool bundle, kept between windows
$script:EndAll    = [datetime]'2026-12-07T07:00:00'    # no run starts at or after this moment (Monday 07:00)
$script:Branch    = 'feature/p1-core'

# ---- native helpers: desktop availability, user idle time, sleep prevention ---------------------------------------------------------
if (-not ('RegNative' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class RegNative {
  [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
  [DllImport("user32.dll", SetLastError = true)] public static extern IntPtr OpenInputDesktop(uint dwFlags, bool fInherit, uint dwDesiredAccess);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool CloseDesktop(IntPtr hDesktop);
  [DllImport("user32.dll", EntryPoint = "GetUserObjectInformationW", SetLastError = true)] public static extern bool GetUserObjectInformation(IntPtr h, int nIndex, byte[] pvInfo, uint nLength, out uint lpnLengthNeeded);
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
  [DllImport("kernel32.dll")] public static extern uint GetTickCount();
  [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint esFlags);
  [DllImport("kernel32.dll")] public static extern bool ProcessIdToSessionId(uint dwProcessId, out uint pSessionId);
  [DllImport("wtsapi32.dll", SetLastError = true)] public static extern bool WTSQuerySessionInformation(IntPtr hServer, int sessionId, int wtsInfoClass, out IntPtr ppBuffer, out int pBytesReturned);
  [DllImport("wtsapi32.dll")] public static extern void WTSFreeMemory(IntPtr pMemory);
  // 0 = the input desktop is "Default" (unlocked, interactive); otherwise a short reason
  public static string InputDesktopName() {
    IntPtr h = OpenInputDesktop(0, false, 0x0100);
    if (h == IntPtr.Zero) return "";
    try {
      uint need; byte[] buf = new byte[256];
      if (!GetUserObjectInformation(h, 2, buf, (uint)buf.Length, out need)) return "?";
      return Encoding.Unicode.GetString(buf, 0, (int)Math.Max(0, (int)need - 2));
    } finally { CloseDesktop(h); }
  }
  public static int ConnectState(int sessionId) {
    IntPtr p; int n;
    if (!WTSQuerySessionInformation(IntPtr.Zero, sessionId, 8, out p, out n)) return -1;
    try { return Marshal.ReadInt32(p); } finally { WTSFreeMemory(p); }
  }
  public static double IdleSeconds() {
    LASTINPUTINFO l = new LASTINPUTINFO(); l.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
    if (!GetLastInputInfo(ref l)) return -1;
    return ((uint)(GetTickCount() - l.dwTime)) / 1000.0;
  }
}
'@
}

# ---- windows ------------------------------------------------------------------------------------------------------------------------
# Night 23:00-07:00 and Day 09:00-17:00, every day; nothing at or after $EndAll. Returns the window containing $Now or $null.
function Get-RegWindow([datetime]$Now) {
  $cands = @()
  foreach ($off in -1, 0) {
    $d = $Now.Date.AddDays($off)
    $cands += [pscustomobject]@{ Name = 'Night'; Start = $d.AddHours(23); End = $d.AddHours(31) }
  }
  $cands += [pscustomobject]@{ Name = 'Day'; Start = $Now.Date.AddHours(9); End = $Now.Date.AddHours(17) }
  foreach ($c in $cands) {
    if ($c.Start -ge $script:EndAll) { continue }
    $end = $c.End; if ($end -gt $script:EndAll) { $end = $script:EndAll }
    if ($Now -ge $c.Start -and $Now -lt $end) { return [pscustomobject]@{ Name = $c.Name; Start = $c.Start; End = $end } }
  }
  return $null
}
function Get-NextRegStart([datetime]$Now) {
  $best = $null
  for ($k = 0; $k -le 8; $k++) {
    foreach ($h in 9, 23) {
      $t = $Now.Date.AddDays($k).AddHours($h)
      if ($t -gt $Now -and $t -lt $script:EndAll -and (-not $best -or $t -lt $best)) { $best = $t }
    }
  }
  return $best
}

# ---- logging and status -------------------------------------------------------------------------------------------------------------
$script:RunDir = $null; $script:St = $null
function Write-RLog([string]$Msg) {
  $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $Msg
  Write-Host $line
  if ($script:RunDir) { Add-Content -LiteralPath (Join-Path $script:RunDir 'run.log') -Value $line -Encoding utf8 }
}
function Save-Status {
  if (-not $script:RunDir -or -not $script:St) { return }
  $script:St.updated = (Get-Date).ToString('s')
  $win = $script:St.window
  if ($win -and $win.end) { $script:St.etaWindowEnd = $win.end }
  $tmp = Join-Path $script:RunDir 'status.json.tmp'
  ($script:St | ConvertTo-Json -Depth 8) | Set-Content -LiteralPath $tmp -Encoding utf8
  Move-Item -LiteralPath $tmp -Destination (Join-Path $script:RunDir 'status.json') -Force
}
function Add-Count([string]$Status) {
  switch ($Status) { 'PASS' { $script:St.counts.pass++ } 'FAIL' { $script:St.counts.fail++ } 'WARN' { $script:St.counts.warn++ } default { $script:St.counts.skip++ } }
}

# ---- processes: run with a timeout, kill the whole tree on timeout or at the window end --------------------------------------------
function Secs-ToWindowEnd { if ($script:WindowEnd) { return [int](($script:WindowEnd - (Get-Date)).TotalSeconds) } else { return 86400 } }
$script:Kids = New-Object System.Collections.Generic.List[int]
function Stop-Tree([int]$ProcId) { try { & taskkill.exe /PID $ProcId /T /F 2>&1 | Out-Null } catch {} }
function Stop-AllKids { foreach ($k in @($script:Kids)) { Stop-Tree $k }; $script:Kids.Clear() }
# returns @{ Exit; TimedOut; Log; Skipped }
function Invoke-Proc([string]$File, [string]$ArgLine, [string]$WorkDir, [string]$LogFile, [int]$TimeoutSec = 600, [switch]$Merge) {
  $left = (Secs-ToWindowEnd) - 30
  if ($left -lt 20) { return @{ Exit = -1; TimedOut = $false; Log = $LogFile; Skipped = 'window end' } }
  $to = [Math]::Min($TimeoutSec, $left)
  $o = "$LogFile.out"; $e = "$LogFile.err"
  $sp = @{ FilePath = $File; PassThru = $true; NoNewWindow = $true; RedirectStandardOutput = $o; RedirectStandardError = $e }
  if ($ArgLine) { $sp.ArgumentList = $ArgLine }
  if ($Merge) {   # stdout and stderr into ONE file in their real order (cargo prints its 'Running <suite>' lines on stderr)
    $sp = @{ FilePath = 'cmd.exe'; PassThru = $true; NoNewWindow = $true; ArgumentList = ('/s /c "' + '"' + $File + '" ' + $ArgLine + ' > "' + $o + '" 2>&1"') }
  }
  if ($WorkDir) { $sp.WorkingDirectory = $WorkDir }
  $p = Start-Process @sp
  $null = $p.Handle   # cache the handle NOW: in Windows PowerShell 5.1 ExitCode is $null for every -PassThru process otherwise (measured: 40 of 40 null)
  [void]$script:Kids.Add($p.Id)
  # wait in 2 s slices: peak working set of the process tree (sum over the process and its descendants) is sampled on the way
  $deadline = (Get-Date).AddSeconds($to); $done = $false; $peak = 0.0
  while ($true) {
    if ($p.WaitForExit(2000)) { $done = $true; break }
    try {
      $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, WorkingSetSize -ErrorAction Stop
      $ids = New-Object 'System.Collections.Generic.HashSet[uint32]'; [void]$ids.Add([uint32]$p.Id)
      do { $n = $ids.Count; foreach ($q in $all) { if ($ids.Contains([uint32]$q.ParentProcessId)) { [void]$ids.Add([uint32]$q.ProcessId) } } } while ($ids.Count -ne $n)
      $sum = 0.0; foreach ($q in $all) { if ($ids.Contains([uint32]$q.ProcessId)) { $sum += [double]$q.WorkingSetSize } }
      if ($sum / 1MB -gt $peak) { $peak = $sum / 1MB }
    } catch {}
    if ((Get-Date) -ge $deadline) { break }
  }
  $timedOut = $false
  if (-not $done) { $timedOut = $true; Stop-Tree $p.Id; [void]$p.WaitForExit(5000) }
  else { $p.WaitForExit() }   # flush the async output
  $code = $null; try { $p.Refresh(); $code = $p.ExitCode } catch {}; if ($null -eq $code) { $code = -1 }
  [void]$script:Kids.Remove($p.Id)
  $txt = ''
  if (Test-Path -LiteralPath $o) { $txt += (Get-Content -LiteralPath $o -Raw -ErrorAction SilentlyContinue) }
  if (Test-Path -LiteralPath $e) { $eerr = Get-Content -LiteralPath $e -Raw -ErrorAction SilentlyContinue; if ($eerr) { $txt += "`n--- stderr ---`n" + $eerr } }
  Set-Content -LiteralPath $LogFile -Value $txt -Encoding utf8
  Remove-Item -LiteralPath $o, $e -Force -ErrorAction SilentlyContinue
  return @{ Exit = $code; TimedOut = $timedOut; Log = $LogFile; Skipped = $null; PeakMB = [math]::Round($peak) }
}

# ---- steps --------------------------------------------------------------------------------------------------------------------------
# $Body returns @{ Status = 'PASS'|'FAIL'|'SKIP'; Note = '...'; Exit = <int> }  (an exception is a FAIL)
function Invoke-Step([string]$Name, [scriptblock]$Body) {
  $rec = [ordered]@{ name = $Name; status = 'RUNNING'; started = (Get-Date).ToString('s'); ended = $null; seconds = 0; exit = $null; note = ''; log = '' }
  [void]$script:St.steps.Add($rec)
  $script:St.current = @{ step = $Name; started = $rec.started }
  Save-Status
  Write-RLog "STEP $Name ..."
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $r = $null
  try { $r = & $Body } catch { $r = @{ Status = 'FAIL'; Note = "exception: $($_.Exception.Message)"; Exit = $null } }
  if (-not $r -or -not $r.Status) { $r = @{ Status = 'FAIL'; Note = 'the step returned no result'; Exit = $null } }
  $sw.Stop()
  $rec.status = $r.Status; $rec.ended = (Get-Date).ToString('s'); $rec.seconds = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  $rec.exit = $r.Exit; $rec.note = [string]$r.Note; if ($r.Log) { $rec.log = [string]$r.Log }; if ($r.PeakMB) { $rec.peakMB = $r.PeakMB }
  Add-Count $r.Status
  $script:St.current = $null
  Save-Status
  Write-RLog ("STEP {0}: {1} ({2} s){3}" -f $Name, $r.Status, $rec.seconds, $(if ($rec.note) { ' - ' + $rec.note } else { '' }))
  return $r
}

# ---- desktop and user activity --------------------------------------------------------------------------------------------------------
function Test-Desktop {
  $sid = [uint32]0
  [void][RegNative]::ProcessIdToSessionId([uint32]$PID, [ref]$sid)
  if ($sid -eq 0) { return @{ Available = $false; Reason = 'session 0 (not an interactive session)' } }
  $st = [RegNative]::ConnectState([int]$sid)
  if ($st -ne 0) { return @{ Available = $false; Reason = "session ${sid} is not Active (WTS state ${st}: disconnected or locked out)" } }
  $name = [RegNative]::InputDesktopName()
  if ($name -eq '') { return @{ Available = $false; Reason = 'the input desktop is not accessible (lock screen)' } }
  if ($name -ne 'Default') { return @{ Available = $false; Reason = "the input desktop is '$name', not 'Default'" } }
  return @{ Available = $true; Reason = "session $sid active, input desktop Default" }
}
function Get-IdleSeconds { return [RegNative]::IdleSeconds() }
# waits until the user has been idle for $MinIdle seconds (for at most $MaxWait seconds); returns $true when idle
function Wait-UserIdle([int]$MinIdle = 60, [int]$MaxWait = 600) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($true) {
    $idle = Get-IdleSeconds
    if ($idle -lt 0 -or $idle -ge $MinIdle) { return $true }
    if ($sw.Elapsed.TotalSeconds -ge $MaxWait) { return $false }
    if ((Secs-ToWindowEnd) -lt 120) { return $false }
    Start-Sleep -Seconds 10
  }
}

# ---- lock file ----------------------------------------------------------------------------------------------------------------------
function Get-LockInfo {
  $f = Join-Path $script:LogsRoot 'run.lock'
  if (-not (Test-Path -LiteralPath $f)) { return $null }
  try { $j = Get-Content -LiteralPath $f -Raw | ConvertFrom-Json } catch { return $null }
  $alive = $false
  if ($j -and $j.pid) { $pr = Get-Process -Id ([int]$j.pid) -ErrorAction SilentlyContinue; if ($pr) { $alive = $true } }
  return [pscustomobject]@{ Pid = $j.pid; Started = $j.started; Run = $j.run; Alive = $alive }
}
function Enter-Lock([string]$RunId) {
  $f = Join-Path $script:LogsRoot 'run.lock'
  $li = Get-LockInfo
  if ($li -and $li.Alive) { return $false }
  @{ pid = $PID; started = (Get-Date).ToString('s'); run = $RunId } | ConvertTo-Json | Set-Content -LiteralPath $f -Encoding ascii
  return $true
}
function Exit-Lock { Remove-Item -LiteralPath (Join-Path $script:LogsRoot 'run.lock') -Force -ErrorAction SilentlyContinue }

# ---- git (the repository's .git may be owned by Administrators: a per-command exception, never the global configuration) ------------
function Git-Args([string[]]$A) { return @('-c', 'safe.directory=C:/Research/similera-p1', '-c', 'safe.directory=C:/Research/similera-reg') + $A }
function Find-Pwsh { $c = Get-Command pwsh.exe -ErrorAction SilentlyContinue; if ($c) { return $c.Source }; return (Get-Command powershell.exe).Source }
function Find-Git { $c = Get-Command git.exe -ErrorAction SilentlyContinue; if ($c) { return $c.Source }; return 'git.exe' }
function Sha256File([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLower() }
function Add-ToolPath {
  foreach ($d in @("$env:USERPROFILE\scoop\apps\rustup-gnu\current\.cargo\bin", "$env:USERPROFILE\.cargo\bin", "$env:USERPROFILE\scoop\apps\mingw\current\bin", "$env:USERPROFILE\scoop\shims")) {
    if ((Test-Path -LiteralPath $d) -and (($env:PATH -split ';') -notcontains $d)) { $env:PATH = "$d;$env:PATH" }
  }
}



