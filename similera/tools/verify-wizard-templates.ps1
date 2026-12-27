# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Real-input verification of the Language Templates dialog (GB-T1) and the New Project wizard (GB-W1) in the real window (own window only).
# Needs an unlocked desktop and an untouched mouse (it moves the real pointer). It starts its own instance with a private settings folder.
# Usage: .\verify-wizard-templates.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Out = '')
$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"

function Utf8-Hook([string]$Line) { [IO.File]::WriteAllText($script:A.Inject, $Line + "`n", (New-Object Text.UTF8Encoding($false))); Start-Sleep -Milliseconds 700 }
function Els-Text { ((Get-Els | Where-Object { $_.W -gt 0 -and -not $_.Off }) | ForEach-Object { $_.Name }) -join "`n" }
# case-sensitive lookup by UI Automation name (the Properties pane has upper-case captions such as LOCATION and CONSTRAINTS)
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $Pattern = Expand-NamePattern $Pattern;
  $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and (Type-Match $_.Type $Type) -and $_.W -gt 0 -and -not $_.Off })
  if ($m.Count -gt $Index) { $m[$Index] } else { $null }
}
function Wait-For([scriptblock]$Cond, [int]$Sec = 20) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function Click-Name([string]$Pattern, [string]$Type = '') { $e = Find-ElC $Pattern $Type; if (-not $e) { return $false }; [void](Click $e); $true }
function Click-Field([string]$Label) { $e = Find-ElC "^$([regex]::Escape($Label))$" 'Text'; if (-not $e) { return $false }; Click-At ($e.X + 430) ($e.Y + $e.H / 2); $true }
function Set-Field([string]$Label, [string]$Value) { if (-not (Click-Field $Label)) { return $false }; [void](Send-Key 'ctrl+a'); Utf8-Hook ("text:" + $Value); $true }
function Has-Text([string]$Pattern) { (Els-Text) -cmatch "(?m)$Pattern" }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok) { Add-Row 'wizard/templates' $Item $Expected $Observed $(if ($Ok) { 'OK' } else { 'FAILED' }) }
function State-Has([string]$Pattern) { (Get-State) -match $Pattern }
# Next until the header says Step n of 6 (a click that follows another closely is sometimes dropped by the test driver)
function Go-Next([int]$n) { for ($k = 0; $k -lt 6; $k++) { [void](Click (Find-ElC '^Next ›$' 'Button')); Start-Sleep -Milliseconds 600; if (Has-Text "Step $n of 6") { return $true } }; $false }

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(wiz-test)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
$proj = Join-Path $cfg 'start\led4'   # the first start's example (1.0.3)
Bring-Front

