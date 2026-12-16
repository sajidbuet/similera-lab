# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-19 S5 check in the real window: Simulate schematic (spec 43 GS-19 slice a). Acceptance 1 (the half adder simulates from drawn input rows and
# matches the truth table), 2 (the flip-flop divider: q at half the clock rate), 4 (a schematic with an ERC error is refused with the message list,
# nothing simulated), 5 (an unchanged schematic simulates to a byte-identical VCD, the $date block aside). Own window only, private settings folder;
# the Simulate button and the drawing of input rows go through the SIMILERA_INJECT hook (real mouse input is the S6 audit).
# Usage: .\verify-simsch-sim.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Fixtures <core\tests\fixtures\simsch> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Fixtures, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 300 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'simsch-sim' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }

# ---- a small VCD reader: the series of one top-level signal of the testbench scope, times in ns
function Read-Vcd([string]$Path) {
  $lines = Get-Content -LiteralPath $Path
  $scale = 1.0; $ids = @{}; $depth = 0; $defs = $true; $t = 0.0; $series = @{}; $tsText = ''
  for ($k = 0; $k -lt $lines.Count; $k++) {
    $l = $lines[$k].Trim()
    if ($defs) {
      if ($l -match '^\$timescale') { $tsText = $l; $j = $k; while ($tsText -notmatch '\$end') { $j++; $tsText += ' ' + $lines[$j].Trim() }; if ($tsText -match '(\d+)\s*(s|ms|us|ns|ps|fs)') { $u = @{ s = 1e9; ms = 1e6; us = 1e3; ns = 1.0; ps = 1e-3; fs = 1e-6 }[$Matches[2]]; $scale = [double]$Matches[1] * $u } }
      elseif ($l -match '^\$scope') { $depth++ }
      elseif ($l -match '^\$upscope') { $depth-- }
      elseif ($l -match '^\$var\s+\S+\s+\d+\s+(\S+)\s+(\S+)' -and $depth -eq 1) { if (-not $ids.ContainsKey($Matches[1])) { $ids[$Matches[1]] = $Matches[2]; $series[$Matches[2]] = New-Object System.Collections.ArrayList } }
      elseif ($l -match '^\$enddefinitions') { $defs = $false }
      continue
    }
    if ($l -match '^#(\d+)') { $t = [double]$Matches[1] * $scale; continue }
    $id = $null; $v = $null
    if ($l -match '^([01xzXZ])(\S+)$') { $v = $Matches[1]; $id = $Matches[2] } elseif ($l -match '^b(\S+)\s+(\S+)$') { $v = $Matches[1]; $id = $Matches[2] }
    if ($id -and $ids.ContainsKey($id)) { [void]$series[$ids[$id]].Add([pscustomobject]@{ T = $t; V = $v }) }
  }
  $series
}
function At($series, [string]$Name, [double]$Ns) { $v = 'none'; foreach ($e in $series[$Name]) { if ($e.T -le $Ns) { $v = $e.V } else { break } }; $v }
function Strip-Date([string]$Path) { ((Get-Content -LiteralPath $Path -Raw) -replace '(?s)\$date.*?\$end', '$date $end') }
function Vcd-Path { Get-ChildItem -LiteralPath $proj -Recurse -Filter 'vwf.vcd' -File -ErrorAction SilentlyContinue | Select-Object -First 1 }
function Vcd-Stamp { $f = Vcd-Path; if ($f) { $f.LastWriteTimeUtc.Ticks } else { 0 } }
# one Simulate (the schematic's button, through the hook): wait for a new vwf.vcd and the end of the run
function Simulate([string]$File) {
  $before = Vcd-Stamp
  Hook-Line "simsch-sim:$File"
  $new = Wait-For { (Vcd-Stamp) -ne $before } 60
  [void](Wait-For { (State-Field 'job') -eq 'false' } 30)
  Start-Sleep -Milliseconds 800
  $new
}

