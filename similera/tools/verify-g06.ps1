# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-06 (report 64 section 9) in the real window: File > Archive Project on a copy of MINI-CPU after Run Simulation (so build/, runs/ and a .vcd exist).
# The save dialog is answered through the SIMILERA_INJECT hook ("archive:<zip>"); everything else is checked on the files: the zip unpacks with
# Expand-Archive, every source comes back byte-for-byte, build/, runs/ and .vcd files are not in it, the manifest lists each file's SHA-256.
# Usage: .\verify-g06.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    if ($st -eq 'OK' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g06)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
    # Run Simulation first (real F5), so the project has build/, runs/ and a waveform file the archive must leave out
    $mode = 'real'
    Send-VK 0x74 $true; Start-Sleep -Milliseconds 60; Send-VK 0x74 $false
    if (-not (Wait-For { (State-Field 'job') -eq 'true' } 4)) { $mode = 'hook'; Hook-Line 'f5' }
    [void](Wait-For { (State-Field 'job') -eq 'false' } 90)
    $vcds = @(Get-ChildItem -LiteralPath $proj -Recurse -Filter *.vcd -ErrorAction SilentlyContinue).Count
    Row 'Run Simulation before archiving' 'build/ and runs/ exist, at least one .vcd' ("build=" + (Test-Path "$proj\build") + " runs=" + (Test-Path "$proj\runs") + " vcd=$vcds") ((Test-Path "$proj\build") -and (Test-Path "$proj\runs") -and $vcds -gt 0) $mode

    $zip = Join-Path $Work 'minicpu-hand-in.zip'
    Hook-Line "archive:$zip"
    $ok = Wait-For { Test-Path -LiteralPath $zip } 10
    Start-Sleep -Milliseconds 600
    $toast = State-Field 'toast'
    Row 'File > Archive Project (dialog answered by the hook)' 'the zip exists; toast "Project archived: ..."' ("zip=$ok toast=$toast") ($ok -and $toast -match 'Project_archived') 'hook'

    $x = Join-Path $Work 'unpacked'
    Expand-Archive -LiteralPath $zip -DestinationPath $x -Force
    $root = Join-Path $x 'minicpu'
    $src = @(Get-ChildItem -LiteralPath $proj -File | Where-Object { $_.Extension -notin '.vcd', '.zip' })
    $bad = @($src | Where-Object { -not (Test-Path (Join-Path $root $_.Name)) -or (Get-FileHash $_.FullName).Hash -ne (Get-FileHash (Join-Path $root $_.Name)).Hash } | ForEach-Object Name)
    Row 'Expand-Archive gives the project folder back' "every top-level source of the project ($($src.Count) files) byte-for-byte" ("unpacked=" + (Test-Path $root) + " differing=[" + ($bad -join ',') + "]") ((Test-Path $root) -and $bad.Count -eq 0) 'real'
    $inzip = @(Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $_.FullName.Substring($root.Length + 1) })
    $gen = @($inzip | Where-Object { $_ -match '^(build|runs)\\' -or $_ -match '\.vcd$' })
    Row 'generated files are left out' 'no build\, runs\ or .vcd entries' ("entries=$($inzip.Count) generated=[" + ($gen -join ',') + "]") ($gen.Count -eq 0) 'real'
    $man = Get-Content -LiteralPath (Join-Path $root 'ARCHIVE-MANIFEST.txt') -Raw
    $h = (Get-FileHash (Join-Path $proj 'mini_cpu.sv') -Algorithm SHA256).Hash.ToLower()
    Row 'the manifest lists SHA-256 sums' 'the line of mini_cpu.sv has its SHA-256' ("found=" + $man.Contains("$h`tmini_cpu.sv")) ($man.Contains("$h`tmini_cpu.sv")) 'real'
    $shot = Shot 'g06-after-archive'
    Row 'capture' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-06: Archive Project (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
