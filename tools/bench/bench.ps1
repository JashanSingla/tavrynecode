<#
Tavryne Code benchmark: compare editor startup and idle resource use on one Windows PC.

Each app starts with a fresh profile, update checks and telemetry off, and no
user extensions. Pass -FluxOnly -Workspace to measure Tavryne Code with a folder open.

  window_ms   launch to the first visible titled top-level window of the launched process
  memory_mb   Task Manager's "Memory" (private working set), summed over all of the
              app's processes, 9 s after launch
  total_ws_mb total working set (private and shared pages), summed, 9 s after launch
  commit_mb   private bytes, summed, 9 s after launch
  cpu_pct     CPU used while idle from 9 s to 39 s after launch, in % of one core
  processes   how many processes the app runs

plus each app's size on disk. Pass -Out to save the raw runs without replacing the
historical default results file. Use -ZedExe and -CodeExe for nonstandard installs.

Use -Rendered with Python, Pillow and windows-capture to time when the test file is visible.
Run on an unlocked desktop and leave the editor windows unobstructed.

  powershell -ExecutionPolicy Bypass -File tools\bench\bench.ps1 -TavryneExe target\release\tavrynecode.exe
#>
param(
    [Parameter(Mandatory)] [string]$TavryneExe,
    [switch]$TavryneOnly,
    [string]$Workspace,
    [string]$BuildCommit,
    [ValidateRange(1, 100)] [int]$Runs = 5,
    [string]$Out = (Join-Path $PSScriptRoot "results.json"),
    [string]$ZedExe = "$env:LOCALAPPDATA\Programs\Zed\zed.exe",
    [string]$CodeExe = "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe",
    [switch]$Rendered
)
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public class Bench {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr h);
  public static double? FirstWindowMs(ProcessStartInfo start, Stopwatch watch, out Process process) {
    watch.Start();
    process = Process.Start(start);
    uint owner = (uint)process.Id;
    bool found = false;
    P inspect = (h, l) => {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      if (pid != owner || !IsWindowVisible(h) || GetWindowTextLength(h) == 0)
        return true;
      found = true;
      return false;
    };
    while (watch.ElapsedMilliseconds < 20000 && !process.HasExited) {
      EnumWindows(inspect, IntPtr.Zero);
      if (found)
        return watch.Elapsed.TotalMilliseconds;
      Thread.Sleep(2);
    }
    return null;
  }
}
"@
$tavryneExe = (Resolve-Path $TavryneExe).Path
if ($Workspace) {
    if (-not $TavryneOnly) { throw "-Workspace requires -FluxOnly." }
    if ($Rendered) { throw "-Rendered opens its own test file." }
    $Workspace = (Resolve-Path -LiteralPath $Workspace).Path
    if (-not (Test-Path -LiteralPath $Workspace -PathType Container)) {
        throw "Workspace must be a directory."
    }
}
$tempRoot = Get-Item -LiteralPath ([IO.Path]::GetTempPath())
$runId = [Guid]::NewGuid().ToString("N").Substring(0, 8)
$tmp = (New-Item -ItemType Directory (Join-Path $tempRoot.FullName "tavrynecode-bench-$runId")).FullName
$tavryneProc = "FluxBench-$runId"
$benchExe = Join-Path $tmp "$tavryneProc.exe"
Copy-Item -LiteralPath $tavryneExe -Destination $benchExe
$probe = Join-Path $PSScriptRoot "render_probe.py"
if ($Rendered) {
    $fixture = Join-Path $tmp "render-sample.txt"
    python $probe $fixture
    if ($LASTEXITCODE -ne 0) { throw "Could not create the render fixture. Install Pillow and windows-capture for Python." }
}
$code = $CodeExe
$zed = $ZedExe

