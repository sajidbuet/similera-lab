# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Acceptance GB-T1 (spec 4.6): every template with `test: elab` elaborates with read_slang --top <top>; every `test: sim` template compiles with its
# `design:` template under iverilog -g2012 and vvp prints `TB RESULT: PASS`; every template also compiles with iverilog -g2012; at least 6 templates.
# Templates have `{{id}}` markers (header `# param:` lines give the defaults); `test: wrap` snippets are tested inside a module made from their `# wrap:` port list.
# This script renders the DEFAULT values only; the width/name/polarity variations are checked by `cargo test -p similera-core --test templates_tools`.
# Usage: powershell -File templates.ps1 -Bundle <bundle-dir>   (the tool bundle of docs/research/measurements/bundle/README.md)
param([Parameter(Mandatory)][string]$Bundle)
$ErrorActionPreference = 'Stop'
$tpl = Join-Path $PSScriptRoot '..\templates'
$yosys = "$Bundle\oss\bin\yosys.exe"; $iv = "$Bundle\oss\bin\iverilog.exe"; $vvp = "$Bundle\oss\bin\vvp.exe"
$work = Join-Path ([IO.Path]::GetTempPath()) "similera-tpl-$PID"; New-Item -ItemType Directory -Force $work | Out-Null
function Expand-Markers($text, $defaults) {
  $high = ($defaults['rst_pol'] -eq 'high'); $rst = if ($defaults['rst']) { $defaults['rst'] } else { 'rst_n' }
  $derived = @{ rst_active = $(if ($high) { $rst } else { "!$rst" }); rst_assert = $(if ($high) { "1'b1" } else { "1'b0" }); rst_release = $(if ($high) { "1'b0" } else { "1'b1" }) }
  [regex]::Replace($text, '\{\{\s*(\w+)\s*\}\}', { param($m) $k = $m.Groups[1].Value; if ($derived.ContainsKey($k)) { $derived[$k] } elseif ($defaults.ContainsKey($k)) { $defaults[$k] } else { throw "unknown marker $k" } })
}
function Read-Tpl($f) {
  $raw = (Get-Content -Raw $f) -replace "`r`n", "`n"
  $head, $body = $raw -split "`n---`n", 2
  $h = @{}; $defaults = @{}
  foreach ($l in $head -split "`n") {
    if ($l -match '^#\s*param:\s*(.*)$') { $p = $Matches[1] -split '\|' | ForEach-Object { $_.Trim() }; $defaults[$p[0]] = $p[3] }
    elseif ($l -match '^#\s*(\w+):\s*(.*)$') { $h[$Matches[1]] = $Matches[2].Trim() }
  }
  $body = Expand-Markers $body $defaults
  if ($h['test'] -eq 'wrap') { $body = "module wrap_t ($(Expand-Markers $h['wrap'] $defaults));`n$body`nendmodule`n" }
  [pscustomobject]@{ Id = [IO.Path]::GetFileNameWithoutExtension($f); H = $h; Body = $body }
}
function Invoke-Tool($exe, $toolArgs) {
  $psi = New-Object Diagnostics.ProcessStartInfo; $psi.FileName = $exe; $psi.Arguments = $toolArgs; $psi.WorkingDirectory = $work
  $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
  $psi.Environment.Clear(); foreach ($k in 'SystemRoot', 'windir', 'TEMP', 'TMP') { $v = [Environment]::GetEnvironmentVariable($k); if ($v) { $psi.Environment[$k] = $v } }
  $psi.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
  $p = [Diagnostics.Process]::Start($psi); $o = $p.StandardOutput.ReadToEndAsync(); $e = $p.StandardError.ReadToEndAsync(); $p.WaitForExit()
  [pscustomobject]@{ Rc = $p.ExitCode; Out = $o.Result + $e.Result }
}
$all = Get-ChildItem $tpl -Filter *.tpl | ForEach-Object { Read-Tpl $_.FullName }
$fail = 0
if ($all.Count -lt 6) { "FAIL: only $($all.Count) templates"; $fail++ }
foreach ($t in $all) { Set-Content "$work\$($t.Id).sv" $t.Body -NoNewline -Encoding ascii }
foreach ($t in $all) {
  $f = "$work\$($t.Id).sv"; $res = @()
  # every template compiles on its own (testbenches together with their design)
  $files = @($f); if ($t.H['design']) { $files += "$work\$($t.H['design']).sv" }
  $r = Invoke-Tool $iv ("-g2012 -s $($t.H['top']) -o `"$work\$($t.Id).vvp`" " + (($files | ForEach-Object { "`"$_`"" }) -join ' '))
  $res += "iverilog rc=$($r.Rc)"; if ($r.Rc -ne 0) { $fail++; $r.Out }
  if ($t.H['test'] -ne 'sim') {
    $r = Invoke-Tool $yosys "-q -p `"read_slang --top $($t.H['top']) $f`""
    $res += "read_slang rc=$($r.Rc)"; if ($r.Rc -ne 0) { $fail++; $r.Out }
  } else {
    $r = Invoke-Tool $vvp "`"$work\$($t.Id).vvp`""
    $ok = $r.Out -match 'TB RESULT: PASS'; $res += "vvp " + ($(if ($ok) { 'PASS' } else { 'NO PASS' })); if (-not $ok) { $fail++; $r.Out }
  }
  "{0,-16} {1,-5} {2}" -f $t.Id, $t.H['test'], ($res -join ', ')
}
"templates: $($all.Count), failures: $fail"
if ($fail -eq 0) { "PASS"; exit 0 } else { "FAIL"; exit 1 }