# ---------------------------------------------------------------- templates
$orig = [IO.File]::ReadAllText("$proj\led4.v")
[void](Send-Key 'ctrl+t'); Start-Sleep -Milliseconds 600
Row 'Ctrl+T opens the dialog' 'Language Templates window with Insert at cursor / New file' ((Has-Text '^Insert at cursor$') -as [string]) ((Has-Text '^Insert at cursor$') -and (Has-Text '^New file$'))
$names = (Els-Text)
$matches9 = ([regex]::Matches($names, '(?m)^(Binary counter|Register with reset|Shift register|Two-flip-flop synchroniser|Finite-state machine \(three processes\)|Testbench with clock and reset|Module skeleton \(clocked, with reset\)|always_ff block \(register with reset\)|always_comb block \(combinational, no latch\))$')); $count = $matches9.Count; $distinct = ($matches9 | ForEach-Object { $_.Value } | Sort-Object -Unique).Count
Row 'the list shows the nine templates (the selected one is also the heading)' '9 distinct names' "$distinct distinct names, $count matches" ($distinct -eq 9)
Shot 'tpl-open' | Out-Null
# select the always_ff snippet and insert it with a caret placed by a real click in the editor first
$null = Click-Name '^always_ff block \(register with reset\)$' 'Button'
Start-Sleep -Milliseconds 400
Row 'a snippet shows its parameter form' 'labels Clock port / Reset port / Register name' ((Has-Text '^Clock port$') -and (Has-Text '^Reset port$') -and (Has-Text '^Register name$') -as [string]) ((Has-Text '^Clock port$') -and (Has-Text '^Reset port$') -and (Has-Text '^Register name$'))
$ins = Find-ElC '^Insert at cursor$' 'Button'
Row 'Insert at cursor enabled for a Verilog file' 'enabled' ("enabled=" + $ins.Enabled) ([bool]$ins.Enabled)
[void](Click $ins); Start-Sleep -Milliseconds 700
Row 'the dialog closes after Insert' 'no Insert button' ((Has-Text '^Insert at cursor$') -as [string]) (-not (Has-Text '^Insert at cursor$'))
[void](Send-Key 'ctrl+s'); Start-Sleep -Milliseconds 600
$after = [IO.File]::ReadAllText("$proj\led4.v")
Row 'the snippet is in the saved file' 'always_ff @(posedge clk) begin ... q <= d;' ("len " + $after.Length + " (was " + $orig.Length + "), tail: " + ($after.Substring([Math]::Max(0, $after.Length - 160)) -replace "`r?`n", " / ")) ($after -match 'always_ff @\(posedge clk\) begin' -and $after -match 'q <= d;' -and $after.Length -gt $orig.Length)
[void](Send-Key 'ctrl+z'); Start-Sleep -Milliseconds 600; [void](Send-Key 'ctrl+s'); Start-Sleep -Milliseconds 600
$undone = [IO.File]::ReadAllText("$proj\led4.v")
Row 'Ctrl+Z undoes the whole insertion in one step' 'file equals the original again' ("equal=" + ($undone -eq $orig) + " len " + $undone.Length + " vs " + $orig.Length) ($undone -eq $orig)

# New file from a template
[void](Send-Key 'ctrl+t'); Start-Sleep -Milliseconds 600
$null = Click-Name '^Binary counter$' 'Button'; Start-Sleep -Milliseconds 400
[void](Click (Find-ElC '^New file$' 'Button')); Start-Sleep -Milliseconds 900
$cf = "$proj\counter.sv"
$pj = if (Test-Path -LiteralPath "$proj\similera.proj") { [IO.File]::ReadAllText("$proj\similera.proj") } else { '' }
Row 'New file writes counter.sv' 'file exists and holds module counter' ("exists=" + (Test-Path -LiteralPath $cf)) ((Test-Path -LiteralPath $cf) -and ([IO.File]::ReadAllText($cf) -match 'module counter'))
Row 'New file adds it to similera.proj sources' 'sources=...counter.sv' ($pj -split "`n" | Where-Object { $_ -match '^sources=' }) ($pj -match '(?m)^sources=.*counter\.sv')
Row 'New file opens it in the editor' 'a counter.sv tab' ((Has-Text '^counter\.sv$') -as [string]) (Has-Text '^counter\.sv$')
# the same file again is refused and not overwritten
$h1 = (Get-FileHash -LiteralPath $cf).Hash
[void](Send-Key 'ctrl+t'); Start-Sleep -Milliseconds 600
$null = Click-Name '^Binary counter$' 'Button'; Start-Sleep -Milliseconds 300
[void](Click (Find-ElC '^New file$' 'Button')); Start-Sleep -Milliseconds 800
Row 'a second New file with the same module name is refused' 'file unchanged' ("same=" + ((Get-FileHash -LiteralPath $cf).Hash -eq $h1)) ((Get-FileHash -LiteralPath $cf).Hash -eq $h1)
Shot 'tpl-after' | Out-Null