$apps = @(
    @{ name = "Tavryne Code"; exe = $tavryneExe; launch = $benchExe; proc = $tavryneProc; dir = $null; prep = {
        param($d)
        $config = Join-Path $d "TavryneCode-GPUI"
        New-Item -ItemType Directory $config | Out-Null
        Set-Content -Encoding utf8 (Join-Path $config "settings.json") '{"update_check":false,"last_build":"benchmark"}'
        $p = New-Object Diagnostics.ProcessStartInfo $benchExe
        $p.UseShellExecute = $false; $p.EnvironmentVariables["APPDATA"] = $d; $p.EnvironmentVariables["USERPROFILE"] = $d
        $p.Arguments = "--new-window"
        if ($Workspace) { $p.Arguments += " `"$Workspace`"" }
        $p } },
    @{ name = "Zed"; exe = $zed; launch = $zed; proc = [IO.Path]::GetFileNameWithoutExtension($zed); dir = (Split-Path $zed); prep = {
        param($d)
        New-Item -ItemType Directory -Force "$d\data\config" | Out-Null
        $zedSettings = @{ telemetry = @{ diagnostics = $false; metrics = $false }; auto_update = $false }
        if ($Rendered) {
            $zedSettings.session = @{ trust_all_worktrees = $true }
        }
        $zedSettings | ConvertTo-Json -Compress | Set-Content -Encoding utf8 "$d\data\config\settings.json"
        $p = New-Object Diagnostics.ProcessStartInfo $zed
        $p.UseShellExecute = $false; $p.EnvironmentVariables["APPDATA"] = $d
        $p.Arguments = "--user-data-dir `"$d\data`""
        $p } },
    @{ name = "VS Code"; exe = $code; launch = $code; proc = [IO.Path]::GetFileNameWithoutExtension($code); dir = (Split-Path $code); prep = {
        param($d)
        New-Item -ItemType Directory -Force "$d\User" | Out-Null
        Set-Content -Encoding utf8 "$d\User\settings.json" '{"telemetry.telemetryLevel":"off","update.mode":"none","workbench.startupEditor":"none","extensions.autoCheckUpdates":false,"extensions.autoUpdate":false,"workbench.enableExperiments":false}'
        $p = New-Object Diagnostics.ProcessStartInfo $code
        $p.UseShellExecute = $false
        $p.EnvironmentVariables["USERPROFILE"] = $d
        $p.Arguments = "--user-data-dir `"$d`" --shared-data-dir `"$d\shared`" --extensions-dir `"$d\ext`" --disable-extensions --skip-welcome --skip-release-notes --disable-workspace-trust --new-window"
        $p } }
)
if ($TavryneOnly) { $apps = @($apps[0]) }

function Sum-PrivateWs($proc) {
    $c = Get-Counter "\Process($proc*)\Working Set - Private"
    $samples = @($c.CounterSamples | Where-Object { $_.InstanceName -match "^$([regex]::Escape($proc))(#\d+)?$" })
    if (-not $samples.Count) { throw "No private working set sample for $proc." }
    ($samples | Measure-Object CookedValue -Sum).Sum / 1MB
}
function Procs($app) {
    @(Get-Process -Name $app.proc -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $app.launch })
}

$cores = [Environment]::ProcessorCount
foreach ($app in $apps) {
    if (-not (Test-Path -LiteralPath $app.exe -PathType Leaf)) {
        throw "$($app.name) not found at $($app.exe)."
    }
    if (Get-Process -Name $app.proc -ErrorAction SilentlyContinue) {
        throw "$($app.name) is running. Close it before benchmarking."
    }
    $app.launch = (Resolve-Path -LiteralPath $app.launch).Path
    $app.samples = @()
}

