# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Scheduled regression of SIMILERA (release 1). REPORT ONLY: it never edits code, never commits or pushes, never touches `main`, never programs a board.
# It tests the CURRENT head of feature/p1-core, rebuilt each window in a dedicated worktree and its own cargo target folder.
#
#   powershell -File scheduled-regression.ps1                 inside a window (Night 23:00-07:00, Day 09:00-17:00; last window ends Mon 2026-12-07 07:00): the full run
#   powershell -File scheduled-regression.ps1 -Quick -Force  short headless run now (build, a few suites, the CLI flow checks; the GUI check is only logged)
#   -SkipGui    never run the GUI part;  -Force  run outside a window (ends after -ForceHours, default 8)
# Steps: sync checkout -> release build -> bundle -> cargo test (--nocapture, skipped-test guard) -> CLI flow checks (led4, MINI-CPU) -> clean-run (once a day)
#        -> GUI part (only if the session is active and the input desktop is the unlocked 'Default'; the user must have been idle 60 s) -> summary.
# Outputs: C:\Research\regression-logs\<yyyy-MM-dd_HHmm>\ (status.json, run.log, step logs, summary.md), latest.txt, history.csv.
param([switch]$Quick, [switch]$Force, [switch]$SkipGui, [int]$ForceHours = 8, [string]$Branch = '')
$ErrorActionPreference = 'Continue'
# -Branch <name>: test another pushed branch than feature/p1-core (e.g. feature/regression-fixes before it is merged); the scheduled task never passes it.
# PowerShell variable names are case-insensitive and a script's parameter IS the variable $script:Branch: the library assigns its default to $script:Branch when it is dot-sourced, which silently overwrote the parameter (run 2026-12-05_1125 tested feature/p1-core): copy the argument first
$branchArg = $Branch
. (Join-Path $PSScriptRoot 'regression-lib.ps1')
if ($branchArg) { $script:Branch = $branchArg }

$now = Get-Date
$win = $null
if ($Quick) { $win = [pscustomobject]@{ Name = 'Quick'; Start = $now; End = $now.AddMinutes(90) } }
elseif ($Force) { $win = [pscustomobject]@{ Name = 'Forced'; Start = $now; End = $now.AddHours($ForceHours) } }
else {
  if ($now -ge $script:EndAll) { Write-Host "after $($script:EndAll): the scheduled regression is over, nothing to do"; exit 0 }
  $win = Get-RegWindow $now
  if (-not $win) { Write-Host "$now is outside every window (Night 23:00-07:00, Day 09:00-17:00): nothing to do"; exit 0 }
}
$script:WindowEnd = $win.End

New-Item -ItemType Directory -Force -Path $script:LogsRoot | Out-Null
$runId = $now.ToString('yyyy-MM-dd_HHmm'); if ($Quick) { $runId += '_quick' }
$script:RunDir = Join-Path $script:LogsRoot $runId
$k = 2; while (Test-Path -LiteralPath $script:RunDir) { $script:RunDir = Join-Path $script:LogsRoot ("{0}_{1}" -f $runId, $k); $k++ }
New-Item -ItemType Directory -Force -Path $script:RunDir | Out-Null
$runName = Split-Path -Leaf $script:RunDir
if (-not (Enter-Lock $runName)) { Write-Host 'another run is active (run.lock): exiting'; Remove-Item -LiteralPath $script:RunDir -Recurse -Force -ErrorAction SilentlyContinue; exit 0 }

$script:St = [ordered]@{
  run = $runName; state = 'running'; quick = [bool]$Quick; started = $now.ToString('s'); updated = $now.ToString('s'); ended = $null
  window = [ordered]@{ name = $win.Name; start = $win.Start.ToString('s'); end = $win.End.ToString('s') }
  etaWindowEnd = $win.End.ToString('s'); commit = ''; commitSubject = ''; source = ''
  counts = [ordered]@{ pass = 0; fail = 0; skip = 0; warn = 0 }
  steps = (New-Object System.Collections.ArrayList); current = $null; desktop = ''
}
Set-Content -LiteralPath (Join-Path $script:LogsRoot 'latest.txt') -Value $script:RunDir -Encoding ascii
Save-Status
[void][RegNative]::SetThreadExecutionState([uint32]2147483649)   # ES_CONTINUOUS | ES_SYSTEM_REQUIRED: no sleep during the window
Write-RLog ("run $runName, window {0} {1} -> {2}{3}" -f $win.Name, $win.Start.ToString('ddd HH:mm'), $win.End.ToString('ddd HH:mm'), $(if ($Quick) { ' (quick)' } else { '' }))

$git = Find-Git; $pwsh = Find-Pwsh
Add-ToolPath
# the PC is also the author's: build, tests and flow checks run at BelowNormal priority (children inherit it); the GUI part switches back to Normal
try { (Get-Process -Id $PID).PriorityClass = 'BelowNormal' } catch { Write-RLog "could not lower the priority: $($_.Exception.Message)" }
$cargo = (Get-Command cargo.exe -ErrorAction SilentlyContinue)
$env:CARGO_TARGET_DIR = $script:TargetDir
$env:SIMILERA_BUNDLE = $script:BundleDir
if (-not $env:TMP) { $env:TMP = $env:TEMP }
$proj = Join-Path $script:Wt 'similera'            # the cargo workspace
$tools = Join-Path $proj 'tools'
$abort = $false
function Test-WindowOpen { return ((Secs-ToWindowEnd) -gt 60) }
function Skip-Rest([string]$why) { Write-RLog "remaining steps not run: $why" }

