use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const BITS_PER_SAMPLE: u16 = 16;
const BLOCK_ALIGN: u16 = CHANNELS * (BITS_PER_SAMPLE / 8);
const BYTES_PER_SECOND: u32 = SAMPLE_RATE * BLOCK_ALIGN as u32;
const BUFFER_BYTES: usize = 4_800; // 25 ms of 48 kHz stereo 16-bit audio
const BUFFER_COUNT: usize = 6;

const WAVE_MAPPER: u32 = u32::MAX;
const WHDR_DONE: u32 = 0x0000_0001;

#[repr(C)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    buffer_length: u32,
    bytes_recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: usize,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveOutOpen(
        device: *mut usize,
        device_id: u32,
        format: *const WaveFormatEx,
        callback: usize,
        instance: usize,
        flags: u32,
    ) -> u32;
    fn waveOutPrepareHeader(device: usize, header: *mut WaveHdr, size: u32) -> u32;
    fn waveOutWrite(device: usize, header: *mut WaveHdr, size: u32) -> u32;
    fn waveOutReset(device: usize) -> u32;
    fn waveOutUnprepareHeader(device: usize, header: *mut WaveHdr, size: u32) -> u32;
    fn waveOutClose(device: usize) -> u32;
}

struct WaveSlot {
    data: Vec<u8>,
    header: WaveHdr,
    in_flight: bool,
    prepared: bool,
}

impl WaveSlot {
    fn new(capacity: usize) -> Self {
        Self {
            data: vec![0_u8; capacity],
            header: WaveHdr {
                data: std::ptr::null_mut(),
                buffer_length: 0,
                bytes_recorded: 0,
                user: 0,
                flags: 0,
                loops: 0,
                next: std::ptr::null_mut(),
                reserved: 0,
            },
            in_flight: false,
            prepared: false,
        }
    }

    fn is_done(&self) -> bool {
        let flags = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(self.header.flags)) };
        flags & WHDR_DONE != 0
    }
}

struct WaveOut {
    handle: usize,
    slots: Vec<WaveSlot>,
}

