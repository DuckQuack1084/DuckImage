use crate::audio::AudioPlayer;
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use image::RgbaImage;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_DECODE_EDGE: u32 = 1920;
const MAX_STILL_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct VideoMetadata {
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: f64,
    pub codec: String,
    pub rotation: i32,
}

impl VideoMetadata {
    pub fn dimensions(&self) -> [f32; 2] {
        [self.width as f32, self.height as f32]
    }
}

#[derive(Debug, Deserialize)]
struct ProbeOutput {
    streams: Vec<ProbeStream>,
    #[serde(default)]
    format: ProbeFormat,
}

#[derive(Debug, Default, Deserialize)]
struct ProbeFormat {
    #[serde(default)]
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    width: u32,
    height: u32,
    #[serde(default)]
    duration: Option<String>,
    #[serde(default)]
    avg_frame_rate: Option<String>,
    #[serde(default)]
    r_frame_rate: Option<String>,
    #[serde(default)]
    codec_name: Option<String>,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    side_data_list: Vec<ProbeSideData>,
}

#[derive(Debug, Deserialize)]
struct ProbeSideData {
    #[serde(default)]
    rotation: Option<i32>,
}

pub fn probe(path: &Path) -> Result<VideoMetadata, String> {
    let ffprobe = find_tool("ffprobe.exe")?;
    let output = Command::new(ffprobe)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|error| format!("Could not start FFprobe: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let probe: ProbeOutput = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Could not read video information: {error}"))?;
    let stream = probe
        .streams
        .into_iter()
        .next()
        .ok_or("This file does not contain a supported video stream.")?;
    let rotation = stream
        .side_data_list
        .iter()
        .find_map(|data| data.rotation)
        .or_else(|| {
            stream
                .tags
                .get("rotate")
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0);
    let (width, height) = display_dimensions(stream.width, stream.height, rotation);
    let duration = stream
        .duration
        .as_deref()
        .or(probe.format.duration.as_deref())
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(0.0);
    let fps = stream
        .avg_frame_rate
        .as_deref()
        .or(stream.r_frame_rate.as_deref())
        .and_then(parse_rate)
        .filter(|value| *value > 0.0)
        .unwrap_or(30.0);
    Ok(VideoMetadata {
        width,
        height,
        duration,
        fps,
        codec: stream
            .codec_name
            .unwrap_or_else(|| "VIDEO".into())
            .to_uppercase(),
        rotation,
    })
}

fn parse_rate(value: &str) -> Option<f64> {
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.parse::<f64>().ok()?;
    let denominator = denominator.parse::<f64>().ok()?;
    (denominator > 0.0).then_some(numerator / denominator)
}

fn display_dimensions(width: u32, height: u32, rotation: i32) -> (u32, u32) {
    if rotation.rem_euclid(180) == 90 {
        (height, width)
    } else {
        (width, height)
    }
}

fn scaled_dimensions(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let largest = width.max(height);
    if largest <= max_edge || largest == 0 {
        return (width.max(1), height.max(1));
    }
    let ratio = max_edge as f64 / largest as f64;
    (
        ((width as f64 * ratio).round() as u32 / 2 * 2).max(2),
        ((height as f64 * ratio).round() as u32 / 2 * 2).max(2),
    )
}

fn orientation_filter(rotation: i32) -> Option<&'static str> {
    match rotation.rem_euclid(360) {
        90 => Some("transpose=clock"),
        180 => Some("hflip,vflip"),
        270 => Some("transpose=cclock"),
        _ => None,
    }
}

pub fn format_time(seconds: f64) -> String {
    let seconds = if seconds.is_finite() && seconds > 0.0 {
        seconds.round() as u64
    } else {
        0
    };
    let hours = seconds / 3600;
    let minutes = seconds % 3600 / 60;
    let remainder = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{remainder:02}")
    } else {
        format!("{minutes}:{remainder:02}")
    }
}

pub fn find_tool(name: &str) -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(executable) = std::env::current_exe() {
        let mut directory = executable.parent();
        for _ in 0..5 {
            if let Some(path) = directory {
                candidates.push(path.join("binaries").join(name));
                directory = path.parent();
            }
        }
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(name),
    );
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| {
            format!("{name} was not found. Keep it in the binaries folder next to Duck Image.")
        })
}

#[derive(Debug)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub image: Arc<ColorImage>,
}

