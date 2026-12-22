<#
.SYNOPSIS
    Compares Duck Image with Microsoft Photos on startup, memory, image decode
    (time to first frame), and folder navigation latency.

.DESCRIPTION
    Generates deterministic test images, launches each viewer, and measures:
      * time until a visible window appears
      * time until the test image is actually painted (center-colour probe)
      * working set, private bytes, peak working set, and CPU time after loading
      * per-step navigation latency through a folder of images
      * optional AVIF/HEIC support probe using the bundled FFmpeg (if present)

    Results are written to results\latest.md and results\latest.csv.

.PARAMETER DuckExe
    Path to duck-image.exe. Defaults to "Duck Image\duck-image.exe" (release
    package) and falls back to .build\target\release or .build\target\debug.

.PARAMETER Runs
    Repetitions for the main 24 MP startup/memory comparison (default 5).

.PARAMETER MatrixRuns
    Repetitions for the 12 MP and 48 MP decode comparison (default 3).

.PARAMETER NavSteps
    Number of images navigated in the folder-navigation test, 1..8 (default 7).

.PARAMETER NavRuns
    Repetitions of the folder-navigation test (default 2).

.PARAMETER CloseExisting
    Close any running Duck Image and Microsoft Photos processes before each
    run for colder measurements (default true; use -CloseExisting:$false to
    leave them alone).

.PARAMETER SkipFormatCheck
    Skip the optional AVIF/HEIC support probe.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File tests\benchmarks\performance\Compare-Photos.ps1
#>
[CmdletBinding()]
param(
    [string]$DuckExe = "",
    [int]$Runs = 5,
    [int]$MatrixRuns = 3,
    [int]$NavSteps = 7,
    [int]$NavRuns = 2,
    [bool]$CloseExisting = $true,
    [switch]$SkipFormatCheck,
    [switch]$KeepWork
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

Add-Type -AssemblyName System.Drawing
$nativeSource = @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;

public static class DuckBenchNative
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

    public static int[] GetWindowSize(IntPtr hWnd)
    {
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) return new int[] { 0, 0 };
        return new int[] { rect.Right - rect.Left, rect.Bottom - rect.Top };
    }

    public static bool Focus(IntPtr hWnd)
    {
        if (hWnd == IntPtr.Zero) return false;
        ShowWindowAsync(hWnd, 9);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0003);
        SetWindowPos(hWnd, new IntPtr(-2), 0, 0, 0, 0, 0x0003);
        BringWindowToTop(hWnd);
        SetForegroundWindow(hWnd);
        if (GetForegroundWindow() == hWnd) return true;
        Thread.Sleep(40);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        BringWindowToTop(hWnd);
        SetForegroundWindow(hWnd);
        Thread.Sleep(40);
        return GetForegroundWindow() == hWnd;
    }

    public static void PressKey(byte vk)
    {
        keybd_event(vk, 0, 0, UIntPtr.Zero);
        Thread.Sleep(15);
        keybd_event(vk, 0, 2, UIntPtr.Zero);
    }

    private static bool PixelMatches(Color c, int r, int g, int b, int tol)
    {
        return Math.Abs(c.R - r) <= tol && Math.Abs(c.G - g) <= tol && Math.Abs(c.B - b) <= tol;
    }

    private static bool CenterMatchesPrintWindow(IntPtr hWnd, int r, int g, int b, int tol)
    {
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) return false;
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w < 40 || h < 40) return false;
        try
        {
            using (Bitmap bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb))
            using (Graphics gr = Graphics.FromImage(bmp))
            {
                IntPtr hdc = gr.GetHdc();
                bool ok = PrintWindow(hWnd, hdc, 2);
                gr.ReleaseHdc(hdc);
                if (!ok) return false;
                return PixelMatches(bmp.GetPixel(w / 2, h / 2), r, g, b, tol);
            }
        }
        catch
        {
            return false;
        }
    }

    public static bool CenterMatches(IntPtr hWnd, int r, int g, int b, int tol)
    {
        if (GetForegroundWindow() != hWnd)
        {
            return CenterMatchesPrintWindow(hWnd, r, g, b, tol);
        }
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) return false;
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w < 40 || h < 40) return false;
        int cx = (rect.Left + rect.Right) / 2;
        int cy = (rect.Top + rect.Bottom) / 2;
        try
        {
            using (Bitmap bmp = new Bitmap(49, 49, PixelFormat.Format32bppArgb))
            using (Graphics gr = Graphics.FromImage(bmp))
            {
                gr.CopyFromScreen(cx - 24, cy - 24, 0, 0, new Size(49, 49), CopyPixelOperation.SourceCopy);
                int hits = 0;
                int[,] pts = { { 24, 24 }, { 24, 12 }, { 24, 36 }, { 12, 24 }, { 36, 24 } };
                for (int i = 0; i < 5; i++)
                {
                    if (PixelMatches(bmp.GetPixel(pts[i, 0], pts[i, 1]), r, g, b, tol)) hits++;
                }
                if (hits >= 5) return true;
            }
        }
        catch
        {
            // Fall through to PrintWindow below.
        }
        return CenterMatchesPrintWindow(hWnd, r, g, b, tol);
    }

    public static bool SaveWindowCapture(IntPtr hWnd, string path)
    {
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) return false;
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w < 40 || h < 40) return false;
        try
        {
            using (Bitmap bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb))
            using (Graphics gr = Graphics.FromImage(bmp))
            {
                IntPtr hdc = gr.GetHdc();
                bool ok = PrintWindow(hWnd, hdc, 2);
                gr.ReleaseHdc(hdc);
                if (!ok) return false;
                bmp.Save(path, ImageFormat.Png);
                return true;
            }
        }
        catch
        {
            return false;
        }
    }
}
"@
Add-Type -TypeDefinition $nativeSource -ReferencedAssemblies @([System.Drawing.Bitmap].Assembly.Location)

