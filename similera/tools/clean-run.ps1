# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Clean-environment run of release 1 from an UNPACKED bundle (gate row M7 emulation; the real M7 is a run on another PC).
# The process gets an EMPTY environment except SystemRoot, windir, TEMP, TMP and a PATH of the two Windows folders: no scoop, MinGW, OSS CAD Suite, Nix or
# SIMILERA_BUNDLE; the programs are called by full path from the bundle and `similera-cli.exe` must find the tools next to itself.
# Design: MINI-CPU (tests\fixtures\mini-cpu, original SystemVerilog fixture; SAP-1 is no longer used). Expected on the 100T: simulation PASS (32 checks), bitstream 3,825,892 bytes.
#   powershell -File similera\tools\clean-run.ps1 -Bundle D:\similera-bundle [-Work <folder>] [-Log clean-run.log]
# Exit code 0 = PASS (every check below), 1 = FAIL. Prints PASS or FAIL with one line per check. Same account and PC as the developer: an emulation, not M7.
param([Parameter(Mandatory = $true)][string]$Bundle,
      [string]$Work = (Join-Path $env:TEMP 'similera-clean-run'),
      [string]$Log = (Join-Path $env:TEMP 'similera-clean-run.log'),
      [string]$Fixture = '',
      [long]$ExpectedBitBytes = 3825892)
$ErrorActionPreference = 'Stop'
$here = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $Fixture) { $Fixture = Join-Path $here '..\core\tests\fixtures\mini-cpu' }
if (-not (Test-Path -LiteralPath "$Bundle\similera-cli.exe")) { Write-Host "FAIL: $Bundle\similera-cli.exe not found (not an unpacked release bundle)" -ForegroundColor Red; exit 1 }
if (-not (Test-Path -LiteralPath $Fixture)) { Write-Host "FAIL: fixture $Fixture not found" -ForegroundColor Red; exit 1 }
$B = (Resolve-Path -LiteralPath $Bundle).Path
if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force $Work | Out-Null
$proj = Join-Path $Work 'mini-cpu'
Copy-Item -LiteralPath $Fixture $proj -Recurse