impl VideoFrame {
    /// Returns the frame as raw RGBA bytes.
    pub fn rgba(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.width as usize * self.height as usize * 4);
        for pixel in &self.image.pixels {
            bytes.extend_from_slice(&pixel.to_srgba_unmultiplied());
        }
        bytes
    }
}

#[derive(Debug)]
pub enum VideoEvent {
    Frame { generation: u64, frame: VideoFrame },
    Ended { generation: u64 },
    Failed { generation: u64, message: String },
}

#[derive(Debug)]
enum DecodeCommand {
    Start {
        generation: u64,
        position: f64,
        speed: f64,
        one_frame: bool,
    },
    Stop,
    Shutdown,
}

struct ActiveDecode {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Option<JoinHandle<()>>,
}

fn stop_decode(active: &mut Option<ActiveDecode>) {
    let Some(decode) = active.take() else { return };
    decode.cancelled.store(true, Ordering::SeqCst);
    if let Ok(mut child) = decode.child.lock()
        && let Some(process) = child.as_mut()
    {
        let _ = process.kill();
    }
    if let Some(worker) = decode.worker {
        let _ = worker.join();
    }
}

pub struct VideoPlayer {
    pub metadata: VideoMetadata,
    pub position: f64,
    pub playing: bool,
    pub loop_playback: bool,
    pub speed: f64,
    pub texture: Option<TextureHandle>,
    pub latest_frame: Option<VideoFrame>,
    pending_frame: Option<VideoFrame>,
    pub error: Option<String>,
    commands: mpsc::Sender<DecodeCommand>,
    events: mpsc::Receiver<VideoEvent>,
    manager: Option<JoinHandle<()>>,
    audio: AudioPlayer,
    generation: u64,
    waiting_for_frame: bool,
    anchor: Option<Instant>,
    anchor_position: f64,
}

impl VideoPlayer {
    pub fn new(path: PathBuf, metadata: VideoMetadata) -> Self {
        let (command_sender, commands) = mpsc::channel();
        let (event_sender, events) = mpsc::sync_channel(2);
        let manager_path = path.clone();
        let audio = AudioPlayer::new(path);
        let manager = std::thread::Builder::new()
            .name("duck-video".into())
            .spawn(move || decode_manager(manager_path, commands, event_sender))
            .ok();
        let started = manager.is_some();
        let mut player = Self {
            metadata,
            position: 0.0,
            playing: false,
            loop_playback: false,
            speed: 1.0,
            texture: None,
            latest_frame: None,
            pending_frame: None,
            error: if started {
                None
            } else {
                Some("Could not start the video worker.".into())
            },
            commands: command_sender,
            events,
            manager,
            audio,
            generation: 0,
            waiting_for_frame: false,
            anchor: None,
            anchor_position: 0.0,
        };
        if started {
            player.seek(0.0);
        }
        player
    }

    pub fn current_position(&self) -> f64 {
        let position = self.anchor.map_or(self.position, |anchor| {
            self.anchor_position + anchor.elapsed().as_secs_f64() * self.speed
        });
        if self.metadata.duration > 0.0 {
            position.clamp(0.0, self.metadata.duration)
        } else {
            position.max(0.0)
        }
    }

    pub fn waiting_for_frame(&self) -> bool {
        self.waiting_for_frame
    }

