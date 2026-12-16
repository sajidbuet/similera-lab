# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# N-06 (report 64 section 9, row E1): checking while typing, in the real window, on a copy of MINI-CPU:
#   1. after the project opens, the check runs once by itself: the known sign-compare warning of mini_debounce.sv line 18, no error;
#   2. a real click in the editor, Ctrl+End, Enter and "x" (real keys; the file is NOT saved): after the pause an error at the new last line;
#      the file on disk is unchanged, the project folder gets no new file or folder, the Messages panel gets no new error;
#   3. two real Backspaces: after the pause the error is gone again;
#   4. Settings > Flow > "Check the design while typing" (default on) unticked by a real click: the status label goes, the setting is saved as
#      live_check=0, and typing an error starts no check; ticked again: one check runs at once and finds the error.
# The results are read from the `live=runs:errors:warnings:file@line,...` field of the app's state file.
# Usage: .\verify-n06.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:Mine = [System.Collections.ArrayList]::new()
function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode) {
    $st = if (-not $Ok) { 'FAILED' } elseif ($Mode -in 'real', 'auto') { 'OK' } else { 'OK (hook)' }
    if ($Mode -eq 'real' -and (Test-InputDesktopLocked)) { $st = 'not verified (desktop locked)' }
    [void]$script:Mine.Add([pscustomobject]@{ Item = $Item; Expected = $Expected; Observed = "$Observed [input: $Mode]"; Status = $st })
    Write-Host "[$st] $Item -> $Observed [input: $Mode]"
}
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern; $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
function Open-FlowSettings { [void](Click (Find-ElC 'Project and tool settings' 'Custom')); Start-Sleep -Milliseconds 800; [void](Click (Find-ElC '^Flow$' 'Button')); Start-Sleep -Milliseconds 600 }
function Live { State-Field 'live' }
function Live-Part([int]$k) { $v = Live; if ($v) { $v.Split(':')[$k] } else { $null } }
function Settled { $v = Live; $v -and -not $v.EndsWith(':busy') }
function Listing([string]$d) { (Get-ChildItem -LiteralPath $d -Force | ForEach-Object { "$($_.Name)|$($_.Length)" } | Sort-Object) -join ';' }
function Hashes([string]$d) { (Get-ChildItem -LiteralPath $d -File | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } | Sort-Object) -join ',' }

