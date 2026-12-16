# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Acceptance GB-N1 (6): the step script of a run, executed from a clean cmd window with an empty environment (only SystemRoot, windir, TEMP, TMP),
# reproduces the synthesis result: the same number of cells in stat.txt as the run's own.
param([Parameter(Mandatory)][string]$Project)
$ErrorActionPreference = 'Stop'
$run = Get-ChildItem "$Project\runs" -Directory | Where-Object { Test-Path "$($_.FullName)\steps\01-yosys.cmd" } | Sort-Object Name | Select-Object -Last 1
if (-not $run) { "FAIL: no run with a yosys step script"; exit 1 }
function Get-CellCount($f) { (Select-String -Path $f -Pattern '^\s*(\d+)\s+cells\s*$' | Select-Object -First 1).Matches[0].Groups[1].Value }
$stat = "$Project\build\stat.txt"
$want = Get-CellCount $stat
$gone = @($stat) + @(Get-ChildItem "$Project\build" -Filter *.json | ForEach-Object { $_.FullName })
foreach ($f in $gone) { if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f } }
$psi = New-Object Diagnostics.ProcessStartInfo
$psi.FileName = "$env:SystemRoot\System32\cmd.exe"
$psi.Arguments = "/c `"$($run.FullName)\steps\01-yosys.cmd`""
$psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
$psi.Environment.Clear()
foreach ($k in 'SystemRoot', 'windir', 'TEMP', 'TMP') { $v = [Environment]::GetEnvironmentVariable($k); if (-not $v -and $k -eq 'windir') { $v = $env:SystemRoot }; $psi.Environment[$k] = $v }
$p = [Diagnostics.Process]::Start($psi); $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync(); $p.WaitForExit()
$got = if (Test-Path $stat) { Get-CellCount $stat } else { '' }
"script: $($run.Name)\steps\01-yosys.cmd  exit=$($p.ExitCode)  cells in run=$want  cells after script=$got"
if ($got -and $got -eq $want) { "PASS"; exit 0 } else { "FAIL"; $o.Result | Select-Object -Last 5; exit 1 }