$proj = Join-Path $Work 'schsim'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'half_adder.simsch') -Destination "$proj\half_adder.simsch"
Copy-Item -LiteralPath (Join-Path $Fixtures 'div2.simsch') -Destination "$proj\div2.simsch"
Copy-Item -LiteralPath (Join-Path $Fixtures 'half_adder_bad.simsch') -Destination "$proj\bad.simsch"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=schsim`ntop=div2`npart=xc7a100tcsg324-1"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-sim-test)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    # ---- acceptance 1: the half adder from drawn input rows
    $first = Simulate 'half_adder.simsch'
    Row 'Simulate half_adder.simsch runs the waveform simulation of its module' 'vwf_dut=half_adder, a new vwf.vcd' ("vcd=$first vwf_dut=" + (State-Field 'vwf_dut') + " half_adder.v=" + (Test-Path -LiteralPath "$proj\half_adder.v")) ($first -and (State-Field 'vwf_dut') -eq 'half_adder')
    Hook-Line 'wave-pattern:a,100,0011'
    Hook-Line 'wave-pattern:b,100,0101'
    $again = Simulate 'half_adder.simsch'
    $vcd = Vcd-Path
    $s = if ($again -and $vcd) { Read-Vcd $vcd.FullName } else { @{} }
    $obs = @(50, 150, 250, 350 | ForEach-Object { "t$_ ab=" + (At $s 'a' $_) + (At $s 'b' $_) + " s=" + (At $s 's' $_) + " c=" + (At $s 'c' $_) }) -join '; '
    $ok = $obs -eq 't50 ab=00 s=0 c=0; t150 ab=01 s=1 c=0; t250 ab=10 s=1 c=0; t350 ab=11 s=0 c=1'
    Row 'acceptance 1: drawn inputs a, b give the half-adder truth table (inputs kept across Simulate)' 'ab=00 s0 c0; 01 s1 c0; 10 s1 c0; 11 s0 c1' $obs $ok
    Start-Sleep -Milliseconds 500
    $shot = Shot 'simsch-sim-half-adder'
    Row 'capture of the waveform after Simulate schematic' 'a PNG' $shot ([bool]$shot)

    # ---- acceptance 5: the same schematic again gives the same VCD (the $date block aside)
    $copy = "$Work\vwf-1.vcd"; Copy-Item -LiteralPath $vcd.FullName -Destination $copy
    $third = Simulate 'half_adder.simsch'
    $same = $third -and ((Strip-Date $copy) -eq (Strip-Date (Vcd-Path).FullName))
    $hasDate = (Get-Content -LiteralPath $copy -Raw) -match '\$date'
    Row 'acceptance 5: an unchanged schematic simulates to a byte-identical VCD' 'equal after removing the $date block' ("new_run=$third equal=$same date_block_present=$hasDate") $same

    # ---- acceptance 2: the divider; the port named clk gets a clock
    $div = Simulate 'div2.simsch'
    $s2 = if ($div) { Read-Vcd (Vcd-Path).FullName } else { @{} }
    $rises = @($s2['clk'] | Where-Object { $_.V -eq '1' }).Count
    $qch = @($s2['q'] | Select-Object -Skip 1).Count
    $q1 = @($s2['q'] | Where-Object { $_.V -eq '1' } | Select-Object -First 2 | ForEach-Object { $_.T }) -join ','
    $c1 = @($s2['clk'] | Where-Object { $_.V -eq '1' } | Select-Object -First 3 | ForEach-Object { $_.T }) -join ','
    $ok2 = $div -and ($rises -ge 4) -and ([math]::Abs($qch - $rises) -le 1)
    Row 'acceptance 2: q of the divider changes once per rising clock edge (half the clock rate)' 'q changes = clock rises (+-1), at least 4' ("vwf_dut=" + (State-Field 'vwf_dut') + " clk_rises=$rises q_changes=$qch q_high_at=[$q1] clk_rise_at=[$c1]") $ok2

    # ---- acceptance 4: a rule-check error refuses the simulation with the messages
    $before = Vcd-Stamp
    Hook-Line 'simsch-sim:bad.simsch'
    Start-Sleep -Seconds 4
    $msgs = State-Field 'sch_msgs'
    $ok4 = ((Vcd-Stamp) -eq $before) -and ($msgs -match 'SCH-003') -and ((State-Field 'vwf_dut') -eq 'div2') -and ((State-Field 'job') -eq 'false')
    Row 'acceptance 4: bad.simsch is refused with its rule-check messages, nothing simulated' 'SCH-003 listed; no new vwf.vcd; the waveform still drives div2' ("vcd_unchanged=" + ((Vcd-Stamp) -eq $before) + " sch_msgs=$msgs vwf_dut=" + (State-Field 'vwf_dut') + " toast=" + (State-Field 'toast')) $ok4
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-19 S5: Simulate schematic (real window, injected Simulate and input drawing)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -ne 'OK' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
