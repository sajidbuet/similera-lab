# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Captures every page of the New Project wizard (and the Templates dialog) in the real window for one theme / interface scale / window size, for the
# visual review of GUI-POLISH-wizard.md. Own window only (PrintWindow). Needs an unlocked desktop and an untouched mouse.
# Usage: .\wizard-shots.ps1 -Exe <similera.exe> -Bundle <bundle> -Work <folder> [-Theme dark] [-Scale 1.0] [-Width 0 -Height 0] [-Tag name]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [string]$Theme = 'dark', [double]$Scale = 1.0, [int]$Width = 0, [int]$Height = 0, [string]$Tag = '')
. "$PSScriptRoot\gui-audit-lib.ps1"
function Find-ElC([string]$Pattern, [string]$Type = '', [int]$Index = 0) { $m = @(Get-Els | Where-Object { $_.Name -cmatch $Pattern -and ($Type -eq '' -or $_.Type -eq $Type) -and $_.W -gt 0 -and -not $_.Off }); if ($m.Count -gt $Index) { $m[$Index] } else { $null } }
if (-not $Tag) { $Tag = "$Theme-$Scale" + $(if ($Width) { "-${Width}x$Height" } else { '' }) }
$w = Join-Path $Work $Tag
Remove-Item -LiteralPath $w -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$w\cfg" | Out-Null
$script:A.Shots = $w
Set-Content -LiteralPath "$w\cfg\gui.cfg" -Value @("theme=$Theme", "ui_scale=$Scale") -Encoding ascii
$p = Start-App -Exe $Exe -Cfg "$w\cfg" -State "$w\state.txt" -Inject "$w\inject.txt" -Bundle $Bundle -Suffix '(shots)'
if ($Width -gt 0) { [void][W32]::SetWindowPos($script:A.Hwnd, [IntPtr]::Zero, 20, 10, $Width, $Height, 0x0004); Start-Sleep -Seconds 2 }
Bring-Front
[void](Send-Key 'ctrl+n'); Start-Sleep -Milliseconds 900
Move-Mouse 900 500; Start-Sleep -Milliseconds 200; Move-Mouse 905 505; Start-Sleep -Milliseconds 400
$names = @('1-name', '2-type', '3-sources', '4-board', '5-constraints', '6-summary')
for ($i = 0; $i -lt 6; $i++) {
  $f = Shot $names[$i]; Write-Host "shot $($names[$i]): $f"
  if ($i -lt 5) { [void](Send-Key 'enter'); Start-Sleep -Milliseconds 700; Move-Mouse 900 500; Move-Mouse 903 503; Start-Sleep -Milliseconds 300 }
}
# RTL variant of the type/sources pages (template picker with preview)
1..6 | ForEach-Object { [void](Click (Find-ElC '^‹ Back$' 'Button')); Start-Sleep -Milliseconds 450 }   # back to the first page (the step list is hidden in a small window)
[void](Send-Key 'enter'); Start-Sleep -Milliseconds 600
[void](Click (Find-ElC 'RTL project' 'RadioButton')); Start-Sleep -Milliseconds 500; Shot '2b-type-rtl' | Out-Null
[void](Send-Key 'enter'); Start-Sleep -Milliseconds 700; Move-Mouse 900 500; Move-Mouse 903 503; Start-Sleep -Milliseconds 300; Shot '3b-sources-template' | Out-Null
Stop-App