$script:Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
if (-not $DuckExe) {
    $candidates = @(
        (Join-Path $script:Root 'Duck Image\duck-image.exe'),
        (Join-Path $script:Root '.build\target\release\duck-image.exe'),
        (Join-Path $script:Root '.build\target\debug\duck-image.exe')
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { $DuckExe = $candidate; break }
    }
}
if (-not $DuckExe -or -not (Test-Path -LiteralPath $DuckExe)) {
    throw "Duck Image executable not found. Pass -DuckExe <path> or run tools\package.ps1 first."
}
$DuckExe = (Resolve-Path -LiteralPath $DuckExe).Path
$script:DuckSourceExe = $DuckExe
$script:Ffmpeg = Join-Path $script:Root 'binaries\ffmpeg.exe'
$script:WorkDir = Join-Path $PSScriptRoot '.work'
$script:ResultsDir = Join-Path $PSScriptRoot 'results'
New-Item -ItemType Directory -Force -Path $script:WorkDir, $script:ResultsDir | Out-Null

# Duck Image stores data\settings.json next to its executable. Run a staged copy
# from the scratch folder so benchmarking never touches a user's packaged settings.
$script:StageDir = Join-Path $script:WorkDir 'duck-image-bench'
$script:StageBinaries = Join-Path $script:StageDir 'binaries'
New-Item -ItemType Directory -Force -Path $script:StageBinaries | Out-Null
$stageExe = Join-Path $script:StageDir 'duck-image.exe'
$sourceHash = (Get-FileHash -LiteralPath $script:DuckSourceExe -Algorithm SHA256).Hash
$stageMatches = (Test-Path -LiteralPath $stageExe) -and
    ((Get-FileHash -LiteralPath $stageExe -Algorithm SHA256).Hash -eq $sourceHash)
if (-not $stageMatches) {
    Copy-Item -LiteralPath $script:DuckSourceExe -Destination $stageExe -Force
}
foreach ($tool in @('ffmpeg.exe', 'ffprobe.exe')) {
    $sourceTool = Join-Path $script:Root "binaries\$tool"
    $stageTool = Join-Path $script:StageBinaries $tool
    if (-not (Test-Path -LiteralPath $sourceTool)) { continue }
    if (-not (Test-Path -LiteralPath $stageTool)) {
        try {
            New-Item -ItemType HardLink -Path $stageTool -Target $sourceTool -ErrorAction Stop | Out-Null
        } catch {
            Copy-Item -LiteralPath $sourceTool -Destination $stageTool -Force
        }
    }
}
$script:DuckExe = $stageExe

$Green = @(40, 230, 90)
$NavColors = @(
    @(240, 40, 40),
    @(40, 220, 60),
    @(40, 90, 240),
    @(240, 220, 40),
    @(240, 40, 200),
    @(40, 220, 230),
    @(250, 140, 30),
    @(150, 70, 240)
)
$NavSteps = [Math]::Max(1, [Math]::Min($NavSteps, $NavColors.Count - 1))
$Runs = [Math]::Max(1, $Runs)
$MatrixRuns = [Math]::Max(1, $MatrixRuns)
$NavRuns = [Math]::Max(1, $NavRuns)

function Write-Utf8NoBom([string]$Path, [string]$Text) {
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

function New-TestImage {
    param(
        [string]$Path,
        [int]$Width,
        [int]$Height,
        [int[]]$Rgb,
        [string]$Format = 'jpeg'
    )
    if (Test-Path -LiteralPath $Path) { return }
    $bitmap = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $rect = New-Object System.Drawing.Rectangle(0, 0, $Width, $Height)
        $start = [System.Drawing.Color]::FromArgb(255, 10, 20, 80)
        $finish = [System.Drawing.Color]::FromArgb(255, 80, 20, 60)
        $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, $start, $finish, [System.Drawing.Drawing2D.LinearGradientMode]::Horizontal)
        try { $graphics.FillRectangle($brush, $rect) } finally { $brush.Dispose() }
        $solidWidth = [int]($Width * 0.4)
        $solidHeight = [int]($Height * 0.4)
        $solidX = [int](($Width - $solidWidth) / 2)
        $solidY = [int](($Height - $solidHeight) / 2)
        $solidBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, $Rgb[0], $Rgb[1], $Rgb[2]))
        try {
            $graphics.FillRectangle($solidBrush, $solidX, $solidY, $solidWidth, $solidHeight)
        } finally {
            $solidBrush.Dispose()
        }
    } finally {
        $graphics.Dispose()
    }
    try {
        if ($Format -eq 'png') {
            $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
        } else {
            $codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() |
                Where-Object { $_.MimeType -eq 'image/jpeg' } | Select-Object -First 1
            $parameters = New-Object System.Drawing.Imaging.EncoderParameters(1)
            $parameters.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter(
                [System.Drawing.Imaging.Encoder]::Quality, [int64]90)
            try {
                $bitmap.Save($Path, $codec, $parameters)
            } finally {
                $parameters.Dispose()
            }
        }
    } finally {
        $bitmap.Dispose()
    }
}