try {
  # ------------------------------------------------------------------------------------------------------------------------ 1. checkout
  $r = Invoke-Step 'sync-checkout' {
    # a test window left running by an earlier run (a GUI script that was skipped or killed) holds the bundle's similera.exe open and makes the bundle step fail (2026-12-05 11:24: 'being used by another process', a '(schematic-test)' window started 07:17): stop every process that runs FROM the regression bundle first
    foreach ($lp in @(Get-Process similera, similera-cli -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like 'C:\Research\regression-bundle*' })) { try { Stop-Process -Id $lp.Id -Force -ErrorAction Stop; Write-RLog "stopped a leftover test process $($lp.Id) ($($lp.MainWindowTitle))" } catch {} }
    $ref = 'origin/' + $script:Branch; $src = 'origin'
    $fetch = Invoke-Proc $git ((Git-Args @('-C', $script:SrcRepo, 'fetch', 'origin', $script:Branch)) -join ' ') $script:SrcRepo (Join-Path $script:RunDir 'git-fetch.log') 90
    $fetchNote = if ($fetch.Exit -eq 0) { 'fetched origin' } else { "fetch failed (exit $($fetch.Exit); offline?)" }
    # every decision below is made from the OUTPUT (a 40-digit hash), never from an exit code alone
    function Get-Hash([string]$Rev, [string]$Where, [string]$LogName) {
      $x = Invoke-Proc $git ((Git-Args @('-C', $Where, 'rev-parse', '--verify', '-q', $Rev)) -join ' ') $Where (Join-Path $script:RunDir $LogName) 30
      $line = ''; if (Test-Path -LiteralPath $x.Log) { $line = ((Get-Content -LiteralPath $x.Log -TotalCount 1) | Out-String).Trim() }
      if ($line -match '^[0-9a-f]{40}$') { return $line } else { return '' }
    }
    $target = Get-Hash $ref $script:SrcRepo 'git-rev.log'
    if (-not $target) { $ref = $script:Branch; $src = 'local branch'; $target = Get-Hash $ref $script:SrcRepo 'git-rev-local.log' }
    if (-not $target) { return @{ Status = 'FAIL'; Note = "neither origin/$($script:Branch) nor $($script:Branch) resolves to a commit"; Exit = $null } }
    if (-not (Test-Path -LiteralPath (Join-Path $script:Wt '.git'))) {
      $w = Invoke-Proc $git ((Git-Args @('-C', $script:SrcRepo, 'worktree', 'add', '--detach', $script:Wt, $target)) -join ' ') $script:SrcRepo (Join-Path $script:RunDir 'git-worktree.log') 120
      if (-not (Test-Path -LiteralPath (Join-Path $script:Wt '.git'))) { return @{ Status = 'FAIL'; Note = "could not create the worktree $($script:Wt)"; Exit = $w.Exit; Log = $w.Log } }
    }
    $c = Invoke-Proc $git ((Git-Args @('-C', $script:Wt, 'checkout', '--detach', '--force', '-q', $target)) -join ' ') $script:Wt (Join-Path $script:RunDir 'git-checkout.log') 120
    $head = Get-Hash 'HEAD' $script:Wt 'git-head.log'
    if ($head -ne $target) { return @{ Status = 'FAIL'; Note = "checkout of $ref failed: HEAD is '$head', expected $target (exit $($c.Exit))"; Exit = $c.Exit; Log = $c.Log } }
    $sub = Invoke-Proc $git ((Git-Args @('-C', $script:Wt, 'log', '-1', '--format=%s')) -join ' ') $script:Wt (Join-Path $script:RunDir 'git-subject.log') 30
    $subject = ''; if (Test-Path -LiteralPath $sub.Log) { $subject = ((Get-Content -LiteralPath $sub.Log -TotalCount 1) | Out-String).Trim() }
    $script:St.commit = $head; $script:St.commitSubject = $subject; $script:St.source = "$src ($ref)"
    Save-Status
    return @{ Status = 'PASS'; Note = ("{0} {1}; {2}" -f $head.Substring(0, 10), $src, $fetchNote); Exit = 0 }
  }
  if ($r.Status -ne 'PASS') { $abort = $true; Skip-Rest ("a required step did not pass: " + $script:St.steps[$script:St.steps.Count - 1].name + " (" + $r.Note + ")") }

  # ------------------------------------------------------------------------------------------------------------------------ 2. build
  if (-not $abort -and (Test-WindowOpen)) {
    if (-not $cargo) { [void](Invoke-Step 'build' { return @{ Status = 'FAIL'; Note = 'cargo.exe not found on PATH'; Exit = $null } }); $abort = $true; Skip-Rest 'a required step did not pass: build (cargo.exe not found)' }
    else {
      $r = Invoke-Step 'build' {
        $b = Invoke-Proc $cargo.Source 'build --release --workspace --locked --offline' $proj (Join-Path $script:RunDir 'build.log') 2700 -Merge
        if ($b.Skipped) { return @{ Status = 'SKIP'; Note = $b.Skipped; Exit = $null } }
        if ($b.TimedOut) { return @{ Status = 'FAIL'; Note = 'timed out'; Exit = $b.Exit; Log = $b.Log } }
        if ($b.Exit -ne 0) { return @{ Status = 'FAIL'; Note = 'cargo build failed (see the log)'; Exit = $b.Exit; Log = $b.Log } }
        $exe = Join-Path $script:TargetDir 'release\similera.exe'
        $note = if (Test-Path -LiteralPath $exe) { 'similera.exe {0:N1} MB' -f ((Get-Item -LiteralPath $exe).Length / 1MB) } else { 'similera.exe missing' }
        return @{ Status = 'PASS'; Note = $note; Exit = 0; Log = $b.Log; PeakMB = $b.PeakMB }
      }
      if ($r.Status -ne 'PASS') { $abort = $true; Skip-Rest ("a required step did not pass: " + $script:St.steps[$script:St.steps.Count - 1].name + " (" + $r.Note + ")") }
    }
  } elseif (-not $abort) { Skip-Rest 'window end'; $abort = $true }

  # ------------------------------------------------------------------------------------------------------------------------ 3. bundle
  if (-not $abort -and (Test-WindowOpen)) {
    $r = Invoke-Step 'bundle' {
      $mb = Join-Path $tools 'make-bundle.ps1'
      $sha = Sha256File $mb
      $stampFile = Join-Path $script:BundleDir '.regression-stamp.json'
      $stamp = $null; if (Test-Path -LiteralPath $stampFile) { try { $stamp = Get-Content -LiteralPath $stampFile -Raw | ConvertFrom-Json } catch {} }
      # -With50T: the regression bundle also carries the optional 50T chip database, because the repository's own test pack::tests::chipdb_verified_against_bundle_when_present
      # (and `validate-pack artix7` without --allow-missing-chipdb) expect every chip database the pack lists (known open point OQ-45); the default release bundle has the 100T only
      $need = (-not (Test-Path -LiteralPath (Join-Path $script:BundleDir 'oss\bin\yosys.exe'))) -or (-not (Test-Path -LiteralPath (Join-Path $script:BundleDir 'data\chipdb\chipdb-xc7a50t.bin'))) -or (-not $stamp) -or ($stamp.makeBundleSha -ne $sha)
      $how = 'kept the existing bundle'
      if ($need) {
        $m = Invoke-Proc $pwsh ("-NoProfile -ExecutionPolicy Bypass -File `"$mb`" -Out $($script:BundleDir) -AppDir $($script:TargetDir)\release -With50T -Force") $proj (Join-Path $script:RunDir 'make-bundle.log') 900
        if ($m.Exit -eq 0 -and (Test-Path -LiteralPath (Join-Path $script:BundleDir 'oss\bin\yosys.exe'))) { $how = 'built by make-bundle.ps1' }
        else {
          # the inputs of make-bundle live outside git and may be gone: fall back to the newest scratchpad release bundle
          $fb = Get-ChildItem -LiteralPath 'C:\Users\Sajid\AppData\Local\Temp\claude\7362a5c8c676c882\661f218c-5c65-4725-9ea5-cf04e9efe5ec\scratchpad' -Directory -Filter 'similera-bundle-rc*' -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
          if ($fb) {
            $rc = Invoke-Proc 'robocopy.exe' ("`"$($fb.FullName)`" `"$($script:BundleDir)`" /E /NFL /NDL /NJH /NJS /NP") $null (Join-Path $script:RunDir 'bundle-fallback.log') 900
            if ($rc.Exit -lt 8) { $how = "make-bundle failed (exit $($m.Exit)); copied $($fb.Name)" }
          }
        }
      }
      if (-not (Test-Path -LiteralPath (Join-Path $script:BundleDir 'oss\bin\yosys.exe'))) { return @{ Status = 'FAIL'; Note = 'no tool bundle (make-bundle failed and no fallback)'; Exit = $null } }
      # put the freshly built program and this commit's packs, boards and templates into the bundle
      foreach ($f in 'similera.exe', 'similera-cli.exe') { Copy-Item -LiteralPath (Join-Path $script:TargetDir "release\$f") -Destination (Join-Path $script:BundleDir $f) -Force }
      $rcOpt = '/E /XF .gitignore /NFL /NDL /NJH /NJS /NP'
      [void](Invoke-Proc 'robocopy.exe' ("`"$proj\packs`" `"$($script:BundleDir)\packs`" $rcOpt") $null (Join-Path $script:RunDir 'sync-packs.log') 120)
      [void](Invoke-Proc 'robocopy.exe' ("`"$proj\boards\nexys_a7_100`" `"$($script:BundleDir)\boards\nexys_a7_100`" $rcOpt") $null (Join-Path $script:RunDir 'sync-boards.log') 120)
      [void](Invoke-Proc 'robocopy.exe' ("`"$proj\core\templates`" `"$($script:BundleDir)\templates`" $rcOpt") $null (Join-Path $script:RunDir 'sync-templates.log') 120)
      @{ makeBundleSha = $sha; updated = (Get-Date).ToString('s'); how = $how } | ConvertTo-Json | Set-Content -LiteralPath $stampFile -Encoding ascii
      return @{ Status = 'PASS'; Note = $how; Exit = 0 }
    }
    if ($r.Status -ne 'PASS') { $abort = $true; Skip-Rest ("a required step did not pass: " + $script:St.steps[$script:St.steps.Count - 1].name + " (" + $r.Note + ")") }
  } elseif (-not $abort) { Skip-Rest 'window end'; $abort = $true }

  # ------------------------------------------------------------------------------------------------------------------------ 4. cargo test
  if (-not $abort -and (Test-WindowOpen)) {
    function Parse-CargoTest([string]$Text) {
      $p = 0; $f = 0; $i = 0; $n = 0
      foreach ($m in [regex]::Matches($Text, 'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored')) { $n++; $p += [int]$m.Groups[2].Value; $f += [int]$m.Groups[3].Value; $i += [int]$m.Groups[4].Value }
      $skips = @(($Text -split "`n") | Where-Object { $_ -match '(?i)\bskipped\b' -and $_ -notmatch '(?i)symlink|\blinks?\b|junction|xc7a200t|trimmed bundle|this bundle has the 50T data' } | Select-Object -First 6)
      $names = @([regex]::Matches($Text, '(?m)^test (\S+) \.\.\. FAILED') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
      return @{ Suites = $n; Passed = $p; Failed = $f; Ignored = $i; Skips = $skips; FailedNames = $names }
    }
    # tests that fail only because of the environment of an unattended session (no clipboard in a locked / disconnected RDP
    # session: rdpclip is not running). The author asked (2026-12-04) not to fix the test for now: it is reported as WARN
    # ('known environment-dependent failure') only when it is the ONLY failed test; any other failed test still fails the run.
    $knownEnvFailures = @('export::tests::text_reaches_the_windows_clipboard')
    $testRuns = if ($Quick) { @(@{ Name = 'cargo test (quick: core lib)'; Args = 'test -p similera-core --lib --release --no-fail-fast --locked --offline -- --nocapture' }, @{ Name = 'cargo test (quick: cli_flow)'; Args = 'test -p similera-core --test cli_flow --release --no-fail-fast --locked --offline -- --nocapture' }) }
                else { @(@{ Name = 'cargo test --workspace'; Args = 'test --workspace --release --no-fail-fast --locked --offline -- --nocapture' }) }
    foreach ($tr in $testRuns) {
      if (-not (Test-WindowOpen)) { break }
      $tname = $tr.Name; $targs = $tr.Args
      [void](Invoke-Step $tname {
        $safe = ($tname -replace '[^\w]+', '_')
        $t = Invoke-Proc $cargo.Source $targs $proj (Join-Path $script:RunDir "$safe.log") 3600 -Merge
        if ($t.Skipped) { return @{ Status = 'SKIP'; Note = $t.Skipped; Exit = $null } }
        $txt = Get-Content -LiteralPath $t.Log -Raw
        $s = Parse-CargoTest $txt
        # per-suite times: the 'Running <target>' line names the suite, the 'test result' line that follows has its time
        $rows = New-Object System.Collections.Generic.List[string]; $cur = ''
        foreach ($ln in ($txt -split "`n")) {
          if ($ln -cmatch '^\s*Running\s+(.*?)\s*(\(|$)') { $cur = $Matches[1] }
          elseif ($ln -match 'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored.*finished in ([\d\.]+)s') { $rows.Add(('{0},{1},{2},{3},{4},{5}' -f ($cur -replace ',', ' '), $Matches[1], $Matches[2], $Matches[3], $Matches[4], $Matches[5])) }
        }
        Set-Content -LiteralPath (Join-Path $script:RunDir ("suites-{0}.csv" -f $safe)) -Value (@('suite,result,passed,failed,ignored,seconds') + $rows) -Encoding ascii
        $note = "{0} suites, {1} passed, {2} failed, {3} ignored" -f $s.Suites, $s.Passed, $s.Failed, $s.Ignored
        if ($t.TimedOut) { return @{ Status = 'FAIL'; Note = "timed out; $note"; Exit = $t.Exit; Log = $t.Log; PeakMB = $t.PeakMB } }
        $onlyKnown = ($s.Failed -gt 0) -and ($s.FailedNames.Count -eq $s.Failed) -and (@($s.FailedNames | Where-Object { $knownEnvFailures -notcontains $_ }).Count -eq 0)
        if ($onlyKnown -and -not $s.Skips.Count) { return @{ Status = 'WARN'; Note = ("$note; KNOWN environment-dependent failure (the only failed test): " + ($s.FailedNames -join ', ') + ' (no clipboard in this session: not a regression)'); Exit = $t.Exit; Log = $t.Log; PeakMB = $t.PeakMB } }
        if ($t.Exit -ne 0 -or $s.Failed -gt 0) { return @{ Status = 'FAIL'; Note = ($note + $(if ($s.FailedNames.Count) { '; failed: ' + ($s.FailedNames -join ', ') } else { '' })); Exit = $t.Exit; Log = $t.Log; PeakMB = $t.PeakMB } }
        if ($s.Skips.Count -gt 0) { return @{ Status = 'FAIL'; Note = ("$note; tool-backed tests SKIPPED although SIMILERA_BUNDLE is set: " + (($s.Skips | ForEach-Object { $_.Trim() }) -join ' || ')); Exit = $t.Exit; Log = $t.Log; PeakMB = $t.PeakMB } }
        return @{ Status = 'PASS'; Note = $note; Exit = $t.Exit; Log = $t.Log; PeakMB = $t.PeakMB }
      })
    }
  } elseif (-not $abort) { Skip-Rest 'window end' }

  # ------------------------------------------------------------------------------------------------------------------------ 5. CLI flow checks
  if (-not $abort -and (Test-WindowOpen)) {
    $cli = Join-Path $script:BundleDir 'similera-cli.exe'
    $flow = Join-Path $script:RunDir 'flow'
    New-Item -ItemType Directory -Force -Path $flow | Out-Null
    $fx = Join-Path $proj 'core\tests\fixtures'
    foreach ($n in 'led4', 'mini-cpu') { Copy-Item -LiteralPath (Join-Path $fx $n) -Destination (Join-Path $flow $n) -Recurse -Force }
    $led = Join-Path $flow 'led4'; $mini = Join-Path $flow 'mini-cpu'
    function Bit-Size([string]$Dir) { $b = Get-ChildItem -LiteralPath $Dir -Filter '*.bit' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1; if ($b) { return $b.Length } else { return -1 } }
    function Cli-Check([string]$Name, [string]$ArgLine, [int]$Expect = 0, [string]$Match = '', [int]$Timeout = 300, [scriptblock]$After = $null) {
      if (-not (Test-WindowOpen)) { return }
      [void](Invoke-Step "cli: $Name" {
        $safe = ($Name -replace '[^\w]+', '_')
        $r = Invoke-Proc $cli $ArgLine $flow (Join-Path $script:RunDir "cli-$safe.log") $Timeout
        if ($r.Skipped) { return @{ Status = 'SKIP'; Note = $r.Skipped; Exit = $null } }
        if ($r.TimedOut) { return @{ Status = 'FAIL'; Note = 'timed out'; Exit = $r.Exit; Log = $r.Log } }
        $txt = Get-Content -LiteralPath $r.Log -Raw
        if ($r.Exit -ne $Expect) { return @{ Status = 'FAIL'; Note = "exit $($r.Exit), expected $Expect"; Exit = $r.Exit; Log = $r.Log } }
        if ($Match -and $txt -notmatch $Match) { return @{ Status = 'FAIL'; Note = "output does not match /$Match/"; Exit = $r.Exit; Log = $r.Log } }
        $extra = ''
        if ($After) { $ar = & $After; if ($ar) { if (-not $ar.Ok) { return @{ Status = 'FAIL'; Note = $ar.Note; Exit = $r.Exit; Log = $r.Log } }; $extra = $ar.Note } }
        return @{ Status = 'PASS'; Note = $extra; Exit = $r.Exit; Log = $r.Log }
      })
    }
    $bundleArg = "--bundle $($script:BundleDir)"
    Cli-Check 'doctor --no-board' "doctor --no-board $bundleArg" 0 '0 problems'
    Cli-Check 'packs list' "packs list $bundleArg" 0
    Cli-Check 'validate-pack artix7' "validate-pack $($script:BundleDir)\packs\artix7 --allow-missing-chipdb $bundleArg" 0
    Cli-Check 'validate-pack nexys_a7_100' "validate-pack $($script:BundleDir)\boards\nexys_a7_100 $bundleArg" 0
    Cli-Check 'data verify' "data verify $bundleArg" 0
    Cli-Check 'explain --list' 'explain --list' 0
    Cli-Check 'simulate mini-cpu' "simulate $mini $bundleArg" 0 'TB RESULT: PASS \(32 checks\)' 300
    Cli-Check 'build mini-cpu' "build $mini $bundleArg" 0 '' 1200 { $s = Bit-Size $mini; @{ Ok = ($s -eq 3825892); Note = "bitstream $s bytes (expected 3,825,892)" } }
    Cli-Check 'build led4' "build $led $bundleArg" 0 '' 1200 { $s = Bit-Size $led; @{ Ok = ($s -eq 3825892); Note = "bitstream $s bytes (expected 3,825,892)" } }
    Cli-Check 'lint mini-cpu' "lint $mini $bundleArg" 0
    Cli-Check 'schem mini-cpu' "schem $mini --svg $flow\mini-cpu-schem.svg $bundleArg" 0 '' 300 { @{ Ok = (Test-Path -LiteralPath "$flow\mini-cpu-schem.svg"); Note = 'svg written' } }
    $tbp = Join-Path $mini 'tb_mini_cpu_ports.sv'
    $tbArg = if (Test-Path -LiteralPath $tbp) { "--tb $tbp" } else { '' }
    Cli-Check 'simulate-netlist mini-cpu' "simulate-netlist $mini $tbArg $bundleArg" 0 '0 mismatches' 600
    Cli-Check 'report mini-cpu' "report $mini --format md" 0
    Cli-Check 'pins check mini-cpu' "pins check $mini" 0
  } elseif (-not $abort) { Skip-Rest 'window end' }

  # ------------------------------------------------------------------------------------------------------------------------ 6. clean-run (once a day)
  if (-not $abort -and -not $Quick -and (Test-WindowOpen)) {
    $marker = Join-Path $script:LogsRoot ("clean-run-{0}.done" -f (Get-Date -Format 'yyyy-MM-dd'))
    if (Test-Path -LiteralPath $marker) { [void](Invoke-Step 'clean-run' { return @{ Status = 'SKIP'; Note = 'already passed today'; Exit = $null } }) }
    else {
      # a FRESH release bundle zip (the default release shape: 100T only), unpacked into its own folder, then the empty-environment run from it
      $zipOut = 'C:\Research\regression-bundle-zip'; $unz = 'C:\Research\regression-bundle-unzipped'
      [void](Invoke-Step 'clean-run: build the bundle zip' {
        $mb = Join-Path $tools 'make-bundle.ps1'
        $m = Invoke-Proc $pwsh ("-NoProfile -ExecutionPolicy Bypass -File `"$mb`" -Out $zipOut -AppDir $($script:TargetDir)\release -Zip -Force") $proj (Join-Path $script:RunDir 'make-bundle-zip.log') 1200
        if ($m.Skipped) { return @{ Status = 'SKIP'; Note = $m.Skipped; Exit = $null } }
        if ($m.Exit -ne 0 -or -not (Test-Path -LiteralPath "$zipOut.zip")) { return @{ Status = 'FAIL'; Note = "make-bundle -Zip failed (exit $($m.Exit))"; Exit = $m.Exit; Log = $m.Log } }
        return @{ Status = 'PASS'; Note = ('zip {0:N1} MB' -f ((Get-Item -LiteralPath "$zipOut.zip").Length / 1MB)); Exit = 0; Log = $m.Log; PeakMB = $m.PeakMB }
      })
      [void](Invoke-Step 'clean-run: unpack the zip' {
        if (-not (Test-Path -LiteralPath "$zipOut.zip")) { return @{ Status = 'SKIP'; Note = 'no zip'; Exit = $null } }
        if (Test-Path -LiteralPath $unz) { Remove-Item -LiteralPath $unz -Recurse -Force }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [System.IO.Compression.ZipFile]::ExtractToDirectory("$zipOut.zip", $unz)
        return @{ Status = 'PASS'; Note = ('{0:N0} files' -f @(Get-ChildItem -LiteralPath $unz -Recurse -File).Count); Exit = 0 }
      })
      [void](Invoke-Step 'clean-run' {
        if (-not (Test-Path -LiteralPath "$unz\similera-cli.exe")) { return @{ Status = 'SKIP'; Note = 'no unpacked bundle'; Exit = $null } }
        $cr = Invoke-Proc $pwsh ("-NoProfile -ExecutionPolicy Bypass -File `"$tools\clean-run.ps1`" -Bundle $unz -Work $($script:RunDir)\clean-work -Log $($script:RunDir)\clean-run.log") $proj (Join-Path $script:RunDir 'clean-run.out.log') 1200
        if ($cr.Skipped) { return @{ Status = 'SKIP'; Note = $cr.Skipped; Exit = $null } }
        if ($cr.Exit -eq 0 -and -not $cr.TimedOut) { Set-Content -LiteralPath $marker -Value (Get-Date).ToString('s') -Encoding ascii; return @{ Status = 'PASS'; Note = 'clean-environment run from the freshly built and unpacked zip'; Exit = 0; Log = $cr.Log } }
        return @{ Status = 'FAIL'; Note = $(if ($cr.TimedOut) { 'timed out' } else { "exit $($cr.Exit)" }); Exit = $cr.Exit; Log = $cr.Log }
      })
    }
  }

  # ------------------------------------------------------------------------------------------------------------------------ 7. GUI part
  $guiOff = $false
  $dk = Test-Desktop
  $script:St.desktop = $dk.Reason; Save-Status
  if ($abort) {
    [void](Invoke-Step 'gui' { return @{ Status = 'SKIP'; Note = 'GUI not run: a required earlier step (checkout, build or bundle) did not pass'; Exit = $null } })
  }
  elseif ($Quick -or $SkipGui) {
    [void](Invoke-Step 'gui: desktop check' { return @{ Status = 'SKIP'; Note = ("GUI not run in this mode; desktop: " + $dk.Reason + $(if ($dk.Available) { ' (available)' } else { ' (unavailable)' })); Exit = $null } })
  }
  elseif (-not $dk.Available) {
    [void](Invoke-Step 'gui' { return @{ Status = 'SKIP'; Note = ("GUI skipped: desktop locked/unavailable (" + $dk.Reason + ")"); Exit = $null } })
  }
  elseif (-not (Test-WindowOpen)) { Skip-Rest 'window end' }
  else {
    try { (Get-Process -Id $PID).PriorityClass = 'Normal' } catch {}   # the GUI scripts need normal responsiveness
    $exe = Join-Path $script:BundleDir 'similera.exe'; $cliExe = Join-Path $script:BundleDir 'similera-cli.exe'
    $guiRoot = Join-Path $script:RunDir 'gui'; New-Item -ItemType Directory -Force -Path $guiRoot | Out-Null
    # result of a GUI script: PASS / FAIL / SKIP from its exit code and the row counts it prints
    function Parse-GuiResult([string]$Text, [int]$Exit, [bool]$TimedOut) {
      if ($TimedOut) { return @{ Status = 'FAIL'; Note = 'timed out' } }
      $failed = $null; $total = $null
      if ($Text -match '(\d+) of (\d+) rows OK') { $total = [int]$Matches[2]; $failed = $total - [int]$Matches[1] }
      elseif ($Text -match 'rows[=:]\s*(\d+),?\s*failed[=:]\s*(\d+)') { $total = [int]$Matches[1]; $failed = [int]$Matches[2] }
      if ($Text -match 'BLANK capture') { return @{ Status = 'SKIP'; Note = 'captures came out blank (the session did not paint the window)' } }
      # exit 3 of gui-audit.ps1: the desktop was locked, real-input rows are 'not verified' (not findings)
      if ($Exit -eq 3 -or $Text -match 'INCOMPLETE: desktop locked') { $at = ''; if ($Text -match 'desktop locked at (\d\d:\d\d)') { $at = $Matches[1] }; $script:GuiIncompleteAt = $at; return @{ Status = 'SKIP'; Note = "GUI incomplete (desktop locked at $at): real-input rows not verified, none is a finding" } }
      if ($null -ne $failed) { if ($failed -gt 0) { return @{ Status = 'FAIL'; Note = "$failed of $total rows failed" } } else { return @{ Status = 'PASS'; Note = "$total rows OK" } } }
      if ($Exit -eq 0) { return @{ Status = 'PASS'; Note = 'exit 0' } }
      if ($Exit -eq 2) { return @{ Status = 'FAIL'; Note = 'the harness failed (exit 2)' } }
      return @{ Status = 'FAIL'; Note = "exit $Exit" }
    }
    function Run-Gui([string]$Label, [string]$Script, [string]$ArgLine, [int]$Timeout = 1500) {
      if ($script:GuiOff) { [void](Invoke-Step "gui: $Label" { return @{ Status = 'SKIP'; Note = 'GUI skipped: ' + $script:GuiWhy; Exit = $null } }); return }
      if (-not (Test-WindowOpen)) { return }
      [void](Invoke-Step "gui: $Label" {
        $d = Test-Desktop
        if (-not $d.Available) { $script:GuiOff = $true; $script:GuiWhy = "desktop locked/unavailable ($($d.Reason))"; return @{ Status = 'SKIP'; Note = "GUI skipped: $($script:GuiWhy)"; Exit = $null } }
        if (-not (Wait-UserIdle 60 600)) { $script:GuiOff = $true; $script:GuiWhy = 'the user is active (not idle for 60 s within 10 min)'; return @{ Status = 'SKIP'; Note = "GUI skipped: $($script:GuiWhy)"; Exit = $null } }
        $work = Join-Path $guiRoot $Label
        $res = $null
        for ($attempt = 1; $attempt -le 2; $attempt++) {
          Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
          New-Item -ItemType Directory -Force -Path $work | Out-Null
          $log = Join-Path $script:RunDir ("gui-{0}-{1}.log" -f $Label, $attempt)
          $a = $ArgLine.Replace('{WORK}', $work).Replace('{OUT}', (Join-Path $script:RunDir "gui-$Label.md"))
          $pr = Invoke-Proc $pwsh ("-NoProfile -ExecutionPolicy Bypass -File `"$Script`" $a") $proj $log $Timeout
          if ($pr.Skipped) { return @{ Status = 'SKIP'; Note = $pr.Skipped; Exit = $null } }
          $txt = Get-Content -LiteralPath $log -Raw -ErrorAction SilentlyContinue
          $res = Parse-GuiResult $txt $pr.Exit $pr.TimedOut
          $res.Exit = $pr.Exit; $res.Log = $log
          # a script that FAILED while the desktop is now locked / disconnected did not find a defect: its real-input rows could not run
          if ($res.Status -eq 'FAIL') {
            $d2 = Test-Desktop
            if (-not $d2.Available) {
              $at = (Get-Date).ToString('HH:mm'); $script:GuiIncompleteAt = $at; $script:GuiOff = $true; $script:GuiWhy = "desktop locked/unavailable ($($d2.Reason))"
              $res = @{ Status = 'SKIP'; Note = "GUI incomplete (desktop unavailable at $at, $($d2.Reason)): the failure is not counted as a finding (was: $($res.Note))"; Exit = $pr.Exit; Log = $log }
              break
            }
          }
          if ($script:GuiIncompleteAt -and $res.Status -eq 'SKIP') { $script:GuiOff = $true; $script:GuiWhy = "desktop locked at $($script:GuiIncompleteAt)"; break }
          if ($res.Status -ne 'FAIL' -or $attempt -ge 2) { break }
          Start-Sleep -Seconds 20
          if (-not (Test-WindowOpen)) { break }
          $res.Note = $res.Note + ' (retrying once)'
        }
        return $res
      })
    }
    $script:GuiOff = $false; $script:GuiWhy = ''; $script:GuiIncompleteAt = $null
    $golden = (Test-Path -LiteralPath (Join-Path $proj 'tests\golden')) -and (@(Get-ChildItem -LiteralPath (Join-Path $proj 'tests\golden') -Filter '*.png' -ErrorAction SilentlyContinue).Count -gt 0)
    $audArgs = "-Exe $exe -Bundle $($script:BundleDir) -Theme dark -Scale 1.0 -Out {OUT}" + $(if ($golden) { ' -Golden' } else { '' })
    Run-Gui 'audit' (Join-Path $tools 'gui-audit.ps1') $audArgs 2700
    $std = "-Exe $exe -Bundle $($script:BundleDir) -Work {WORK} -Out {OUT}"
    foreach ($v in 'gs1-gs12', 'gs11-gs7', 'gs13', 'gs14b', 'gs15', 'gs16', 'gs9', 'wave-style', 'schematic', 'lint', 'wizard-templates') {
      $sp = Join-Path $tools "verify-$v.ps1"
      if (Test-Path -LiteralPath $sp) { Run-Gui "verify-$v" $sp $std 1500 } else { [void](Invoke-Step "gui: verify-$v" { return @{ Status = 'SKIP'; Note = 'script not in this commit'; Exit = $null } }) }
    }
    $sp = Join-Path $tools 'verify-gs17.ps1'
    if (Test-Path -LiteralPath $sp) { Run-Gui 'verify-gs17' $sp "-Exe $exe -Cli $cliExe -Work {WORK} -Out {OUT}" 1500 }
    $sp = Join-Path $tools 'verify-gs8.ps1'
    if (Test-Path -LiteralPath $sp) {
      $p8 = Join-Path $guiRoot 'gs8-project'; if (-not (Test-Path -LiteralPath $p8)) { Copy-Item -LiteralPath (Join-Path $fx 'mini-cpu') -Destination $p8 -Recurse }
      Run-Gui 'verify-gs8' $sp "-Exe $exe -Bundle $($script:BundleDir) -Project $p8 -Work {WORK}" 1500
    }
  }
}
catch {
  Write-RLog ("UNEXPECTED ERROR: " + $_.Exception.Message + " at " + $_.InvocationInfo.PositionMessage)
  $script:St.counts.fail++
}
finally {
  Stop-AllKids
  $script:St.current = $null
  $windowCut = (Secs-ToWindowEnd) -lt 0
  $script:St.state = if ($script:St.counts.fail -gt 0) { 'finished with failures' } elseif ($windowCut) { 'stopped at the window end' } else { 'finished' }
  $script:St.ended = (Get-Date).ToString('s')
  Save-Status
  # summary.md
  $c = $script:St.counts
  $md = New-Object System.Collections.Generic.List[string]
  $md.Add("# Scheduled regression $($script:St.run)")
  $md.Add('')
  $md.Add("- window: $($script:St.window.name) $($script:St.window.start) -> $($script:St.window.end)$(if ($script:St.quick) { ' (quick mode)' })")
  $md.Add("- started $($script:St.started), ended $($script:St.ended): **$($script:St.state)**")
  $md.Add("- commit: $($script:St.commit) - $($script:St.commitSubject) [$($script:St.source)]")
  $md.Add("- PASS $($c.pass), FAIL $($c.fail), SKIP $($c.skip), WARN $($c.warn) (WARN = known environment-dependent failure, not a regression)")
  $md.Add("- desktop at the GUI check: $($script:St.desktop)")
  if ($script:GuiIncompleteAt) { $md.Add("- **GUI incomplete (desktop locked at $($script:GuiIncompleteAt))**: the real-input rows after that moment are 'not verified', not findings; rerun in an unlocked window for them") }
  $md.Add('')
  $md.Add('| Step | Status | Seconds | Note |')
  $md.Add('|---|---|---|---|')
  foreach ($s in $script:St.steps) { $pk = ''; if ($s.peakMB) { $pk = " [peak $($s.peakMB) MB]" }; $md.Add(("| {0} | {1} | {2} | {3}{4} |" -f $s.name, $s.status, $s.seconds, (([string]$s.note) -replace '\|', '/'), $pk)) }
  $bad = @($script:St.steps | Where-Object { $_.status -eq 'FAIL' })
  if ($bad.Count -gt 0) { $md.Add(''); $md.Add('## Failures'); foreach ($s in $bad) { $md.Add("- **$($s.name)**: $($s.note) (log: $($s.log))") } }
  $wn = @($script:St.steps | Where-Object { $_.status -eq 'WARN' })
  if ($wn.Count -gt 0) { $md.Add(''); $md.Add('## Warnings (known environment-dependent, not regressions)'); foreach ($s in $wn) { $md.Add("- **$($s.name)**: $($s.note) (log: $($s.log))") } }
  $sk = @($script:St.steps | Where-Object { $_.status -eq 'SKIP' })
  if ($sk.Count -gt 0) { $md.Add(''); $md.Add('## Skipped'); foreach ($s in $sk) { $md.Add("- $($s.name): $($s.note)") } }
  $md.Add(''); $md.Add('Report only: this run changed no code and pushed nothing.')
  Set-Content -LiteralPath (Join-Path $script:RunDir 'summary.md') -Value $md -Encoding utf8
  # history.csv
  $hist = Join-Path $script:LogsRoot 'history.csv'
  if (-not (Test-Path -LiteralPath $hist)) { Set-Content -LiteralPath $hist -Value 'run,started,ended,window,commit,state,pass,fail,skip,summary' -Encoding ascii }
  Add-Content -LiteralPath $hist -Value ('{0},{1},{2},{3},{4},{5},{6},{7},{8},{9}' -f $script:St.run, $script:St.started, $script:St.ended, $script:St.window.name, $(if ($script:St.commit.Length -ge 10) { $script:St.commit.Substring(0, 10) } else { $script:St.commit }), ($script:St.state -replace ',', ';'), $c.pass, $c.fail, $c.skip, (Join-Path $script:RunDir 'summary.md')) -Encoding ascii
  Write-RLog "done: PASS $($c.pass) FAIL $($c.fail) SKIP $($c.skip) - $($script:St.state)"
  Exit-Lock
  [void][RegNative]::SetThreadExecutionState([uint32]2147483648)   # ES_CONTINUOUS: sleep allowed again
}
if ($script:St.counts.fail -gt 0) { exit 1 } else { exit 0 }





