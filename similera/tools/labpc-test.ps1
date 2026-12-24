# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# Lab-PC acceptance test of a SIMILERA Lab installer (Windows PowerShell 5.1 or later, run by the author on the lab PC).
# Run it from the test kit folder (Run-LabTest.cmd). It writes everything to results\<PC>-<time>\ inside the kit folder:
# automatic steps (install, file check, environment check, build, simulation, board simulation, board load) and the
# author's answers to the checks only a person can make (the board's LEDs, the window). Nothing is sent anywhere.
param(
  [switch]$SkipInstall,     # SIMILERA Lab is already installed on this PC: test that copy
  [switch]$NoBoard          # no Nexys A7 connected: skip detection and loading
)
$ErrorActionPreference = 'Continue'
$kit = $PSScriptRoot
Get-ChildItem $kit -Recurse -File -ErrorAction SilentlyContinue | Unblock-File -ErrorAction SilentlyContinue   # files copied from OneDrive or a download
$expectSetup = 'f085b434e16cded6ebfc0fc00623c24ba79086d41bc113234d3102c9a6fab136'
$expectVersion = '1.0.0-beta.2'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $kit "results\$env:COMPUTERNAME-$stamp"; New-Item -ItemType Directory $out -Force | Out-Null
$log = Join-Path $out 'labpc-test.log'
$results = New-Object System.Collections.ArrayList
function W($m) { $l = "{0:HH:mm:ss} {1}" -f (Get-Date), $m; Add-Content -Path $log -Value $l -Encoding UTF8; Write-Host $l }
function Add-Result($name, $ok, $note) {
  $s = if ($ok -eq $true) { 'PASS' } elseif ($ok -eq $false) { 'FAIL' } else { 'SKIP' }
  [void]$results.Add([pscustomobject]@{ Step = $name; Result = $s; Note = $note }); W "   -> $s $note"
}
function Step($name, [scriptblock]$b) {
  W "== $name"; $t = [Diagnostics.Stopwatch]::StartNew()
  try { & $b } catch { W "EXCEPTION: $($_.Exception.Message)"; Add-Result $name $false "exception: $($_.Exception.Message)" }
  W ("   ({0:N1} s)" -f $t.Elapsed.TotalSeconds)
}
function Read-Answer($q) {   # y / n / s(kip), with an optional note
  while ($true) {
    $a = (Read-Host "$q [y = yes, n = no, s = skip]").Trim().ToLower()
    if ($a -in 'y','n','s') { break }
  }
  $note = ''
  if ($a -eq 'n') { $note = Read-Host 'What did you see? (one line)' }
  W "   asked: $q -> $a $note"
  if ($a -eq 'y') { return @($true, $note) } elseif ($a -eq 'n') { return @($false, $note) } else { return @($null, 'skipped by the tester') }
}
function Exit-Ok($code) { return ($code -eq 0) }

W "SIMILERA Lab-PC test, kit $kit"
Step 'this PC' {
  $os = Get-CimInstance Win32_OperatingSystem; $cpu = Get-CimInstance Win32_Processor | Select -First 1
  $disk = Get-PSDrive ($env:LOCALAPPDATA.Substring(0,1))
  W "OS: $($os.Caption) $($os.Version) build $($os.BuildNumber), $($os.OSArchitecture)"
  W "CPU: $($cpu.Name.Trim()), $($cpu.NumberOfLogicalProcessors) threads; RAM: $([int]($os.TotalVisibleMemorySize/1MB)) GB"
  W ("free space on {0}: {1:N1} GB" -f $disk.Name, ($disk.Free/1GB))
  $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  W "running as administrator: $admin (not needed)"
  W "PowerShell $($PSVersionTable.PSVersion)"
  $ftdi = Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -like 'USB\VID_0403*' -or $_.FriendlyName -like '*Digilent*' }
  foreach ($d in $ftdi) { W "USB device: $($d.FriendlyName) | $($d.Status) | $($d.InstanceId)" }
  if (-not $ftdi) { W 'no FTDI (VID 0403) USB device present' }
  Add-Result 'this PC' $true "$($os.Caption) build $($os.BuildNumber)"
}