function Initialize-TestAssets {
    $assets = @{}
    $assets['12'] = Join-Path $script:WorkDir 'big-12mp.jpg'
    $assets['24'] = Join-Path $script:WorkDir 'big-24mp.jpg'
    $assets['48'] = Join-Path $script:WorkDir 'big-48mp.jpg'
    Write-Host "Preparing test images in $($script:WorkDir) ..."
    New-TestImage -Path $assets['12'] -Width 4000 -Height 3000 -Rgb $Green -Format jpeg
    New-TestImage -Path $assets['24'] -Width 6000 -Height 4000 -Rgb $Green -Format jpeg
    New-TestImage -Path $assets['48'] -Width 8000 -Height 6000 -Rgb $Green -Format jpeg
    $navDir = Join-Path $script:WorkDir 'nav'
    New-Item -ItemType Directory -Force -Path $navDir | Out-Null
    $assets['navDir'] = $navDir
    for ($i = 0; $i -lt $NavColors.Count; $i++) {
        $name = 'nav-{0:00}.jpg' -f ($i + 1)
        New-TestImage -Path (Join-Path $navDir $name) -Width 1600 -Height 1200 -Rgb $NavColors[$i] -Format jpeg
    }
    return $assets
}

function Stop-TestApps {
    if (-not $CloseExisting) { return }
    Get-Process -Name 'duck-image' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Process -Name 'Photos' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 180
}

function Get-ProcessIds([string]$Name) {
    $ids = @()
    foreach ($process in @(Get-Process -Name $Name -ErrorAction SilentlyContinue)) {
        $ids += $process.Id
    }
    return $ids
}

function Wait-ForDuckWindow {
    param($Process, $Stopwatch, [int]$TimeoutMs)
    $deadline = $Stopwatch.ElapsedMilliseconds + $TimeoutMs
    while ($Stopwatch.ElapsedMilliseconds -lt $deadline) {
        $Process.Refresh()
        if ($Process.HasExited) { return $null }
        $handle = $Process.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero) {
            $title = $Process.MainWindowTitle
            if (-not [string]::IsNullOrWhiteSpace($title)) {
                $size = [DuckBenchNative]::GetWindowSize($handle)
                if ($size[0] -ge 300 -and $size[1] -ge 200) {
                    return @{ Handle = $handle; Title = $title; WindowMs = [double]$Stopwatch.Elapsed.TotalMilliseconds; ViewerId = $Process.Id }
                }
            }
        }
        Start-Sleep -Milliseconds 8
    }
    return $null
}

function Wait-ForPhotosWindow {
    param([int[]]$BaselineIds, $Stopwatch, [int]$TimeoutMs, [string]$ExpectedName)
    $deadline = $Stopwatch.ElapsedMilliseconds + $TimeoutMs
    while ($Stopwatch.ElapsedMilliseconds -lt $deadline) {
        $newProcesses = @(Get-Process -Name 'Photos' -ErrorAction SilentlyContinue |
            Where-Object {
                ($BaselineIds -notcontains $_.Id) -and
                ($_.MainWindowHandle -ne [IntPtr]::Zero) -and
                (-not [string]::IsNullOrWhiteSpace($_.MainWindowTitle))
            })
        if ($newProcesses.Count -gt 0) {
            $viewer = $newProcesses | Where-Object { $_.MainWindowTitle -like "*$ExpectedName*" } | Select-Object -First 1
            if (-not $viewer) {
                $viewer = $newProcesses | Sort-Object -Property WorkingSet64 -Descending | Select-Object -First 1
            }
            $viewer.Refresh()
            $handle = $viewer.MainWindowHandle
            $size = [DuckBenchNative]::GetWindowSize($handle)
            if ($size[0] -ge 300 -and $size[1] -ge 200) {
                return @{ Handle = $handle; Title = $viewer.MainWindowTitle; WindowMs = [double]$Stopwatch.Elapsed.TotalMilliseconds; ViewerId = $viewer.Id }
            }
        }
        Start-Sleep -Milliseconds 8
    }
    return $null
}

function Wait-ForColor {
    param([IntPtr]$Handle, [int[]]$Rgb, $Stopwatch, [int]$TimeoutMs, [int]$Tolerance = 45)
    $deadline = $Stopwatch.ElapsedMilliseconds + $TimeoutMs
    while ($Stopwatch.ElapsedMilliseconds -lt $deadline) {
        if ([DuckBenchNative]::CenterMatches($Handle, $Rgb[0], $Rgb[1], $Rgb[2], $Tolerance)) {
            return [double]$Stopwatch.Elapsed.TotalMilliseconds
        }
        Start-Sleep -Milliseconds 8
    }
    return $null
}

