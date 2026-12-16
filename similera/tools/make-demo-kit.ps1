# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Licensed under the Apache License, Version 2.0.
#
# The demo kit for the TA and faculty demo (author 2026-12-13): a demo lab file, a roster, five student submissions that show what the TA's
# checks find, a sign-off sheet shaped like a Microsoft Forms export, and the result of `similera-cli lab verify`. Everything is made with
# SIMILERA's own command line from the built-in led4 example; the student ids, names and e-mail addresses are invented (the sign-off sheet has the shape of the students' own form: e-mail, lab section, code).
#   powershell -File similera\tools\make-demo-kit.ps1 [-Out C:\Research\similera-demo-kit] [-Cli <similera-cli.exe>] [-Bundle <bundle dir>]
#                                                     [-SignoffForm <the Form's pre-filled link, with {code} where the code goes>]
# The lab has a Check Lab step (groups count and hold) with the practice testbench tools\demo-kit\tb_led4_practice.sv, handed out with the lab
# (<Out>\handout) and put into every student project. The TA's marking testbench tools\demo-kit\tb_led4_marking.sv goes to <Out>\ta, never to a
# student. <Out>\ta also gets the honest student's Check Lab run (key practice) and marking run as text, as a check that both testbenches work.
# Scenarios (the ids are parameters; defaults in brackets):
#   -Honest    [2006001]  honest: part B done with the student's own variant; the TA scanned the code at the demo
#   -Changed   [2006002]  honest at the demo, then changed led4.v before handing in: code_mismatch
#   -Copier    [2006003]  copied the honest student's files (with that pin variant), renamed signals and added comments: check_failed (step B4);
#                         the script stops if the copier's own variant is the same pin, because then the copy would not be caught
#   -LabEdit   [2006004]  edited the lab file (removed a step): lab_modified
#   -NoSignoff [2006005]  honest, but never submitted the sign-off form: no_signoff
param(
  [string]$Out = 'C:\Research\similera-demo-kit',
  [string]$Cli = (Join-Path $PSScriptRoot '..\target\release\similera-cli.exe'),
  [string]$Bundle = 'C:\Research\similera-bundle-2026-12-13b',
  [string]$SignoffForm = 'https://forms.office.com/REPLACE-WITH-YOUR-PRE-FILLED-LINK?code={code}',
  [string]$Honest = '2006001', [string]$Changed = '2006002', [string]$Copier = '2006003', [string]$LabEdit = '2006004', [string]$NoSignoff = '2006005'
)
$ErrorActionPreference = 'Stop'
$Cli = (Resolve-Path $Cli).Path
if (Test-Path $Out) { throw "$Out exists: remove it first (the kit is made from scratch)" }
New-Item -ItemType Directory -Path $Out, "$Out\work", "$Out\submissions", "$Out\handout", "$Out\ta" | Out-Null

function Write-Text($path, $text) { [IO.File]::WriteAllText($path, $text.Replace("`r`n", "`n").Replace("`n", "`r`n")) }
function Read-Text($path) { [IO.File]::ReadAllText($path) }

