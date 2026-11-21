# Build the Windows portable ZIP.
# Run from PowerShell: pwsh ./scripts/package-windows.ps1
$ErrorActionPreference = "Stop"

$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $Root

$Version = (Select-String -Path "Cargo.toml" -Pattern '^version = "(.*)"' |
    Select-Object -First 1).Matches.Groups[1].Value
$Dist = Join-Path $Root "dist"
$Stage = Join-Path $Dist "TavryneCode"

& (Join-Path $PSScriptRoot "build-release.ps1")

Write-Host "==> staging portable ZIP"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Path $Stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Stage "portable") | Out-Null

Copy-Item "target\release\tavryne.exe" (Join-Path $Stage "tavryne.exe")
Copy-Item "README.md" $Stage
Copy-Item "LICENSE" $Stage
Copy-Item -Recurse "themes" (Join-Path $Stage "themes")
Copy-Item -Recurse "assets" (Join-Path $Stage "assets")

$Archive = Join-Path $Dist "TavryneCode-Windows-x64.zip"
if (Test-Path $Archive) { Remove-Item -Force $Archive }
Compress-Archive -Path $Stage -DestinationPath $Archive -CompressionLevel Optimal
Write-Host "==> wrote $Archive"