function Get-MemorySnapshot {
    param([int[]]$ViewerId, [int[]]$AllIds)
    $viewerProcess = Get-Process -Id $ViewerId[0] -ErrorAction SilentlyContinue
    $processes = @()
    foreach ($id in ($AllIds | Sort-Object -Unique)) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p) { $processes += $p }
    }
    $viewerWs = if ($viewerProcess) { [double]$viewerProcess.WorkingSet64 } else { 0.0 }
    $viewerPrivate = if ($viewerProcess) { [double]$viewerProcess.PrivateMemorySize64 } else { 0.0 }
    $totalWs = 0.0
    $totalPrivate = 0.0
    $peakWs = 0.0
    $cpuMs = 0.0
    foreach ($p in $processes) {
        $p.Refresh()
        $totalWs += [double]$p.WorkingSet64
        $totalPrivate += [double]$p.PrivateMemorySize64
        $peakWs += [double]$p.PeakWorkingSet64
        $cpuMs += [double]$p.TotalProcessorTime.TotalMilliseconds
    }
    return @{
        ViewerWsMB = [Math]::Round($viewerWs / 1MB, 1)
        TotalWsMB = [Math]::Round($totalWs / 1MB, 1)
        ViewerPrivateMB = [Math]::Round($viewerPrivate / 1MB, 1)
        TotalPrivateMB = [Math]::Round($totalPrivate / 1MB, 1)
        PeakWsMB = [Math]::Round($peakWs / 1MB, 1)
        CpuMs = [Math]::Round($cpuMs, 1)
    }
}

function Close-LaunchedProcess {
    param([string]$App, [int[]]$BaselineIds, [int[]]$LaunchedIds)
    if ($App -eq 'Duck Image') {
        foreach ($id in ($LaunchedIds | Sort-Object -Unique)) {
            Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
        }
    } else {
        foreach ($id in (Get-ProcessIds 'Photos')) {
            if ($BaselineIds -notcontains $id) {
                Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
            }
        }
    }
    Start-Sleep -Milliseconds 120
}

function Measure-AppRun {
    param(
        [ValidateSet('Duck Image', 'Microsoft Photos')]
        [string]$App,
        [string]$File,
        [int[]]$Rgb,
        [int]$TimeoutMs = 25000
    )
    Stop-TestApps
    $baselinePhotos = @()
    if ($App -eq 'Microsoft Photos') { $baselinePhotos = @(Get-ProcessIds 'Photos') }
    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $window = $null
    $launchedIds = @()
    try {
        if ($App -eq 'Duck Image') {
            $process = Start-Process -FilePath $script:DuckExe -ArgumentList ('"' + $File + '"') -PassThru
            $launchedIds = @($process.Id)
            $window = Wait-ForDuckWindow -Process $process -Stopwatch $stopwatch -TimeoutMs $TimeoutMs
        } else {
            $uri = 'ms-photos:viewer?fileName=' + [Uri]::EscapeDataString($File)
            Start-Process -FilePath $uri | Out-Null
            $window = Wait-ForPhotosWindow -BaselineIds $baselinePhotos -Stopwatch $stopwatch -TimeoutMs $TimeoutMs -ExpectedName ([IO.Path]::GetFileName($File))
        }
        if (-not $window) {
            return [pscustomobject]@{
                App = $App; Success = $false; Error = 'window not found'; WindowMs = $null; FirstFrameMs = $null
                ViewerWsMB = $null; TotalWsMB = $null; ViewerPrivateMB = $null; TotalPrivateMB = $null
                PeakWsMB = $null; CpuMs = $null; Title = ''
            }
        }
        [void][DuckBenchNative]::Focus($window.Handle)
        $remaining = [Math]::Max(500, $TimeoutMs - [int]$stopwatch.ElapsedMilliseconds)
        $firstFrameMs = Wait-ForColor -Handle $window.Handle -Rgb $Rgb -Stopwatch $stopwatch -TimeoutMs $remaining -Tolerance 45
        if ($App -eq 'Microsoft Photos') {
            $launchedIds = @(Get-Process -Name 'Photos' -ErrorAction SilentlyContinue |
                Where-Object { $baselinePhotos -notcontains $_.Id } | ForEach-Object { $_.Id })
        }
        if (-not $firstFrameMs) {
            return [pscustomobject]@{
                App = $App; Success = $false; Error = 'image not rendered'; WindowMs = [Math]::Round($window.WindowMs, 1); FirstFrameMs = $null
                ViewerWsMB = $null; TotalWsMB = $null; ViewerPrivateMB = $null; TotalPrivateMB = $null
                PeakWsMB = $null; CpuMs = $null; Title = $window.Title
            }
        }
        Start-Sleep -Milliseconds 250
        $memory = Get-MemorySnapshot -ViewerId @([int]$window.ViewerId) -AllIds $launchedIds
        return [pscustomobject]@{
            App = $App
            Success = $true
            Error = ''
            WindowMs = [Math]::Round($window.WindowMs, 1)
            FirstFrameMs = [Math]::Round($firstFrameMs, 1)
            ViewerWsMB = $memory.ViewerWsMB
            TotalWsMB = $memory.TotalWsMB
            ViewerPrivateMB = $memory.ViewerPrivateMB
            TotalPrivateMB = $memory.TotalPrivateMB
            PeakWsMB = $memory.PeakWsMB
            CpuMs = $memory.CpuMs
            Title = $window.Title
        }
    } finally {
        Close-LaunchedProcess -App $App -BaselineIds $baselinePhotos -LaunchedIds $launchedIds
    }
}

