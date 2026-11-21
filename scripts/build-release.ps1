# Build the release binary on Windows.
# Run from PowerShell: pwsh ./scripts/build-release.ps1
$ErrorActionPreference = "Stop"

$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $Root

Write-Host "==> cargo build --release"
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$Binary = Join-Path $Root "target\release\tavryne.exe"
if (-not (Test-Path $Binary)) {
    Write-Error "expected $Binary"
    exit 1
}
Write-Host "==> built $Binary"
