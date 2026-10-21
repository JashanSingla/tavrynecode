# Install Tavryne Code for the current user (no admin needed).
#   From the release ZIP: double-click Install.cmd (it runs this script).
#   From a build:         powershell -ExecutionPolicy Bypass -File packaging/windows/install.ps1 -Exe <path>\tavrynecode.exe
# Copies the exe, adds a Start Menu shortcut (so Windows Search finds "Tavryne Code"),
# "Open with Tavryne Code" in Explorer (skip it with -NoShell) and an entry in
# Settings > Apps with a working Uninstall.
#
# The install folder is outside AppData on purpose: when this runs from a
# packaged (MSIX) host, writes to AppData\Local are redirected into that host's
# private package folder. Tavryne Code updates itself in this folder.
param(
  [string]$Exe = "$PSScriptRoot\TavryneCode.exe",
  [string]$Dir = "$env:USERPROFILE\.tavrynecode\app",
  [switch]$NoShell
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path $Exe)) { throw "TavryneCode.exe not found at $Exe" }

# A running copy keeps the exe locked.
Get-Process Tavryne Code -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Dir, "OrdinalIgnoreCase") } | Stop-Process -Force
New-Item -ItemType Directory -Force $Dir | Out-Null
Copy-Item $Exe "$Dir\TavryneCode.exe" -Force
# The release version (for example v0.0.1-pre.1) is the exe's product version.
$build = (Get-Item "$Dir\TavryneCode.exe").VersionInfo.ProductVersion

$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tavryne Code.lnk"
$regKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tavryne Code"

@"
# Uninstall Tavryne Code. Settings and the session in %APPDATA%\TavryneCode-GPUI are kept.
Get-Process Tavryne Code -ErrorAction SilentlyContinue | Where-Object { `$_.Path -eq '$Dir\TavryneCode.exe' } | Stop-Process -Force
Start-Process -FilePath '$Dir\TavryneCode.exe' -ArgumentList '--unregister-shell' -Wait -ErrorAction SilentlyContinue
Remove-Item '$shortcut' -Force -ErrorAction SilentlyContinue
Remove-Item '$regKey' -Recurse -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300
Remove-Item '$Dir' -Recurse -Force -ErrorAction SilentlyContinue
"@ | Set-Content -Encoding utf8 "$Dir\uninstall.ps1"

$ws = New-Object -ComObject WScript.Shell
$lnk = $ws.CreateShortcut($shortcut)
$lnk.TargetPath = "$Dir\TavryneCode.exe"
$lnk.WorkingDirectory = $env:USERPROFILE
$lnk.IconLocation = "$Dir\TavryneCode.exe,0"
$lnk.Description = "Tavryne Code - lightweight native code editor"
$lnk.Save()
# The shell caches the shortcut's icon by path; a reinstall with a new icon kept the
# old one on the taskbar and in Start until this.
Start-Process -FilePath "$env:SystemRoot\System32\ie4uinit.exe" -ArgumentList "-show" -WindowStyle Hidden -Wait -ErrorAction SilentlyContinue

# "Open with Tavryne Code" in Explorer (src/shell.rs has the file types).
$shellArg = if ($NoShell) { "--unregister-shell" } else { "--register-shell" }
Start-Process -FilePath "$Dir\TavryneCode.exe" -ArgumentList $shellArg -Wait -ErrorAction SilentlyContinue

New-Item -Path $regKey -Force | Out-Null
$size = [int]((Get-Item "$Dir\TavryneCode.exe").Length / 1KB)
$props = @{
  DisplayName = "Tavryne Code"; DisplayVersion = $build; Publisher = "Jashan Singla"
  DisplayIcon = "$Dir\TavryneCode.exe,0"; InstallLocation = $Dir
  URLInfoAbout = "https://github.com/JashanSingla/tavrynecode"
  UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$Dir\uninstall.ps1`""
}
foreach ($k in $props.Keys) { Set-ItemProperty -Path $regKey -Name $k -Value $props[$k] }
Set-ItemProperty -Path $regKey -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -Path $regKey -Name NoRepair -Value 1 -Type DWord
Set-ItemProperty -Path $regKey -Name EstimatedSize -Value $size -Type DWord

Write-Host "Installed Tavryne Code $build to $Dir"
Write-Host "Start Menu: $shortcut"