function Measure-NavigationRun {
    param(
        [ValidateSet('Duck Image', 'Microsoft Photos')]
        [string]$App,
        [string]$FirstFile,
        [int]$Steps
    )
    Stop-TestApps
    $baselinePhotos = @()
    if ($App -eq 'Microsoft Photos') { $baselinePhotos = @(Get-ProcessIds 'Photos') }
    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $launchedIds = @()
    $result = [pscustomobject]@{ App = $App; Success = $false; Steps = @(); StepMs = @(); Error = ''; TotalMs = $null }
    try {
        $window = $null
        if ($App -eq 'Duck Image') {
            $process = Start-Process -FilePath $script:DuckExe -ArgumentList ('"' + $FirstFile + '"') -PassThru
            $launchedIds = @($process.Id)
            $window = Wait-ForDuckWindow -Process $process -Stopwatch $stopwatch -TimeoutMs 25000
        } else {
            $uri = 'ms-photos:viewer?fileName=' + [Uri]::EscapeDataString($FirstFile)
            Start-Process -FilePath $uri | Out-Null
            $window = Wait-ForPhotosWindow -BaselineIds $baselinePhotos -Stopwatch $stopwatch -TimeoutMs 25000 -ExpectedName ([IO.Path]::GetFileName($FirstFile))
        }
        if (-not $window) { $result.Error = 'window not found'; return $result }
        [void][DuckBenchNative]::Focus($window.Handle)
        $first = Wait-ForColor -Handle $window.Handle -Rgb $NavColors[0] -Stopwatch $stopwatch -TimeoutMs 20000 -Tolerance 45
        if (-not $first) { $result.Error = 'first image not rendered'; return $result }
        Start-Sleep -Milliseconds 250
        $stepTimes = @()
        $totalSw = [System.Diagnostics.Stopwatch]::StartNew()
        for ($i = 1; $i -le $Steps; $i++) {
            Start-Sleep -Milliseconds 100
            $stepSw = [System.Diagnostics.Stopwatch]::StartNew()
            [DuckBenchNative]::PressKey(0x27)
            $stepMs = Wait-ForColor -Handle $window.Handle -Rgb $NavColors[$i] -Stopwatch $stepSw -TimeoutMs 8000 -Tolerance 45
            if (-not $stepMs) {
                $result.Error = "step $i not rendered"
                break
            }
            $stepTimes += [Math]::Round($stepMs, 1)
        }
        $result.StepMs = $stepTimes
        $result.TotalMs = [Math]::Round($totalSw.Elapsed.TotalMilliseconds, 1)
        $result.Success = ($stepTimes.Count -eq $Steps)
        return $result
    } finally {
        Close-LaunchedProcess -App $App -BaselineIds $baselinePhotos -LaunchedIds $launchedIds
    }
}

function Measure-FormatProbe {
    param([ValidateSet('Duck Image', 'Microsoft Photos')][string]$App, [string]$File, [int[]]$Rgb)
    $run = Measure-AppRun -App $App -File $File -Rgb $Rgb -TimeoutMs 8000
    return $run.Success
}

function Get-Median {
    param([double[]]$Values)
    $clean = @($Values | Where-Object { $null -ne $_ } | Sort-Object)
    if ($clean.Count -eq 0) { return $null }
    $middle = [int][Math]::Floor($clean.Count / 2)
    if ($clean.Count % 2 -eq 1) { return [double]$clean[$middle] }
    return ([double]$clean[$middle - 1] + [double]$clean[$middle]) / 2.0
}

function Format-Summary {
    param([double[]]$Values, [int]$Decimals = 1)
    $clean = @($Values | Where-Object { $null -ne $_ })
    if ($clean.Count -eq 0) { return 'n/a' }
    $median = Get-Median -Values $clean
    $min = ($clean | Measure-Object -Minimum).Minimum
    $max = ($clean | Measure-Object -Maximum).Maximum
    $fmt = 'F' + $Decimals
    if ($clean.Count -eq 1) { return $median.ToString($fmt) }
    return ('{0} ({1}-{2})' -f $median.ToString($fmt), ([double]$min).ToString($fmt), ([double]$max).ToString($fmt))
}