    pub fn toggle_playback(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn play(&mut self) {
        if self.playing {
            return;
        }
        let mut position = self.current_position();
        if self.metadata.duration > 0.0 && position >= self.metadata.duration - 0.05 {
            position = 0.0;
        }
        self.position = position;
        self.anchor_position = position;
        self.anchor = Some(Instant::now());
        self.playing = true;
        self.start_decode(position, false);
    }

    pub fn pause(&mut self) {
        if !self.playing && self.anchor.is_none() {
            return;
        }
        self.position = self.current_position();
        self.playing = false;
        self.anchor = None;
        self.generation += 1;
        self.pending_frame = None;
        let _ = self.commands.send(DecodeCommand::Stop);
        self.audio.stop();
        self.waiting_for_frame = false;
    }

    pub fn seek(&mut self, position: f64) {
        self.position = if self.metadata.duration > 0.0 {
            position.clamp(0.0, self.metadata.duration)
        } else {
            position.max(0.0)
        };
        if self.playing {
            self.anchor_position = self.position;
            self.anchor = Some(Instant::now());
            self.start_decode(self.position, false);
        } else {
            self.generation += 1;
            let _ = self.commands.send(DecodeCommand::Stop);
            self.start_decode(self.position, true);
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(0.25, 2.0);
        if (speed - self.speed).abs() < 0.001 {
            return;
        }
        let position = self.current_position();
        self.speed = speed;
        self.seek(position);
    }

    pub fn step(&mut self, frames: i32) {
        let position = self.current_position() + frames as f64 / self.metadata.fps;
        self.pause();
        self.seek(position);
    }

    fn start_decode(&mut self, position: f64, one_frame: bool) {
        self.generation += 1;
        self.pending_frame = None;
        self.waiting_for_frame = true;
        self.error = None;
        if !one_frame {
            self.audio.start(position, self.speed);
        } else {
            self.audio.stop();
        }
        if self
            .commands
            .send(DecodeCommand::Start {
                generation: self.generation,
                position,
                speed: self.speed,
                one_frame,
            })
            .is_err()
        {
            self.audio.stop();
            self.anchor = None;
            self.error = Some("The video worker stopped unexpectedly.".into());
            self.playing = false;
        }
    }

    pub fn poll(&mut self, ctx: &Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                VideoEvent::Frame { generation, frame } if generation == self.generation => {
                    // Keep only the newest frame. Older queued frames are dropped
                    // before they reach the GPU, so slow frames do not pile up.
                    self.pending_frame = Some(frame);
                    self.waiting_for_frame = false;
                }
                VideoEvent::Ended { generation } if generation == self.generation => {
                    self.show_pending_frame(ctx);
                    self.waiting_for_frame = false;
                    if self.playing {
                        if self.loop_playback {
                            self.playing = false;
                            self.anchor = None;
                            self.position = 0.0;
                            self.play();
                        } else {
                            self.playing = false;
                            self.anchor = None;
                            self.audio.stop();
                            if self.metadata.duration > 0.0 {
                                self.position = self.metadata.duration;
                            }
                        }
                    } else {
                        self.anchor = None;
                    }
                }
                VideoEvent::Failed {
                    generation,
                    message,
                } if generation == self.generation => {
                    self.show_pending_frame(ctx);
                    self.error = Some(message);
                    self.playing = false;
                    self.anchor = None;
                    self.audio.stop();
                    self.waiting_for_frame = false;
                }
                _ => {}
            }
        }
        self.show_pending_frame(ctx);
        if self.playing {
            self.position = self.current_position();
        }
    }

    /// Uploads the newest decoded frame to the GPU, if there is one.
    fn show_pending_frame(&mut self, ctx: &Context) {
        let Some(frame) = self.pending_frame.take() else {
            return;
        };
        let image = frame.image.clone();
        if let Some(texture) = self.texture.as_mut() {
            texture.set(image, TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture(
                "duck-video-frame",
                image,
                TextureOptions::LINEAR,
            ));
        }
        self.latest_frame = Some(frame);
    }

    pub fn export_png(&self, path: &Path) -> Result<(), String> {
        let frame = self
            .latest_frame
            .as_ref()
            .ok_or("No video frame is available yet.")?;
        let image = RgbaImage::from_raw(frame.width, frame.height, frame.rgba())
            .ok_or("Could not prepare the video frame.")?;
        image.save(path).map_err(|error| error.to_string())
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.audio.stop();
        let _ = self.commands.send(DecodeCommand::Shutdown);
        if let Some(manager) = self.manager.take() {
            let _ = manager.join();
        }
    }
}

