# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Creates an ignored work project `proj-sap1` from the SAP-1 book code (outside this repository; not committed, OQ-8 of docs/research/43-gui-feature-specs.md).
# Usage: powershell -File make-proj-sap1.ps1 [-Out <dir>] [-Book C:\Research\book-FLES\code]
param([string]$Out = (Join-Path $PSScriptRoot 'work\proj-sap1'), [string]$Book = 'C:\Research\book-FLES\code')
$ErrorActionPreference = 'Stop'
$xdc = Join-Path $PSScriptRoot '..\..\..\docs\research\measurements\k2\sap1-run\sap1.xdc'
if (-not (Test-Path "$Book\week12\rtl\sap1.sv")) { "skipped: no SAP-1 sources at $Book"; exit 2 }
if (Test-Path $Out) { Remove-Item -LiteralPath $Out -Recurse -Force }
New-Item -ItemType Directory -Force $Out | Out-Null
Copy-Item "$Book\week12\rtl\*.sv", "$Book\week12\rtl\lab12.hex", "$Book\week12\tb\tb_sap1.sv", "$Book\week07\rtl\sync2.sv", "$Book\week08\rtl\modn.sv" $Out
if (Test-Path $xdc) { Copy-Item $xdc $Out } else { "warning: sap1.xdc not found at $xdc" }
Set-Content "$Out\similera.proj" "format=1`nname=proj-sap1`ntop=lab12_board_top`npart=xc7a100tcsg324-1`nconstraints=sap1.xdc`nsim_top=tb_sap1`n" -Encoding ascii
"created $Out"
