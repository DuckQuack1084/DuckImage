use crate::library::{self, MediaKind, classify};
use crate::video::{self, VideoMetadata, VideoPlayer};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, ImageDecoder, ImageFormat, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

const MAX_IMAGE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ANIMATION_FRAMES: usize = 1200;
const MAX_ANIMATION_BYTES: u64 = 512 * 1024 * 1024;
/// Large stills are uploaded to the GPU and their CPU buffer is released. The
/// file is decoded again only when the user copies, exports, or resizes it.
const MAX_RETAINED_PIXELS: u64 = 8_000_000;

#[derive(Debug)]
pub enum DecodedMedia {
    Still {
        format: String,
        pixels: RgbaImage,
    },
    Animated {
        format: String,
        frames: Vec<AnimationFrame>,
    },
    Video {
        path: PathBuf,
        metadata: VideoMetadata,
    },
}

#[derive(Debug, Clone)]
pub struct AnimationFrame {
    pub pixels: RgbaImage,
    pub delay: f32,
}

pub enum LoadedMedia {
    Still {
        format: String,
        size: [u32; 2],
        pixels: Option<RgbaImage>,
        source_path: PathBuf,
        texture: TextureHandle,
    },
    Animated {
        format: String,
        frames: Vec<AnimationFrame>,
        frame_index: usize,
        elapsed: f32,
        playing: bool,
        loop_playback: bool,
        texture: TextureHandle,
    },
    Video(VideoPlayer),
}

