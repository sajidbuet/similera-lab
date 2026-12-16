# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Looks at the Reports tab (Implementation page) of a project that has build results: starts the app on that project with the debug hook
# `reports_impl` (and an optional theme), waits, and saves a window capture of the app's own window (PrintWindow, never a screen grab) for each
# theme given. The capture is for a person (or a reviewer) to look at: nothing is judged by this script. Delete the captures when done.
# Needs an unlocked desktop. Usage: .\verify-gs8.ps1 -Exe <similera.exe> -Bundle <bundle> -Project <project folder with build\ and runs\> -Work <scratch folder> [-Themes dark,light]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Work, [string[]]$Themes = @('dark', 'light'))
. "$PSScriptRoot\gui-audit-lib.ps1"
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Work\cfg" | Out-Null
$script:A.Shots = $Work
foreach ($t in $Themes) {
  Set-Content -LiteralPath "$Work\cfg\gui.cfg" -Value "last=$Project`nfirst_run_done=1`nbundle=$Bundle" -Encoding ascii
  $demo = if ($t -eq 'dark') { 'reports_impl' } else { "reports_impl,theme=$t" }
  $p = Start-App -Exe $Exe -Cfg "$Work\cfg" -State "$Work\state.txt" -Inject "$Work\inject.txt" -Bundle $Bundle -Suffix '(gs8)' -Demo $demo
  Bring-Front
  Start-Sleep -Seconds 3
  # a window that is idle can be captured blank (nothing has been repainted yet): move the pointer over it and capture again until the file has content
  $f = $null
  for ($try = 0; $try -lt 6; $try++) {
    $w = Win-Rect
    Move-Mouse ($w.L + $w.W / 2) ($w.T + $w.H / 2); Start-Sleep -Milliseconds 300; Move-Mouse ($w.L + $w.W / 2 + 40) ($w.T + $w.H / 2 + 25); Start-Sleep -Milliseconds 700
    $f = Shot "gs8-implementation-$t"
    if ($f -and (Get-Item -LiteralPath $f).Length -gt 60000) { break }
  }
  $len = if ($f) { (Get-Item -LiteralPath $f).Length } else { 0 }
  if ($len -le 60000) { "theme $t : BLANK capture ($len bytes): the window was not painted into the capture (an idle window, or a desktop session that does not render it); nothing to look at, delete $f" }
  else { "theme $t : capture $f ($len bytes)" }
  Stop-App
  Start-Sleep -Milliseconds 800
}


