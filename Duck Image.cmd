@echo off
setlocal
set "DUCK_ROOT=%~dp0"
set "RUSTUP_HOME=%DUCK_ROOT%.rustup"
set "CARGO_HOME=%DUCK_ROOT%.cargo"
set "TEMP=%DUCK_ROOT%.build\temp"
set "TMP=%TEMP%"
set "PATH=%CARGO_HOME%\bin;%PATH%"
set "NEEDS_PACKAGE=0"
if not exist "%DUCK_ROOT%Duck Image\duck-image.exe" set "NEEDS_PACKAGE=1"
if not exist "%DUCK_ROOT%Duck Image\duck-image.ico" set "NEEDS_PACKAGE=1"
if not exist "%DUCK_ROOT%Duck Image\tools\register-file-types.ps1" set "NEEDS_PACKAGE=1"
if not exist "%DUCK_ROOT%Duck Image\binaries\ffmpeg.exe" set "NEEDS_PACKAGE=1"
if not exist "%DUCK_ROOT%Duck Image\binaries\ffprobe.exe" set "NEEDS_PACKAGE=1"
if "%NEEDS_PACKAGE%"=="1" (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%DUCK_ROOT%tools\bootstrap.ps1"
    if errorlevel 1 exit /b 1
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%DUCK_ROOT%tools\package.ps1"
    if errorlevel 1 exit /b 1
)
start "" "%DUCK_ROOT%Duck Image\duck-image.exe" %*
