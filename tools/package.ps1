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
. (Join-Path $PSScriptRoot "embed-icon.ps1")
Embed-DuckIcon -Exe (Join-Path $dist "duck-image.exe") -Icon (Join-Path $dist "duck-image.ico")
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
