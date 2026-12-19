# Build a release of Tavryne Code on Windows and pack it like CI does:
#   powershell -ExecutionPolicy Bypass -File packaging/windows/build.ps1 [-Install]
# Output: dist\Tavryne Code-v0.0.1-pre.1-windows-x64.zip
# -Install also installs it for this user (install.ps1).
#
# CARGO_TARGET_DIR defaults to a path without spaces (MinGW windres breaks on them).
# HLSL shaders need fxc.exe: from the Windows SDK, or GPUI_FXC_PATH (tools/fxc-shim).
param([switch]$Install)
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\..\.."
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "$env:USERPROFILE\.tavrynecode-target" }
if (-not $env:GPUI_FXC_PATH -and (Test-Path "$env:USERPROFILE\.tavrynecode-tools\fxc.exe")) {
  $env:GPUI_FXC_PATH = "$env:USERPROFILE\.tavrynecode-tools\fxc.exe"
}
if (-not $env:TAVRYNECODE_BUILD) {
  $ver = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
  $env:TAVRYNECODE_BUILD = "v$ver"
}
Write-Host "Building $env:TAVRYNECODE_BUILD"

Push-Location $root
try { cargo build --release; if ($LASTEXITCODE) { throw "cargo build failed" } } finally { Pop-Location }

$name = "Tavryne Code-$env:TAVRYNECODE_BUILD-windows-x64"
$stage = Join-Path $root "dist\$name"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\release\tavrynecode.exe" "$stage\TavryneCode.exe"
Copy-Item "$PSScriptRoot\install.ps1", "$PSScriptRoot\Install.cmd", "$PSScriptRoot\README.txt" $stage
$zip = Join-Path $root "dist\$name.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\*" -DestinationPath $zip
Write-Host "Packed $zip"

if ($Install) { & "$PSScriptRoot\install.ps1" -Exe "$stage\TavryneCode.exe" }
