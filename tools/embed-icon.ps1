# Embeds the Duck Image .ico resources into a Windows executable.
# Usage: . .\tools\embed-icon.ps1; Embed-DuckIcon -Exe path\to\app.exe -Icon path\to\duck-image.ico
$ErrorActionPreference = "Stop"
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

function Embed-DuckIcon {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [Parameter(Mandatory = $true)][string]$Icon
    )
    [DuckImageResourceWriter]::Embed((Resolve-Path -LiteralPath $Exe).Path, (Resolve-Path -LiteralPath $Icon).Path)
}
