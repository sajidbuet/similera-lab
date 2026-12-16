# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-16 (report 64 section 9) in the real window: severity rules and hide patterns of the Messages panel. Lint (real click) on in_async.v of
# core/tests/fixtures/lint-clk gives two LNT-010 warnings; right-click a row > Treat LNT-010 (input-unsynchronised) as > Error (real clicks)
# makes both Errors and writes severity= into similera.proj. Then the app is started again with suppress=LNT-01* in the project file: after
# Lint the two rows are hidden by the pattern.
# Usage: .\verify-g16.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -eq 'real') { 'OK' } else { 'OK (hook)' }
    # a real-input row is not verified (neither OK nor FAILED) while the screen is locked: the clicks never reach the window
    if ($Mode -eq 'real' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}

$proj = Join-Path $Work 'p'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Copy-Item -LiteralPath (Join-Path $Fixtures 'lint-clk\in_async.v') -Destination $proj
Set-Content -LiteralPath "$proj\pins.xdc" -Encoding ascii -Value "create_clock -period 10.000 [get_ports clk]"
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=p`ntop=in_async`npart=xc7a100tcsg324-1`nconstraints=pins.xdc"
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
function Lint-Rows([int]$Sec = 40) {
    $btn = Find-El '^Check Design \(Lint\)'
    if ($btn) { [void](Click $btn) }
    # a click that lands while the window is still settling is lost: click once more if no lint output came
    if (-not (Wait-For { ((Names (Get-Els)) -join "`n") -match 'lint finished' } 15) -and $btn) { $btn = Find-El '^Check Design \(Lint\)'; if ($btn) { [void](Click $btn) } }
    [void](Wait-For { ((Names (Get-Els)) -join "`n") -match 'lint finished' } $Sec)
    Start-Sleep -Milliseconds 600
    $script:R = @((Get-Els) | Where-Object { $_.Name -match 'LNT-010' })
    return [bool]$btn
}
function Open-App([string]$Tag) {
    $null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state-$Tag.txt" -Inject "$Work\inject-$Tag.txt" -Bundle $Bundle -Suffix "(g16$Tag)"
    $script:A.Shots = $Work
    if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800
}

Open-App 'a'
try {
    $btn = Lint-Rows
    $rows = $script:R
    Row 'Check Design (Lint) (real click)' 'two LNT-010 rows, errors=0' ("button=$btn rows=$($rows.Count) errors=$(State-Field 'errors')") ($btn -and $rows.Count -ge 2 -and (State-Field 'errors') -eq '0') 'real'
    $menu = $null; $item = $null
    if ($rows.Count -gt 0) { [void](Click $rows[0] -Right); Start-Sleep -Milliseconds 600; $menu = Find-El '^Treat LNT-010 \(input-unsynchronised\) as' }
    if ($menu) { Hover $menu; [void](Click $menu); Start-Sleep -Milliseconds 600; $item = Find-El '^Error$' }
    if ($item) { [void](Click $item) }
    [void](Wait-For { (State-Field 'errors') -eq '2' } 5)
    $pt = Get-Content -LiteralPath "$proj\similera.proj" -Raw
    Row 'right-click > Treat LNT-010 (input-unsynchronised) as > Error (real clicks)' 'errors=2; similera.proj has severity=LNT-010/input-unsynchronised:error' ("menu=" + [bool]$menu + " item=" + [bool]$item + " errors=$(State-Field 'errors') proj_rule=" + ($pt -match 'severity=LNT-010/input-unsynchronised:error')) ((State-Field 'errors') -eq '2' -and $pt -match 'severity=LNT-010/input-unsynchronised:error') 'real'
    $shot = Shot 'g16-rule'
    Row 'capture after the rule' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

# the hide pattern, written into the project file before the app starts (the loading path)
$pt = (Get-Content -LiteralPath "$proj\similera.proj" -Raw).TrimEnd() + "`nsuppress=LNT-01*`n"
Set-Content -LiteralPath "$proj\similera.proj" -Value $pt -Encoding ascii -NoNewline
Open-App 'b'
try {
    $btn = Lint-Rows
    $names = (Names (Get-Els)) -join "`n"
    $chip = @((Get-Els) | Where-Object { $_.Name -match '^Hidden\s+2' }).Count
    Row 'suppress=LNT-01* in the project file, Lint again (real click)' 'no LNT-010 row, the Hidden chip counts 2, errors=0' ("rows=$($script:R.Count) hidden_chip=$chip errors=$(State-Field 'errors')") ($btn -and $script:R.Count -eq 0 -and $chip -ge 1 -and (State-Field 'errors') -eq '0') 'real'
    $shot = Shot 'g16-hidden'
    Row 'capture after the pattern' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-16: severity rules and hide patterns (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