fn decode_manager(
    path: PathBuf,
    commands: mpsc::Receiver<DecodeCommand>,
    events: mpsc::SyncSender<VideoEvent>,
) {
    let mut active: Option<ActiveDecode> = None;
    let mut metadata: Option<VideoMetadata> = None;
    while let Ok(first) = commands.recv() {
        // Take every command that is already queued. Fast seeks then start only
        // the newest decoder, not one FFmpeg process for each slider step.
        let mut batch = vec![first];
        while let Ok(next) = commands.try_recv() {
            batch.push(next);
            if batch.len() >= 64 {
                break;
            }
        }
        let mut pending: Option<(u64, f64, f64, bool)> = None;
        let mut quit = false;
        for command in batch {
            match command {
                DecodeCommand::Start {
                    generation,
                    position,
                    speed,
                    one_frame,
                } => pending = Some((generation, position, speed, one_frame)),
                DecodeCommand::Stop => {
                    pending = None;
                    stop_decode(&mut active);
                }
                DecodeCommand::Shutdown => {
                    quit = true;
                    break;
                }
            }
        }
        if quit {
            break;
        }
        let Some((generation, position, speed, one_frame)) = pending else {
            continue;
        };
        stop_decode(&mut active);
        let info = match metadata.clone() {
            Some(info) => info,
            None => match probe(&path) {
                Ok(info) => {
                    metadata = Some(info.clone());
                    info
                }
                Err(message) => {
                    let never = AtomicBool::new(false);
                    let _ = send_event(
                        &events,
                        &never,
                        VideoEvent::Failed { generation, message },
                    );
                    continue;
                }
            },
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(None));
        let decoder_path = path.clone();
        let decoder_info = info;
        let decoder_cancelled = cancelled.clone();
        let decoder_child = child.clone();
        let decoder_events = events.clone();
        match std::thread::Builder::new()
            .name("duck-video-decode".into())
            .spawn(move || {
                if let Err(message) = decode_video(
                    &decoder_path,
                    &decoder_info,
                    position,
                    speed,
                    one_frame,
                    generation,
                    decoder_cancelled.clone(),
                    decoder_child,
                    &decoder_events,
                ) && !decoder_cancelled.load(Ordering::SeqCst)
                {
                    let _ = send_event(
                        &decoder_events,
                        &decoder_cancelled,
                        VideoEvent::Failed {
                            generation,
                            message,
                        },
                    );
                }
            }) {
            Ok(worker) => {
                active = Some(ActiveDecode {
                    cancelled,
                    child,
                    worker: Some(worker),
                });
            }
            Err(error) => {
                let never = AtomicBool::new(false);
                let _ = send_event(
                    &events,
                    &never,
                    VideoEvent::Failed {
                        generation,
                        message: format!("Could not start the video decoder: {error}"),
                    },
                );
            }
        }
    }
    stop_decode(&mut active);
}

fn send_event(
    events: &mpsc::SyncSender<VideoEvent>,
    cancelled: &AtomicBool,
    mut event: VideoEvent,
) -> bool {
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return false;
        }
        match events.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Full(returned)) => {
                event = returned;
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_video(
    path: &Path,
    metadata: &VideoMetadata,
    position: f64,
    speed: f64,
    one_frame: bool,
    generation: u64,
    cancelled: Arc<AtomicBool>,
    shared_child: Arc<Mutex<Option<Child>>>,
    events: &mpsc::SyncSender<VideoEvent>,
) -> Result<(), String> {
    let ffmpeg = find_tool("ffmpeg.exe")?;
    let (width, height) = scaled_dimensions(metadata.width, metadata.height, MAX_DECODE_EDGE);
    let mut filters = Vec::new();
    if let Some(orientation) = orientation_filter(metadata.rotation) {
        filters.push(orientation.to_owned());
    }
    if (width, height) != (metadata.width, metadata.height) {
        filters.push(format!("scale={width}:{height}"));
    }
    // Showinfo writes each frame's timestamp to stderr. The decoder thread
    // uses those timestamps to pace frames to real time (and to the selected
    // playback speed) instead of showing them as fast as FFmpeg can decode.
    filters.push("showinfo=checksum=0".to_owned());
    let mut command = Command::new(ffmpeg);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-hide_banner",
            "-loglevel",
            "info",
            "-nostdin",
            "-threads",
            "4",
            "-noautorotate",
            "-ss",
        ])
        .arg(format!("{position:.3}"))
        .arg("-i")
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
        .arg(filters.join(","))
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgba"]);
    if one_frame {
        command.args(["-frames:v", "1"]);
    }
    command
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start FFmpeg: {error}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("Could not open the FFmpeg video stream.")?;
    let stderr = child.stderr.take();
    {
        let mut guard = shared_child
            .lock()
            .map_err(|_| "Video process lock failed.")?;
        *guard = Some(child);
    }
    let (pts_sender, pts_receiver) = mpsc::channel::<f64>();
    if let Some(stderr) = stderr {
        let _ = std::thread::Builder::new()
            .name("duck-video-info".into())
            .spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if let Some(pts) = parse_showinfo_pts(&line)
                                && pts_sender.send(pts).is_err()
                            {
                                break;
                            }
                        }
                    }
                }
            });
    }
    if cancelled.load(Ordering::SeqCst) {
        return Ok(());
    }
    let frame_size = width as usize * height as usize * 4;
    let mut buffer = vec![0_u8; frame_size];
    let mut frame_index = 0_u64;
    let mut first_pts: Option<f64> = None;
    let mut epoch: Option<Instant> = None;
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(());
        }
        if let Err(error) = stdout.read_exact(&mut buffer) {
            if error.kind() == std::io::ErrorKind::UnexpectedEof
                && !cancelled.load(Ordering::SeqCst)
            {
                let _ = send_event(events, &cancelled, VideoEvent::Ended { generation });
                return Ok(());
            }
            return Err(format!("Could not read the decoded video: {error}"));
        }
        if !one_frame {
            let pts = pts_receiver
                .recv_timeout(Duration::from_millis(250))
                .unwrap_or(frame_index as f64 / metadata.fps.max(1.0));
            let start = *first_pts.get_or_insert(pts);
            let start_time = *epoch.get_or_insert_with(Instant::now);
            let offset = (pts - start).max(0.0) / speed.max(0.01);
            let deadline = start_time + Duration::from_secs_f64(offset);
            if !wait_until(deadline, &cancelled) {
                return Ok(());
            }
        }
        if !send_event(
            events,
            &cancelled,
            VideoEvent::Frame {
                generation,
                frame: VideoFrame {
                    width,
                    height,
                    // Convert to GPU pixels here, off the UI thread.
                    image: Arc::new(ColorImage::new(
                        [width as usize, height as usize],
                        buffer
                            .chunks_exact(4)
                            .map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
                            .collect(),
                    )),
                },
            },
        ) {
            return Ok(());
        }
        if one_frame {
            let _ = send_event(events, &cancelled, VideoEvent::Ended { generation });
            return Ok(());
        }
        frame_index += 1;
    }
}

