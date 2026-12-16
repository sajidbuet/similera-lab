# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18 acceptance 7 (real window): a schematic with buses as the top of a MINI-CPU project builds through the flow to a bitstream.
# The project: the MINI-CPU fixture's modules (not its board top), its XDC, and mini_sch_top.simsch (the board top drawn as a schematic, with
# sub-bus labels on the 16-bit led port). Real clicks and keys: Ctrl+S (writes mini_sch_top.v), the Generate Bitstream toolbar button.
# Usage: .\verify-simsch-bit.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Work, [Parameter(Mandatory)][string]$Fixtures, [string]$Out = '')
. (Join-Path $PSScriptRoot 'gui-audit-lib.ps1')
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$script:A.Shots = $Work
$cfg = "$Work\cfg"; $state = "$Work\state.txt"; $inj = "$Work\inject.txt"
New-Item -ItemType Directory -Force -Path $cfg | Out-Null

function Wait-For([scriptblock]$Cond, [int]$Sec = 12) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Cond) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Row([string]$Item, [string]$Expected, [string]$Observed, [bool]$Ok, [string]$Mode = 'real') {
  $allReal = @($Mode.Split('/') | Where-Object { $_ -ne 'real' }).Count -eq 0
  $st = if (-not $Ok) { 'FAILED' } elseif ($allReal) { 'OK' } else { 'OK (hook)' }
  Add-Row 'simsch-bit' $Item $Expected "$Observed [input: $Mode]" $st
}
function Sch([string]$Name) { $s = State-Field 'simsch'; if ($s -and $s -match "(?:^|;)$([regex]::Escape($Name))=([^;]*)") { $Matches[1] } else { $null } }
function Key([string]$Combo) { $m = Send-Key $Combo; Start-Sleep -Milliseconds 300; $m }
function Click-Name([string]$Pattern) { $e = Find-El $Pattern; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 400; $true } else { $false } }
function Show-Sch([string]$File) { Hook-Line "simsch-jump:$File,0"; [void](Wait-For { (Sch 'simt') } 6); Start-Sleep -Milliseconds 600 }

# ---- the project
$proj = Join-Path $Work 'minisch'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Get-ChildItem -LiteralPath (Join-Path $Fixtures 'mini-cpu') -File | Where-Object { $_.Name -notin 'mini_board_top.sv', 'similera.proj', 'README.md', '.gitignore', 'tb_mini_board.sv' } | Copy-Item -Destination $proj
Copy-Item -LiteralPath (Join-Path $Fixtures 'simsch\mini_sch_top.simsch') -Destination $proj
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=minisch`ntop=mini_sch_top`npart=xc7a100tcsg324-1`nconstraints=mini_cpu.xdc`nsim_top=tb_mini_cpu"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-bit)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'mini_sch_top.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    # the side panels and the output closed, so the drawing gets the window (as the other checks)
    [void](Key 'ctrl+b'); [void](Key 'ctrl+alt+b'); [void](Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800
    # ---- the drawing: 8 parts, 5 ports, buses, clean; the modules of the project are in the list (mini_sync and the others)
    # the eight modules of the MINI-CPU sources (the entries themselves are checked by the blocks and hierarchy checks)
    $mb = Find-El '^Modules \(8\)$'
    Row 'mini_sch_top.simsch opens with 8 parts, 5 ports, bus lines and a clean rule check; the library offers the 8 MINI-CPU modules' 'parts=8 ports=5 buses>0 erc=0/0; a Modules (8) button' ("parts=" + (Sch 'parts') + " ports=" + (Sch 'ports') + " buses=" + (Sch 'buses') + " erc=" + (Sch 'erc') + "; button=$([bool]$mb)") ((Sch 'parts') -eq '8' -and (Sch 'ports') -eq '5' -and [int](Sch 'buses') -gt 0 -and (Sch 'erc') -eq '0/0' -and [bool]$mb) 'uia'
    $shot1 = Shot 'minisch-drawing'

    # ---- Ctrl+S writes the generated top
    $mk = Key 'ctrl+s'
    $okv = Wait-For { Test-Path "$proj\mini_sch_top.v" } 8
    $v = if ($okv) { Get-Content -LiteralPath "$proj\mini_sch_top.v" -Raw } else { '' }
    $want = 'mini_cpu u_cpu (.clk(clk), .rst(rst), .ce(ce), .out_reg(led[7:0]), .pc(led[11:8]), .state(led[15:14]), .halted(led[12]), .zero_flag(led[13]));'
    Row 'Ctrl+S writes mini_sch_top.v with the CPU instance on the led sub-buses' $want ("written=$okv; " + (($v -split "`n" | Where-Object { $_ -match 'mini_cpu u_cpu' } | ForEach-Object { $_.Trim() }) -join ' ')) ($v.Contains($want)) "real/$mk"

    # ---- Generate Bitstream (its key F8; real when the window has the keyboard, else the hook): synthesis, implementation, bitstream
    $mb8 = Key 'f8'; $okb = $true
    $bit = "$proj\build\mini_sch_top.bit"
    $done = Wait-For { (Test-Path $bit) -and (State-Field 'job') -eq 'false' } 300
    Start-Sleep -Seconds 2
    $run = Get-ChildItem -LiteralPath "$proj\runs" -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
    $rj = if ($run) { Get-Content -LiteralPath "$($run.FullName)\run.json" -Raw | ConvertFrom-Json } else { $null }
    $size = if (Test-Path $bit) { (Get-Item $bit).Length } else { 0 }
    Row 'Generate Bitstream (F8) runs synthesis, implementation and the bitstream of the schematic top' 'run status ok, target Generate Bitstream, top mini_sch_top, a .bit file' ("click=$okb done=$done run=$($run.Name) status=$($rj.status) target=$($rj.target) top=$($rj.top) bit=$size bytes") ($okb -and $done -and $rj.status -eq 'ok' -and $rj.top -eq 'mini_sch_top' -and $size -gt 0) $mb8
    $shot2 = Shot 'minisch-after-bitstream'
    Row 'captures' 'two PNGs' "$shot1 $shot2" ([bool]$shot1 -and [bool]$shot2) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-18 acceptance 7: a schematic with buses to a bitstream (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
