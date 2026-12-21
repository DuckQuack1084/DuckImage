#![windows_subsystem = "windows"]

//! Per-user installer for Duck Image.
//!
//! The setup executable carries its payload appended after the PE image:
//!
//!   stub | compressed files blob | index | footer (32 bytes)
//!
//! It needs no administrator rights: files go to
//! `%LOCALAPPDATA%\Programs\Duck Image`, shortcuts are created on the Desktop
//! and in the Start Menu, and an uninstall entry is added under HKCU.

use flate2::read::ZlibDecoder;
use std::ffi::{c_void, OsStr};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, UpdateWindow};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

mod powershell;
const FOOTER_MAGIC: &[u8; 8] = b"DUCKIS01";
const FOOTER_LEN: usize = 32;
const VERSION: &str = "0.1.0";

const MB_OKCANCEL: u32 = 0x0000_0001;
const MB_YESNO: u32 = 0x0000_0004;
const MB_ICONERROR: u32 = 0x0000_0010;
const MB_ICONQUESTION: u32 = 0x0000_0020;
const MB_ICONINFORMATION: u32 = 0x0000_0040;
const MB_SETFOREGROUND: u32 = 0x0001_0000;
const IDOK: i32 = 1;
const IDYES: i32 = 6;

const PBM_SETPOS: u32 = 0x0402;
const PBM_SETRANGE32: u32 = 0x0406;

static PROGRESS_WINDOW: AtomicI32 = AtomicI32::new(0);

struct Entry {
    path: String,
    size: u64,
    offset: u64,
    compressed_size: u64,
}

struct Payload<'a> {
    bytes: &'a [u8],
    blob_offset: usize,
    entries: Vec<Entry>,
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

