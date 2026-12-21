#![windows_subsystem = "windows"]

//! Uninstaller copied into the install folder as `unins000.exe` by Duck Image Setup.
//! Supports an optional `/S` argument for a silent uninstall.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO,
    MessageBoxW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const IDYES: i32 = 6;

mod powershell {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    /// Encodes a script as UTF-16LE Base64 for `powershell.exe -EncodedCommand`.
    pub fn encode_command(script: &str) -> String {
        let utf16: Vec<u16> = script.encode_utf16().collect();
        let mut bytes = Vec::with_capacity(utf16.len() * 2);
        for unit in utf16 {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
            let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
            if chunk.len() > 1 {
                out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(TABLE[(triple & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn message_box(text: &str, title: &str, flags: u32) -> i32 {
    let text = wide(text);
    let title = wide(title);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            flags | MB_SETFOREGROUND,
        )
    }
}

fn is_app_executable(wide_name: &[u16]) -> bool {
    const APP: &[u8] = b"duck-image.exe";
    let len = wide_name
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(wide_name.len());
    if len != APP.len() {
        return false;
    }
    wide_name[..len]
        .iter()
        .zip(APP)
        .all(|(&unit, &expected)| unit < 0x80 && (unit as u8).eq_ignore_ascii_case(&expected))
}

fn app_is_running() -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut running = false;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                if is_app_executable(&entry.szExeFile) {
                    running = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        running
    }
}

fn main() {
    let silent = std::env::args()
        .skip(1)
        .any(|arg| arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("--silent"));

    // Never remove the app while it is open: the executable would stay locked
    // and the installation would be left half-uninstalled without an uninstaller.
    if app_is_running() {
        if !silent {
            message_box(
                "Duck Image is currently running.\n\nClose all Duck Image windows and run the uninstaller again.",
                "Uninstall Duck Image",
                MB_OK | MB_ICONINFORMATION,
            );
        }
        std::process::exit(1);
    }

    if !silent
        && message_box(
            "Remove Duck Image from your computer?\n\nYour pictures and videos are not touched.",
            "Uninstall Duck Image",
            MB_YESNO | MB_ICONQUESTION,
        ) != IDYES
    {
        return;
    }

    let Ok(exe) = std::env::current_exe() else {
        message_box(
            "Could not locate the Duck Image installation.",
            "Uninstall Duck Image",
            MB_OK | MB_ICONERROR,
        );
        return;
    };
    let Some(install_dir) = exe.parent().map(|parent| parent.to_path_buf()) else {
        return;
    };
    let install = install_dir.display().to_string();

    let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$ws = New-Object -ComObject WScript.Shell
foreach ($dir in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'))) {
    if ($dir) { Remove-Item -LiteralPath (Join-Path $dir 'Duck Image.lnk') -Force }
}
Remove-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Duck Image' -Recurse -Force
Remove-Item -LiteralPath 'HKCU:\Software\Classes\DuckImage.Image' -Recurse -Force
Remove-Item -LiteralPath 'HKCU:\Software\Classes\DuckImage.Video' -Recurse -Force
Remove-Item -LiteralPath 'HKCU:\Software\Classes\Applications\duck-image.exe' -Recurse -Force
Remove-ItemProperty -LiteralPath 'HKCU:\Software\RegisteredApplications' -Name 'Duck Image' -Force
"#;

    let encoded = powershell::encode_command(script);
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NoLogo",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    // Delete the rest of the install folder (including this uninstaller) after
    // this process exits. A detached PowerShell does the cleanup so paths with
    // spaces or apostrophes are passed safely without cmd.exe quoting rules.
    let escaped_install = install.replace('\'', "''");
    let cleanup = format!(
        "Start-Sleep -Milliseconds 700\nRemove-Item -LiteralPath '{escaped_install}' -Recurse -Force -ErrorAction SilentlyContinue"
    );
    let cleanup_encoded = powershell::encode_command(&cleanup);
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NoLogo",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &cleanup_encoded,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    if !silent {
        message_box(
            "Duck Image has been removed.",
            "Uninstall Duck Image",
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