# ---------------------------------------------------------------- wizard
$parent = Join-Path $Work 'Lab & Übung'
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 700
Row 'Ctrl+N opens the wizard' 'six-page breadcrumb' ((Has-Text '^1\. Name and location$') -as [string]) (Has-Text '^1\. Name and location$')
# validation: a bad name blocks Next and shows PRJ-001
[void](Set-Field 'Project name' 'a&b'); Start-Sleep -Milliseconds 500
$next = Find-ElC '^Next ›$' 'Button'
Row 'a name with & is refused (PRJ-001) and Next is disabled' 'PRJ-001 text, Next disabled' ("prj001=" + (Has-Text 'PRJ-001') + " next.enabled=" + $next.Enabled) ((Has-Text 'PRJ-001') -and -not $next.Enabled)
[void](Set-Field 'Project name' 'CON'); Start-Sleep -Milliseconds 400
$next = Find-ElC '^Next ›$' 'Button'
Row 'a reserved name (CON) is refused with PRJ-001' 'PRJ-001, Next disabled' ("prj001=" + (Has-Text 'PRJ-001') + " next.enabled=" + $next.Enabled) ((Has-Text 'reserved') -and -not $next.Enabled)
$afile = Join-Path $Work 'afile.txt'; Set-Content -LiteralPath $afile -Value 'x'
[void](Set-Field 'Project name' 'ok'); [void](Set-Field 'Location' "$afile\sub"); Start-Sleep -Milliseconds 500
$next = Find-ElC '^Next ›$' 'Button'
Row 'a location below a file is refused' 'message says it is a file, Next disabled' ("isfile=" + (Has-Text 'is a file') + " next.enabled=" + $next.Enabled) ((Has-Text 'is a file') -and -not $next.Enabled)
Shot 'wiz-errors' | Out-Null
# a good name with spaces and non-ASCII letters, a location with & and Ü
# a click that follows another closely is sometimes dropped by the test driver: fill both fields again until the preview shows the expected path
for ($try = 0; $try -lt 4; $try++) {
  [void](Set-Field 'Project name' 'Prüf Übung ä'); [void](Set-Field 'Location' $parent); Start-Sleep -Milliseconds 700
  if ((Has-Text 'Lab & Übung\\Prüf Übung ä') -and -not (Has-Text 'PRJ-001')) { break }
}
Row 'the path is shown before anything is written' 'Will create ...\Prüf Übung ä' ((Els-Text) -split "`n" | Where-Object { $_ -cmatch 'Prüf Übung ä' } | Select-Object -First 1) ((Has-Text 'Prüf Übung ä') -and -not (Test-Path -LiteralPath (Join-Path $parent 'Prüf Übung ä')))
Shot 'wiz-page1' | Out-Null
foreach ($n in 2..5) { [void](Go-Next $n); if ($n -eq 2) { Shot 'wiz-page2' | Out-Null }; if ($n -eq 4) { Shot 'wiz-page4' | Out-Null } }
Row 'page 5 (constraints) reached with Next' 'the constraint options' ((Has-Text 'clock only') -as [string]) (Has-Text 'clock only')
[void](Go-Next 6); Start-Sleep -Milliseconds 400
Row 'the summary lists the files and the project file' 'similera.proj and board=nexys_a7_100' ((Has-Text '^similera\.proj') -as [string]) ((Has-Text 'similera\.proj') -and (Has-Text 'board=nexys_a7_100'))
Shot 'wiz-summary' | Out-Null
$sumTxt = (Get-Els | Where-Object { $_.Name -match '^format=1' } | Select-Object -First 1).Name
[void](Click (Find-ElC '^Create$' 'Button')); Start-Sleep -Milliseconds 2500
$newdir = Join-Path $parent 'Prüf Übung ä'
Row 'Create writes the folder' 'similera.proj in the new folder' ("exists=" + (Test-Path -LiteralPath "$newdir\similera.proj")) (Test-Path -LiteralPath "$newdir\similera.proj")
$written = if (Test-Path -LiteralPath "$newdir\similera.proj") { [IO.File]::ReadAllText("$newdir\similera.proj").Trim() } else { '' }
Row 'the summary equals the written project file' 'identical text' ("summary starts: " + ($sumTxt -replace "`n", ' | ')) ($sumTxt -and (($sumTxt -replace '\s+', ' ').Trim() -eq ($written -replace '\s+', ' ').Trim()))
Row 'the new project is open in the window' 'status bar shows the project' ((Get-State) -replace '(?s)^(.{0,120}).*', '$1') (State-Has 'project=Prüf Übung ä')
# the whole flow from the GUI on a path with non-ASCII letters and &: Generate Bitstream
# the Flow Navigator item is found by its LABEL (the accessible name since 2026-12-04); the old pattern was the tooltip text 'fpga-as: write the bitstream' (regression 2026-12-05: done=False)
$gb = Find-ElC '^Generate Bitstream$' 'Custom'; if (-not $gb) { $gb = Find-ElC 'Write the bitstream' 'Custom' }
[void](Click $gb); Start-Sleep -Seconds 2
$done = Wait-For { (State-Has 'job=false') -and (Get-ChildItem -LiteralPath "$newdir\build" -Filter *.bit -ErrorAction SilentlyContinue) } 120
$bit = Get-ChildItem -LiteralPath "$newdir\build" -Filter *.bit -ErrorAction SilentlyContinue | Select-Object -First 1
Row 'Generate Bitstream in a path with Ü, ä, & and spaces' 'bitstream 3,825,892 bytes' ("done=$done size=" + $(if ($bit) { $bit.Length } else { 'none' })) ($bit -and $bit.Length -eq 3825892)
Shot 'wiz-built' | Out-Null

