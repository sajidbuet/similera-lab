# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# GS-18b check (real window): Find net; cross-probing between a schematic drawing and the RTL viewer both ways; New schematic from the RTL
# viewer. The project: the MINI-CPU modules, its XDC and mini_sch_top.simsch (the board top drawn as a schematic) as the top.
# Real clicks and keys (SendInput); the sheet is opened with the injection hook.
# Usage: .\verify-simsch-rtl.ps1 -Exe <similera.exe> -Bundle <tool bundle> -Work <scratch folder> -Fixtures <core\tests\fixtures> [-Out <results.md>]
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
  Add-Row 'simsch-rtl' $Item $Expected "$Observed [input: $Mode]" $st
}
function Field([string]$Group, [string]$Name) { $s = State-Field $Group; if ($s -and $s -match "(?:^|;)$([regex]::Escape($Name))=([^;]*)") { $Matches[1] } else { $null } }
function Sch([string]$Name) { Field 'simsch' $Name }
function Vw([string]$Name) { Field 'schem' $Name }
function Ppp { $v = State-Field 'ppp'; if ($v) { [double]$v } else { 1.0 } }
function G([double]$gx, [double]$gy) {
  $o = (Sch 'org').Split(','); $px = [double](Sch 'px'); $r = Client-Origin; $k = Ppp
  [pscustomobject]@{ X = [int]($r.X + ([double]$o[0] + $gx * $px) * $k); Y = [int]($r.Y + ([double]$o[1] + $gy * $px) * $k) }
}
function Click-G([double]$gx, [double]$gy) { $q = G $gx $gy; Click-At $q.X $q.Y; Start-Sleep -Milliseconds 400 }
function Key([string]$Combo) { $m = Send-Key $Combo; Start-Sleep -Milliseconds 300; $m }
function Click-Name([string]$Pattern) { $e = Find-El $Pattern; if ($e) { [void](Click $e); Start-Sleep -Milliseconds 500; $true } else { $false } }
function Show-Sch([string]$File) { Hook-Line "simsch-jump:$File,0"; [void](Wait-For { (Sch 'simt') } 6); Start-Sleep -Milliseconds 600 }
function Type-Text([string]$Text) { Bring-Front; foreach ($ch in $Text.ToCharArray()) { $vk = [int][char]([string]$ch).ToUpper(); Send-VK $vk $true; Send-VK $vk $false; Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 300 }
# Find net through the toolbar box. Keys are sent only once the box is known to hold the keyboard: the first letter is typed and read back
# (findtxt); a key that reached the sheet instead would act there (a run on 2026-12-08 lost the click on the box and its Ctrl+A, Delete deleted
# the drawing). The box is cleared with Backspace, never with Ctrl+A and Delete.
function Find-Net([string]$Text) {
  $box = Find-El '^Find net$' 'Edit'
  if (-not $box) { return 'no box' }
  $old = Sch 'findtxt'; if ($old -eq '-') { $old = '' }
  for ($try = 0; $try -lt 3; $try++) {
    [void](Click $box); Start-Sleep -Milliseconds 300
    # a harmless probe: x typed into the box, then taken back
    Type-Text 'x'
    if ((Sch 'findtxt') -eq "${old}x") { Send-VK 0x08 $true; Send-VK 0x08 $false; Start-Sleep -Milliseconds 200; break }
    if ($try -eq 2) { return 'box not focused' }
  }
  foreach ($c in $old.ToCharArray()) { Send-VK 0x08 $true; Send-VK 0x08 $false; Start-Sleep -Milliseconds 60 }
  Type-Text $Text
  if ((Sch 'findtxt') -ne $Text) { return "box holds $(Sch 'findtxt')" }
  [void](Key 'enter'); Start-Sleep -Milliseconds 500
  'real'
}

# ---- the project
$proj = Join-Path $Work 'rtl'
New-Item -ItemType Directory -Force -Path $proj | Out-Null
Get-ChildItem -LiteralPath (Join-Path $Fixtures 'mini-cpu') -File | Where-Object { $_.Name -notin 'mini_board_top.sv', 'similera.proj', 'README.md', '.gitignore', 'tb_mini_board.sv' } | Copy-Item -Destination $proj
Copy-Item -LiteralPath (Join-Path $Fixtures 'simsch\mini_sch_top.simsch') -Destination $proj
Set-Content -LiteralPath "$proj\similera.proj" -Encoding ascii -Value "format=1`nname=rtl`ntop=mini_sch_top`npart=xc7a100tcsg324-1`nconstraints=mini_cpu.xdc`nsim_top=tb_mini_cpu"
Set-Content -LiteralPath "$cfg\gui.cfg" -Value "last=$proj" -Encoding ascii

$p = Start-App -Exe $Exe -Cfg $cfg -State $state -Inject $inj -Bundle $Bundle -Suffix '(simsch-rtl)'
if (-not $script:A.Hwnd -or $script:A.Hwnd -eq [IntPtr]::Zero) { Write-Host 'the window did not start'; exit 1 }
Bring-Front
try {
    Show-Sch 'mini_sch_top.simsch'
    $mx = Find-El '^Maximize$'; if ($mx) { [void](Click $mx); Start-Sleep -Milliseconds 800 }
    [void](Key 'ctrl+b'); [void](Key 'ctrl+alt+b'); [void](Key 'ctrl+j')
    Start-Sleep -Milliseconds 800; [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800

    # ---- Find net
    $m1 = Find-Net 'led'
    $sel1 = Sch 'sel'; $t1 = State-Field 'toast'
    $shot1 = Shot 'rtl-find-led'
    $m2 = Find-Net 'zzz'
    $sel2 = Sch 'sel'; $t2 = State-Field 'toast'
    Row 'Find net: typing led and Enter selects the led port, its five slices and their wires; zzz finds nothing and keeps the selection' 'sel >= 12 after led; a toast naming the nets; after zzz the same sel and a no-net toast' ("led: $m1 sel=$sel1 toast=$t1; zzz: $m2 sel=$sel2 toast=$t2") ([int]$sel1 -ge 12 -and $t1 -like '*led*' -and $sel2 -eq $sel1 -and $t2 -like '*no_net*')

    # ---- Ctrl+S writes the generated Verilog (the cross-probe reads its lines)
    [void](Key 'esc')
    $mk = Key 'ctrl+s'
    $okv = Wait-For { Test-Path "$proj\mini_sch_top.v" } 8

    # ---- the CPU block: Show in RTL viewer (the viewer is made first, then the box is selected by its instance name)
    Click-G 70 4
    $selA = Sch 'selid'
    $okA = Click-Name '^Show in RTL viewer$'
    $gotA = Wait-For { (Vw 'sellabel') -eq 'u_cpu' } 90
    Row 'select the u_cpu block, Show in RTL viewer: the viewer is made and its u_cpu box is selected' 'selid=u_cpu; viewer mod=mini_sch_top sellabel=u_cpu' ("saved=$okv/$mk selid=$selA click=$okA viewer mod=" + (Vw 'mod') + " sellabel=" + (Vw 'sellabel') + " boxes=" + (Vw 'boxes')) ($okv -and $selA -eq 'u_cpu' -and $okA -and $gotA)
    $shot2 = Shot 'rtl-viewer-u_cpu'

    # ---- the inverter: its box is found by its line of mini_sch_top.v
    # back on the sheet: the view is fitted again before its grid is read (the last frame of the sheet was drawn before the viewer took the tab)
    Show-Sch 'mini_sch_top.simsch'
    [void](Key 'esc'); [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 800
    Click-G 26 1
    $selB = Sch 'selid'
    $okB = Click-Name '^Show in RTL viewer$'
    $gotB = Wait-For { $l = Vw 'sellabel'; $l -and $l -ne 'u_cpu' -and $l -ne '-' } 15
    $lblB = Vw 'sellabel'
    $lineB = (Select-String -LiteralPath "$proj\mini_sch_top.v" -Pattern '^\s+not u_inv ').LineNumber
    Row 'select the inverter u_inv, Show in RTL viewer: the box of its line of mini_sch_top.v is selected' "selid=u_inv; sellabel names mini_sch_top.v:$lineB (or u_inv)" ("selid=$selB click=$okB sellabel=$lblB; toast=" + (State-Field 'toast')) ($selB -eq 'u_inv' -and $okB -and $gotB -and ($lblB -like "*mini_sch_top.v:$lineB*" -or $lblB -eq 'u_inv'))

    # ---- back: Show in drawing on the selected viewer box selects u_inv in the drawing
    $okC = Click-Name '^Show in drawing$'
    $gotC = Wait-For { (Sch 'selid') -eq 'u_inv' -and (Sch 'mod') -eq 'mini_sch_top' } 8
    Row 'in the viewer, Show in drawing on that box opens mini_sch_top.simsch with u_inv selected' 'mod=mini_sch_top selid=u_inv' ("click=$okC mod=" + (Sch 'mod') + " selid=" + (Sch 'selid')) ($okC -and $gotC)

    # ---- New schematic from this (the viewer's module): a drawing of the same design, clean
    $okV = Click-Name '^Schematic$'
    $okD = Click-Name '^New schematic from this$'
    $gotD = Wait-For { (Sch 'mod') -eq 'mini_sch_top_sch' } 10
    Start-Sleep -Milliseconds 800
    $exists = Test-Path "$proj\mini_sch_top_sch.simsch"
    Row 'in the viewer, New schematic from this makes mini_sch_top_sch.simsch from the netlist and opens it: 8 parts, 5 ports, clean' 'file exists; mod=mini_sch_top_sch parts=8 ports=5 erc=0/0' ("tab=$okV click=$okD file=$exists mod=" + (Sch 'mod') + " parts=" + (Sch 'parts') + " ports=" + (Sch 'ports') + " buses=" + (Sch 'buses') + " erc=" + (Sch 'erc')) ($okD -and $gotD -and $exists -and (Sch 'parts') -eq '8' -and (Sch 'ports') -eq '5' -and (Sch 'erc') -eq '0/0')
    [void](Click-Name '^Fit$'); Start-Sleep -Milliseconds 600
    $shot3 = Shot 'rtl-seeded'
    Row 'captures' 'three PNGs' "$shot1 $shot2 $shot3" ([bool]$shot1 -and [bool]$shot2 -and [bool]$shot3) 'hook'
} finally {
    Stop-App
}
$rows = $script:A.Rows
$md = "# GS-18b: Find net, cross-probe with the RTL viewer, New schematic from the RTL viewer (real window)`n`n| Item | Expected | Observed | Result |`n|---|---|---|---|`n" + (($rows | ForEach-Object { "| $($_.Item) | $($_.Expected) | $($_.Observed -replace '\|', '/') | $($_.Status) |" }) -join "`n") + "`n"
if ($Out) { Set-Content -LiteralPath $Out -Value $md -Encoding utf8 }
$md
$failed = @($rows | Where-Object { $_.Status -notlike 'OK*' }).Count
Write-Host "$failed row(s) failed"
exit $(if ($failed) { 1 } else { 0 })
