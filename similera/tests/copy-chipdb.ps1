# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Copies the chip databases from a tool bundle into the Artix-7 pack folder (they are not committed: 40.1 MB and 30.5 MB), then validates the pack.
# Usage: .\copy-chipdb.ps1 -Bundle <bundle> [-Pack <packs\artix7>]
param([Parameter(Mandatory)][string]$Bundle, [string]$Pack = "$PSScriptRoot\..\packs\artix7")
$ErrorActionPreference = 'Stop'
$src = Join-Path $Bundle 'data\chipdb'
if (-not (Test-Path -LiteralPath $src)) { Write-Host "skipped: $src does not exist (no chip databases to copy)"; exit 0 }
New-Item -ItemType Directory -Force -Path (Join-Path $Pack 'chipdb') | Out-Null
foreach ($n in 'chipdb-xc7a100t.bin', 'chipdb-xc7a50t.bin') {
  $f = Join-Path $src $n
  if (Test-Path -LiteralPath $f) { Copy-Item -LiteralPath $f -Destination (Join-Path $Pack 'chipdb') -Force; Write-Host "copied $n" } else { Write-Host "not in the bundle: $n" }
}
$cli = Get-ChildItem -Path "$PSScriptRoot\..\..\similera-p1-target*\*\similera-cli.exe", "$PSScriptRoot\..\target\*\similera-cli.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
if ($cli) { & $cli.FullName validate-pack $Pack } else { Write-Host "similera-cli.exe not found: run `similera-cli validate-pack $Pack` yourself" }