fn main() {
    let silent = std::env::args()
        .skip(1)
        .any(|arg| arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("--silent"));
    if let Err(error) = run(silent) {
        if !silent {
            message_box(
                &format!("Duck Image could not be installed.\n\n{error}"),
                "Duck Image Setup",
                MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}

fn run(silent: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let bytes = fs::read(&exe).map_err(|error| format!("Could not read setup file: {error}"))?;
    let payload = parse_payload(&bytes)?;
    let Some(install_dir) = install_directory() else {
        return Err("LOCALAPPDATA is not available.".to_owned());
    };

    let prompt = format!(
        "Install Duck Image {VERSION} for this Windows account?\n\n\
         It will be installed to:\n{}\n\n\
         Desktop and Start Menu shortcuts will be created.\n\
         Administrator rights are not required.",
        install_dir.display()
    );
    if !silent
        && message_box(&prompt, "Duck Image Setup", MB_OKCANCEL | MB_ICONQUESTION) != IDOK
    {
        return Ok(());
    }

    fs::create_dir_all(&install_dir)
        .map_err(|error| format!("Could not create {}: {error}", install_dir.display()))?;

    let progress = if silent {
        None
    } else {
        Progress::new("Duck Image Setup", "Installing Duck Image…")
    };
    let total_compressed: u64 = payload.entries.iter().map(|entry| entry.compressed_size).sum();
    let mut done: u64 = 0;
    let mut installed_bytes: u64 = 0;

    for (index, entry) in payload.entries.iter().enumerate() {
        if progress.is_some() {
            let fraction = if total_compressed > 0 {
                done as f32 / total_compressed as f32
            } else {
                0.0
            };
            progress.as_ref().unwrap().update(
                fraction,
                &format!("Installing Duck Image…  {}", entry.path),
            );
        }
        let relative = Path::new(&entry.path);
        if !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        {
            return Err(format!("Invalid path in setup payload: {}", entry.path));
        }
        let target = install_dir.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
        }
        let start = payload.blob_offset + entry.offset as usize;
        let end = start + entry.compressed_size as usize;
        if end > payload.bytes.len() {
            return Err("The setup payload is incomplete.".to_owned());
        }
        let mut decoder = ZlibDecoder::new(&payload.bytes[start..end]);
        let file = File::create(&target).map_err(|error| {
            format!(
                "Could not write {}: {error}\n\nIf Duck Image is currently open, close it and run setup again.",
                target.display()
            )
        })?;
        let mut writer = BufWriter::new(file);
        let written = io::copy(&mut decoder, &mut writer)
            .map_err(|error| format!("Could not extract {}: {error}", entry.path))?;
        writer
            .flush()
            .map_err(|error| format!("Could not finish writing {}: {error}", entry.path))?;
        if written != entry.size {
            return Err(format!("Extracted size mismatch for {}", entry.path));
        }
        installed_bytes += written;
        done += entry.compressed_size;
        if index + 1 == payload.entries.len() {
            if let Some(progress) = &progress {
                progress.update(1.0, "Finishing installation…");
            }
        }
    }

    let script = setup_script(&install_dir, installed_bytes);
    run_powershell(&script).map_err(|error| {
        format!("Duck Image files were copied, but shortcuts could not be created:\n{error}")
    })?;

    drop(progress);

    let launch = if silent {
        0
    } else {
        message_box(
            &format!("Duck Image {VERSION} is installed.\n\nLaunch it now?"),
            "Duck Image Setup",
            MB_YESNO | MB_ICONINFORMATION,
        )
    };
    if launch == IDYES {
        let app = install_dir.join("duck-image.exe");
        Command::new(&app)
            .current_dir(&install_dir)
            .spawn()
            .map_err(|error| format!("Could not launch {}: {error}", app.display()))?;
    }
    Ok(())
}

fn install_directory() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Programs").join("Duck Image"))
}

fn parse_payload(bytes: &[u8]) -> Result<Payload<'_>, String> {
    if bytes.len() < FOOTER_LEN {
        return Err("Setup file is incomplete.".to_owned());
    }
    let footer = &bytes[bytes.len() - FOOTER_LEN..];
    if &footer[..8] != FOOTER_MAGIC {
        return Err("Setup payload was not found in this file.".to_owned());
    }
    let read_u64 = |offset: usize| -> u64 {
        u64::from_le_bytes(footer[offset..offset + 8].try_into().unwrap())
    };
    let blob_offset = read_u64(8) as usize;
    let index_offset = read_u64(16) as usize;
    let index_len = read_u64(24) as usize;
    let index_end = index_offset
        .checked_add(index_len)
        .filter(|end| *end <= bytes.len() - FOOTER_LEN)
        .ok_or_else(|| "Setup index is out of range.".to_owned())?;
    if blob_offset > index_offset {
        return Err("Setup payload offsets are invalid.".to_owned());
    }
    let index = &bytes[index_offset..index_end];
    if index.len() < 4 {
        return Err("Setup index is truncated.".to_owned());
    }
    let count = u32::from_le_bytes(index[..4].try_into().unwrap()) as usize;
    let mut cursor = 4usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if cursor + 2 > index.len() {
            return Err("Setup index is truncated.".to_owned());
        }
        let path_len = u16::from_le_bytes(index[cursor..cursor + 2].try_into().unwrap()) as usize;
        cursor += 2;
        if cursor + path_len + 24 > index.len() {
            return Err("Setup index is truncated.".to_owned());
        }
        let path = String::from_utf8(index[cursor..cursor + path_len].to_vec())
            .map_err(|_| "Setup index contains an invalid path.".to_owned())?;
        cursor += path_len;
        let size = u64::from_le_bytes(index[cursor..cursor + 8].try_into().unwrap());
        cursor += 8;
        let offset = u64::from_le_bytes(index[cursor..cursor + 8].try_into().unwrap());
        cursor += 8;
        let compressed_size = u64::from_le_bytes(index[cursor..cursor + 8].try_into().unwrap());
        cursor += 8;
        let start = blob_offset
            .checked_add(offset as usize)
            .ok_or_else(|| "Setup entry offset overflow.".to_owned())?;
        let end = start
            .checked_add(compressed_size as usize)
            .ok_or_else(|| "Setup entry size overflow.".to_owned())?;
        if end > index_offset {
            return Err("Setup entry is out of range.".to_owned());
        }
        entries.push(Entry {
            path,
            size,
            offset,
            compressed_size,
        });
    }
    if cursor != index.len() {
        return Err("Setup index has trailing data.".to_owned());
    }
    if entries.is_empty() {
        return Err("Setup payload is empty.".to_owned());
    }
    Ok(Payload {
        bytes,
        blob_offset,
        entries,
    })
}