function Run-Clean([string]$bat) {
  $psi = New-Object Diagnostics.ProcessStartInfo
  $psi.FileName = "$env:SystemRoot\System32\cmd.exe"
  $psi.Arguments = "/c `"$bat`""
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
  $psi.WorkingDirectory = $Work
  $psi.Environment.Clear()
  $psi.Environment['SystemRoot'] = $env:SystemRoot
  $psi.Environment['windir'] = $env:SystemRoot
  $psi.Environment['TEMP'] = $env:TEMP; $psi.Environment['TMP'] = $env:TEMP
  $psi.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = [Diagnostics.Process]::Start($psi)
  $out = $p.StandardOutput.ReadToEndAsync(); $err = $p.StandardError.ReadToEndAsync()
  $p.WaitForExit()
  [pscustomobject]@{ Rc = $p.ExitCode; Sec = [math]::Round($sw.Elapsed.TotalSeconds, 1); Out = $out.Result; Err = $err.Result }
}
function Bat($name, $text) { $f = Join-Path $Work "$name.bat"; Set-Content -LiteralPath $f $text -Encoding ascii; $f }
Set-Content -LiteralPath $Log "clean-environment run from the bundle at $B, $(Get-Date -Format s)"
$results = New-Object System.Collections.ArrayList
function Check([string]$name, [bool]$ok, [string]$detail) {
  [void]$results.Add([pscustomobject]@{ Name = $name; Ok = $ok; Detail = $detail })
  Add-Content -LiteralPath $Log ("{0} {1}: {2}" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail)
}

# 1. every program starts from its own folder
$r = Run-Clean (Bat 'versions' @"
@echo off
"$B\oss\bin\yosys.exe" -V
"$B\oss\bin\openFPGALoader.exe" -V
"$B\oss\bin\iverilog.exe" -V | findstr /B "Icarus"
"$B\xilinx\nextpnr-himbaechel.exe" --list-uarch
"$B\xilinx\fpga-as.exe" --help 2>&1 | findstr /C:"fpga" /C:"prjxray"
"$B\similera-cli.exe" explain --list | findstr /B /C:"YOS-007" /C:"HW-006"
"@)
Add-Content -LiteralPath $Log "== versions rc=$($r.Rc) $($r.Sec) s`n$($r.Out)$($r.Err)"
$all = $r.Out + $r.Err
Check 'programs start' (($all -match 'Yosys') -and ($all -match 'Icarus') -and ($all -match 'xilinx') -and ($all -match 'fpga' ) -and ($all -match 'YOS-007') -and ($all -match 'HW-006')) "output has Yosys, Icarus, the xilinx architecture, fpga-as, and the explanation ids (rc $($r.Rc), $($r.Sec) s)"

# 2. doctor: tools, TEMP/TMP, chip database hash, X-Ray data, write permission (no board probe: a lab PC may have none)
$r = Run-Clean (Bat 'doctor' "@echo off`r`n`"$B\similera-cli.exe`" doctor --no-board --project `"$proj`"")
Add-Content -LiteralPath $Log "== doctor rc=$($r.Rc) $($r.Sec) s`n$($r.Out)$($r.Err)"
Check 'doctor (no board)' ($r.Rc -eq 0) "exit $($r.Rc), $($r.Sec) s"

# 3. simulation with the bundle's Icarus
$r = Run-Clean (Bat 'simulate' "@echo off`r`n`"$B\similera-cli.exe`" simulate `"$proj`"")
Add-Content -LiteralPath $Log "== simulate rc=$($r.Rc) $($r.Sec) s`n$($r.Out)$($r.Err)"
Check 'simulate MINI-CPU' (($r.Rc -eq 0) -and ($r.Out -match 'TB RESULT: PASS')) ("exit $($r.Rc), " + $(if ($r.Out -match '(TB RESULT: [^\r\n]+)') { $Matches[1] } else { 'no TB RESULT line' }) + ", $($r.Sec) s")

# 4. lint (advice only)
$r = Run-Clean (Bat 'lint' "@echo off`r`n`"$B\similera-cli.exe`" lint `"$proj`"")
Add-Content -LiteralPath $Log "== lint rc=$($r.Rc) $($r.Sec) s`n$($r.Out)$($r.Err)"
Check 'lint MINI-CPU' ($r.Rc -eq 0) "exit $($r.Rc) (0 = no Error finding), $($r.Sec) s"

# 5. the whole flow: Yosys, nextpnr, fpga-as
$r = Run-Clean (Bat 'build' "@echo off`r`n`"$B\similera-cli.exe`" build `"$proj`"")
Add-Content -LiteralPath $Log "== build rc=$($r.Rc) $($r.Sec) s`n$($r.Out)$($r.Err)"
$bit = Get-ChildItem -LiteralPath $proj -Recurse -Filter *.bit -ErrorAction SilentlyContinue | Select-Object -First 1
$len = if ($bit) { $bit.Length } else { -1 }
Check 'build MINI-CPU (Yosys, nextpnr, fpga-as)' (($r.Rc -eq 0) -and ($len -eq $ExpectedBitBytes)) "exit $($r.Rc), bitstream $len bytes (expected $ExpectedBitBytes), $($r.Sec) s"
$runs = Get-ChildItem -LiteralPath (Join-Path $proj 'runs') -Directory -ErrorAction SilentlyContinue
Check 'run folders written' (@($runs).Count -ge 3) "$(@($runs).Count) run folder(s) in the project (simulate, lint, build)"

$fail = @($results | Where-Object { -not $_.Ok }).Count
foreach ($x in $results) { Write-Host ("{0} {1}: {2}" -f $(if ($x.Ok) { 'PASS' } else { 'FAIL' }), $x.Name, $x.Detail) -ForegroundColor $(if ($x.Ok) { 'Green' } else { 'Red' }) }
$verdict = if ($fail -eq 0) { 'PASS' } else { 'FAIL' }
Add-Content -LiteralPath $Log "$verdict ($($results.Count - $fail) of $($results.Count) checks)"
Write-Host "$verdict ($($results.Count - $fail) of $($results.Count) checks); log: $Log"
exit $(if ($fail -eq 0) { 0 } else { 1 })