# ---- the demo lab file: Lab 1 with a per-student pin for sw0 and a placeholder for the TA's sign-off form
$lab = (& $Cli lab builtin lab1 | Out-String)
$lab = $lab.Replace('"title": "Lab 1: from source to board"', '"title": "Lab 1 (demo): from source to board"')
$lab = $lab.Replace('"project":', "`"signoff_form`": `"$SignoffForm`",`n  `"variants`": { `"pin`": [`"J15`", `"L16`", `"M13`"] },`n  `"project`":")
$lab = $lab.Replace('"pin": "J15"', '"pin": "{v:pin}"').Replace('put sw0 on J15, the slide switch SW0', 'put sw0 on {v:pin} (your variant: J15 is the switch SW0, L16 is SW1, M13 is SW2)')
$lab = $lab.Replace('PACKAGE_PIN J15 [get_ports sw0]', 'PACKAGE_PIN {v:pin} [get_ports sw0]')
# the pause switch is the student's variant (J15 = SW0, L16 = SW1, M13 = SW2), so the steps after B4 name it by its pin, not as SW0
$lab = $lab.Replace('set SW0 to 1 at 5 ms', 'set the switch on {v:pin} to 1 at 5 ms')
$lab = $lab.Replace('Program Device, then move SW0:', 'Program Device, then move the switch on {v:pin}:')
if ($lab -match 'SW0 to 1|move SW0') { throw 'a step still names SW0 for the pause switch' }
# Check Lab, before the new bitstream: the practice testbench's two groups (the weights are for marking later)
$check = @'
{ "kind": "step", "id": "bcheck", "part": "b", "title": "Check Lab", "requires": ["b1", "b3"],
      "check": [{ "kind": "groups", "tb": "tb_led4_practice.sv", "groups": { "count": 20, "hold": 10 } }],
      "body": "Your TA hands out tb_led4_practice.sv with this lab: put it into the project folder. Check Lab runs it on your saved files. count: the LEDs count while sw0 is 0; hold: they stop while sw0 is 1. Your mark comes from the TA's marking testbench, which checks the same groups with other inputs." },

'@
$at = $lab.IndexOf('{ "kind": "step", "id": "b6"'); if ($at -lt 0) { throw 'step b6 not found in the built-in lab' }
$lab = $lab.Insert($at, $check.Replace("`r`n", "`n"))
Write-Text "$Out\lab1-demo.simlab" $lab
& $Cli lab validate "$Out\lab1-demo.simlab" | Select-Object -First 2
if ($LASTEXITCODE -ne 0) { throw 'the demo lab file does not read' }
Copy-Item "$Out\lab1-demo.simlab", "$PSScriptRoot\demo-kit\tb_led4_practice.sv" "$Out\handout\"
Copy-Item "$PSScriptRoot\demo-kit\tb_led4_marking.sv" "$Out\ta\"

# ---- the roster
Write-Text "$Out\roster.csv" ("Student ID,Name`n" + ((@($Honest, $Changed, $Copier, $LabEdit, $NoSignoff) | Sort-Object | ForEach-Object { "$_,Student $_" }) -join "`n") + "`n")

function New-StudentProject($id) {
  $d = "$Out\work\$id"
  & $Cli new led4 --dir $d --example led4 | Out-Null
  $p = "$d\led4"
  Copy-Item "$Out\lab1-demo.simlab" "$p\lab.simlab"
  Copy-Item "$Out\handout\tb_led4_practice.sv" "$p\tb_led4_practice.sv"
  Write-Text "$p\lab-student.txt" "$id`n"
  return $p
}
# part B of the lab: sw0 pauses the counter, the testbench drives it, the pin is the student's variant
function Set-PartB($p, $id) {
  $v = (& $Cli lab variant "$p\lab.simlab" --student $id | Select-String '^variant: pin=').ToString().Split('=')[1].Trim()
  $t = Read-Text "$p\led4.v"
  $t = [regex]::Replace($t, '(input\s+wire\s+clk,\r?\n)', "`$1    input  wire       sw0,`n")
  $t = $t.Replace("always @(posedge clk) cnt <= cnt + 1'b1;", "always @(posedge clk) if (!sw0) cnt <= cnt + 1'b1;")
  Write-Text "$p\led4.v" $t
  Write-Text "$p\tb_led4.sv" ((Read-Text "$p\tb_led4.sv").Replace('dut (.clk(clk), .led(led));', "dut (.clk(clk), .sw0(1'b0), .led(led));"))
  Write-Text "$p\led4.xdc" ((Read-Text "$p\led4.xdc").TrimEnd() + "`nset_property PACKAGE_PIN $v [get_ports sw0]`nset_property IOSTANDARD LVCMOS33 [get_ports sw0]`n")
  return $v
}
function Get-Code($p, $id) { (& $Cli lab code $p --student $id | Select-String '^submission code: ').ToString().Split(':')[1].Trim() }
function Submit($p, $id) { & $Cli lab submit $p --student $id --replace | Out-Null; Move-Item "$(Split-Path $p)\$id-lab1.zip" "$Out\submissions\$id-lab1.zip" }

$rows = @()
$t0 = [datetime]'2026-12-14T09:10:00'
function Add-Signoff($id, $code, $minutes) {
  $tm = $t0.AddMinutes($minutes).ToString('M/d/yy H:mm:ss')
  $script:rows += "$($script:rows.Count + 1),$tm,$tm,$id@example.edu,Student $id,B1,$code"
}

# the honest student
$a = New-StudentProject $Honest; $pa = Set-PartB $a $Honest
Add-Signoff $Honest (Get-Code $a $Honest) 2
Submit $a $Honest
# the copier: copies the honest student's files (that pin variant, not its own), renames and comments
$pc = (& $Cli lab variant "$Out\lab1-demo.simlab" --student $Copier | Select-String '^variant: pin=').ToString().Split('=')[1].Trim()
if ($pc -eq $pa) { throw "the copier $Copier has the honest student's variant ($pa): the copy would not be caught; choose another -Copier" }
$b = New-StudentProject $Copier
foreach ($f in 'led4.v', 'tb_led4.sv', 'led4.xdc') { Copy-Item "$a\$f" "$b\$f" -Force }
$t = (Read-Text "$b\led4.v").Replace('cnt', 'counter').Replace('// led4.v -- four LEDs show the top bits of a free-running counter.', "// My counter design (Lab 1)`n// The LEDs show the top four bits of my counter.")
Write-Text "$b\led4.v" $t
Add-Signoff $Copier (Get-Code $b $Copier) 6
Submit $b $Copier
# changed after the demo
$c = New-StudentProject $Changed; $null = Set-PartB $c $Changed
Add-Signoff $Changed (Get-Code $c $Changed) 9
Write-Text "$c\led4.v" ((Read-Text "$c\led4.v").Replace('parameter W = 28', 'parameter W = 26'))
Submit $c $Changed
# edits the lab file (drops the last step)
$d = New-StudentProject $LabEdit; $null = Set-PartB $d $LabEdit
# the step object of b7 is cut out by matching its braces outside strings (step texts can hold braces, e.g. {v:pin})
function Get-ObjectEnd($s, $open) { $depth = 0; $inStr = $false; for ($k = $open; $k -lt $s.Length; $k++) { $ch = $s[$k]
    if ($inStr) { if ($ch -eq '\') { $k++ } elseif ($ch -eq '"') { $inStr = $false } }
    elseif ($ch -eq '"') { $inStr = $true } elseif ($ch -eq '{') { $depth++ } elseif ($ch -eq '}') { $depth--; if ($depth -eq 0) { return $k } } }
  throw 'unbalanced braces in the lab file' }
$lt = Read-Text "$d\lab.simlab"; $o = $lt.LastIndexOf('{', $lt.IndexOf('"id": "b7"')); $i = $lt.LastIndexOf(',', $o); $j = Get-ObjectEnd $lt $o
Write-Text "$d\lab.simlab" ($lt.Remove($i, $j - $i + 1))
& $Cli lab validate "$d\lab.simlab" | Out-Null; if ($LASTEXITCODE -ne 0) { throw "the edited lab file of $LabEdit does not read" }
Add-Signoff $LabEdit (Get-Code $d $LabEdit) 12
Submit $d $LabEdit
# honest, not scanned
$e = New-StudentProject $NoSignoff; $null = Set-PartB $e $NoSignoff
Submit $e $NoSignoff

Write-Text "$Out\signoff.csv" ("ID,Start time,Completion time,Email,Name,Lab section,Submission code`n" + ($rows -join "`n") + "`n")

# ---- the TA's check
& $Cli lab verify "$Out\submissions" --published "$Out\lab1-demo.simlab" --roster "$Out\roster.csv" --signoff "$Out\signoff.csv" --out "$Out\results.csv"
Get-Content "$Out\results.csv"
# the honest student must come out clean: an honest student with the same variant makes the same files (same_files_as), so choose ids
# whose variants differ (similera-cli lab variant <lab> --student <id>)
$hr = Import-Csv "$Out\results.csv" | Where-Object student -eq $Honest.ToUpperInvariant()
if (-not $hr -or $hr.result -ne 'ok') { throw "the honest student $Honest is not ok in results.csv ($($hr.flags)): choose ids with other variants" }

# ---- both testbenches on the honest student: its Check Lab run (key practice, as the Lab panel runs it) and the TA's marking run (a fresh key)
& $Cli lab run "$Out\work\$Honest\led4" --tb "$Out\handout\tb_led4_practice.sv" --groups count,hold --key practice --bundle $Bundle *>&1 | Set-Content "$Out\ta\check-lab-$Honest.txt"
$key = -join ((1..8) | ForEach-Object { [char](97 + (Get-Random -Maximum 26)) })
& $Cli lab run "$Out\submissions\$Honest-lab1.zip" --tb "$Out\ta\tb_led4_marking.sv" --groups count,hold --key $key --bundle $Bundle *>&1 | Set-Content "$Out\ta\marking-$Honest.txt"
if ($LASTEXITCODE -ne 0) { throw "the marking run of $Honest did not pass: $Out\ta\marking-$Honest.txt" }
Get-Content "$Out\ta\check-lab-$Honest.txt", "$Out\ta\marking-$Honest.txt" | Select-String '^\s+(count|hold):|^status|^flags'
"kit: $Out"
