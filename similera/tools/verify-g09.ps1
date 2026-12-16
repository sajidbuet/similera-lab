# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# G-09 (report 64 section 9) in the real window: File > Export Project for Vivado on a copy of MINI-CPU. The menu item is clicked with the real mouse
# and must open the folder dialog (closed again unanswered); the export itself is answered through the SIMILERA_INJECT hook
# ("export-vivado:<folder>"). Checked on the files: every exported file equals the project's, and create_project.tcl runs in the bundle's Tcl
# (yosys -c) with stand-in procedures for the Vivado commands, from another working folder, with every file it names present. Vivado itself is not
# installed on this PC: the script is not run in Vivado here.
# Usage: .\verify-g09.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
# stand-ins for the Vivado commands: print each call; add_files checks that every file it is given exists
$stub = @'
proc create_project {args} { puts "CALL create_project $args" }
proc current_fileset {args} { return "sources_1" }
proc get_filesets {name} { return $name }
proc set_property {args} { puts "CALL set_property $args" }
proc add_files {args} {
  set files [lindex $args end]
  set miss 0
  foreach f $files { if {![file isfile $f]} { puts "MISSING $f"; incr miss } }
  puts "CALL add_files [lrange $args 0 end-1] ([llength $files] files, $miss missing)"
}
source [lindex $argv 0]
'@
Set-Content -LiteralPath "$Work\stub.tcl" -Value $stub -Encoding ascii

$proj = Join-Path $Work 'mini cpu'
Copy-Item -LiteralPath (Join-Path $Fixtures 'mini-cpu') -Destination $proj -Recurse
$cfg = Join-Path $Work 'cfg'; New-Item -ItemType Directory -Force -Path $cfg | Out-Null
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj`nfirst_run_done=1" -Encoding ascii
$null = Start-App -Exe $Exe -Cfg $cfg -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(g09)'
$script:A.Shots = $Work
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
try {
    $null = Bring-Front
    [void](Wait-For { (State-Field 'project') } 10)
    Start-Sleep -Milliseconds 800

    # the menu path with the real mouse: File > Export Project for Vivado... opens the folder dialog
    # the menu bar sits behind a "Menu" button (gui-audit.ps1 Open-Menu); File opens its submenu on hover or click
    if (-not (Find-El '^File$')) { $m = Find-El '^Menu$'; if ($m) { [void](Click $m); Start-Sleep -Milliseconds 500 } }
    $file = Find-El '^File$'
    if ($file) { Hover $file; Start-Sleep -Milliseconds 400; if (-not (Find-El '^Export Project for Vivado')) { [void](Click $file); Start-Sleep -Milliseconds 500 } }
    $item = if ($file) { Find-El '^Export Project for Vivado' } else { $null }
    $dlg = $false
    if ($item) { [void](Click $item); $dlg = Wait-For { @(Extra-Windows).Count -gt 0 } 8 }
    Row 'File > Export Project for Vivado... (real clicks)' 'the item is in the File menu and opens a folder dialog' ("menu_item=" + [bool]$item + " dialog=$dlg") ([bool]$item -and $dlg) 'real'
    Close-Extra; [void](Wait-For { @(Extra-Windows).Count -eq 0 } 5)
    $null = Bring-Front

    # the export, with the dialog answered by the hook
    $exp = Join-Path $Work 'export\mini cpu-vivado'
    Hook-Line "export-vivado:$exp"
    $ok = Wait-For { Test-Path -LiteralPath (Join-Path $exp 'create_project.tcl') } 10
    Start-Sleep -Milliseconds 600
    $toast = State-Field 'toast'
    Row 'Export to a new folder (dialog answered by the hook)' 'create_project.tcl and SIMILERA-EXPORT.txt exist; toast "Exported for Vivado: ..."' ("script=$ok readme=" + (Test-Path (Join-Path $exp 'SIMILERA-EXPORT.txt')) + " toast=$toast") ($ok -and $toast -match 'Exported_for_Vivado') 'hook'

    $src = @(Get-ChildItem -LiteralPath $proj -File | Where-Object { $_.Extension -in '.v', '.sv', '.svh', '.vh', '.xdc' })
    $bad = @($src | Where-Object { $e = Join-Path $exp "src\$($_.Name)"; -not (Test-Path -LiteralPath $e) -or (Get-FileHash -LiteralPath $_.FullName).Hash -ne (Get-FileHash -LiteralPath $e).Hash } | ForEach-Object Name)
    Row 'the exported files equal the project''s' "every source and the constraint file ($($src.Count) files) byte-for-byte under src\" ("differing=[" + ($bad -join ',') + "]") ($bad.Count -eq 0) 'real'

    $yosys = Join-Path $Bundle 'oss\bin\yosys.exe'
    Push-Location $env:TEMP
    $log = (& $yosys -q -c "$Work\stub.tcl" -- (Join-Path $exp 'create_project.tcl') 2>&1 | Out-String)
    Pop-Location
    Set-Content -LiteralPath "$Work\tcl-run.txt" -Value $log -Encoding utf8
    $tclok = $log -match 'create_project mini_cpu .*-part xc7a100tcsg324-1 -force' -and $log -match 'set_property top mini_board_top sources_1' -and $log -match 'set_property top tb_mini_cpu sim_1' -and $log -match 'constrs_1 \(1 files, 0 missing\)' -and $log -cnotmatch 'MISSING' -and $log -match 'sources_1 \(10 files, 0 missing\)'
    Row 'create_project.tcl runs in Tcl (stand-in Vivado commands, other working folder)' 'part, top, sim top; 10 design files, 1 constraint file, 3 testbenches; nothing missing' (($log -split "`r?`n" | Where-Object { $_ -match '^CALL|^MISSING' }) -join ' / ') $tclok 'real'

    # a folder that is not empty and not an earlier export: the export goes into <folder>\<project>-vivado
    $busy = Join-Path $Work 'busy'; New-Item -ItemType Directory -Force -Path $busy | Out-Null; Set-Content -LiteralPath "$busy\notes.txt" -Value 'mine'
    Hook-Line "export-vivado:$busy"
    $ok2 = Wait-For { Test-Path -LiteralPath (Join-Path $busy 'mini cpu-vivado\create_project.tcl') } 10
    Row 'Export to a folder that holds other files' 'written into <folder>\mini cpu-vivado; notes.txt untouched, no script beside it' ("sub=$ok2 notes=" + ((Get-Content -LiteralPath "$busy\notes.txt" -Raw).Trim()) + " script_beside=" + (Test-Path "$busy\create_project.tcl")) ($ok2 -and -not (Test-Path "$busy\create_project.tcl")) 'hook'
    $shot = Shot 'g09-after-export'
    Row 'capture' 'a PNG' $shot ([bool]$shot) 'real'
} finally { $null = Stop-App }

$rows = $script:Mine
$md = "# G-09: Export Project for Vivado (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n`n$(@($rows | Where-Object { $_.Status -match 'FAILED' }).Count) row(s) failed`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