impl LoadedMedia {
    pub fn new(decoded: DecodedMedia, source_path: &Path, ctx: &Context) -> Self {
        match decoded {
            DecodedMedia::Still { format, pixels } => {
                let size = [pixels.width(), pixels.height()];
                let texture = ctx.load_texture(
                    "duck-still-image",
                    ColorImage::from_rgba_unmultiplied(
                        [size[0] as usize, size[1] as usize],
                        pixels.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                );
                let pixels = should_retain_pixels(size).then_some(pixels);
                Self::Still {
                    format,
                    size,
                    pixels,
                    source_path: source_path.to_path_buf(),
                    texture,
                }
            }
            DecodedMedia::Animated { format, frames } => {
                let first = frames.first().expect("Animated media always has a frame");
                let texture = ctx.load_texture(
                    "duck-animation-frame",
                    ColorImage::from_rgba_unmultiplied(
                        [
                            first.pixels.width() as usize,
                            first.pixels.height() as usize,
                        ],
                        first.pixels.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                );
                Self::Animated {
                    format,
                    frames,
                    frame_index: 0,
                    elapsed: 0.0,
                    playing: true,
                    loop_playback: true,
                    texture,
                }
            }
            DecodedMedia::Video { path, metadata } => Self::Video(VideoPlayer::new(path, metadata)),
        }
    }

    pub fn sample_pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        match self {
            Self::Still { pixels, .. } => {
                let pixels = pixels.as_ref()?;
                if x < pixels.width() && y < pixels.height() {
                    Some(pixels.get_pixel(x, y).0)
                } else {
                    None
                }
            }
            Self::Animated {
                frames,
                frame_index,
                ..
            } => frames.get(*frame_index).and_then(|frame| {
                if x < frame.pixels.width() && y < frame.pixels.height() {
                    Some(frame.pixels.get_pixel(x, y).0)
                } else {
                    None
                }
            }),
            Self::Video(_) => None,
        }
    }

    pub fn dimensions(&self) -> [f32; 2] {
        match self {
            Self::Still { size, .. } => [size[0] as f32, size[1] as f32],
            Self::Animated { frames, .. } => {
                let image = &frames[0].pixels;
                [image.width() as f32, image.height() as f32]
            }
            Self::Video(player) => player.metadata.dimensions(),
        }
    }

    /// The texture to draw for this media, if the first frame is ready.
    pub fn texture(&self) -> Option<&TextureHandle> {
        match self {
            Self::Still { texture, .. } | Self::Animated { texture, .. } => Some(texture),
            Self::Video(player) => player.texture.as_ref(),
        }
    }

    /// True while a video waits for its next decoded frame.
    pub fn waiting_for_video_frame(&self) -> bool {
        match self {
            Self::Video(player) => player.waiting_for_frame(),
            _ => false,
        }
    }

    pub fn kind(&self) -> MediaKind {
        match self {
            Self::Still { .. } => MediaKind::Image,
            Self::Animated { .. } => MediaKind::AnimatedImage,
            Self::Video(_) => MediaKind::Video,
        }
    }

    pub fn format_label(&self) -> String {
        match self {
            Self::Still { format, .. } => format.clone(),
            Self::Animated { format, .. } => format.clone(),
            Self::Video(player) => player.metadata.codec.clone(),
        }
    }

    pub fn duration(&self) -> f32 {
        match self {
            Self::Animated { frames, .. } => frames.iter().map(|frame| frame.delay).sum(),
            Self::Video(player) => player.metadata.duration as f32,
            Self::Still { .. } => 0.0,
        }
    }

    pub fn poll(&mut self, ctx: &Context, delta: f32) {
        match self {
            Self::Still { .. } => {}
            Self::Animated {
                frames,
                frame_index,
                elapsed,
                playing,
                loop_playback: looped,
                texture,
                ..
            } => {
                if !*playing || frames.is_empty() {
                    return;
                }
                *elapsed += delta.min(0.25);
                let mut changed = false;
                let mut advances = 0;
                while *elapsed >= frames[*frame_index].delay && advances < 20 {
                    *elapsed -= frames[*frame_index].delay;
                    if *frame_index + 1 >= frames.len() && !*looped {
                        *frame_index = frames.len() - 1;
                        *playing = false;
                        *elapsed = 0.0;
                        changed = true;
                        break;
                    }
                    *frame_index = (*frame_index + 1) % frames.len();
                    changed = true;
                    advances += 1;
                }
                if changed {
                    let frame = &frames[*frame_index];
                    texture.set(
                        ColorImage::from_rgba_unmultiplied(
                            [
                                frame.pixels.width() as usize,
                                frame.pixels.height() as usize,
                            ],
                            frame.pixels.as_raw(),
                        ),
                        TextureOptions::LINEAR,
                    );
                }
            }
            Self::Video(player) => player.poll(ctx),
        }
    }

    pub fn toggle_playback(&mut self) {
        match self {
            Self::Animated { playing, .. } => *playing = !*playing,
            Self::Video(player) => player.toggle_playback(),
            Self::Still { .. } => {}
        }
    }

    pub fn is_playing(&self) -> bool {
        match self {
            Self::Animated { playing, .. } => *playing,
            Self::Video(player) => player.playing,
            Self::Still { .. } => false,
        }
    }

    pub fn set_loop(&mut self, loop_playback: bool) {
        match self {
            Self::Animated {
                loop_playback: looped,
                ..
            } => *looped = loop_playback,
            Self::Video(player) => player.loop_playback = loop_playback,
            Self::Still { .. } => {}
        }
    }

    pub fn loop_playback(&self) -> bool {
        match self {
            Self::Animated { loop_playback, .. } => *loop_playback,
            Self::Video(player) => player.loop_playback,
            Self::Still { .. } => false,
        }
    }

    /// Playback progress in 0..=1 for animated images and videos.
    pub fn progress(&self) -> Option<f32> {
        match self {
            Self::Animated {
                frames, frame_index, ..
            } => {
                if frames.len() <= 1 {
                    Some(0.0)
                } else {
                    Some(*frame_index as f32 / (frames.len() - 1) as f32)
                }
            }
            Self::Video(player) => {
                if player.metadata.duration > 0.0 {
                    Some((player.current_position() / player.metadata.duration) as f32)
                } else {
                    Some(0.0)
                }
            }
            Self::Still { .. } => None,
        }
    }

    /// Jump to a fraction of the animation/video timeline.
    pub fn seek_fraction(&mut self, fraction: f32) {
        let fraction = fraction.clamp(0.0, 1.0);
        match self {
            Self::Animated {
                frames,
                frame_index,
                elapsed,
                texture,
                ..
            } => {
                if frames.is_empty() {
                    return;
                }
                let index = ((frames.len() - 1) as f32 * fraction).round() as usize;
                if index != *frame_index {
                    *frame_index = index;
                    let frame = &frames[index];
                    texture.set(
                        ColorImage::from_rgba_unmultiplied(
                            [
                                frame.pixels.width() as usize,
                                frame.pixels.height() as usize,
                            ],
                            frame.pixels.as_raw(),
                        ),
                        TextureOptions::LINEAR,
                    );
                }
                *elapsed = 0.0;
            }
            Self::Video(player) => {
                let position = player.metadata.duration * fraction as f64;
                player.pause();
                player.seek(position);
            }
            Self::Still { .. } => {}
        }
    }

    /// Step one animation frame or video frame, pausing playback.
    pub fn step_frame(&mut self, delta: i32) {
        match self {
            Self::Animated {
                frames,
                frame_index,
                elapsed,
                playing,
                texture,
                ..
            } => {
                if frames.is_empty() {
                    return;
                }
                *playing = false;
                *elapsed = 0.0;
                let index = (*frame_index as i32 + delta).rem_euclid(frames.len() as i32) as usize;
                *frame_index = index;
                let frame = &frames[index];
                texture.set(
                    ColorImage::from_rgba_unmultiplied(
                        [frame.pixels.width() as usize, frame.pixels.height() as usize],
                        frame.pixels.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                );
            }
            Self::Video(player) => player.step(delta),
            Self::Still { .. } => {}
        }
    }

    pub fn frame_description(&self) -> Option<String> {
        match self {
            Self::Animated {
                frames,
                frame_index,
                ..
            } => Some(format!("Frame {} / {}", frame_index + 1, frames.len())),
            Self::Video(player) => Some(video::format_time(player.current_position())),
            Self::Still { .. } => None,
        }
    }

    /// True when the current frame is ready to copy or export.
    pub fn has_frame(&self) -> bool {
        match self {
            Self::Still { .. } => true,
            Self::Animated { frames, .. } => !frames.is_empty(),
            Self::Video(player) => player.latest_frame.is_some(),
        }
    }

    pub fn copy_pixels(&self) -> Result<(u32, u32, Vec<u8>), String> {
        match self {
            Self::Still {
                pixels,
                source_path,
                ..
            } => match pixels {
                Some(pixels) => Ok((pixels.width(), pixels.height(), pixels.as_raw().clone())),
                None => reload_still_pixels(source_path),
            },
            Self::Animated {
                frames,
                frame_index,
                ..
            } => {
                let image = &frames[*frame_index].pixels;
                Ok((image.width(), image.height(), image.as_raw().clone()))
            }
            Self::Video(player) => player
                .latest_frame
                .as_ref()
                .map(|frame| (frame.width, frame.height, frame.rgba()))
                .ok_or_else(|| "Wait for the first frame before copying or exporting.".into()),
        }
    }

    pub fn export_png(&self, path: &Path) -> Result<(), String> {
        match self {
            Self::Video(player) => player.export_png(path),
            _ => {
                let (width, height, pixels) = self.copy_pixels()?;
                let image = RgbaImage::from_raw(width, height, pixels)
                    .ok_or("Could not prepare this frame for export.")?;
                image.save(path).map_err(|error| error.to_string())
            }
        }
    }
}

fn should_retain_pixels(size: [u32; 2]) -> bool {
    u64::from(size[0]) * u64::from(size[1]) <= MAX_RETAINED_PIXELS
}

/// Decodes a still again when its CPU pixel buffer was released after upload.
fn reload_still_pixels(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    match load(path)? {
        DecodedMedia::Still { pixels, .. } => {
            Ok((pixels.width(), pixels.height(), pixels.into_raw()))
        }
        _ => Err("This file is no longer a still image. Reopen it to refresh.".into()),
    }
}

pub fn load(path: &Path) -> Result<DecodedMedia, String> {
    match classify(path) {
        Some(MediaKind::AnimatedImage | MediaKind::Image) => load_image(path),
        Some(MediaKind::Video) => Ok(DecodedMedia::Video {
            path: path.to_path_buf(),
            metadata: video::probe(path)?,
        }),
        None => Err("Duck Image does not recognize this file type.".into()),
    }
}

fn load_image(path: &Path) -> Result<DecodedMedia, String> {
    match library::extension(path).as_deref() {
        Some("gif") => return load_gif(path),
        Some("apng") | Some("png") => {
            if is_apng(path)? {
                return load_apng(path);
            }
        }
        Some("webp") => {
            if is_animated_webp(path)? {
                return load_animated_webp(path);
            }
        }
        _ => {}
    }
    if library::uses_ffmpeg_image(path) {
        return load_ffmpeg_still(path);
    }
    load_still(path)
}

fn is_apng(path: &Path) -> Result<bool, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("Could not open this image: {error}"))?
        .with_guessed_format()
        .map_err(|error| format!("Could not identify the image: {error}"))?;
    if reader.format() != Some(ImageFormat::Png) {
        return Ok(false);
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = PngDecoder::new(BufReader::new(file))
        .map_err(|error| format!("Could not open this PNG: {error}"))?;
    decoder
        .is_apng()
        .map_err(|error| format!("Could not read this PNG: {error}"))
}

fn is_animated_webp(path: &Path) -> Result<bool, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("Could not open this image: {error}"))?
        .with_guessed_format()
        .map_err(|error| format!("Could not identify the image: {error}"))?;
    if reader.format() != Some(ImageFormat::WebP) {
        return Ok(false);
    }
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = WebPDecoder::new(BufReader::new(file))
        .map_err(|error| format!("Could not open this WebP: {error}"))?;
    Ok(decoder.has_animation())
}

