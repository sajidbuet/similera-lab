param([string]$Bundle = $env:SIMILERA_BUNDLE, [string]$Cli, [string]$Out = "$PSScriptRoot\fixtures\pack")
# Captures the command lines the CURRENT flow records for the led4 and MINI-CPU fixtures (runs/<id>/commands.jsonl and build/synth.ys),
# with the project folder and the bundle masked (<PROJECT>, <BUNDLE>), as the golden files of tests/pack_resolver.rs (GB-D1, spec D1-2).
# Needs a bundle (SIMILERA_BUNDLE) and the release binary of similera-cli. Re-run only when flow.rs changes on purpose.
$ErrorActionPreference = 'Stop'
if (-not $Bundle -or -not (Test-Path -LiteralPath "$Bundle\xilinx\nextpnr-himbaechel.exe")) { throw 'SIMILERA_BUNDLE does not point at a bundle' }
if (-not $Cli) { throw 'pass -Cli <path to similera-cli.exe>' }
New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($name in 'led4', 'mini-cpu') {
  $src = "$PSScriptRoot\fixtures\$name"
  $work = Join-Path $env:TEMP "similera-gold-$name-$PID"
  if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
  New-Item -ItemType Directory $work | Out-Null
  Get-ChildItem -LiteralPath $src -File | Copy-Item -Destination $work
  & $Cli build $work --bundle $Bundle | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "build of $name failed (exit $LASTEXITCODE)" }
  $run = Get-ChildItem -LiteralPath "$work\runs" -Directory | Sort-Object Name | Select-Object -Last 1
  $mask = { param($s)
    $s = $s.Replace($work, '<PROJECT>').Replace($Bundle, '<BUNDLE>')
    $s = $s.Replace(($work -replace '\\', '/'), '<PROJECT>').Replace(($Bundle -replace '\\', '/'), '<BUNDLE>')
    $s }
  $lines = foreach ($l in Get-Content -LiteralPath "$($run.FullName)\commands.jsonl") {
    $r = $l | ConvertFrom-Json
    [pscustomobject]@{ tool = $r.tool; args = @($r.args | ForEach-Object { & $mask $_ }) } | ConvertTo-Json -Compress
  }
  Set-Content -LiteralPath "$Out\golden-commands-$name.jsonl" -Value $lines -Encoding utf8
  $ys = (Get-Content -LiteralPath "$work\build\synth.ys" -Raw)
  Set-Content -LiteralPath "$Out\golden-synth-$name.ys" -Value (& $mask $ys) -Encoding utf8 -NoNewline
  Write-Host "$name : $($lines.Count) commands, synth.ys $((Get-Item "$Out\golden-synth-$name.ys").Length) bytes"
  Remove-Item -LiteralPath $work -Recurse -Force
}