fn ps_quote(text: &str) -> String {
    text.replace('\'', "''")
}

fn setup_script(install_dir: &Path, installed_bytes: u64) -> String {
    let install = ps_quote(&install_dir.display().to_string());
    let size_kb = installed_bytes.div_ceil(1024).max(1);
    format!(
        r#"$ErrorActionPreference = 'Stop'
$install = '{install}'
$exe = Join-Path $install 'duck-image.exe'
$ico = Join-Path $install 'duck-image.ico'
$uninstaller = Join-Path $install 'unins000.exe'
$ws = New-Object -ComObject WScript.Shell
$desktop = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')
foreach ($dir in @($desktop, $programs)) {{
    if (-not $dir -or -not (Test-Path -LiteralPath $dir)) {{ continue }}
    $shortcut = $ws.CreateShortcut((Join-Path $dir 'Duck Image.lnk'))
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $install
    $shortcut.IconLocation = ($ico + ',0')
    $shortcut.Description = 'Duck Image - image, GIF and video viewer'
    $shortcut.Save()
}}
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Duck Image'
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name DisplayName -Value 'Duck Image' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name DisplayVersion -Value '{version}' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name Publisher -Value 'Duck Image' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name InstallLocation -Value $install -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name DisplayIcon -Value ($ico + ',0') -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name UninstallString -Value ('"' + $uninstaller + '"') -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name QuietUninstallString -Value ('"' + $uninstaller + '" /S') -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name NoModify -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $key -Name NoRepair -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $key -Name EstimatedSize -Value {size_kb} -PropertyType DWord -Force | Out-Null
"#,
        version = VERSION,
    )
}

fn run_powershell(script: &str) -> Result<(), String> {
    let encoded = powershell::encode_command(script);
    let output = Command::new("powershell.exe")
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
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("Could not start PowerShell: {error}"))?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if details.is_empty() {
            format!("PowerShell exited with {}", output.status)
        } else {
            details
        });
    }
    Ok(())
}

unsafe extern "system" fn progress_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => 0,
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

struct Progress {
    hwnd: HWND,
    bar: HWND,
    label: HWND,
}

impl Progress {
    fn new(title: &str, text: &str) -> Option<Self> {
        unsafe {
            let controls = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_PROGRESS_CLASS,
            };
            InitCommonControlsEx(&controls);

            let instance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("DuckImageSetupProgress");
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(progress_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as usize as *mut c_void,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&class);

            let width = 470;
            let height = 150;
            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let title_w = wide(title);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title_w.as_ptr(),
                WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                (screen_w - width) / 2,
                (screen_h - height) / 2,
                width,
                height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            PROGRESS_WINDOW.store(hwnd as isize as i32, Ordering::Relaxed);

            let static_class = wide("STATIC");
            let text_w = wide(text);
            let label = CreateWindowExW(
                0,
                static_class.as_ptr(),
                text_w.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                18,
                16,
                width - 36,
                24,
                hwnd,
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );
            let progress_class = wide("msctls_progress32");
            let bar = CreateWindowExW(
                0,
                progress_class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE,
                18,
                56,
                width - 36,
                24,
                hwnd,
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );
            if label.is_null() || bar.is_null() {
                DestroyWindow(hwnd);
                return None;
            }
            SendMessageW(bar, PBM_SETRANGE32, 0, 1000);
            SendMessageW(bar, PBM_SETPOS, 0, 0);

            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            Self::pump();
            Some(Self { hwnd, bar, label })
        }
    }

    fn update(&self, fraction: f32, text: &str) {
        let fraction = fraction.clamp(0.0, 1.0);
        let text: String = if text.chars().count() > 58 {
            let mut short: String = text.chars().take(55).collect();
            short.push_str("...");
            short
        } else {
            text.to_owned()
        };
        unsafe {
            let wide_text = wide(&text);
            SetWindowTextW(self.label, wide_text.as_ptr());
            SendMessageW(
                self.bar,
                PBM_SETPOS,
                (fraction * 1000.0).round() as usize,
                0,
            );
        }
        Self::pump();
    }

    fn pump() {
        unsafe {
            let mut message = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
        Self::pump();
        PROGRESS_WINDOW.store(0, Ordering::Relaxed);
    }
}