fn load_still(path: &Path) -> Result<DecodedMedia, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("Could not open this image: {error}"))?
        .with_guessed_format()
        .map_err(|error| format!("Could not identify the image: {error}"))?;
    let format = reader.format().unwrap_or(ImageFormat::Png);
    let image = reader
        .decode()
        .map_err(|error| format!("Could not decode this image: {error}"))?;
    let width = image.width();
    let height = image.height();
    if u64::from(width) * u64::from(height) * 4 > MAX_IMAGE_BYTES {
        return Err(
            "This image is too large for smooth viewing (maximum 512 MB of pixels).".into(),
        );
    }
    Ok(DecodedMedia::Still {
        format: image_format_name(format).into(),
        pixels: image.to_rgba8(),
    })
}

fn load_ffmpeg_still(path: &Path) -> Result<DecodedMedia, String> {
    let pixels = video::decode_image_still(path)?;
    Ok(DecodedMedia::Still {
        format: ffmpeg_format_name(path).into(),
        pixels,
    })
}

fn load_gif(path: &Path) -> Result<DecodedMedia, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = GifDecoder::new(BufReader::new(file))
        .map_err(|error| format!("Could not open this GIF: {error}"))?;
    let dimensions = decoder.dimensions();
    collect_animation(decoder, dimensions, "GIF")
}

