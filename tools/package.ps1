$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$ffmpeg = Join-Path $root "binaries\ffmpeg.exe"
$ffprobe = Join-Path $root "binaries\ffprobe.exe"
if (-not (Test-Path $ffmpeg) -or -not (Test-Path $ffprobe)) {
    throw "Bundled FFmpeg tools are missing. Run tools\bootstrap.ps1 -Media first."
}

& (Join-Path $PSScriptRoot "duck.ps1") build --release --locked --offline
if ($LASTEXITCODE -ne 0) { throw "Duck Image release build failed." }

$dist = Join-Path $root "Duck Image"
$executable = Join-Path $root ".build\target\release\duck-image.exe"
New-Item -ItemType Directory -Force -Path $dist, (Join-Path $dist "binaries"), (Join-Path $dist "tools") | Out-Null
Copy-Item $executable (Join-Path $dist "duck-image.exe") -Force
& (Join-Path $dist "duck-image.exe") --write-icon
if ($LASTEXITCODE -ne 0) { throw "Could not generate the Duck Image file icon." }
$iconResourceSource = @'
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

public static class DuckImageResourceWriter {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr BeginUpdateResource(string fileName, bool deleteExistingResources);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool UpdateResource(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] data, uint size);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool EndUpdateResource(IntPtr update, bool discard);

    private static IntPtr ResourceId(int id) { return new IntPtr(id); }

    public static void Embed(string executable, string iconPath) {
        byte[] icon = File.ReadAllBytes(iconPath);
        if (icon.Length < 22 || BitConverter.ToUInt16(icon, 2) != 1) {
            throw new InvalidDataException("The Duck Image ICO file is invalid.");
        }
        int count = BitConverter.ToUInt16(icon, 4);
        if (count < 1) { throw new InvalidDataException("The Duck Image ICO file has no images."); }
        int entry = 6;
        int imageSize = BitConverter.ToInt32(icon, entry + 8);
        int imageOffset = BitConverter.ToInt32(icon, entry + 12);
        if (imageSize <= 0 || imageOffset < 0 || imageOffset + imageSize > icon.Length) {
            throw new InvalidDataException("The Duck Image ICO image data is invalid.");
        }
        byte[] image = new byte[imageSize];
        Array.Copy(icon, imageOffset, image, 0, imageSize);
        byte[] group = new byte[20];
        group[2] = 1;
        group[4] = 1;
        group[6] = icon[entry];
        group[7] = icon[entry + 1];
        group[8] = icon[entry + 2];
        ushort planes = BitConverter.ToUInt16(icon, entry + 4);
        if (planes == 0) { planes = 1; }
        byte[] planeBytes = BitConverter.GetBytes(planes);
        Array.Copy(planeBytes, 0, group, 10, 2);
        Array.Copy(icon, entry + 6, group, 12, 2);
        byte[] sizeBytes = BitConverter.GetBytes(imageSize);
        Array.Copy(sizeBytes, 0, group, 14, 4);
        group[18] = 1;

        IntPtr update = BeginUpdateResource(executable, false);
        if (update == IntPtr.Zero) { throw new Win32Exception(Marshal.GetLastWin32Error()); }
        bool completed = false;
        try {
            if (!UpdateResource(update, ResourceId(3), ResourceId(1), 1033, image, (uint)image.Length)) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
            if (!UpdateResource(update, ResourceId(14), ResourceId(1), 1033, group, (uint)group.Length)) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
            completed = true;
        } finally {
            if (!EndUpdateResource(update, !completed)) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
        }
    }
}
'@
if (-not ('DuckImageResourceWriter' -as [type])) {
    Add-Type -TypeDefinition $iconResourceSource -Language CSharp
}
[DuckImageResourceWriter]::Embed((Join-Path $dist "duck-image.exe"), (Join-Path $dist "duck-image.ico"))
Copy-Item (Join-Path $PSScriptRoot "register-file-types.ps1") (Join-Path $dist "tools\register-file-types.ps1") -Force
Copy-Item (Join-Path $root "assets\icons\LICENSE.txt") (Join-Path $dist "icons-LICENSE.txt") -Force
Copy-Item (Join-Path $root "LICENSE") (Join-Path $dist "LICENSE.txt") -Force
Copy-Item $ffmpeg (Join-Path $dist "binaries\ffmpeg.exe") -Force
Copy-Item $ffprobe (Join-Path $dist "binaries\ffprobe.exe") -Force
$license = Get-ChildItem (Join-Path $root ".downloads") -Filter LICENSE -Recurse |
    Where-Object { $_.FullName -match "ffmpeg-.*-essentials_build" } |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $license) { throw "The FFmpeg license could not be found in .downloads." }
Copy-Item $license.FullName (Join-Path $dist "binaries\FFmpeg-LICENSE.txt") -Force
$launcher = @"
@echo off
setlocal
start "" "%~dp0duck-image.exe" %*
"@
Set-Content -LiteralPath (Join-Path $dist "Duck Image.cmd") -Value $launcher -Encoding ASCII
Write-Host "Duck Image is ready in $dist"
