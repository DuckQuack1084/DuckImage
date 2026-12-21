$ErrorActionPreference = "Stop"
$CargoArgs = @($args)
if ($CargoArgs.Count -eq 0) { $CargoArgs = @("build", "--release") }
$root = Split-Path -Parent $PSScriptRoot
$env:RUSTUP_HOME = Join-Path $root ".rustup"
$env:CARGO_HOME = Join-Path $root ".cargo"
$env:TEMP = Join-Path $root ".build\temp"
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
$env:Path = "$env:CARGO_HOME\bin;$env:Path"

$cargo = Join-Path $env:CARGO_HOME "bin\cargo.exe"
if (-not (Test-Path $cargo)) {
    & (Join-Path $PSScriptRoot "bootstrap.ps1") -Rust
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Push-Location $root
try {
    & $cargo @CargoArgs
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $code