impl WaveOut {
    fn open() -> Option<Self> {
        let format = WaveFormatEx {
            format_tag: 1, // WAVE_FORMAT_PCM
            channels: CHANNELS,
            samples_per_sec: SAMPLE_RATE,
            avg_bytes_per_sec: BYTES_PER_SECOND,
            block_align: BLOCK_ALIGN,
            bits_per_sample: BITS_PER_SAMPLE,
            cb_size: 0,
        };
        let mut handle = 0usize;
        let result = unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &format, 0, 0, 0) };
        if result != 0 || handle == 0 {
            return None;
        }
        let slots = (0..BUFFER_COUNT)
            .map(|_| WaveSlot::new(BUFFER_BYTES))
            .collect();
        Some(Self { handle, slots })
    }

    fn free_slot(&self, start: usize, cancelled: &AtomicBool) -> Option<usize> {
        loop {
            for offset in 0..self.slots.len() {
                let index = (start + offset) % self.slots.len();
                let slot = &self.slots[index];
                if !slot.in_flight || slot.is_done() {
                    return Some(index);
                }
            }
            if cancelled.load(Ordering::SeqCst) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn queue(&mut self, index: usize, length: usize) -> bool {
        let handle = self.handle;
        let header_size = std::mem::size_of::<WaveHdr>() as u32;
        let slot = &mut self.slots[index];
        if slot.prepared {
            unsafe { waveOutUnprepareHeader(handle, &mut slot.header, header_size) };
            slot.prepared = false;
        }
        slot.in_flight = false;
        slot.header = WaveHdr {
            data: slot.data.as_mut_ptr(),
            buffer_length: length as u32,
            bytes_recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: std::ptr::null_mut(),
            reserved: 0,
        };
        let header = &mut slot.header as *mut WaveHdr;
        if unsafe { waveOutPrepareHeader(handle, header, header_size) } != 0 {
            return false;
        }
        slot.prepared = true;
        if unsafe { waveOutWrite(handle, header, header_size) } != 0 {
            unsafe { waveOutUnprepareHeader(handle, header, header_size) };
            slot.prepared = false;
            return false;
        }
        slot.in_flight = true;
        true
    }

    fn all_done(&self) -> bool {
        self.slots
            .iter()
            .all(|slot| !slot.in_flight || slot.is_done())
    }

    fn drain(&self, cancelled: &AtomicBool) {
        while !self.all_done() {
            if cancelled.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for WaveOut {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.handle);
            let header_size = std::mem::size_of::<WaveHdr>() as u32;
            for slot in &mut self.slots {
                if slot.prepared {
                    waveOutUnprepareHeader(self.handle, &mut slot.header, header_size);
                    slot.prepared = false;
                }
            }
            waveOutClose(self.handle);
        }
    }
}

enum AudioCommand {
    Start { position: f64, speed: f64 },
    Stop,
    Shutdown,
}

struct ActiveAudio {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Option<JoinHandle<()>>,
}

fn stop_audio(active: &mut Option<ActiveAudio>) {
    let Some(audio) = active.take() else {
        return;
    };
    audio.cancelled.store(true, Ordering::SeqCst);
    if let Ok(mut child) = audio.child.lock()
        && let Some(process) = child.as_mut()
    {
        let _ = process.kill();
    }
    if let Some(worker) = audio.worker {
        let _ = worker.join();
    }
}

pub struct AudioPlayer {
    commands: mpsc::Sender<AudioCommand>,
    worker: Option<JoinHandle<()>>,
}

impl AudioPlayer {
    pub fn new(path: PathBuf) -> Self {
        let (sender, commands) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("duck-video-audio".into())
            .spawn(move || audio_manager(path, commands))
            .ok();
        Self {
            commands: sender,
            worker,
        }
    }

    pub fn start(&self, position: f64, speed: f64) {
        let _ = self.commands.send(AudioCommand::Start { position, speed });
    }

    pub fn stop(&self) {
        let _ = self.commands.send(AudioCommand::Stop);
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        let _ = self.commands.send(AudioCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn audio_manager(path: PathBuf, commands: mpsc::Receiver<AudioCommand>) {
    let mut active: Option<ActiveAudio> = None;
    while let Ok(first) = commands.recv() {
        let mut batch = vec![first];
        while let Ok(next) = commands.try_recv() {
            batch.push(next);
            if batch.len() >= 32 {
                break;
            }
        }
        let mut pending: Option<(f64, f64)> = None;
        let mut quit = false;
        for command in batch {
            match command {
                AudioCommand::Start { position, speed } => pending = Some((position, speed)),
                AudioCommand::Stop => {
                    pending = None;
                    stop_audio(&mut active);
                }
                AudioCommand::Shutdown => {
                    quit = true;
                    break;
                }
            }
        }
        if quit {
            break;
        }
        if let Some((position, speed)) = pending {
            stop_audio(&mut active);
            active = Some(spawn_audio(path.clone(), position, speed));
        } else if active
            .as_ref()
            .and_then(|audio| audio.worker.as_ref())
            .is_some_and(|worker| worker.is_finished())
        {
            stop_audio(&mut active);
        }
    }
    stop_audio(&mut active);
}

fn spawn_audio(path: PathBuf, position: f64, speed: f64) -> ActiveAudio {
    let cancelled = Arc::new(AtomicBool::new(false));
    let child = Arc::new(Mutex::new(None));
    let worker_cancelled = cancelled.clone();
    let worker_child = child.clone();
    let worker = std::thread::Builder::new()
        .name("duck-video-audio-decode".into())
        .spawn(move || {
            let _ = play_audio(&path, position, speed, worker_cancelled, worker_child);
        })
        .ok();
    ActiveAudio {
        cancelled,
        child,
        worker,
    }
}

fn atempo_filter(speed: f64) -> Option<String> {
    let mut remaining = speed.clamp(0.25, 4.0);
    if (remaining - 1.0).abs() < 0.001 {
        return None;
    }
    let mut stages = Vec::new();
    while remaining < 0.5 {
        stages.push("atempo=0.5".to_owned());
        remaining /= 0.5;
    }
    while remaining > 2.0 {
        stages.push("atempo=2.0".to_owned());
        remaining /= 2.0;
    }
    if (remaining - 1.0).abs() >= 0.001 || stages.is_empty() {
        stages.push(format!("atempo={remaining:.6}"));
    }
    Some(stages.join(","))
}

fn play_audio(
    path: &Path,
    position: f64,
    speed: f64,
    cancelled: Arc<AtomicBool>,
    shared_child: Arc<Mutex<Option<Child>>>,
) -> Result<(), String> {
    let Ok(ffmpeg) = crate::video::find_tool("ffmpeg.exe") else {
        return Ok(());
    };
    let Some(mut wave) = WaveOut::open() else {
        return Ok(());
    };
    let mut command = Command::new(ffmpeg);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss"])
        .arg(format!("{position:.3}"))
        .arg("-i")
        .arg(path)
        .args(["-map", "0:a:0?", "-vn", "-sn", "-dn"]);
    if let Some(filter) = atempo_filter(speed) {
        command.args(["-af", &filter]);
    }
    command
        .args(["-f", "s16le", "-acodec", "pcm_s16le", "-ac", "2", "-ar", "48000", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return Ok(()),
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        return Ok(());
    };
    if let Ok(mut guard) = shared_child.lock() {
        *guard = Some(child);
    }
    if cancelled.load(Ordering::SeqCst) {
        stop_child(&shared_child);
        return Ok(());
    }

    let mut next = 0usize;
    'stream: loop {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let Some(index) = wave.free_slot(next, &cancelled) else {
            break;
        };
        next = (index + 1) % wave.slots.len();
        let slot = &mut wave.slots[index];
        let mut filled = 0usize;
        let mut eof = false;
        while filled < slot.data.len() {
            if cancelled.load(Ordering::SeqCst) {
                break 'stream;
            }
            match stdout.read(&mut slot.data[filled..]) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(count) => filled += count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    eof = true;
                    break;
                }
            }
        }
        if filled == 0 || !wave.queue(index, filled) {
            break;
        }
        if eof {
            break;
        }
    }
    if !cancelled.load(Ordering::SeqCst) {
        wave.drain(&cancelled);
    }
    stop_child(&shared_child);
    Ok(())
}

fn stop_child(shared_child: &Arc<Mutex<Option<Child>>>) {
    if let Ok(mut guard) = shared_child.lock()
        && let Some(mut child) = guard.take()
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_filter_covers_supported_speeds() {
        assert_eq!(atempo_filter(1.0), None);
        assert_eq!(atempo_filter(2.0).as_deref(), Some("atempo=2.000000"));
        assert_eq!(atempo_filter(0.5).as_deref(), Some("atempo=0.500000"));
        assert_eq!(
            atempo_filter(0.25).as_deref(),
            Some("atempo=0.5,atempo=0.500000")
        );
    }

    #[test]
    fn wave_out_accepts_silence() {
        let Some(mut wave) = WaveOut::open() else {
            eprintln!("skipping audio output test: no waveOut device");
            return;
        };
        let cancelled = AtomicBool::new(false);
        let index = wave.free_slot(0, &cancelled).expect("free audio slot");
        assert!(wave.queue(index, BUFFER_BYTES));
        wave.drain(&cancelled);
    }

    #[test]
    fn audio_player_starts_and_stops_cleanly() {
        let Ok(ffmpeg) = crate::video::find_tool("ffmpeg.exe") else {
            eprintln!("skipping audio player test: bundled FFmpeg is not installed");
            return;
        };
        let directory =
            std::env::temp_dir().join(format!("duck-image-audio-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let audio_path = directory.join("silence.m4a");
        let output = Command::new(ffmpeg)
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo",
                "-t",
                "2.0",
                "-c:a",
                "aac",
            ])
            .arg(&audio_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let started = std::time::Instant::now();
        let player = AudioPlayer::new(audio_path);
        player.start(0.0, 1.0);
        std::thread::sleep(Duration::from_millis(150));
        player.stop();
        player.start(0.5, 2.0);
        std::thread::sleep(Duration::from_millis(100));
        drop(player);
        assert!(started.elapsed() < Duration::from_secs(3));

        std::fs::remove_dir_all(directory).unwrap();
    }
}
