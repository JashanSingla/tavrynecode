# Build the Windows installer and portable ZIP.
# Run from PowerShell: pwsh ./scripts/package-windows.ps1
$ErrorActionPreference = "Stop"

$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $Root

$Version = (Select-String -Path "Cargo.toml" -Pattern '^version = "(.*)"' |
    Select-Object -First 1).Matches.Groups[1].Value
$Dist = Join-Path $Root "dist"
$Stage = Join-Path $Dist "TavryneCode-$Version-Windows-x64"

function Sign-TavryneFile {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not $env:WINDOWS_CERTIFICATE_PFX) {
        Write-Warning "WINDOWS_CERTIFICATE_PFX is unset; $Path will be unsigned"
        return
    }

    $TempRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
    $Pfx = Join-Path $TempRoot "tavryne-signing.pfx"
    [IO.File]::WriteAllBytes($Pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE_PFX))
    try {
        & signtool.exe sign /fd SHA256 /f $Pfx /p $env:WINDOWS_CERTIFICATE_PASSWORD `
            /tr http://timestamp.digicert.com /td SHA256 $Path
        if ($LASTEXITCODE -ne 0) { throw "signtool failed for $Path" }
        Get-AuthenticodeSignature $Path | Format-List
    }
    finally {
        Remove-Item $Pfx -Force -ErrorAction SilentlyContinue
    }
}

& (Join-Path $PSScriptRoot "build-release.ps1")
Sign-TavryneFile (Join-Path $Root "target\release\tavryne.exe")

Write-Host "==> staging portable ZIP"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Path $Stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Stage "portable") | Out-Null

Copy-Item "target\release\tavryne.exe" (Join-Path $Stage "tavryne.exe")
Copy-Item "packaging\windows\tavrynecode.cmd" (Join-Path $Stage "tavrynecode.cmd")
Copy-Item "packaging\coderun\install-coderun.ps1" (Join-Path $Stage "install-coderun.ps1")
Copy-Item "packaging\coderun\install-coderun.cmd" (Join-Path $Stage "install-coderun.cmd")
Copy-Item "packaging\coderun\release.env" (Join-Path $Stage "release.env")
Copy-Item "README.md" $Stage
Copy-Item "LICENSE" $Stage
Copy-Item -Recurse "themes" (Join-Path $Stage "themes")
Copy-Item -Recurse "assets" (Join-Path $Stage "assets")
@"
Tavryne Code portable mode

Keep this folder beside tavryne.exe to store settings, themes, sessions and
logs here instead of in the platform configuration directory.

The archive root contains tavrynecode.cmd. Run it from a terminal to launch
Tavryne Code with files or folders, for example:

  ..\tavrynecode.cmd .
  ..\tavrynecode.cmd src\main.rs

Add the archive root to PATH if you want the command available everywhere.

Run install-coderun.cmd to install or update CodeRun manually. Tavryne Code
also does this automatically on first launch.
"@ | Set-Content -Path (Join-Path $Stage "portable\README.txt") -Encoding UTF8

$Archive = Join-Path $Dist "TavryneCode-$Version-Windows-x64.zip"
if (Test-Path $Archive) { Remove-Item -Force $Archive }
Compress-Archive -Path $Stage -DestinationPath $Archive -CompressionLevel Optimal
Write-Host "==> wrote $Archive"

Write-Host "==> building Windows installer"
$Iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
if (-not $Iscc) {
    $Candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe")
    )
    $Iscc = $Candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Iscc) {
    Write-Host "Inno Setup not found; installing it with Chocolatey"
    choco install innosetup --no-progress -y
    $Iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
}
if (-not $Iscc) {
    throw "ISCC.exe not found. Install Inno Setup 6 and rerun."
}

& $Iscc (Join-Path $Root "packaging\windows\installer\tavryne.iss") `
    "/DAppVersion=$Version" `
    "/DSourceDir=$Root" `
    "/DOutputDir=$Dist" `
    "/DIconFile=$(Join-Path $Root 'packaging\windows\icon.ico')"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }

$Setup = Join-Path $Dist "TavryneCode-Setup-$Version-x64.exe"
if (-not (Test-Path $Setup)) { throw "expected $Setup" }
Sign-TavryneFile $Setup
Write-Host "==> wrote $Setup"
