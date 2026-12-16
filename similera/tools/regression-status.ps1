# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Progress of the scheduled regression in one screen (read only; changes nothing).
#   powershell -File regression-status.ps1                 the latest run: active or not, window, current step, counts, commit, last log lines, next start
#   powershell -File regression-status.ps1 -Follow         the same, refreshed every 5 s (Ctrl+C to stop)
#   powershell -File regression-status.ps1 -Tail 40        more log lines (default 15)
#   powershell -File regression-status.ps1 -History        table of all past runs (history.csv)
#   powershell -File regression-status.ps1 -Open           open the log folder in Explorer
#   powershell -File regression-status.ps1 -Run 2026-12-05_2300   a specific run instead of the latest
param([switch]$Follow, [int]$Tail = 15, [switch]$History, [switch]$Open, [string]$Run = '')
$ErrorActionPreference = 'SilentlyContinue'
$here = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
. (Join-Path $here 'regression-lib.ps1')

function Fmt-Span([TimeSpan]$t) { if ($t.TotalSeconds -lt 0) { return 'ended' }; return ('{0}h {1:00}m' -f [int][Math]::Floor($t.TotalHours), $t.Minutes) }
function Show-Status {
  $now = Get-Date
  Write-Host ("SIMILERA scheduled regression - {0}" -f $now.ToString('ddd yyyy-MM-dd HH:mm:ss')) -ForegroundColor Cyan
  $lock = Get-LockInfo
  if ($lock -and $lock.Alive) { Write-Host ("A run is ACTIVE: {0} (pid {1}, started {2})" -f $lock.Run, $lock.Pid, $lock.Started) -ForegroundColor Green }
  elseif ($lock) { Write-Host ("No run is active (stale lock of {0}, pid {1} is gone)" -f $lock.Run, $lock.Pid) -ForegroundColor Yellow }
  else { Write-Host 'No run is active.' }
  $w = Get-RegWindow $now
  if ($w) { Write-Host ("Window now: {0} {1} -> {2}  (ends in {3})" -f $w.Name, $w.Start.ToString('ddd HH:mm'), $w.End.ToString('ddd HH:mm'), (Fmt-Span ($w.End - $now))) }
  else { Write-Host 'Window now: none (outside Night 23:00-07:00 and Day 09:00-17:00).' }
  $next = Get-NextRegStart $now
  if ($next) { Write-Host ("Next scheduled start: {0}  (in {1}); the last window ends {2}" -f $next.ToString('ddd yyyy-MM-dd HH:mm'), (Fmt-Span ($next - $now)), $script:EndAll.ToString('ddd yyyy-MM-dd HH:mm')) }
  else { Write-Host ("No further window: the schedule ended {0}." -f $script:EndAll.ToString('ddd yyyy-MM-dd HH:mm')) }
  $t = Get-ScheduledTask -TaskName 'SimileraRegression*'
  if ($t) { foreach ($x in $t) { $i = Get-ScheduledTaskInfo -TaskName $x.TaskName; Write-Host ("Task {0}: {1}; last run {2}, last result {3}, next run {4}" -f $x.TaskName, $x.State, $i.LastRunTime, $i.LastTaskResult, $i.NextRunTime) } }
  else { Write-Host 'Scheduled tasks SimileraRegression-* are not registered (run setup-scheduled-regression.ps1).' -ForegroundColor Yellow }
  Write-Host ''
  $dir = $null
  if ($Run) { $dir = Join-Path $script:LogsRoot $Run }
  elseif (Test-Path -LiteralPath (Join-Path $script:LogsRoot 'latest.txt')) { $dir = (Get-Content -LiteralPath (Join-Path $script:LogsRoot 'latest.txt') -TotalCount 1).Trim() }
  if (-not $dir -or -not (Test-Path -LiteralPath $dir)) { Write-Host 'No run folder yet (C:\Research\regression-logs is empty).'; return }
  $sf = Join-Path $dir 'status.json'
  if (-not (Test-Path -LiteralPath $sf)) { Write-Host "Run folder $dir has no status.json yet."; return }
  $s = Get-Content -LiteralPath $sf -Raw | ConvertFrom-Json
  Write-Host ("Run {0}: {1}{2}" -f $s.run, $s.state, $(if ($s.quick) { ' (quick mode)' } else { '' })) -ForegroundColor Cyan
  Write-Host ("  window {0}: {1} -> {2}; started {3}; updated {4}" -f $s.window.name, $s.window.start, $s.window.end, $s.started, $s.updated)
  Write-Host ("  commit {0} {1}" -f $(if ($s.commit.Length -ge 10) { $s.commit.Substring(0, 10) } else { $s.commit }), $s.commitSubject)
  Write-Host ("  source {0}" -f $s.source)
  $warnN = 0; if ($s.counts.PSObject.Properties['warn']) { $warnN = [int]$s.counts.warn }
  Write-Host ("  PASS {0}   FAIL {1}   SKIP {2}   WARN {3}" -f $s.counts.pass, $s.counts.fail, $s.counts.skip, $warnN) -ForegroundColor $(if ($s.counts.fail -gt 0) { 'Red' } else { 'Green' })
  if ($s.current) { $el = $now - [datetime]$s.current.started; Write-Host ("  current step: {0} (running {1:N0} s)" -f $s.current.step, $el.TotalSeconds) -ForegroundColor Yellow }
  if ($s.window.end -and $s.state -eq 'running') { Write-Host ("  time until the window ends: {0}" -f (Fmt-Span ([datetime]$s.window.end - $now))) }
  Write-Host ("  desktop at the GUI check: {0}" -f $s.desktop)
  $steps = @($s.steps)
  if ($steps.Count -gt 0) {
    Write-Host '  steps (last 12):'
    foreach ($st in ($steps | Select-Object -Last 12)) {
      $col = switch ($st.status) { 'PASS' { 'Green' } 'FAIL' { 'Red' } 'SKIP' { 'DarkYellow' } 'WARN' { 'Yellow' } default { 'Yellow' } }
      $note = [string]$st.note; if ($note.Length -gt 70) { $note = $note.Substring(0, 67) + '...' }
      Write-Host ("    {0,-5} {1,6} s  {2}  {3}" -f $st.status, $st.seconds, $st.name, $note) -ForegroundColor $col
    }
  }
  $fails = @($steps | Where-Object { $_.status -eq 'FAIL' })
  if ($fails.Count -gt 0) { Write-Host '  FAILED steps:' -ForegroundColor Red; foreach ($f in $fails) { Write-Host ("    {0}: {1}  [{2}]" -f $f.name, $f.note, $f.log) -ForegroundColor Red } }
  Write-Host ''
  Write-Host ("Last {0} log lines ({1}):" -f $Tail, (Join-Path $dir 'run.log'))
  if (Test-Path -LiteralPath (Join-Path $dir 'run.log')) { Get-Content -LiteralPath (Join-Path $dir 'run.log') -Tail $Tail | ForEach-Object { Write-Host "  $_" } }
  $sm = Join-Path $dir 'summary.md'
  Write-Host ''
  if (Test-Path -LiteralPath $sm) { Write-Host "Summary: $sm" } else { Write-Host 'Summary: not written yet (written when the run ends).' }
}

if ($Open) { Start-Process explorer.exe $script:LogsRoot; return }
if ($History) {
  $h = Join-Path $script:LogsRoot 'history.csv'
  if (Test-Path -LiteralPath $h) { Import-Csv -LiteralPath $h | Format-Table run, window, commit, state, pass, fail, skip -AutoSize | Out-String -Width 200 | Write-Host }
  else { Write-Host 'No history yet (history.csv is written when a run ends).' }
  return
}
if ($Follow) { while ($true) { Clear-Host; Show-Status; Start-Sleep -Seconds 5 } } else { Show-Status }