$startedAt = [DateTimeOffset]::Now.ToString("o")
$launchOrder = @()
for ($i = 0; $i -lt $Runs; $i++) {
    for ($j = 0; $j -lt $apps.Count; $j++) {
        $a = $apps[($i + $j) % $apps.Count]
        $run = $i + 1
        $d = Join-Path $tmp "$($a.name -replace ' ', '')-$run"
        New-Item -ItemType Directory -Force $d | Out-Null
        $psi = & $a.prep $d
        $sw = New-Object Diagnostics.Stopwatch
        $root = $null
        try {
            if ($Rendered) {
                $profileEnv = @{}
                foreach ($key in @("APPDATA", "USERPROFILE")) {
                    $profileEnv[$key] = $psi.EnvironmentVariables[$key]
                }
                $inputJson = @{
                    exe = $a.launch
                    arguments = $psi.Arguments + " `"$fixture`""
                    env = $profileEnv
                } | ConvertTo-Json -Compress
                $sample = $inputJson | python $probe
                if ($LASTEXITCODE -ne 0) { throw "$($a.name) run $run did not complete the render check." }
                $a.samples += $sample | ConvertFrom-Json
                $launchOrder += $a.name
                Write-Host ("{0} run {1}: {2}" -f $a.name, $run, $sample)
                continue
            }
            $ms = [Bench]::FirstWindowMs($psi, $sw, [ref]$root)
            if ($null -eq $ms) {
                throw "$($a.name) run $run did not show a titled window within 20 seconds."
            }
            Start-Sleep -Milliseconds ([math]::Max(0, 9000 - $sw.ElapsedMilliseconds))
            $mem = Sum-PrivateWs $a.proc
            $ps = Procs $a
            if (-not $ps.Count) { throw "$($a.name) exited before its memory sample." }
            $totalWs = ($ps | Measure-Object WorkingSet64 -Sum).Sum / 1MB
            $commit = ($ps | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
            $cpu0 = ($ps | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum
            $cpuWatch = [Diagnostics.Stopwatch]::StartNew()
            Start-Sleep -Seconds 30
            $ps2 = Procs $a
            if (-not $ps2.Count) { throw "$($a.name) exited before its CPU sample." }
            $cpu1 = ($ps2 | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum
            $a.samples += [ordered]@{
                window_ms = [math]::Round($ms, 2)
                memory_mb = [math]::Round($mem, 1)
                total_ws_mb = [math]::Round($totalWs, 1)
                commit_mb = [math]::Round($commit, 1)
                cpu_pct = [math]::Round(($cpu1 - $cpu0) / $cpuWatch.Elapsed.TotalMilliseconds * 100, 2)
                processes = $ps2.Count
            }
            $launchOrder += $a.name
            Write-Host ("{0} run {1}: {2}" -f $a.name, $run, ($a.samples[-1] | ConvertTo-Json -Compress))
        } finally {
            Procs $a | Stop-Process -Force -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 3
        }
    }
}

$results = @()
foreach ($a in $apps) {
    $size = if ($a.dir) { (Get-ChildItem $a.dir -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum } else { (Get-Item $a.exe).Length }
    $ver = (Get-Item $a.exe).VersionInfo
    $results += [ordered]@{
        name = $a.name
        version = if ($a.name -eq "Tavryne Code") { ([string]$ver.FileVersion).Trim() } else { ([string]$ver.ProductVersion).Trim() }
        build_commit = if ($a.name -eq "Tavryne Code" -and $BuildCommit) { $BuildCommit }
        sha256 = (Get-FileHash -LiteralPath $a.exe -Algorithm SHA256).Hash.ToLower()
        disk_mb = [math]::Round($size / 1MB, 1)
        runs = $a.samples
    }
}
$cpuName = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
$ram = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
$os = (Get-CimInstance Win32_OperatingSystem)
$doc = [ordered]@{
    date = (Get-Date -Format "yyyy-MM-dd")
    started_at = $startedAt
    launch_order = $launchOrder
    machine = [ordered]@{ cpu = $cpuName; cores = $cores; ram_gb = $ram; os = "$($os.Caption) $($os.BuildNumber)" }
    workspace = if ($Workspace) { Split-Path -Leaf $Workspace } else { "no folder" }
    method = "Fresh profiles, update checks and telemetry off, no user extensions. Cache managed by Windows; app order rotates each round. window_ms: Windows monotonic timer from process launch to the first visible titled window owned by that process, polled every 2 ms. memory_mb / total_ws_mb / commit_mb: private working set, total working set and private bytes, sampled at about 9 s. cpu_pct: CPU from about 9 s to 39 s, as % of one logical core. Memory and CPU cover processes with the app's executable name and exclude helpers with other names. Disk sizes are in MiB (Tavryne Code: one program file)."
    apps = $results
}
if ($Rendered) {
    $doc.workspace = "plain-text fixture, no folder"
    $doc.method = "Fresh profiles with no user extensions. The generated plain-text fixture is pretrusted in test profiles. Launch order rotates by round. Windows Graphics Capture reads only the editor window. A monotonic timer measures process launch to the first capture showing two patterns from the file, with consecutive matches spanning at least 100 ms. Windows manages the cache."
    $doc.fixture_sha256 = (Get-FileHash -LiteralPath $fixture -Algorithm SHA256).Hash.ToLowerInvariant()
    $doc.probe_sha256 = (Get-FileHash -LiteralPath $probe -Algorithm SHA256).Hash.ToLowerInvariant()
}
$doc | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $Out
Write-Host "Wrote $Out"
$resolvedTemp = Get-Item -LiteralPath $tmp
$tempParent = $tempRoot.FullName.TrimEnd([char[]]'\/')
if ($resolvedTemp.Parent.FullName.TrimEnd([char[]]'\/') -eq $tempParent -and
    $resolvedTemp.Name -eq "tavrynecode-bench-$runId" -and
    -not ($resolvedTemp.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    Remove-Item -LiteralPath $resolvedTemp.FullName -Recurse -Force
}
