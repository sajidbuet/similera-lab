# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Builds the pin part of a board pack (spec 43 section 9.13) from a Digilent master XDC (commented-out pin lines). Fixes two defects of the
# first generator (docs/research/measurements/gui-specs/board-data/make-board-json.ps1): the port name was cut at the first `]` ("SW[0"),
# and the clock key was `standard` instead of `std`.
# The vendor file does not give a pin direction. `dir` is derived from the section heading ONLY where the heading says it (switches, buttons,
# the clock and the reset are inputs; LEDs and the 7-segment display are outputs); every other section stays "not recorded" [I].
# Usage: make-board-json.ps1 -Xdc <master.xdc> -Id nexys_a7_100 -Title "Nexys A7-100T" -Part xc7a100t -Package csg324 -Speed 1 `
#          -ClockPort CLK100MHZ -Commit <sha> -XdcSha <sha256> -Out <board.json>
param([string]$Xdc,[string]$Id,[string]$Title,[string]$Part,[string]$Package,[string]$Speed,[string]$Out,[string]$ClockPort,[string]$Commit,[string]$XdcSha)
$ErrorActionPreference = 'Stop'
$section = 'misc'; $res = New-Object System.Collections.ArrayList; $mhz = $null
function Dir-Of($sec) {
  switch -Regex ($sec) {
    '^(clock_signal|switches|buttons|cpu_reset_button)$' { return 'in' }
    '^(leds|7_segment_display)$' { return 'out' }
    default { return 'not recorded' }
  }
}
foreach ($line in Get-Content $Xdc) {
  if ($line -match '^##\s*(.+?)\s*$' -and $line -notmatch 'This file|To use it|uncomment|rename|Note:') { $section = ($Matches[1] -replace '[^A-Za-z0-9]+', '_').Trim('_').ToLower(); continue }
  if ($line -match '^#\s*create_clock.*-period\s+([0-9.]+)') { $mhz = [math]::Round(1000.0 / [double]$Matches[1], 3); continue }
  if ($line -match 'PACKAGE_PIN\s+(\S+)\s+IOSTANDARD\s+(\S+)\s*\}\s*\[get_ports\s*\{\s*([^\s\}]+)\s*\}') {
    $pin = $Matches[1]; $std = $Matches[2]; $port = $Matches[3]
    $sch = ''; if ($line -match 'Sch=(\S+)') { $sch = $Matches[1] }
    $base = ($port -replace '\[\d+\]$', '')
    $idx = $null; if ($port -match '\[(\d+)\]$') { $idx = [int]$Matches[1] }
    $rid = (($port -replace '\[(\d+)\]$', '$1') -replace '[^A-Za-z0-9_]', '_').ToLower()
    $o = [ordered]@{ id = $rid; port = $port; base = $base; pin = $pin; group = $section; std = $std; dir = (Dir-Of $section); label = $(if ($sch) { $sch } else { $port }) }
    if ($null -ne $idx) { $o['index'] = $idx }
    [void]$res.Add([pscustomobject]$o)
  }
}
$clk = $res | Where-Object { $_.port -eq $ClockPort } | Select-Object -First 1
if (-not $clk) { throw "clock port $ClockPort not found" }
$ids = $res | Group-Object id | Where-Object { $_.Count -gt 1 }
if ($ids) { throw "duplicate resource ids: $($ids.Name -join ', ')" }
$pins = $res | Group-Object pin | Where-Object { $_.Count -gt 1 }
if ($pins) { throw "pin used twice: $($pins.Name -join ', ')" }
$doc = [ordered]@{ pack_format = 1; kind = 'board'; revision = 1; id = $Id; title = $Title; vendor = 'Digilent'
  device_pack = [ordered]@{ id = 'artix7'; min_revision = 1; max_revision = 1 }
  part = [ordered]@{ name = "$Part$Package-$Speed"; package = $Package; speed = "-$Speed" }
  clock = [ordered]@{ resource = $clk.id; port = $clk.port; pin = $clk.pin; mhz = $mhz; std = $clk.std }
  resources = $res; bank_voltage = 'not recorded'
  licence = [ordered]@{ pin_data = 'MIT (Digilent digilent-xdc; notice kept)'; notices = 'THIRD_PARTY.md'; source_repo = 'https://github.com/Digilent/digilent-xdc'; commit = $Commit; file_sha256 = $XdcSha } }
$doc | ConvertTo-Json -Depth 6 | Set-Content $Out -Encoding utf8
'{0}: {1} resources, clock {2} {3} MHz' -f $Id, $res.Count, $clk.pin, $mhz
