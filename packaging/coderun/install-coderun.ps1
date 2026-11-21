<#
.SYNOPSIS
Install or update CodeRun from the latest GitHub release.

.DESCRIPTION
Bundled with Tavryne Code. Downloads only the prebuilt archive for Windows and
the current CPU architecture, verifies it against the release SHA256SUMS
asset, and installs it atomically. It never clones the CodeRun repository or
runs a downloaded installation script.

.PARAMETER Mode
user (default) or system. Affects the default directories and PATH scope.

.PARAMETER InstallDir
Directory for coderun.ps1 and coderun.cmd. Defaults to
%LOCALAPPDATA%\TavryneCode\tools for user mode and
%ProgramData%\TavryneCode\tools for system mode.

.PARAMETER BinDir
Directory added to PATH. Defaults to InstallDir.

.PARAMETER PointerFile
Path written for Tavryne Code discovery. Defaults to
%LOCALAPPDATA%\TavryneCode\coderun.path or
%ProgramData%\TavryneCode\coderun.path.

.PARAMETER NoPath
Do not modify PATH. Use when an installer already manages the PATH entry.

.PARAMETER Quiet
Suppress human-readable progress output.

.PARAMETER PrintAsset
Print "windows <arch> <asset>" and exit.

.PARAMETER PrintDirs
Print "<install-dir> <bin-dir>" and exit.
#>
[CmdletBinding()]
param(
    [ValidateSet("user", "system")]
    [string]$Mode = "user",
    [string]$InstallDir = "",
    [string]$BinDir = "",
    [string]$PointerFile = "",
    [switch]$NoPath,
    [switch]$Quiet,
    [switch]$PrintAsset,
    [switch]$PrintDirs
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Repo = "pjprogrammers/coderun"
$MinVersion = "2.4.1"

$ReleaseEnv = Join-Path $ScriptDir "release.env"
if (Test-Path -LiteralPath $ReleaseEnv -PathType Leaf) {
    foreach ($line in Get-Content -LiteralPath $ReleaseEnv) {
        $trimmed = $line.Trim()
        if (-not $trimmed -or $trimmed.StartsWith("#")) { continue }
        $parts = $trimmed.Split("=", 2)
        if ($parts.Count -ne 2) { continue }
        switch ($parts[0].Trim()) {
            "CODERUN_REPO" { $Repo = $parts[1].Trim() }
            "CODERUN_MIN_VERSION" { $MinVersion = $parts[1].Trim() }
        }
    }
}

function Get-CodeRunArchitecture {
    try {
        $architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
        if ($architecture -eq "Arm64") { return "arm64" }
        if ($architecture -eq "X64") { return "x64" }
    }
    catch {
        # Windows PowerShell 5.1 on older .NET Framework builds.
    }
    if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { return "arm64" }
    return "x64"
}

function Write-Status {
    param([string]$Message)
    if (-not $Quiet) { Write-Host $Message }
}

function Test-VersionAtLeast {
    param([string]$Have, [string]$Want)
    $haveParts = $Have.Split(".")
    $wantParts = $Want.Split(".")
    for ($index = 0; $index -lt 3; $index++) {
        $havePart = 0
        $wantPart = 0
        [void][int]::TryParse($haveParts[$index], [ref]$havePart)
        [void][int]::TryParse($wantParts[$index], [ref]$wantPart)
        if ($havePart -gt $wantPart) { return $true }
        if ($havePart -lt $wantPart) { return $false }
    }
    return $true
}

function Add-ToPath {
    param([string]$Directory, [string]$Scope)
    $current = [Environment]::GetEnvironmentVariable("Path", $Scope)
    if (-not $current) { $current = "" }
    $entries = $current -split ";" | Where-Object { $_ -ne "" }
    if ($entries -contains $Directory) { return }
    $updated = if ($current.Trim()) { "$current;$Directory" } else { $Directory }
    [Environment]::SetEnvironmentVariable("Path", $updated, $Scope)
}

try {
    $Arch = Get-CodeRunArchitecture
    $Asset = "coderun-windows-$Arch.zip"

    if ($PrintAsset) {
        Write-Output "windows $Arch $Asset"
        exit 0
    }

    if (-not $InstallDir) {
        $InstallDir = if ($Mode -eq "system") {
            Join-Path $env:ProgramData "TavryneCode\tools"
        }
        else {
            Join-Path $env:LOCALAPPDATA "TavryneCode\tools"
        }
    }
    if (-not $BinDir) { $BinDir = $InstallDir }
    if (-not $PointerFile) {
        $PointerFile = if ($Mode -eq "system") {
            Join-Path $env:ProgramData "TavryneCode\coderun.path"
        }
        else {
            Join-Path $env:LOCALAPPDATA "TavryneCode\coderun.path"
        }
    }

    if ($PrintDirs) {
        Write-Output "$InstallDir $BinDir"
        exit 0
    }

    $BaseUrl = "https://github.com/$Repo/releases/latest/download"
    $TempDir = Join-Path ([IO.Path]::GetTempPath()) ("coderun-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

    try {
        Write-Status "Installing CodeRun for windows-$Arch..."
        Write-Status "Downloading $BaseUrl/$Asset"

        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $archive = Join-Path $TempDir $Asset
        $sums = Join-Path $TempDir "SHA256SUMS"
        Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $archive -UseBasicParsing -TimeoutSec 180
        Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS" -OutFile $sums -UseBasicParsing -TimeoutSec 60

        $entry = Get-Content -LiteralPath $sums |
            Where-Object { $_ -match ("\s+" + [regex]::Escape($Asset) + "$") } |
            Select-Object -First 1
        if (-not $entry) { throw "SHA256SUMS does not list $Asset" }
        $expected = ($entry -split "\s+")[0].ToLowerInvariant()
        $actual = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $expected) { throw "checksum mismatch for $Asset" }

        $extract = Join-Path $TempDir "extract"
        Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force
        $runner = Join-Path $extract "coderun.ps1"
        $launcher = Join-Path $extract "coderun.cmd"
        if (-not (Test-Path -LiteralPath $runner -PathType Leaf)) {
            throw "archive does not contain coderun.ps1"
        }
        if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
            throw "archive does not contain coderun.cmd"
        }

        $versionOutput = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $runner --version
        if ($LASTEXITCODE -ne 0) { throw "downloaded runner failed its version check" }
        $firstLine = @($versionOutput)[0]
        if ($firstLine -notmatch "^coderun\s+(\S+)") {
            throw "downloaded runner did not report a version"
        }
        $version = $Matches[1]
        if (-not (Test-VersionAtLeast -Have $version -Want $MinVersion)) {
            throw "CodeRun $version is older than the required $MinVersion"
        }

        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        $targetRunner = Join-Path $InstallDir "coderun.ps1"
        $targetLauncher = Join-Path $InstallDir "coderun.cmd"
        $temporaryRunner = "$targetRunner.new.$PID"
        $temporaryLauncher = "$targetLauncher.new.$PID"
        Copy-Item -LiteralPath $runner -Destination $temporaryRunner -Force
        Copy-Item -LiteralPath $launcher -Destination $temporaryLauncher -Force
        Move-Item -LiteralPath $temporaryRunner -Destination $targetRunner -Force
        Move-Item -LiteralPath $temporaryLauncher -Destination $targetLauncher -Force
        Write-Status "Installed CodeRun $version to $InstallDir"

        $existing = Get-Command coderun -ErrorAction SilentlyContinue
        if ($existing -and $existing.Source) {
            $existingDirectory = Split-Path -Parent $existing.Source
            if ($existingDirectory -ne $InstallDir) {
                Write-Warning "an independent CodeRun already exists at $($existing.Source); leaving it untouched"
            }
        }

        if (-not $NoPath) {
            $scope = if ($Mode -eq "system") { "Machine" } else { "User" }
            Add-ToPath -Directory $BinDir -Scope $scope
        }

        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $PointerFile) | Out-Null
        Set-Content -LiteralPath $PointerFile -Value $targetLauncher -Encoding ASCII

        Write-Output "CODERUN_VERSION=$version"
        Write-Output "CODERUN_PATH=$targetLauncher"
        Write-Output "CODERUN_BIN=$BinDir"
        Write-Status "Run 'coderun --check' to see which language toolchains are available."
    }
    finally {
        Remove-Item -LiteralPath $TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
catch {
    Write-Error $_.Exception.Message
    exit 1
}
