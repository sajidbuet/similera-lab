# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
# SIMILERA Web (report 78, section 7): runs the browser test harness web-test.mjs (Node 23+, local Microsoft Edge, no other dependency).
#   pwsh -File similera\tools\web-test.ps1 -Out <results folder> [-Dist <folder>] [-Scenario <json>[,<json>...]] [-Build] [-- extra web-test.mjs arguments]
# -Build first runs build-web.ps1 and build-webflow.ps1 into the dist folder (otherwise nothing is built; the dist must exist).
# With several scenarios, each one writes into <Out>\<scenario name>. Exit code: 0 = all passed, 1 = a failure, 2 = the harness failed.
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Dist = "",
    [string[]]$Scenario = @(),
    [switch]$Build,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
$ErrorActionPreference = "Stop"
$ws = Split-Path -Parent $PSScriptRoot            # similera/
if (-not $Dist) { $Dist = Join-Path $ws "target-web\dist" }
if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw "node is not on PATH" }
if ($Build) {
    pwsh -File (Join-Path $PSScriptRoot "build-web.ps1") -Out $Dist; if ($LASTEXITCODE -ne 0) { exit 2 }
    pwsh -File (Join-Path $PSScriptRoot "build-webflow.ps1") -Dist $Dist; if ($LASTEXITCODE -ne 0) { exit 2 }
}
if (-not (Test-Path (Join-Path $Dist "index.html"))) { Write-Error "no index.html in $Dist (use -Build)"; exit 2 }
$Scenario = @($Scenario | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
if (-not $Scenario.Count) { $Scenario = @(Get-ChildItem (Join-Path $PSScriptRoot "web-test-scenarios") -Filter *.json | ForEach-Object FullName) }
$worst = 0
foreach ($s in $Scenario) {
    $o = if ($Scenario.Count -gt 1) { Join-Path $Out ([IO.Path]::GetFileNameWithoutExtension($s)) } else { $Out }
    node (Join-Path $PSScriptRoot "web-test.mjs") --dist $Dist --scenario $s --out $o @Rest
    $worst = [Math]::Max($worst, $LASTEXITCODE)
}
exit $worst