fn load_apng(path: &Path) -> Result<DecodedMedia, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = PngDecoder::new(BufReader::new(file))
        .map_err(|error| format!("Could not open this APNG: {error}"))?;
    let dimensions = decoder.dimensions();
    let decoder = decoder
        .apng()
        .map_err(|error| format!("Could not read this APNG: {error}"))?;
    collect_animation(decoder, dimensions, "APNG")
}

fn load_animated_webp(path: &Path) -> Result<DecodedMedia, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = WebPDecoder::new(BufReader::new(file))
        .map_err(|error| format!("Could not open this WebP: {error}"))?;
    let dimensions = decoder.dimensions();
    collect_animation(decoder, dimensions, "Animated WebP")
}

fn collect_animation<'a, D>(
    decoder: D,
    (canvas_width, canvas_height): (u32, u32),
    format: &'static str,
) -> Result<DecodedMedia, String>
where
    D: AnimationDecoder<'a>,
{
    if u64::from(canvas_width) * u64::from(canvas_height) * 4 > MAX_ANIMATION_BYTES {
        return Err(
            "This animation is too large for smooth playback (maximum 512 MB of frames).".into(),
        );
    }
    let mut frames = Vec::new();
    let mut total_bytes = 0_u64;
    for frame in decoder.into_frames() {
        let frame =
            frame.map_err(|error| format!("Could not decode an animation frame: {error}"))?;
        if frames.len() >= MAX_ANIMATION_FRAMES {
            return Err(
                "This animation has too many frames for smooth playback (maximum 1,200).".into(),
            );
        }
        let buffer = frame.buffer();
        total_bytes += u64::from(buffer.width()) * u64::from(buffer.height()) * 4;
        if total_bytes > MAX_ANIMATION_BYTES {
            return Err(
                "This animation is too large for smooth playback (maximum 512 MB of frames)."
                    .into(),
            );
        }
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let delay = if denominator == 0 {
            0.1
        } else {
            (numerator as f32 / denominator as f32 / 1000.0).clamp(0.01, 10.0)
        };
        let pixels = if buffer.width() == canvas_width && buffer.height() == canvas_height {
            buffer.clone()
        } else {
            let mut canvas = RgbaImage::new(canvas_width, canvas_height);
            let left = frame
                .left()
                .min(canvas_width.saturating_sub(buffer.width()));
            let top = frame
                .top()
                .min(canvas_height.saturating_sub(buffer.height()));
            image::imageops::overlay(&mut canvas, buffer, i64::from(left), i64::from(top));
            canvas
        };
        frames.push(AnimationFrame { pixels, delay });
    }
    if frames.is_empty() {
        return Err(format!("This {format} does not contain any frames."));
    }
    Ok(DecodedMedia::Animated {
        format: format.into(),
        frames,
    })
}

fn ffmpeg_format_name(path: &Path) -> &'static str {
    match library::extension(path).as_deref() {
        Some("avif") => "AVIF",
        Some("heic") => "HEIC",
        Some("heif") => "HEIF",
        Some("jp2" | "j2k" | "jpf" | "jpx") => "JPEG 2000",
        Some("pcx") => "PCX",
        Some("psd") => "PSD",
        Some("sgi") => "SGI",
        Some("ras") => "Sun Raster",
        Some("xbm") => "XBM",
        Some("xpm") => "XPM",
        Some("dpx") => "DPX",
        Some("fits" | "fit" | "fts") => "FITS",
        _ => "IMAGE",
    }
}

