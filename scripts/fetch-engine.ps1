# Downloads the PhotoRec recovery engine (Windows build) into ./engine
# Usage:  powershell -ExecutionPolicy Bypass -File scripts/fetch-engine.ps1 [-Version 7.2]
param([string]$Version = "7.2")
$ErrorActionPreference = "Stop"
$root   = Split-Path -Parent $PSScriptRoot
$engine = Join-Path $root "engine"
$tmp    = Join-Path $env:TEMP "salvora-engine"
$url    = "https://www.cgsecurity.org/testdisk-$Version.win64.zip"

Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp, $engine | Out-Null
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile "$tmp\testdisk.zip" -UseBasicParsing
Write-Host ("SHA256: " + (Get-FileHash "$tmp\testdisk.zip" -Algorithm SHA256).Hash)
Expand-Archive "$tmp\testdisk.zip" -DestinationPath "$tmp\x" -Force

$exe = Get-ChildItem "$tmp\x" -Recurse -Filter "photorec_win.exe" | Select-Object -First 1
if (-not $exe) { throw "photorec_win.exe not found in the archive" }
$src = $exe.Directory.FullName

# Engine + the DLLs it needs. QPhotoRec/TestDisk GUIs are not shipped.
Copy-Item "$src\photorec_win.exe" $engine -Force
Get-ChildItem $src -Filter "*.dll" | Copy-Item -Destination $engine -Force
foreach ($doc in "COPYING", "COPYING.txt", "AUTHORS", "AUTHORS.txt", "README", "README.txt") {
  if (Test-Path "$src\$doc") { Copy-Item "$src\$doc" "$engine\PHOTOREC-$doc" -Force }
}
"PhotoRec $Version by Christophe Grenier (CGSecurity), GPL-2.0-or-later.`nSource: https://www.cgsecurity.org/testdisk-$Version.tar.bz2" |
  Set-Content "$engine\PHOTOREC-SOURCE.txt"
Write-Host "Engine ready in $engine"
