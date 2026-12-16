# Downloads the recovery engine (PhotoRec, GPL) (Windows build) into ./engine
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

# Everything the engine needs (DLLs, terminfo database ...). Other programs of
# the package (TestDisk, QPhotoRec, fidentify) and their Qt files are left out.
Get-ChildItem $src -Recurse | ForEach-Object { Write-Host ("  pkg: " + $_.FullName.Substring($src.Length)) }
Get-ChildItem $src | Where-Object {
  $_.Name -notmatch '^(testdisk|qphotorec|fidentify|photorec)_win\.exe$' -and $_.Name -notmatch '^Qt|^qt|^platforms$|^imageformats$|\.html$|^(COPYING|AUTHORS|README|NEWS|ChangeLog|THANKS|INFO|VERSION)'
} | Copy-Item -Destination $engine -Recurse -Force
Copy-Item "$src\photorec_win.exe" "$engine\salvora-engine.exe" -Force
foreach ($doc in "COPYING", "COPYING.txt", "AUTHORS", "AUTHORS.txt") {
  if (Test-Path "$src\$doc") { Copy-Item "$src\$doc" "$engine\ENGINE-$doc" -Force }
}
Copy-Item "$root\third-party\GPL-2.0.txt" "$engine\GPL-2.0.txt" -Force
Copy-Item "$root\THIRD-PARTY-NOTICES.md" "$engine\THIRD-PARTY-NOTICES.txt" -Force
Write-Host "Engine ready in $engine"