# Cancel leaves nothing behind
$cdir = Join-Path $parent 'cancel-me'
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 700
[void](Set-Field 'Project name' 'cancel-me'); [void](Set-Field 'Location' $parent); Start-Sleep -Milliseconds 400
[void](Click (Find-ElC '^Next ›$' 'Button')); Start-Sleep -Milliseconds 400
[void](Click (Find-ElC '^Cancel$' 'Button')); Start-Sleep -Milliseconds 600
Row 'Cancel after editing asks before discarding' 'Discard / Keep editing' ((Has-Text '^Discard$') -as [string]) ((Has-Text '^Discard$') -and (Has-Text '^Keep editing$'))
Shot 'wiz-confirm' | Out-Null
[void](Click (Find-ElC '^Discard$' 'Button')); Start-Sleep -Milliseconds 600
Row 'Discard closes the wizard and writes nothing' 'no folder, no wizard' ("exists=" + (Test-Path -LiteralPath $cdir) + " wizard=" + (Has-Text '^1\. Name and location$')) ((-not (Test-Path -LiteralPath $cdir)) -and -not (Has-Text '^1\. Name and location$'))
# Esc closes it too
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 700
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 600
Row 'Esc closes the wizard' 'wizard gone' ("wizard=" + (Has-Text '^1\. Name and location$')) (-not (Has-Text '^1\. Name and location$'))

# Esc on an edited wizard asks first
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 700
[void](Set-Field 'Project name' 'edited'); Start-Sleep -Milliseconds 300
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 700
Row 'Esc on an edited wizard asks before discarding' 'Keep editing / Discard shown' ((Has-Text '^Keep editing$') -as [string]) ((Has-Text '^Keep editing$') -and (Has-Text '^Discard$'))
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 600
Row 'a second Esc keeps editing' 'wizard open, no confirmation' ("open=" + (Has-Text '^1\. Name and location$') + " confirm=" + (Has-Text '^Keep editing$')) ((Has-Text '^1\. Name and location$') -and -not (Has-Text '^Keep editing$'))
[void](Send-Key 'esc'); Start-Sleep -Milliseconds 600
[void](Click (Find-ElC '^Discard$' 'Button')); Start-Sleep -Milliseconds 600

# the 50T entry
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 700
[void](Set-Field 'Project name' 'fifty'); [void](Set-Field 'Location' $parent); Start-Sleep -Milliseconds 400
# a click that follows another one closely is sometimes dropped by the test driver: repeat until the Board page shows
for ($k = 0; $k -lt 8 -and -not (Has-Text 'Nexys A7-50T'); $k++) { [void](Click (Find-ElC '^Next ›$' 'Button')); Start-Sleep -Milliseconds 500 }
Row 'the board page lists both boards, the 50T marked build only' 'Nexys A7-50T and build only' ((Has-Text 'Nexys A7-50T') -as [string]) ((Has-Text 'Nexys A7-50T') -and (Has-Text 'build only'))
Shot 'wiz-board' | Out-Null
[void](Send-Key 'esc')

Stop-App
if ($Out) { $script:A.Rows | ForEach-Object { "| {0} | {1} | {2} | {3} |" -f $_.Item, $_.Expected, ($_.Observed -replace '\|', '/'), $_.Status } | Set-Content -LiteralPath $Out -Encoding utf8 }
$bad = @($script:A.Rows | Where-Object { $_.Status -ne 'OK' }).Count
Write-Host ("rows: {0}, failed: {1}" -f $script:A.Rows.Count, $bad)