/// Extracts the output timestamp from an FFmpeg `showinfo` log line.
fn parse_showinfo_pts(line: &str) -> Option<f64> {
    if !line.contains("Parsed_showinfo") {
        return None;
    }
    let start = line.find("pts_time:")? + "pts_time:".len();
    let rest = &line[start..];
    let end = rest
        .find(|character: char| character.is_whitespace())
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

/// Sleeps until `deadline`, waking periodically so cancellation stays responsive.
fn wait_until(deadline: Instant, cancelled: &AtomicBool) -> bool {
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(4)));
    }
}

pub fn decode_thumbnail(path: &Path, max_width: u32, max_height: u32) -> Result<RgbaImage, String> {
    let metadata = probe(path)?;
    let (width, height) =
        scaled_dimensions(metadata.width, metadata.height, max_width.max(max_height));
    let ratio = (max_width as f64 / width as f64).min(max_height as f64 / height as f64);
    let (width, height) = (
        ((width as f64 * ratio).round() as u32 / 2 * 2).max(2),
        ((height as f64 * ratio).round() as u32 / 2 * 2).max(2),
    );
    let seek = if metadata.duration > 1.0 { 1.0 } else { 0.0 };
    let mut filters = Vec::new();
    if let Some(orientation) = orientation_filter(metadata.rotation) {
        filters.push(orientation.to_owned());
    }
    filters.push(format!("scale={width}:{height}"));
    let ffmpeg = find_tool("ffmpeg.exe")?;
    let output = Command::new(ffmpeg)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-noautorotate",
            "-ss",
        ])
        .arg(format!("{seek:.3}"))
        .arg("-i")
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-frames:v", "1", "-vf"])
        .arg(filters.join(","))
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .output()
        .map_err(|error| format!("Could not create a video preview: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    RgbaImage::from_raw(width, height, output.stdout)
        .ok_or_else(|| "Could not read the video preview.".into())
}

/// Decodes the first frame of a still image that the bundled `image` codecs do not
/// support (AVIF, HEIC, JPEG 2000, PSD, PCX, and friends) through FFmpeg.
pub fn decode_image_still(path: &Path) -> Result<RgbaImage, String> {
    decode_image_frame(path, None)
}

/// Fast downscaled decode of a still image for gallery thumbnails.
pub fn decode_image_thumbnail(
    path: &Path,
    max_width: u32,
    max_height: u32,
) -> Result<RgbaImage, String> {
    decode_image_frame(path, Some((max_width, max_height)))
}

fn decode_image_frame(path: &Path, fit: Option<(u32, u32)>) -> Result<RgbaImage, String> {
    let metadata = probe(path)?;
    let (mut width, mut height) = (metadata.width, metadata.height);
    if width == 0 || height == 0 {
        return Err("This image has no visible pixels.".into());
    }
    if u64::from(width) * u64::from(height) * 4 > MAX_STILL_BYTES {
        return Err(
            "This image is too large for smooth viewing (maximum 512 MB of pixels).".into(),
        );
    }
    let mut filters = Vec::new();
    if let Some(orientation) = orientation_filter(metadata.rotation) {
        filters.push(orientation.to_owned());
    }
    if let Some((max_width, max_height)) = fit {
        let ratio = (f64::from(max_width) / f64::from(width))
            .min(f64::from(max_height) / f64::from(height))
            .min(1.0);
        width = ((f64::from(width) * ratio).round() as u32 / 2 * 2).max(2);
        height = ((f64::from(height) * ratio).round() as u32 / 2 * 2).max(2);
        filters.push(format!("scale={width}:{height}"));
    }
    let ffmpeg = find_tool("ffmpeg.exe")?;
    let mut command = Command::new(ffmpeg);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-noautorotate",
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
        ]);
    if !filters.is_empty() {
        command.args(["-vf"]).arg(filters.join(","));
    }
    command.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    let output = command
        .output()
        .map_err(|error| format!("Could not start FFmpeg: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if message.is_empty() {
            "Could not decode this image.".into()
        } else {
            message
        });
    }
    if output.stdout.len() != width as usize * height as usize * 4 {
        return Err("Could not read the decoded image.".into());
    }
    RgbaImage::from_raw(width, height, output.stdout)
        .ok_or_else(|| "Could not read the decoded image.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_frame_queue_can_be_cancelled() {
        let (sender, receiver) = mpsc::sync_channel(0);
        let cancelled = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let worker_finished = finished.clone();
        let worker = std::thread::Builder::new()
            .name("duck-video-cancel-test".into())
            .spawn(move || {
                send_event(
                    &sender,
                    &worker_cancelled,
                    VideoEvent::Ended { generation: 1 },
                );
                worker_finished.store(true, Ordering::SeqCst);
            })
            .unwrap();

        std::thread::sleep(Duration::from_millis(30));
        assert!(!finished.load(Ordering::SeqCst));
        cancelled.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !finished.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(finished.load(Ordering::SeqCst));
        worker.join().unwrap();
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn parses_frame_rates_and_times() {
        let rate = parse_rate("30000/1001").expect("valid frame rate");
        assert!((rate - 29.970_029_970_029_966).abs() < 1e-12);
        assert_eq!(parse_rate("0/0"), None);
        assert_eq!(format_time(65.4), "1:05");
        assert_eq!(format_time(3661.0), "1:01:01");
    }

    #[test]
    fn parses_showinfo_timestamps() {
        let line = "[Parsed_showinfo_0 @ 00000279a095df40] n:   1 pts:    512 pts_time:0.0333333 duration:    512 fmt:yuv420p s:320x240";
        assert!((parse_showinfo_pts(line).unwrap() - 0.0333333).abs() < 1e-9);
        let config = "[Parsed_showinfo_0 @ 00000279a095df40] config in time_base: 1/15360, frame_rate: 30/1";
        assert_eq!(parse_showinfo_pts(config), None);
    }

    #[test]
    fn paces_video_decoding_to_realtime() {
        let Ok(ffmpeg) = find_tool("ffmpeg.exe") else {
            eprintln!("skipping video pacing test: bundled FFmpeg is not installed");
            return;
        };
        if find_tool("ffprobe.exe").is_err() {
            eprintln!("skipping video pacing test: bundled FFprobe is not installed");
            return;
        }
        let directory =
            std::env::temp_dir().join(format!("duck-image-pacing-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let video_path = directory.join("paced.mp4");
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
                "testsrc=size=64x48:rate=20",
                "-t",
                "1.0",
                "-c:v",
                "mpeg4",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let metadata = probe(&video_path).unwrap();
        let (events, received) = mpsc::sync_channel(64);
        let cancelled = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(None));
        let started = Instant::now();
        decode_video(
            &video_path,
            &metadata,
            0.0,
            1.0,
            false,
            1,
            cancelled,
            child,
            &events,
        )
        .unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed.as_secs_f64() >= 0.8 && elapsed.as_secs_f64() < 2.5,
            "1s video should be paced to real time, took {elapsed:?}"
        );

        let mut frames = 0;
        let mut ended = false;
        while let Ok(event) = received.try_recv() {
            match event {
                VideoEvent::Frame { generation, .. } if generation == 1 => frames += 1,
                VideoEvent::Ended { generation } if generation == 1 => ended = true,
                other => panic!("unexpected video event: {other:?}"),
            }
        }
        assert_eq!(frames, 20);
        assert!(ended);

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn swaps_rotated_dimensions() {
        assert_eq!(display_dimensions(1920, 1080, 90), (1080, 1920));
        assert_eq!(display_dimensions(1920, 1080, 0), (1920, 1080));
        let (width, height) = scaled_dimensions(3840, 2160, 1920);
        assert_eq!((width, height), (1920, 1080));
    }

    #[test]
    fn probes_and_decodes_bundled_video() {
        let Ok(ffmpeg) = find_tool("ffmpeg.exe") else {
            eprintln!("skipping video decode test: bundled FFmpeg is not installed");
            return;
        };
        if find_tool("ffprobe.exe").is_err() {
            eprintln!("skipping video decode test: bundled FFprobe is not installed");
            return;
        }
        let directory =
            std::env::temp_dir().join(format!("duck-image-video-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let video_path = directory.join("sample.mp4");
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
                "testsrc=size=64x48:rate=10",
                "-t",
                "1.0",
                "-c:v",
                "mpeg4",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let metadata = probe(&video_path).unwrap();
        assert_eq!((metadata.width, metadata.height), (64, 48));
        assert!((metadata.duration - 1.0).abs() < 0.05);
        assert!((metadata.fps - 10.0).abs() < 0.01);

        let thumbnail = decode_thumbnail(&video_path, 32, 32).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (32, 24));

        let (events, received) = mpsc::sync_channel(4);
        let cancelled = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(None));
        decode_video(
            &video_path,
            &metadata,
            0.0,
            1.0,
            true,
            1,
            cancelled,
            child.clone(),
            &events,
        )
        .unwrap();
        match received.recv().unwrap() {
            VideoEvent::Frame { generation, frame } => {
                assert_eq!(generation, 1);
                assert_eq!((frame.width, frame.height), (64, 48));
                assert_eq!(frame.image.size, [64, 48]);
                assert_eq!(frame.image.pixels.len(), 64 * 48);
                assert_eq!(frame.rgba().len(), 64 * 48 * 4);
            }
            other => panic!("expected a decoded frame, got {other:?}"),
        }
        assert!(matches!(
            received.recv().unwrap(),
            VideoEvent::Ended { generation: 1 }
        ));
        if let Ok(mut guard) = child.lock()
            && let Some(mut process) = guard.take()
        {
            let _ = process.kill();
            let _ = process.wait();
        }

        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn decodes_ffmpeg_backed_still_and_thumbnail() {
        let Ok(ffmpeg) = find_tool("ffmpeg.exe") else {
            eprintln!("skipping FFmpeg still test: bundled FFmpeg is not installed");
            return;
        };
        if find_tool("ffprobe.exe").is_err() {
            eprintln!("skipping FFmpeg still test: bundled FFprobe is not installed");
            return;
        }
        let directory =
            std::env::temp_dir().join(format!("duck-image-still-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let avif_path = directory.join("sample.avif");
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
                "testsrc=size=80x60:rate=1",
                "-frames:v",
                "1",
                "-c:v",
                "libaom-av1",
                "-still-picture",
                "1",
            ])
            .arg(&avif_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let metadata = probe(&avif_path).unwrap();
        assert_eq!((metadata.width, metadata.height), (80, 60));
        let still = decode_image_still(&avif_path).unwrap();
        assert_eq!((still.width(), still.height()), (80, 60));

        let thumbnail = decode_image_thumbnail(&avif_path, 32, 32).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (32, 24));

        let broken = directory.join("broken.avif");
        std::fs::write(&broken, b"not an image").unwrap();
        assert!(decode_image_still(&broken).is_err());

        std::fs::remove_dir_all(directory).unwrap();
    }
}