$app = Join-Path $env:LOCALAPPDATA 'Programs\similera-lab'
if (-not $SkipInstall) {
  Step 'installer checksum' {
    $setup = Get-ChildItem $kit -Filter 'SIMILERA-*+lab-setup.exe' | Select -First 1
    if (-not $setup) { Add-Result 'installer checksum' $false 'no SIMILERA-*+lab-setup.exe in the kit folder'; return }
    $h = (Get-FileHash $setup.FullName -Algorithm SHA256).Hash.ToLower()
    W "setup $($setup.Name) $h"
    Add-Result 'installer checksum' ($h -eq $expectSetup) $h
    $script:setup = $setup
  }
  Step 'install' {
    if (Test-Path $app) { W "an install folder exists already: $app (the setup updates it)" }
    W 'installing silently (about 1-3 minutes)...'
    $p = Start-Process $script:setup.FullName -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',"/LOG=`"$out\setup.log`"" -Wait -PassThru
    Add-Result 'install' ($p.ExitCode -eq 0) "setup exit $($p.ExitCode)"
  }
} else { W "== install skipped (-SkipInstall): testing the copy in $app" }

Step 'installed copy' {
  $u = Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall | % { Get-ItemProperty $_.PSPath } | ? DisplayName -like 'SIMILERA*'
  W "uninstall entry: $($u.DisplayName) | version $($u.DisplayVersion) | $($u.InstallLocation)"
  $missing = @('similera.exe','LICENSE','NOTICES.md','SOURCE-OFFER.md','LICENSES','SOURCES','unins000.exe') | ? { -not (Test-Path (Join-Path $app $_)) }
  $lnk = Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'SIMILERA*.lnk' -ErrorAction SilentlyContinue
  W "start-menu shortcuts: $(@($lnk | % Name) -join ', ')"
  $ok = (Test-Path $app) -and (-not $missing) -and ("$($u.DisplayVersion)" -like "$expectVersion*")
  Add-Result 'installed copy' $ok ("version $($u.DisplayVersion); missing: " + ($(if ($missing) { $missing -join ',' } else { 'none' })))
}
Step 'installed files identical to the release' {
  $ref = Join-Path $kit 'reference\installed-hashes.txt'
  $base = (Resolve-Path $app).Path.TrimEnd('\') + '\'
  $mine = Get-ChildItem $app -Recurse -File | ? { $_.FullName -notlike '*\unins000.*' } | % {
    '{0}|{1}|{2}' -f $_.FullName.Substring($base.Length), $_.Length, (Get-FileHash $_.FullName -Algorithm SHA256).Hash }
  $mine | Set-Content "$out\installed-hashes.txt" -Encoding UTF8
  $want = Get-Content $ref | ? { $_ -and $_ -notlike 'unins000.*' }
  $d = Compare-Object @($want) @($mine)
  $d | % { "$($_.SideIndicator) $($_.InputObject)" } | Set-Content "$out\installed-diff.txt" -Encoding UTF8
  Add-Result 'installed files identical to the release' ($d.Count -eq 0) "$(@($mine).Count) files, $($d.Count) differences (installed-diff.txt)"
}

$cli = Join-Path $kit 'similera-cli.exe'
$work = Join-Path $env:TEMP "similera-labtest-$stamp"; New-Item -ItemType Directory $work -Force | Out-Null
Copy-Item (Join-Path $kit 'projects\*') $work -Recurse
Step 'similera-cli --version' { $v = (& $cli --version 2>&1) -join ' '; Add-Result 'similera-cli --version' ($v -like "*$expectVersion*") $v }
Step 'environment check' {
  if ($NoBoard) { & $cli doctor --bundle $app --no-board *> "$out\doctor.txt" } else { & $cli doctor --bundle $app *> "$out\doctor.txt" }
  $rc = $LASTEXITCODE; Get-Content "$out\doctor.txt" | Select -Last 4 | % { W "   $_" }
  Add-Result 'environment check' (Exit-Ok $rc) "doctor exit $rc (doctor.txt)"
}
Step 'build led4 to a bitstream' {
  & $cli build "$work\led4" --to bit --bundle $app *> "$out\build-led4.txt"; $rc = $LASTEXITCODE
  $script:bit = Get-ChildItem "$work\led4" -Recurse -Filter *.bit | Sort LastWriteTime | Select -Last 1
  Add-Result 'build led4 to a bitstream' ((Exit-Ok $rc) -and $script:bit) "exit $rc; bit $($script:bit.Length) B"
}
Step 'build mini-cpu to a bitstream' {
  & $cli build "$work\mini-cpu" --to bit --bundle $app *> "$out\build-mcpu.txt"; $rc = $LASTEXITCODE
  $script:bitm = Get-ChildItem "$work\mini-cpu" -Recurse -Filter *.bit | Sort LastWriteTime | Select -Last 1
  Add-Result 'build mini-cpu to a bitstream' ((Exit-Ok $rc) -and $script:bitm) "exit $rc"
}
Step 'simulate mini-cpu (Icarus)' {
  & $cli simulate "$work\mini-cpu" --bundle $app *> "$out\sim-mcpu.txt"; $rc = $LASTEXITCODE
  $line = (Select-String -Path "$out\sim-mcpu.txt" -Pattern 'RESULT' | Select -First 1).Line
  Add-Result 'simulate mini-cpu (Icarus)' ((Exit-Ok $rc) -and ($line -match 'PASS')) "exit $rc; $line"
}
Step 'board simulation, Icarus' {
  & $cli board-sim "$work\led4" --run 200us --engine icarus --run-sim --bundle $app --timeout-s 600 *> "$out\boardsim-ivl.txt"; $rc = $LASTEXITCODE
  Add-Result 'board simulation, Icarus' (Exit-Ok $rc) "exit $rc"
}
Step 'board simulation, Verilator (bundled MinGW)' {
  Copy-Item "$work\led4" "$work\led4v" -Recurse
  & $cli board-sim "$work\led4v" --run 200us --engine verilator --run-sim --bundle $app --timeout-s 900 *> "$out\boardsim-vlt.txt"; $rc = $LASTEXITCODE
  Add-Result 'board simulation, Verilator (bundled MinGW)' (Exit-Ok $rc) "exit $rc"
}

if ($NoBoard) { Add-Result 'board detect' $null '-NoBoard'; Add-Result 'board load led4' $null '-NoBoard' }
else {
  Step 'board detect' {
    Read-Host 'Connect the Nexys A7 by USB (PROG/UART port) and switch it on, then press Enter'
    & $cli load --detect *> "$out\load-detect.txt"; $rc = $LASTEXITCODE
    Get-Content "$out\load-detect.txt" | Select -Last 3 | % { W "   $_" }
    Add-Result 'board detect' (Exit-Ok $rc) "exit $rc (load-detect.txt)"
  }
  Step 'board load led4' {
    if (-not $script:bit) { Add-Result 'board load led4' $false 'no bitstream from the build step'; return }
    & $cli load --bit $script:bit.FullName --project "$work\led4" *> "$out\load-led4.txt"; $rc = $LASTEXITCODE
    Get-Content "$out\load-led4.txt" | Select -Last 3 | % { W "   $_" }
    $a = Read-Answer 'LEDs LD0-LD3 count in binary, LD0 blinking about 1.5 times a second?'
    Add-Result 'board load led4' ((Exit-Ok $rc) -and ($a[0] -eq $true)) "load exit $rc; LEDs: $($a[0]) $($a[1])"
  }
}

Step 'window (checks by eye)' {
  $cd = Join-Path $env:APPDATA 'similera'; New-Item -ItemType Directory $cd -Force | Out-Null
  Set-Content "$cd\last-crash.txt" "$(Get-Date -Format s) SIMILERA Lab: internal error at lab-PC test: a crash record written by the test script (not a real crash)"
  Write-Host ''
  Write-Host 'The SIMILERA window opens now. Make the checks below in it; the questions follow. Keep the window open until asked.'
  Write-Host "Test projects (copies): $work"
  $p = Start-Process (Join-Path $app 'similera.exe') -WorkingDirectory $app -PassThru
  Start-Sleep 15; $p.Refresh(); W "window alive after 15 s: $(-not $p.HasExited); title '$($p.MainWindowTitle)'"
  $checks = @(
    @('window: title shows SIMILERA Lab 1.0.0-beta.2', 'Is the window title "SIMILERA Lab 1.0.0-beta.2"?'),
    @('window: APP-001 at start', 'Did a notice "SIMILERA closed unexpectedly last time" appear, with APP-001 in Messages? (it was planted by this test)'),
    @('window: recent projects folded', 'On the Welcome page, is "Recent projects" folded (closed) until you click it?'),
    @('window: open a project', "Open Project -> $work\mini-cpu : does it open and list its files?"),
    @('window: simulation and waveform', 'Run Simulation: does it finish with PASS and show the waveform?'),
    @('window: build', 'Run the build to a bitstream (Generate Bitstream): does it finish without errors?'),
    @('window: program the board', 'Program the board from the window (skip if no board): does it load and the board run?'),
    @('window: no Windows error box', 'During all of this, did NO Windows error dialog (System Error, "has stopped working") appear?')
  )
  foreach ($c in $checks) { $a = Read-Answer $c[1]; Add-Result $c[0] $a[0] $a[1] }
  $p.Refresh()
  if (-not $p.HasExited) { $null = $p.CloseMainWindow(); Start-Sleep 5; $p.Refresh(); W "window closed on request: $($p.HasExited)" } else { W "window had exited, code $($p.ExitCode)" }
  $kept = Get-ChildItem $cd -Filter 'crash-*.txt' -ErrorAction SilentlyContinue | Sort LastWriteTime | Select -Last 1
  Add-Result 'crash record taken at start' (-not (Test-Path "$cd\last-crash.txt")) "kept as $($kept.Name)"
}

$extra = Read-Host 'Anything else to note (lab name, board serial, problems)? Enter to skip'
if ($extra) { W "note: $extra" }
if ((Read-Host 'Uninstall SIMILERA Lab from this PC now? [y/N]').Trim().ToLower() -eq 'y') {
  Step 'uninstall' {
    Get-Process similera -ErrorAction SilentlyContinue | ? { $_.Path -like "$app*" } | % { W "close the window first: pid $($_.Id)" }
    $p = Start-Process (Join-Path $app 'unins000.exe') -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -PassThru
    Start-Sleep 5; Add-Result 'uninstall' ($p.ExitCode -eq 0) "exit $($p.ExitCode); folder left: $(Test-Path $app)"
  }
} else { W 'kept installed' }

$results | Export-Csv "$out\summary.csv" -NoTypeInformation -Encoding UTF8
$fail = @($results | ? Result -eq 'FAIL').Count; $pass = @($results | ? Result -eq 'PASS').Count; $skip = @($results | ? Result -eq 'SKIP').Count
W "SUMMARY: $pass pass, $fail fail, $skip skipped"
$results | Format-Table -AutoSize | Out-String -Width 200 | Tee-Object -FilePath "$out\summary.txt" | Write-Host
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "Results: $out"
Write-Host 'Bring that folder back (OneDrive syncs it if this kit folder is in OneDrive).'
Read-Host 'Press Enter to close'