function Get-MachineInfo {
    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $package = Get-AppxPackage -Name 'Microsoft.Windows.Photos' -ErrorAction SilentlyContinue |
        Sort-Object -Property Version -Descending | Select-Object -First 1
    $duck = Get-Item -LiteralPath $script:DuckSourceExe
    $hash = (Get-FileHash -LiteralPath $script:DuckSourceExe -Algorithm SHA256).Hash
    $displayPath = $script:DuckSourceExe
    $rootPrefix = $script:Root.TrimEnd('\') + '\'
    if ($displayPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        $displayPath = $displayPath.Substring($rootPrefix.Length)
    }
    return @{
        Caption = $os.Caption
        Version = $os.Version
        Cpu = if ($cpu) { $cpu.Name.Trim() } else { 'unknown' }
        RamGB = [Math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
        PhotosVersion = if ($package) { $package.Version.ToString() } else { 'not installed' }
        PhotosPackage = if ($package) { $package.PackageFullName } else { 'n/a' }
        DuckPath = $displayPath
        DuckSizeMB = [Math]::Round($duck.Length / 1MB, 2)
        DuckHash = $hash
    }
}

# ---------------------------------------------------------------------------
# Run benchmarks
# ---------------------------------------------------------------------------
$assets = Initialize-TestAssets
$machine = Get-MachineInfo
$rawRows = New-Object System.Collections.Generic.List[object]
$allResults = @()

Write-Host 'Measuring 12 MP / 24 MP / 48 MP image open (window + first frame + memory) ...'
$matrix = @(
    @{ Label = '12 MP'; Key = '12'; Runs = $MatrixRuns },
    @{ Label = '24 MP'; Key = '24'; Runs = $Runs },
    @{ Label = '48 MP'; Key = '48'; Runs = $MatrixRuns }
)
$matrixResults = @{}
foreach ($entry in $matrix) {
    $path = $assets[$entry.Key]
    $entryRows = @()
    foreach ($app in @('Duck Image', 'Microsoft Photos')) {
        for ($runIndex = 1; $runIndex -le $entry.Runs; $runIndex++) {
            $measurement = Measure-AppRun -App $app -File $path -Rgb $Green
            $allResults += $measurement
            $entryRows += $measurement
            $rawRows.Add([pscustomobject]@{
                Scenario = $entry.Label + ' JPEG'
                App = $app
                Run = $runIndex
                Success = $measurement.Success
                WindowMs = $measurement.WindowMs
                FirstFrameMs = $measurement.FirstFrameMs
                ViewerWsMB = $measurement.ViewerWsMB
                TotalWsMB = $measurement.TotalWsMB
                ViewerPrivateMB = $measurement.ViewerPrivateMB
                TotalPrivateMB = $measurement.TotalPrivateMB
                PeakWsMB = $measurement.PeakWsMB
                CpuMs = $measurement.CpuMs
                Error = $measurement.Error
            })
        }
    }
    $matrixResults[$entry.Key] = $entryRows
    Write-Host ("  {0} done." -f $entry.Label)
}

Write-Host 'Measuring folder navigation latency ...'
$navFirst = Join-Path $assets['navDir'] 'nav-01.jpg'
$navResults = @()
foreach ($app in @('Duck Image', 'Microsoft Photos')) {
    for ($runIndex = 1; $runIndex -le $NavRuns; $runIndex++) {
        $nav = Measure-NavigationRun -App $app -FirstFile $navFirst -Steps $NavSteps
        $navResults += [pscustomobject]@{ App = $app; Run = $runIndex; Result = $nav }
        foreach ($stepMs in @($nav.StepMs)) {
            $rawRows.Add([pscustomobject]@{
                Scenario = 'Folder navigation'
                App = $app
                Run = $runIndex
                Success = $nav.Success
                WindowMs = $null
                FirstFrameMs = $stepMs
                ViewerWsMB = $null
                TotalWsMB = $null
                ViewerPrivateMB = $null
                TotalPrivateMB = $null
                PeakWsMB = $null
                CpuMs = $null
                Error = $nav.Error
            })
        }
    }
    Write-Host ("  {0} navigation done." -f $app)
}

$formatProbes = @()
if (-not $SkipFormatCheck -and (Test-Path -LiteralPath $script:Ffmpeg)) {
    Write-Host 'Checking AVIF and HEIC rendering support ...'
    $probePng = Join-Path $script:WorkDir 'probe.png'
    New-TestImage -Path $probePng -Width 800 -Height 600 -Rgb $Green -Format png
    $probeFiles = @()
    $avifPath = Join-Path $script:WorkDir 'probe.avif'
    if (-not (Test-Path -LiteralPath $avifPath)) {
        & $script:Ffmpeg -hide_banner -loglevel error -y -i $probePng -frames:v 1 -c:v libaom-av1 -still-picture 1 $avifPath 2>$null | Out-Null
    }
    if ((Test-Path -LiteralPath $avifPath) -and ((Get-Item -LiteralPath $avifPath).Length -gt 0)) {
        $probeFiles += @{ Label = 'AVIF'; Path = $avifPath }
    }
    $heicPath = Join-Path $script:WorkDir 'probe.heic'
    if (-not (Test-Path -LiteralPath $heicPath)) {
        & $script:Ffmpeg -hide_banner -loglevel error -y -i $probePng -frames:v 1 -vf format=yuv420p -c:v libx265 -tag:v hvc1 -brand heic -f mp4 $heicPath 2>$null | Out-Null
    }
    if ((Test-Path -LiteralPath $heicPath) -and ((Get-Item -LiteralPath $heicPath).Length -gt 0)) {
        $probeFiles += @{ Label = 'HEIC'; Path = $heicPath }
    }
    foreach ($probe in $probeFiles) {
        foreach ($app in @('Duck Image', 'Microsoft Photos')) {
            $ok = Measure-FormatProbe -App $app -File $probe.Path -Rgb $Green
            $formatProbes += [pscustomobject]@{ Format = $probe.Label; App = $app; Rendered = $ok }
        }
    }
}

# ---------------------------------------------------------------------------
# Build report
# ---------------------------------------------------------------------------
$now = Get-Date
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add('# Duck Image vs Microsoft Photos - performance benchmark')
$lines.Add('')
$lines.Add(('Generated: {0}' -f $now.ToString('yyyy-MM-dd HH:mm:ss')))
$lines.Add('')
$lines.Add('## Environment')
$lines.Add('')
$lines.Add('| Item | Value |')
$lines.Add('| --- | --- |')
$lines.Add(('| OS | {0} ({1}) |' -f $machine.Caption, $machine.Version))
$lines.Add(('| CPU | {0} |' -f $machine.Cpu))
$lines.Add(('| RAM | {0} GB |' -f $machine.RamGB))
$lines.Add(('| Duck Image | `{0}` ({1} MB, SHA256 `{2}`) |' -f $machine.DuckPath, $machine.DuckSizeMB, $machine.DuckHash))
$lines.Add(('| Microsoft Photos | {0} (`{1}`) |' -f $machine.PhotosVersion, $machine.PhotosPackage))
$lines.Add(('| Test assets | 4000x3000 (12 MP), 6000x4000 (24 MP), 8000x6000 (48 MP) JPEGs; {0} navigation images (1600x1200) |' -f $NavColors.Count))
$lines.Add('')
$lines.Add('## Time to first painted frame (JPEG)')
$lines.Add('')
$lines.Add('Median (min-max) in milliseconds from launch until the test image colour is painted in the centre of the window.')
$lines.Add('')
$lines.Add('| Image | App | Runs | Window appears (ms) | First frame painted (ms) |')
$lines.Add('| --- | --- | ---: | ---: | ---: |')
foreach ($entry in $matrix) {
    $rows = @($matrixResults[$entry.Key] | Where-Object { $_.Success })
    foreach ($app in @('Duck Image', 'Microsoft Photos')) {
        $appRows = @($rows | Where-Object { $_.App -eq $app })
        $windowSummary = Format-Summary -Values @($appRows | ForEach-Object { [double]$_.WindowMs })
        $frameSummary = Format-Summary -Values @($appRows | ForEach-Object { [double]$_.FirstFrameMs })
        $lines.Add(('| {0} | {1} | {2} | {3} | {4} |' -f $entry.Label, $app, $appRows.Count, $windowSummary, $frameSummary))
    }
}
$lines.Add('')
$lines.Add('## Startup and memory after loading a 24 MP JPEG')
$lines.Add('')
$rows24 = @($matrixResults['24'] | Where-Object { $_.Success })
$lines.Add('| Metric | Duck Image | Microsoft Photos |')
$lines.Add('| --- | ---: | ---: |')
$duck24 = @($rows24 | Where-Object { $_.App -eq 'Duck Image' })
$photo24 = @($rows24 | Where-Object { $_.App -eq 'Microsoft Photos' })
$metricRows = @(
    @{ Label = 'Window appears (ms)'; Duck = @($duck24 | ForEach-Object { [double]$_.WindowMs }); Photos = @($photo24 | ForEach-Object { [double]$_.WindowMs }) },
    @{ Label = 'First frame painted (ms)'; Duck = @($duck24 | ForEach-Object { [double]$_.FirstFrameMs }); Photos = @($photo24 | ForEach-Object { [double]$_.FirstFrameMs }) },
    @{ Label = 'Working set - viewer process (MB)'; Duck = @($duck24 | ForEach-Object { [double]$_.ViewerWsMB }); Photos = @($photo24 | ForEach-Object { [double]$_.ViewerWsMB }) },
    @{ Label = 'Working set - all app processes (MB)'; Duck = @($duck24 | ForEach-Object { [double]$_.TotalWsMB }); Photos = @($photo24 | ForEach-Object { [double]$_.TotalWsMB }) },
    @{ Label = 'Private bytes - viewer process (MB)'; Duck = @($duck24 | ForEach-Object { [double]$_.ViewerPrivateMB }); Photos = @($photo24 | ForEach-Object { [double]$_.ViewerPrivateMB }) },
    @{ Label = 'Private bytes - all app processes (MB)'; Duck = @($duck24 | ForEach-Object { [double]$_.TotalPrivateMB }); Photos = @($photo24 | ForEach-Object { [double]$_.TotalPrivateMB }) },
    @{ Label = 'Peak working set - all app processes (MB)'; Duck = @($duck24 | ForEach-Object { [double]$_.PeakWsMB }); Photos = @($photo24 | ForEach-Object { [double]$_.PeakWsMB }) },
    @{ Label = 'CPU time after load (ms)'; Duck = @($duck24 | ForEach-Object { [double]$_.CpuMs }); Photos = @($photo24 | ForEach-Object { [double]$_.CpuMs }) }
)
foreach ($metric in $metricRows) {
    $lines.Add(('| {0} | {1} | {2} |' -f $metric.Label, (Format-Summary -Values $metric.Duck), (Format-Summary -Values $metric.Photos)))
}
$lines.Add('')
$lines.Add('## Folder navigation (Right Arrow, next image)')
$lines.Add('')
$lines.Add(('Each of {0} steps waits until the next image colour is painted. Median per-step latency in milliseconds.' -f $NavSteps))
$lines.Add('')
$lines.Add('| App | Runs | Completed | Median step (ms) | Fastest step (ms) | Slowest step (ms) | All steps (ms) |')
$lines.Add('| --- | ---: | ---: | ---: | ---: | ---: | --- |')
foreach ($app in @('Duck Image', 'Microsoft Photos')) {
    $appNavRuns = @($navResults | Where-Object { $_.App -eq $app })
    $stepValues = @()
    $completed = 0
    foreach ($navRun in $appNavRuns) {
        if ($navRun.Result.Success) { $completed++ }
        $stepValues += @($navRun.Result.StepMs)
    }
    $medianStep = Format-Summary -Values @($stepValues) -Decimals 1
    $minStep = if ($stepValues.Count -gt 0) { ([double](($stepValues | Measure-Object -Minimum).Minimum)).ToString('F1') } else { 'n/a' }
    $maxStep = if ($stepValues.Count -gt 0) { ([double](($stepValues | Measure-Object -Maximum).Maximum)).ToString('F1') } else { 'n/a' }
    $allSteps = if ($stepValues.Count -gt 0) { ($stepValues | ForEach-Object { $_.ToString('F0') }) -join ', ' } else { 'n/a' }
    $lines.Add(('| {0} | {1} | {2} / {1} | {3} | {4} | {5} | {6} |' -f $app, $appNavRuns.Count, $completed, $medianStep, $minStep, $maxStep, $allSteps))
}
$lines.Add('')
if ($formatProbes.Count -gt 0) {
    $lines.Add('## Modern format support probe (AVIF / HEIC)')
    $lines.Add('')
    $lines.Add('Whether the viewer painted the generated image within 8 seconds.')
    $lines.Add('')
    $lines.Add('| Format | Duck Image | Microsoft Photos |')
    $lines.Add('| --- | --- | --- |')
    foreach ($label in @('AVIF', 'HEIC')) {
        $duckProbe = $formatProbes | Where-Object { $_.Format -eq $label -and $_.App -eq 'Duck Image' } | Select-Object -First 1
        $photoProbe = $formatProbes | Where-Object { $_.Format -eq $label -and $_.App -eq 'Microsoft Photos' } | Select-Object -First 1
        $duckText = if ($duckProbe -and $duckProbe.Rendered) { 'rendered' } else { 'not rendered' }
        $photoText = if ($photoProbe -and $photoProbe.Rendered) { 'rendered' } else { 'not rendered (codec extension missing or unsupported)' }
        $lines.Add(('| {0} | {1} | {2} |' -f $label, $duckText, $photoText))
    }
    $lines.Add('')
}
$lines.Add('## Method and caveats')
$lines.Add('')
$lines.Add('- Both apps are launched on the same machine, back-to-back, with the same generated image files. Microsoft Photos is opened through its `ms-photos:viewer?fileName=` protocol, matching how Windows invokes it for a file.')
$lines.Add('- "First frame painted" uses a centre-colour probe over the window, so it includes process startup, UI creation, image decode, and first paint. It is an end-to-end responsiveness metric rather than a pure codec benchmark.')
$lines.Add('- Working set and private bytes are sampled 250 ms after the first frame appears; Photos reports both its viewer process and all new Photos processes (viewer + helper).')
$lines.Add('- Tests run with the normal file cache. First runs are effectively colder than later runs; median values are reported to reduce noise.')
$lines.Add('- The format probe reflects this machine at run time. Microsoft Photos needs the AV1/HEVC Video Extensions installed from the Store to display AVIF/HEIC; Duck Image decodes them with its bundled FFmpeg.')
$lines.Add('- Duck Image is launched from a staged copy in `.work\duck-image-bench` (same executable bytes) so the benchmark never writes to a packaged `data\settings.json`.')
$lines.Add('- Raw per-run data is in `results\latest.csv`. Run with `-Runs`, `-MatrixRuns`, `-NavRuns` to increase sample sizes.')
$lines.Add('')
$report = ($lines -join "`n") + "`n"
$reportPath = Join-Path $script:ResultsDir 'latest.md'
$csvPath = Join-Path $script:ResultsDir 'latest.csv'
Write-Utf8NoBom -Path $reportPath -Text $report
$csvText = ($rawRows | ConvertTo-Csv -NoTypeInformation) -join "`n"
Write-Utf8NoBom -Path $csvPath -Text ($csvText + "`n")

if (-not $KeepWork) {
    # Generated assets stay in tests\benchmarks\performance\.work (git-ignored) so re-runs
    # are fast. Pass -KeepWork when you want to inspect them afterwards.
}

Write-Host ''
Write-Host $report
Write-Host ("Report: {0}" -f $reportPath)
Write-Host ("Raw CSV: {0}" -f $csvPath)