fn image_format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::WebP => "WebP",
        ImageFormat::Gif => "GIF",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Ico => "ICO",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Tga => "TGA",
        ImageFormat::Pnm => "PNM",
        ImageFormat::Dds => "DDS",
        ImageFormat::Hdr => "HDR",
        ImageFormat::OpenExr => "EXR",
        ImageFormat::Farbfeld => "Farbfeld",
        ImageFormat::Qoi => "QOI",
        ImageFormat::Avif => "AVIF",
        _ => "IMAGE",
    }
}

pub struct MediaRequest {
    pub generation: u64,
    pub path: PathBuf,
}

pub struct MediaResponse {
    pub generation: u64,
    pub path: PathBuf,
    pub result: Result<DecodedMedia, String>,
}

pub fn start_worker() -> (mpsc::Sender<MediaRequest>, mpsc::Receiver<MediaResponse>) {
    let (request_sender, requests) = mpsc::channel::<MediaRequest>();
    let (response_sender, responses) = mpsc::channel();
    std::thread::Builder::new()
        .name("duck-media-loader".into())
        .spawn(move || {
            while let Ok(request) = requests.recv() {
                let result = load(&request.path);
                if response_sender
                    .send(MediaResponse {
                        generation: request.generation,
                        path: request.path,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .expect("Could not start media loader");
    (request_sender, responses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_delays_are_bounded() {
        assert_eq!((0.0_f32).clamp(0.01, 10.0), 0.01);
        assert_eq!((100.0_f32).clamp(0.01, 10.0), 10.0);
        assert_eq!(image_format_name(ImageFormat::WebP), "WebP");
        assert_eq!(image_format_name(ImageFormat::Farbfeld), "Farbfeld");
    }

    #[test]
    fn retains_only_moderate_stills_in_memory() {
        assert!(should_retain_pixels([1920, 1080]));
        assert!(should_retain_pixels([4000, 2000]));
        assert!(!should_retain_pixels([6000, 4000]));
        assert!(!should_retain_pixels([8000, 6000]));
    }

    #[test]
    fn names_ffmpeg_backed_formats() {
        assert_eq!(ffmpeg_format_name(Path::new("photo.avif")), "AVIF");
        assert_eq!(ffmpeg_format_name(Path::new("photo.HEIC")), "HEIC");
        assert_eq!(ffmpeg_format_name(Path::new("scan.jp2")), "JPEG 2000");
        assert_eq!(ffmpeg_format_name(Path::new("drawing.psd")), "PSD");
        assert_eq!(ffmpeg_format_name(Path::new("photo.cr2")), "IMAGE");
    }

    #[test]
    fn decodes_still_and_animated_gif() {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame as ImageFrame};

        let directory =
            std::env::temp_dir().join(format!("duck-image-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();

        let png_path = directory.join("sample.png");
        let pixels = RgbaImage::from_raw(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
        .unwrap();
        pixels.save(&png_path).unwrap();
        match load(&png_path).unwrap() {
            DecodedMedia::Still { format, pixels } => {
                assert_eq!(format, "PNG");
                assert_eq!((pixels.width(), pixels.height()), (2, 2));
            }
            other => panic!("expected a still image, got {other:?}"),
        }
        let (width, height, reloaded) = reload_still_pixels(&png_path).unwrap();
        assert_eq!((width, height), (2, 2));
        assert_eq!(reloaded.len(), 16);

        let gif_path = directory.join("sample.gif");
        let mut encoder = GifEncoder::new(File::create(&gif_path).unwrap());
        for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            let mut data = Vec::with_capacity(16);
            for _ in 0..4 {
                data.extend_from_slice(&color);
            }
            let frame = ImageFrame::from_parts(
                RgbaImage::from_raw(2, 2, data).unwrap(),
                0,
                0,
                Delay::from_numer_denom_ms(100, 1),
            );
            encoder.encode_frame(frame).unwrap();
        }
        drop(encoder);
        match load(&gif_path).unwrap() {
            DecodedMedia::Animated { format, frames } => {
                assert_eq!(format, "GIF");
                assert_eq!(frames.len(), 2);
                assert!((frames[0].delay - 0.1).abs() < 0.001);
                assert_eq!(
                    (frames[0].pixels.width(), frames[0].pixels.height()),
                    (2, 2)
                );
            }
            other => panic!("expected an animation, got {other:?}"),
        }

        std::fs::remove_dir_all(directory).unwrap();
    }
}
