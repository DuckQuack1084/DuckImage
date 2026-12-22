param(
    [switch]$Register,
    [switch]$Unregister
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$packageRoot = Join-Path $root "Duck Image"
if (Test-Path (Join-Path $packageRoot "duck-image.exe")) {
    $root = $packageRoot
}
$executable = Join-Path $root "duck-image.exe"
$icon = Join-Path $root "duck-image.ico"
if (-not ($Register -or $Unregister)) { $Register = $true }
if ($Register -and $Unregister) { throw "Choose either -Register or -Unregister." }

$imageExtensions = @("apng", "avif", "bmp", "dds", "dpx", "exr", "ff", "fit", "fits", "fts", "gif", "hdr", "heic", "heif", "ico", "j2k", "jfif", "jif", "jpe", "jpeg", "jpf", "jp2", "jpg", "jpx", "pam", "pbm", "pcx", "pgm", "png", "pnm", "ppm", "psd", "qoi", "ras", "sgi", "tga", "tif", "tiff", "webp", "xbm", "xpm")
$videoExtensions = @("3g2", "3gp", "asf", "avi", "divx", "f4v", "flv", "m2t", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "mxf", "ogv", "rm", "rmvb", "ts", "vob", "webm", "wmv")
$imageProgId = "DuckImage.Image"
$videoProgId = "DuckImage.Video"

function Set-RegistryValue {
    param(
        [string]$Path,
        [string]$Name,
        [string]$Value,
        [string]$Kind = "String"
    )
    $relativePath = $Path -replace '^HKCU:\\', ''
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($relativePath, $true)
    if ($null -eq $key) { throw "Could not open registry key $Path" }
    try {
        $valueKind = [Enum]::Parse([Microsoft.Win32.RegistryValueKind], $Kind, $true)
        $key.SetValue($Name, $Value, $valueKind)
    } finally {
        $key.Dispose()
    }
}

function Set-RegistryDefault {
    param([string]$Path, [string]$Value)
    $relativePath = $Path -replace '^HKCU:\\', ''
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($relativePath, $true)
    if ($null -eq $key) { throw "Could not open registry key $Path" }
    try {
        $key.SetValue('', $Value, [Microsoft.Win32.RegistryValueKind]::String)
    } finally {
        $key.Dispose()
    }
}

if ($Register) {
    if (-not (Test-Path $executable -PathType Leaf)) {
        throw "Duck Image executable was not found at $executable"
    }
    if (-not (Test-Path $icon -PathType Leaf)) {
        throw "Duck Image icon was not found at $icon"
    }

    $openCommand = '"' + $executable + '" "%1"'
    $iconLocation = '"' + $icon + '",0'
    foreach ($progId in @($imageProgId, $videoProgId)) {
        $classPath = "HKCU:\Software\Classes\$progId"
        Set-RegistryDefault $classPath "Duck Image media"
        Set-RegistryValue $classPath "FriendlyTypeName" "Duck Image media"
        Set-RegistryDefault "$classPath\DefaultIcon" $iconLocation
        Set-RegistryDefault "$classPath\shell\open\command" $openCommand
    }

    $appPath = "HKCU:\Software\Classes\Applications\duck-image.exe"
    Set-RegistryDefault $appPath "Duck Image"
    Set-RegistryValue $appPath "FriendlyAppName" "Duck Image"
    Set-RegistryDefault "$appPath\shell\open\command" $openCommand
    Set-RegistryDefault "$appPath\Capabilities" "DuckImage"
    Set-RegistryValue "$appPath\Capabilities" "ApplicationName" "Duck Image"
    Set-RegistryValue "$appPath\Capabilities" "ApplicationDescription" "A fast, native image, GIF, and video viewer."
    Set-RegistryValue "HKCU:\Software\RegisteredApplications" "Duck Image" "Software\Classes\Applications\duck-image.exe\Capabilities"

    foreach ($extension in $imageExtensions) {
        $progId = $imageProgId
        Set-RegistryValue "$appPath\Capabilities\FileAssociations" ".$extension" $progId
        Set-RegistryValue "$appPath\SupportedTypes" ".$extension" ""
        Set-RegistryValue "HKCU:\Software\Classes\.$extension\OpenWithProgids" $progId ""
    }
    foreach ($extension in $videoExtensions) {
        $progId = $videoProgId
        Set-RegistryValue "$appPath\Capabilities\FileAssociations" ".$extension" $progId
        Set-RegistryValue "$appPath\SupportedTypes" ".$extension" ""
        Set-RegistryValue "HKCU:\Software\Classes\.$extension\OpenWithProgids" $progId ""
    }

    $appPaths = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\duck-image.exe"
    Set-RegistryDefault $appPaths $executable
    Set-RegistryValue $appPaths "Path" $root

    if (-not ('DuckImageShellNotify' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class DuckImageShellNotify {
    [DllImport("shell32.dll")]
    private static extern void SHChangeNotify(int eventId, int flags, IntPtr item1, IntPtr item2);

    public static void AssociationsChanged() {
        SHChangeNotify(0x08000000, 0x0000, IntPtr.Zero, IntPtr.Zero);
    }
}
'@
    }
    [DuckImageShellNotify]::AssociationsChanged()
    Write-Host "Duck Image was registered for this Windows account."
} else {
    Remove-Item "HKCU:\Software\Classes\$imageProgId" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item "HKCU:\Software\Classes\$videoProgId" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item "HKCU:\Software\Classes\Applications\duck-image.exe" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\duck-image.exe" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty "HKCU:\Software\RegisteredApplications" "Duck Image" -ErrorAction SilentlyContinue
    foreach ($extension in $imageExtensions) {
        Remove-ItemProperty "HKCU:\Software\Classes\.$extension\OpenWithProgids" $imageProgId -ErrorAction SilentlyContinue
    }
    foreach ($extension in $videoExtensions) {
        Remove-ItemProperty "HKCU:\Software\Classes\.$extension\OpenWithProgids" $videoProgId -ErrorAction SilentlyContinue
    }
    Write-Host "Duck Image registration was removed for this Windows account."
}
