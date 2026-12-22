param(
    [switch]$Rust,
    [switch]$Media,
    [switch]$Vendor
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$env:RUSTUP_HOME = Join-Path $root ".rustup"
$env:CARGO_HOME = Join-Path $root ".cargo"
$env:TEMP = Join-Path $root ".build\temp"
$env:TMP = $env:TEMP
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
$downloads = Join-Path $root ".downloads"
$tools = Join-Path $root "tools"
$installAll = -not ($Rust -or $Media -or $Vendor)

New-Item -ItemType Directory -Force -Path $env:TEMP, $downloads, $tools | Out-Null

if ($Rust -or $installAll) {
    $installer = Join-Path $tools "rustup-init.exe"
    if (-not (Test-Path $installer)) {
        Write-Host "Downloading the official Rust installer into this project..."
        Invoke-WebRequest "https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe" -OutFile $installer
    }

    $cargo = Join-Path $env:CARGO_HOME "bin\cargo.exe"
    if (-not (Test-Path $cargo)) {
        Write-Host "Installing Rust inside $root..."
        & $installer -y --no-modify-path --profile minimal --default-toolchain stable --default-host x86_64-pc-windows-gnu
        if ($LASTEXITCODE -ne 0) { throw "Rust installation failed." }
    }
    & (Join-Path $env:CARGO_HOME "bin\rustup.exe") component add rustfmt clippy --toolchain stable
    if ($LASTEXITCODE -ne 0) { throw "Rust component installation failed." }
}

if ($Media -or $installAll) {
    $binaries = Join-Path $root "binaries"
    New-Item -ItemType Directory -Force -Path $binaries | Out-Null
    if (-not (Test-Path (Join-Path $binaries "ffmpeg.exe")) -or -not (Test-Path (Join-Path $binaries "ffprobe.exe"))) {
        $archive = Join-Path $downloads "ffmpeg-release-essentials.zip"
        if (-not (Test-Path $archive)) {
            Write-Host "Downloading FFmpeg into this project (about 90 MB)..."
            Invoke-WebRequest "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip" -OutFile $archive
        }
        $ffmpeg = Get-ChildItem $downloads -Filter ffmpeg.exe -Recurse -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        $ffprobe = Get-ChildItem $downloads -Filter ffprobe.exe -Recurse -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $ffmpeg -or -not $ffprobe) {
            Write-Host "Extracting FFmpeg..."
            Expand-Archive -LiteralPath $archive -DestinationPath $downloads -Force
            $ffmpeg = Get-ChildItem $downloads -Filter ffmpeg.exe -Recurse | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            $ffprobe = Get-ChildItem $downloads -Filter ffprobe.exe -Recurse | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        }
        if (-not $ffmpeg -or -not $ffprobe) { throw "FFmpeg executables were not found in the archive." }
        Copy-Item $ffmpeg.FullName (Join-Path $binaries "ffmpeg.exe") -Force
        Copy-Item $ffprobe.FullName (Join-Path $binaries "ffprobe.exe") -Force
    }
    Write-Host "FFmpeg is available in $binaries"
}

$vendorReady = Test-Path (Join-Path $root "vendor") -PathType Container
if ($Vendor -or ($installAll -and -not $vendorReady)) {
    # A fresh clone has no vendor folder yet, but .cargo/config.toml is configured
    # for offline vendored builds. Temporarily step it aside so cargo can resolve
    # and vendor dependencies from crates.io, then restore it for normal builds.
    $cargoConfig = Join-Path $root ".cargo\config.toml"
    $cargoConfigBackup = Join-Path $env:TEMP "duck-image-cargo-config.toml"
    $configMoved = $false
    if (-not $vendorReady -and (Test-Path -LiteralPath $cargoConfig)) {
        Copy-Item -LiteralPath $cargoConfig -Destination $cargoConfigBackup -Force
        Remove-Item -LiteralPath $cargoConfig -Force
        $configMoved = $true
    }
    Push-Location $root
    try {
        if (-not (Test-Path -LiteralPath (Join-Path $root "Cargo.lock"))) {
            & (Join-Path $env:CARGO_HOME "bin\cargo.exe") generate-lockfile
            if ($LASTEXITCODE -ne 0) { throw "Could not resolve dependencies." }
        }
        & (Join-Path $env:CARGO_HOME "bin\cargo.exe") vendor vendor
        if ($LASTEXITCODE -ne 0) { throw "Could not vendor dependencies." }
    } finally {
        Pop-Location
        if ($configMoved) {
            Copy-Item -LiteralPath $cargoConfigBackup -Destination $cargoConfig -Force
        }
    }
}

Write-Host "Bootstrap complete. All downloaded files remain inside $root."