$proj = Join-Path $Work 'minicpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$list0 = Listing $proj; $hash0 = Hashes $proj
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(n06)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    # 1. the first check after the project opened
    $ok1 = Wait-For { (Settled) -and [int](Live-Part 0) -ge 1 } 15
    $l1 = Live
    $err0 = State-Field 'errors'
    Row 'project opened' 'one check by itself: 0 errors, the sign-compare warning at mini_debounce.sv@18' "live=$l1" ($ok1 -and (Live-Part 1) -eq '0' -and $l1 -match 'mini_debounce\.sv@18') 'auto'

    # 2. type into the editor of the open file (real click, real keys), no save
    $rect = (State-Field 'central_rects') -replace '^\[|\]$', ''
    $pane = ($rect.Split(',') | Where-Object { $_ -like 'F:*' } | Select-Object -First 1); if (-not $pane) { $pane = $rect.Split(',')[0] }
    $v = $pane.Split(':'); $ppp = [double](State-Field 'ppp'); $o = Client-Origin
    $cx = $o.X + [int](([double]$v[1] + 120) * $ppp); $cy = $o.Y + [int](([double]$v[2] + 80) * $ppp)
    Click-At $cx $cy
    $how = 'real'
    Bring-Front; Send-VK 0x11 $true; Send-VK 0x23 $true; Send-VK 0x23 $false; Send-VK 0x11 $false; Start-Sleep -Milliseconds 300
    foreach ($k in @('enter', 'x')) { $r = Send-Key $k; if ($r -eq 'hook') { $how = 'hook' } }
    $docs1 = if ((Get-State) -match 'docs=\[([^\]]*)\]') { $Matches[1] } else { '' }
    $edited = $docs1.Split(' ') | Where-Object { $_ -match '\*:' } | Select-Object -First 1
    $file = if ($edited) { ($edited -split '\*:')[0] } else { '' }
    $ok2 = Wait-For { (Settled) -and [int](Live-Part 1) -ge 1 } 15
    $l2 = Live
    Start-Sleep -Milliseconds 300
    $shot1 = Shot 'n06-error'
    $at = if ($file) { [regex]::Matches($l2, [regex]::Escape($file) + '@(\d+)') | ForEach-Object { [int]$_.Groups[1].Value } } else { @() }
    $lines = if ($file) { ([IO.File]::ReadAllText((Join-Path $proj $file)).Split([char]10).Count) + 1 } else { 0 }
    Row 'Enter and x after the last line (real click and keys), not saved' "an error in the edited file at its new last line ($lines)" "edited=$file live=$l2" ($ok2 -and $file -and ($at -contains $lines)) $how
    $list1 = Listing $proj; $hash1 = Hashes $proj
    Row 'project folder after the check' 'no file or folder added, no file changed (the check ran on a copy)' "same_listing=$($list1 -eq $list0) same_contents=$($hash1 -eq $hash0)" (($list1 -eq $list0) -and ($hash1 -eq $hash0)) 'auto'
    $err1 = State-Field 'errors'
    Row 'Messages panel' 'no new error row (live findings are drawn in the editor only)' "errors $err0 -> $err1" ($err0 -eq $err1) 'auto'

    # 3. undo the typing with real Backspaces
    Bring-Front; foreach ($i in 1..2) { Send-VK 0x08 $true; Send-VK 0x08 $false; Start-Sleep -Milliseconds 150 }
    Start-Sleep -Milliseconds 300
    $ok3 = Wait-For { (Settled) -and (Live-Part 1) -eq '0' -and [int](Live-Part 0) -ge 3 } 15
    $l3 = Live
    $shot2 = Shot 'n06-clean'
    Row 'two Backspaces (real keys)' 'after the pause: 0 errors again, the warning stays' "live=$l3" ($ok3 -and $l3 -match 'mini_debounce\.sv@18') 'real'
    # 4. the setting (default on): untick it with a real click, then type an error
    $label0 = [bool](Find-ElC '^Live check:')
    Open-FlowSettings
    $cb = Find-ElC '^Check the design while typing'
    if ($cb) { [void](Click $cb) }
    $saved = Wait-For { (Get-Content -LiteralPath "$cfg\gui.cfg" -Raw) -match 'live_check=0' } 8
    $label1 = [bool](Find-ElC '^Live check:')
    $shot3 = Shot 'n06-setting-off'
    [void](Send-Key 'esc'); Start-Sleep -Milliseconds 500
    $runs0 = [int](Live-Part 0)
    Click-At $cx $cy
    Bring-Front; Send-VK 0x11 $true; Send-VK 0x23 $true; Send-VK 0x23 $false; Send-VK 0x11 $false; Start-Sleep -Milliseconds 300
    foreach ($k in @('enter', 'x')) { [void](Send-Key $k) }
    Start-Sleep -Milliseconds 2500
    $runs1 = [int](Live-Part 0); $l4 = Live
    $off = [bool]$cb -and $label0 -and -not $label1 -and $saved -and $runs1 -eq $runs0 -and (Live-Part 1) -eq '0' -and (Live-Part 2) -eq '0'
    Row 'Settings > Flow: untick "Check the design while typing" (real click), then type an error' 'status label gone; live_check=0 saved; no check runs, no mark' "checkbox=$([bool]$cb) label $label0 -> $label1 saved=$saved runs $runs0 -> $runs1 live=$l4" $off 'real'
    Open-FlowSettings
    $cb2 = Find-ElC '^Check the design while typing'
    if ($cb2) { [void](Click $cb2) }
    $ok5 = Wait-For { (Settled) -and [int](Live-Part 0) -gt $runs1 -and [int](Live-Part 1) -ge 1 } 15
    $saved2 = Wait-For { (Get-Content -LiteralPath "$cfg\gui.cfg" -Raw) -match 'live_check=1' } 8
    [void](Send-Key 'esc')
    Row 'tick it again (real click)' 'one check runs at once and finds the typed error; live_check=1 saved' "live=$(Live) saved=$saved2" ($ok5 -and $saved2) 'real'
    Row 'captures' 'three PNGs' "$shot1 ; $shot2 ; $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'auto'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# N-06: checking while typing (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
