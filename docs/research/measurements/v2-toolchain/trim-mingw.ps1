# Copyright (c) 2026 Sajid Muhaimin Choudhury.
# Trims MinGW-Builds GCC 16.2.0 (x86_64, posix threads, SEH, UCRT, release 16.2.0-rt_v14-rev1, installed by scoop) to what the Verilator
# engine needs: g++ compiling C++20 and linking -static (author 2026-12-09: "trim the local MinGW-Builds 16.2.0"). Copies into
# <Out>\mingw64 (the place vlt::find looks: <bundle>\mingw64\bin\g++.exe) and writes <Out>\mingw64\TRIM-MANIFEST.txt (every file, size,
# SHA-256). Left out: Fortran, OpenMP, quad-precision, LTO (lto1), the debugger, Python, Tcl/Tk, make, the binutils other than as and ld,
# documentation, and the large Windows "umbrella" import libraries (onecore, windowsapp, mincore and the like) that a console program
# linked by g++'s default library list never names.
param(
  [string] $Src = (Join-Path $env:USERPROFILE 'scoop\apps\mingw\current'),
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
$ver = '16.2.0'; $tgt = 'x86_64-w64-mingw32'
$dst = Join-Path $Out 'mingw64'
if (Test-Path $dst) { Remove-Item $dst -Recurse -Force }
function Copy-One([string]$rel) {
  $from = Join-Path $Src $rel; $to = Join-Path $dst $rel
  if (-not (Test-Path $from)) { throw "missing in the source: $rel" }
  New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
  Copy-Item $from $to -Recurse -Force
}
# the driver, the assembler and the linker, and the one DLL they need besides Windows' own UCRT (objdump -p, 2026-12-09)
foreach ($f in 'g++.exe', 'as.exe', 'ld.exe', 'libwinpthread-1.dll') { Copy-One "bin\$f" }
# the C++ compiler proper, the link wrapper; the LTO plugin and wrapper are kept small so the driver finds what it probes for
foreach ($f in 'cc1plus.exe', 'collect2.exe', 'liblto_plugin.dll', 'lto-wrapper.exe') { Copy-One "libexec\gcc\$tgt\$ver\$f" }
# GCC's own headers (C++ library, intrinsics) and libraries, without Fortran, OpenMP and quad precision
$lg = "lib\gcc\$tgt\$ver"
Get-ChildItem (Join-Path $Src $lg) | Where-Object { $_.Name -notmatch '^(finclude|install-tools|plugin)$|gfortran|libcaf_|quadmath|gomp|\.py$' } | ForEach-Object { Copy-One "$lg\$($_.Name)" }
# MinGW-w64's headers and import libraries, without the umbrella libraries
Copy-One "$tgt\include"
$skip = '^lib(onecore|onecoreuap|windowscoreheadless|windowsapp|mincore|nanosrv|wsmsvc)'
Get-ChildItem (Join-Path $Src "$tgt\lib") -Recurse -File | Where-Object { $_.Name -notmatch $skip } | ForEach-Object {
  Copy-One ($_.FullName.Substring($Src.Length + 1))
}
# the licences shipped with the build, and its build information
Copy-One 'licenses'
Copy-One 'build-info.txt'
# manifest
$files = Get-ChildItem $dst -Recurse -File | Sort-Object FullName
$lines = [System.Collections.Generic.List[string]]::new()
$lines.Add('# Copyright (c) 2026 Sajid Muhaimin Choudhury.')
$lines.Add("trimmed from $Src (MinGW-Builds GCC $ver, x86_64 posix seh ucrt, rt_v14 rev1), $(Get-Date -Format 'yyyy-MM-dd HH:mm')")
$lines.Add(('files {0}, bytes {1:N0} ({2:N1} MB)' -f $files.Count, ($files | Measure-Object Length -Sum).Sum, (($files | Measure-Object Length -Sum).Sum / 1MB)))
foreach ($f in $files) { $lines.Add(('{0}  {1,12}  {2}' -f (Get-FileHash $f.FullName -Algorithm SHA256).Hash.ToLower(), $f.Length, $f.FullName.Substring($dst.Length + 1))) }
[IO.File]::WriteAllText((Join-Path $dst 'TRIM-MANIFEST.txt'), ($lines -join "`n") + "`n")
$lines[2]
