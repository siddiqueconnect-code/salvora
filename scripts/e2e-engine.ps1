# End-to-end test of the recovery engine on a Windows machine (CI runner, admin).
# Creates a small virtual disk, copies photos, deletes them, then runs the engine
# with the same arguments Salvora uses and reports how many files came back.
param([string]$Fs = "fat32", [string]$Letter = "R")
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $PSScriptRoot
$engine = Join-Path $root "engine\salvora-engine.exe"
$vhd = "C:\salvora-e2e-$Fs.vhd"
$work = "C:\salvora-e2e-$Fs"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null

@"
create vdisk file=$vhd maximum=64 type=fixed
select vdisk file=$vhd
attach vdisk
create partition primary
format fs=$Fs quick label=E2E
assign letter=$Letter
"@ | Set-Content "$work\dp.txt" -Encoding ascii
diskpart /s "$work\dp.txt" | Out-Null
Start-Sleep 3
function Replug {
  # Like unplugging and plugging the USB back in: forces Windows to write everything.
  "select vdisk file=$vhd`ndetach vdisk" | Set-Content "$work\dp-off.txt" -Encoding ascii
  diskpart /s "$work\dp-off.txt" | Out-Null
  Start-Sleep 2
  "select vdisk file=$vhd`nattach vdisk" | Set-Content "$work\dp-on.txt" -Encoding ascii
  diskpart /s "$work\dp-on.txt" | Out-Null
  Start-Sleep 4
  if (-not (Get-PSDrive -Name $Letter -ErrorAction SilentlyContinue)) {
    Get-Partition -DiskNumber (Get-DiskImage -ImagePath $vhd | Get-Disk).Number | Where-Object Type -ne Reserved | Select-Object -First 1 | Set-Partition -NewDriveLetter $Letter
    Start-Sleep 2
  }
}
Copy-Item "$root\tests\fixtures\*" "${Letter}:\"
Replug
Write-Host "Copied:"; Get-ChildItem "${Letter}:\" | ForEach-Object { Write-Host "  $($_.Name)" }
Remove-Item "${Letter}:\*" -Force
Replug
Write-Host "Deleted. Remaining: $((Get-ChildItem "${Letter}:\").Count)"

$disk = (Get-Partition -DriveLetter $Letter | Get-Disk).Number
# Diagnostic: are the deleted photos' bytes still on the disk at all?
try {
  $fsr = New-Object System.IO.FileStream("\\.\PhysicalDrive$disk", [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
  $buf = New-Object byte[] (64MB); $n = 0
  while ($n -lt $buf.Length) { $r = $fsr.Read($buf, $n, 1MB); if ($r -le 0) { break }; $n += $r }
  $fsr.Close()
  $txt = [System.Text.Encoding]::ASCII.GetString($buf, 0, $n)
  $jfif = ([regex]::Matches($txt, "JFIF")).Count; $webp = ([regex]::Matches($txt, "WEBPVP8")).Count
  Write-Output "::warning title=engine e2e::raw disk after delete: read=$n JFIF=$jfif WEBP=$webp"
} catch { Write-Output "::warning title=engine e2e::raw read failed: $_" }
$script = "options,keep_corrupted_file_no,paranoid,fileopt,everything,disable,jpg,enable,riff,enable,freespace,search"
$part = (Get-Partition -DriveLetter $Letter).PartitionNumber
# Same as the app: drive letter -> physical disk + partition number
# App logic: partition number, free space only on NTFS, whole space otherwise
$devices = @("\\.\PhysicalDrive$disk|$part,")
$wholeScript = $script -replace "freespace", "wholespace"
$results = @()
foreach ($entry in $devices) {
  $dev, $prefix = $entry.Split("|")
  $name = ($entry -replace '[\\\.:/|,]', '')
  $out = "$work\out-$name"
  New-Item -ItemType Directory -Force $out | Out-Null
  $p = Start-Process -FilePath $engine -ArgumentList @("/log", "/logname", "$out\engine.log", "/d", "$out\recup_dir", "/cmd", $dev, $(if ($Fs -eq "ntfs") { "$prefix$script" } else { "$prefix$wholeScript" })) `
       -WorkingDirectory $out -NoNewWindow -PassThru -Wait -RedirectStandardOutput "$out\stdout.txt" -RedirectStandardError "$out\stderr.txt"
  $files = @(Get-ChildItem $out -Recurse -File | Where-Object { $_.Directory.Name -like "recup_dir*" -and $_.Name -ne "report.xml" })
  $line = "fs=$Fs device=$dev partition=[$prefix] exit=$($p.ExitCode) recovered=$($files.Count) [$($files.Name -join ', ')]"
  Write-Host $line
  Write-Output "::warning title=engine e2e::$line"
  if (Test-Path "$out\engine.log") { Write-Output "::warning title=engine log $dev::$((Get-Content "$out\engine.log" | Select-String -NotMatch '^\s*$' | Select-Object -Last 25) -join ' | ')" }
  else { Write-Output "::warning title=engine e2e::no engine.log for $dev; stdout: $((Get-Content "$out\stdout.txt" -Raw) -replace '\s+',' ')" }
  $results += $files.Count
}
"select vdisk file=$vhd`ndetach vdisk" | Set-Content "$work\dp2.txt" -Encoding ascii
diskpart /s "$work\dp2.txt" | Out-Null
if ($results[0] -lt 2) { Write-Output "::error::engine recovered fewer than 2 files on $Fs"; exit 1 }
