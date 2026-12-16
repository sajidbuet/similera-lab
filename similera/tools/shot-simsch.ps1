# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18 S2 screenshots: opens `simsch_view` on a .simsch file once per theme and UI scale and saves a PrintWindow capture of its own window
# (never CopyFromScreen). Usage: tools\shot-simsch.ps1 -Exe <simsch_view.exe> -File <x.simsch> -Out <folder> [-Themes dark,light] [-Scales 1.0,1.75]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Out, [string[]]$Themes = @('dark', 'light'), [string[]]$Scales = @('1.0', '1.75'))
. (Join-Path $PSScriptRoot 'gui-audit-lib.ps1')
[void][W32]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$script:A.Shots = $Out
$stem = [IO.Path]::GetFileNameWithoutExtension($File)
foreach ($t in $Themes) {
  foreach ($s in $Scales) {
    $env:SIMSCH_THEME = $t; $env:SIMSCH_SCALE = $s
    $p = Start-Process -FilePath $Exe -ArgumentList "`"$File`"" -PassThru
    $script:A.Proc = $p
    $h = [IntPtr]::Zero
    foreach ($i in 1..40) { Start-Sleep -Milliseconds 250; $h = Main-Hwnd $p.Id; if ($h -ne [IntPtr]::Zero) { break } }
    if ($h -eq [IntPtr]::Zero) { Write-Output "no window for $t $s"; Stop-Process -Id $p.Id -Force; continue }
    $script:A.Hwnd = $h
    Start-Sleep -Milliseconds 1500
    $f = Shot "$stem-$t-$($s -replace '\.', '_')"
    $bmp = [Drawing.Bitmap]::FromFile($f); $n = Bmp-Colours $bmp; $bmp.Dispose()
    Write-Output "$f colours=$n"
    Stop-Process -Id $p.Id -Force
  }
}
Remove-Item Env:SIMSCH_THEME, Env:SIMSCH_SCALE -ErrorAction SilentlyContinue
