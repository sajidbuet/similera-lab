# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Sets up the scheduled regression: stable copies of the scripts in C:\Research\regression-tools, the dedicated worktree C:\Research\similera-reg,
# and TWO scheduled tasks for the CURRENT USER (normal privileges, "run only when the user is logged on"):
#   SimileraRegression-Night   daily 23:00 (ends 07:00)      SimileraRegression-Day   daily 09:00 (ends 17:00)
# Both stop being triggered after Monday 2026-12-07 07:00 (trigger EndBoundary) and the script exits at once after that moment as a second guard.
#   powershell -File setup-scheduled-regression.ps1            create (or replace) the two tasks
#   powershell -File setup-scheduled-regression.ps1 -Remove    remove the two tasks (the scripts, logs and worktree stay)
# Only these two tasks are created; nothing else on the system is changed except the folders named above.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'regression-lib.ps1')
$names = 'SimileraRegression-Night', 'SimileraRegression-Day'

if ($Remove) {
  foreach ($n in $names) { if (Get-ScheduledTask -TaskName $n -ErrorAction SilentlyContinue) { Unregister-ScheduledTask -TaskName $n -Confirm:$false; Write-Host "removed task $n" } else { Write-Host "task $n is not registered" } }
  return
}

# 1. folders and stable copies of the scheduler scripts (the task points at the copies, so edits in a development worktree cannot break a window)
New-Item -ItemType Directory -Force -Path $script:LogsRoot, $script:ToolsDir | Out-Null
foreach ($f in 'scheduled-regression.ps1', 'regression-lib.ps1', 'regression-status.ps1') {
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination (Join-Path $script:ToolsDir $f) -Force
  Write-Host ("copied {0} -> {1}" -f $f, $script:ToolsDir)
}

# 2. the dedicated worktree (detached at origin/feature/p1-core; the scheduled run refreshes it with `git fetch` and `checkout --detach` each window)
$git = Find-Git
if (-not (Test-Path -LiteralPath (Join-Path $script:Wt '.git'))) {
  & $git (Git-Args @('-C', $script:SrcRepo, 'fetch', 'origin', $script:Branch)) 2>&1 | Out-Null
  & $git (Git-Args @('-C', $script:SrcRepo, 'rev-parse', '--verify', '-q', "origin/$($script:Branch)")) 2>&1 | Out-Null
  $ref = if ($LASTEXITCODE -eq 0) { "origin/$($script:Branch)" } else { $script:Branch }
  & $git (Git-Args @('-C', $script:SrcRepo, 'worktree', 'add', '--detach', $script:Wt, $ref))
  if ($LASTEXITCODE -ne 0) { throw "could not create the worktree $($script:Wt) from $ref" }
  Write-Host "created worktree $($script:Wt) at $ref"
} else { Write-Host "worktree $($script:Wt) exists" }

# 3. the two scheduled tasks
$pwsh = Find-Pwsh
$user = "$env:USERDOMAIN\$env:USERNAME"
$arg = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$($script:ToolsDir)\scheduled-regression.ps1`""
$action = New-ScheduledTaskAction -Execute $pwsh -Argument $arg -WorkingDirectory $script:ToolsDir
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 8) -MultipleInstances IgnoreNew -DontStopOnIdleEnd
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$end = $script:EndAll.ToString('s')
foreach ($spec in @(@{ Name = 'SimileraRegression-Night'; At = '23:00'; Desc = 'SIMILERA scheduled regression, night window 23:00-07:00 (report only; stops after Mon 2026-12-07 07:00)' },
                    @{ Name = 'SimileraRegression-Day'; At = '09:00'; Desc = 'SIMILERA scheduled regression, day window 09:00-17:00 (report only; stops after Mon 2026-12-07 07:00)' })) {
  $trig = New-ScheduledTaskTrigger -Daily -At $spec.At
  $trig.EndBoundary = $end
  if (Get-ScheduledTask -TaskName $spec.Name -ErrorAction SilentlyContinue) { Unregister-ScheduledTask -TaskName $spec.Name -Confirm:$false }
  [void](Register-ScheduledTask -TaskName $spec.Name -Action $action -Trigger $trig -Settings $settings -Principal $principal -Description $spec.Desc)
  Write-Host ("registered {0}: daily {1} for {2}, normal privileges, only when logged on, limit 8 h, trigger ends {3}" -f $spec.Name, $spec.At, $user, $end)
}
Get-ScheduledTask -TaskName 'SimileraRegression*' | Get-ScheduledTaskInfo | Format-Table TaskName, NextRunTime, LastRunTime, LastTaskResult -AutoSize | Out-String | Write-Host
Write-Host 'Check progress:   powershell -File C:\Research\regression-tools\regression-status.ps1 [-Follow]'
Write-Host 'Stop a run:       Stop-ScheduledTask -TaskName SimileraRegression-Night   (or -Day)'
Write-Host 'Disable / remove: Disable-ScheduledTask -TaskName SimileraRegression-Night ;  powershell -File setup-scheduled-regression.ps1 -Remove'
