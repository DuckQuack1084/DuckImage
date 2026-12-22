use crate::video;
use egui::ColorImage;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

pub const IMAGE_EXTENSIONS: &[&str] = &[
    "apng", "avif", "bmp", "dds", "dpx", "exr", "ff", "fit", "fits", "fts", "gif", "hdr", "heic",
    "heif", "ico", "j2k", "jfif", "jif", "jpe", "jpeg", "jpf", "jp2", "jpg", "jpx", "pam", "pbm",
    "pcx", "pgm", "png", "pnm", "ppm", "psd", "qoi", "ras", "sgi", "tga", "tif", "tiff", "webp",
    "xbm", "xpm",
];
/// Extensions decoded through the bundled FFmpeg build. These cover modern and
/// legacy still formats that the pure-Rust `image` codecs do not implement.
pub const FFMPEG_IMAGE_EXTENSIONS: &[&str] = &[
    "avif", "dpx", "fit", "fits", "fts", "heic", "heif", "j2k", "jp2", "jpf", "jpx", "pcx", "psd",
    "ras", "sgi", "xbm", "xpm",
];
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "3g2", "3gp", "asf", "avi", "divx", "f4v", "flv", "m2t", "m2ts", "m4v", "mkv", "mov", "mp4",
    "mpeg", "mpg", "mts", "mxf", "ogv", "rm", "rmvb", "ts", "vob", "webm", "wmv",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    AnimatedImage,
    Video,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::AnimatedImage => "Animated image",
            Self::Video => "Video",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub kind: MediaKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    Name,
    Newest,
    Oldest,
    Largest,
    Smallest,
}

impl SortOrder {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Newest => "Newest first",
            Self::Oldest => "Oldest first",
            Self::Largest => "Largest first",
            Self::Smallest => "Smallest first",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundChoice {
    Grid,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentChoice {
    DuckYellow,
    CyberCyan,
    #[default]
    NordicBlue,
    EmeraldGreen,
    AmethystViolet,
}

#[allow(dead_code)]
impl AccentChoice {
    pub fn label(self) -> &'static str {
        match self {
            Self::DuckYellow => "Duck Yellow",
            Self::CyberCyan => "Cyber Cyan",
            Self::NordicBlue => "Nordic Blue",
            Self::EmeraldGreen => "Emerald Green",
            Self::AmethystViolet => "Amethyst Violet",
        }
    }

    pub fn color(self) -> egui::Color32 {
        match self {
            Self::DuckYellow => egui::Color32::from_rgb(255, 205, 45),
            Self::CyberCyan => egui::Color32::from_rgb(45, 212, 245),
            Self::NordicBlue => egui::Color32::from_rgb(92, 166, 255),
            Self::EmeraldGreen => egui::Color32::from_rgb(72, 214, 146),
            Self::AmethystViolet => egui::Color32::from_rgb(186, 132, 255),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(default)]
    pub ui_version: u32,
    pub theme: ThemeChoice,
    pub accent: AccentChoice,
    pub background: BackgroundChoice,
    pub sort_order: SortOrder,
    pub show_sidebar: bool,
    pub show_filmstrip: bool,
    pub show_minimap: bool,
    pub show_pixel_grid: bool,
    pub slideshow_seconds: f32,
    pub last_directory: Option<PathBuf>,
    pub recent_files: Vec<PathBuf>,
    pub favorites: HashSet<PathBuf>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            ui_version: Self::CURRENT_UI_VERSION,
            theme: ThemeChoice::Dark,
            accent: AccentChoice::NordicBlue,
            background: BackgroundChoice::Solid,
            sort_order: SortOrder::Name,
            show_sidebar: false,
            show_filmstrip: false,
            show_minimap: false,
            show_pixel_grid: true,
            slideshow_seconds: 5.0,
            last_directory: None,
            recent_files: Vec::new(),
            favorites: HashSet::new(),
        }
    }
}

impl Preferences {
    /// Version 2 is the minimal, Windows Photos-style layout.
    pub const CURRENT_UI_VERSION: u32 = 2;

    pub fn path() -> PathBuf {
        std::env::current_exe()
            .unwrap_or_else(|_| PathBuf::from("."))
            .parent()
            .unwrap_or(Path::new("."))
            .join("data")
            .join("settings.json")
    }

    pub fn load() -> Self {
        let parsed = fs::read(Self::path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok());
        let Some(mut preferences) = parsed else {
            return Self::default();
        };
        if preferences.ui_version < Self::CURRENT_UI_VERSION {
            preferences.migrate_to_current_ui();
            let _ = preferences.save();
        }
        preferences
    }

    /// One-time migration from the old always-visible sidebar/filmstrip/grid look.
    /// Folder, recents, favorites, sorting, slideshow timing and theme are preserved.
    pub fn migrate_to_current_ui(&mut self) {
        self.ui_version = Self::CURRENT_UI_VERSION;
        self.accent = AccentChoice::NordicBlue;
        self.background = BackgroundChoice::Solid;
        self.show_sidebar = false;
        self.show_filmstrip = false;
        self.show_minimap = false;
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let parent = path.parent().ok_or("Invalid settings path")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        // The navigation drawer is an overlay, not a saved layout preference.
        let mut persisted = self.clone();
        persisted.show_sidebar = false;
        let bytes = serde_json::to_vec_pretty(&persisted).map_err(|error| error.to_string())?;
        fs::write(path, bytes).map_err(|error| error.to_string())
    }

    /// Friendly filesystem path without the Windows verbatim prefix.
    pub fn display_path(path: &Path) -> String {
        let text = path.display().to_string();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = text.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            text
        }
    }

    pub fn remember(&mut self, path: &Path) {
        self.recent_files.retain(|item| item != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(12);
    }

    pub fn is_favorite(&self, path: &Path) -> bool {
        self.favorites.contains(path)
    }

    pub fn toggle_favorite(&mut self, path: &Path) -> bool {
        if self.favorites.remove(path) {
            false
        } else {
            self.favorites.insert(path.to_path_buf());
            true
        }
    }
}

pub fn extension(path: &Path) -> Option<String> {
    path.extension()?.to_str().map(str::to_ascii_lowercase)
}

pub fn classify(path: &Path) -> Option<MediaKind> {
    match extension(path)?.as_str() {
        "gif" | "apng" => Some(MediaKind::AnimatedImage),
        value if IMAGE_EXTENSIONS.contains(&value) => Some(MediaKind::Image),
        value if VIDEO_EXTENSIONS.contains(&value) => Some(MediaKind::Video),
        _ => None,
    }
}

/// True when still images with this extension should be decoded through FFmpeg.
pub fn uses_ffmpeg_image(path: &Path) -> bool {
    extension(path).is_some_and(|value| FFMPEG_IMAGE_EXTENSIONS.contains(&value.as_str()))
}

pub fn is_supported(path: &Path) -> bool {
    path.is_file() && classify(path).is_some()
}

pub fn scan_directory(directory: &Path) -> Result<Vec<LibraryEntry>, String> {
    let entries = fs::read_dir(directory).map_err(|error| error.to_string())?;
    let mut media = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(kind) = classify(&path) else {
            continue;
        };
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let name = name.to_owned();
        media.push(LibraryEntry {
            path,
            name,
            size: metadata.len(),
            modified: metadata.modified().ok(),
            kind,
        });
    }
    Ok(media)
}

pub fn compare_names(left: &str, right: &str) -> Ordering {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let (mut a, mut b) = (0, 0);
    while a < left.len() && b < right.len() {
        if left[a].is_ascii_digit() && right[b].is_ascii_digit() {
            let start_a = a;
            let start_b = b;
            while a < left.len() && left[a].is_ascii_digit() {
                a += 1;
            }
            while b < right.len() && right[b].is_ascii_digit() {
                b += 1;
            }
            let number_a = left[start_a..a]
                .iter()
                .collect::<String>()
                .trim_start_matches('0')
                .parse::<u128>()
                .unwrap_or(0);
            let number_b = right[start_b..b]
                .iter()
                .collect::<String>()
                .trim_start_matches('0')
                .parse::<u128>()
                .unwrap_or(0);
            let ordering = number_a.cmp(&number_b);
            if ordering != Ordering::Equal {
                return ordering;
            }
        } else {
            let ordering = left[a]
                .to_ascii_lowercase()
                .cmp(&right[b].to_ascii_lowercase());
            if ordering != Ordering::Equal {
                return ordering;
            }
            a += 1;
            b += 1;
        }
    }
    (left.len() - a).cmp(&(right.len() - b))
}

pub fn sort_entries(entries: &mut [LibraryEntry], order: SortOrder) {
    entries.sort_by(|left, right| {
        let ordering = match order {
            SortOrder::Name => compare_names(&left.name, &right.name),
            SortOrder::Newest => right.modified.cmp(&left.modified),
            SortOrder::Oldest => left.modified.cmp(&right.modified),
            SortOrder::Largest => right.size.cmp(&left.size),
            SortOrder::Smallest => left.size.cmp(&right.size),
        };
        ordering.then_with(|| compare_names(&left.name, &right.name))
    });
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 1;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[allow(dead_code)]
pub fn format_timestamp(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_date(days);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {}, {} · {:02}:{:02}",
        MONTHS[(month - 1).clamp(0, 11) as usize],
        day,
        year,
        day_seconds / 3600,
        day_seconds % 3600 / 60
    )
}

fn civil_date(days_since_epoch: i64) -> (i64, i64, i64) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}

/// Days since the Unix epoch for gallery date grouping.
pub fn day_number(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        / 86_400
}

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// "December 19, 2026" for a day number returned by [`day_number`].
pub fn format_day_heading(days_since_epoch: i64) -> String {
    let (year, month, day) = civil_date(days_since_epoch);
    format!(
        "{} {}, {}",
        MONTH_NAMES[(month - 1).clamp(0, 11) as usize],
        day,
        year
    )
}

/// "December 19, 2026" for a file timestamp.
pub fn format_long_date(time: SystemTime) -> String {
    format_day_heading(day_number(time))
}

/// "9:59 PM" for a file timestamp (matching the UTC basis of the rest of the app).
pub fn format_clock(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let day_seconds = seconds.rem_euclid(86_400);
    let hour = day_seconds / 3600;
    let minute = day_seconds % 3600 / 60;
    let suffix = if hour < 12 { "AM" } else { "PM" };
    let hour12 = match hour % 12 {
        0 => 12,
        other => other,
    };
    format!("{hour12}:{minute:02} {suffix}")
}

pub struct ThumbnailWorker {
    sender: mpsc::Sender<PathBuf>,
    receiver: mpsc::Receiver<(PathBuf, Result<Thumbnail, String>)>,
    requested: HashSet<PathBuf>,
    pending: usize,
}

#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<egui::Color32>,
}

impl Thumbnail {
    pub fn from_rgba(image: RgbaImage) -> Self {
        let width = image.width() as usize;
        let height = image.height() as usize;
        let pixels = image
            .pixels()
            .map(|pixel| {
                egui::Color32::from_rgba_unmultiplied(pixel[0], pixel[1], pixel[2], pixel[3])
            })
            .collect();
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn color_image(&self) -> ColorImage {
        ColorImage::new([self.width, self.height], self.pixels.clone())
    }
}

impl ThumbnailWorker {
    pub fn new() -> Self {
        let (request_sender, requests) = mpsc::channel::<PathBuf>();
        let requests = Arc::new(Mutex::new(requests));
        let (result_sender, receiver) = mpsc::channel();
        let workers = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
            .clamp(1, 3);
        for index in 0..workers {
            let requests = Arc::clone(&requests);
            let result_sender = result_sender.clone();
            std::thread::Builder::new()
                .name(format!("duck-thumbnails-{index}"))
                .spawn(move || loop {
                    let path = {
                        let Ok(receiver) = requests.lock() else {
                            break;
                        };
                        let Ok(path) = receiver.recv() else {
                            break;
                        };
                        path
                    };
                    let result = load_thumbnail(&path)
                        .map(Thumbnail::from_rgba)
                        .map_err(|error| error.to_string());
                    if result_sender.send((path, result)).is_err() {
                        break;
                    }
                })
                .expect("Could not start thumbnail worker");
        }
        Self {
            sender: request_sender,
            receiver,
            requested: HashSet::new(),
            pending: 0,
        }
    }

    pub fn request(&mut self, path: &Path) {
        if self.requested.insert(path.to_path_buf())
            && self.sender.send(path.to_path_buf()).is_ok()
        {
            self.pending += 1;
        }
    }

    /// Forgets a previously requested path so an evicted thumbnail can be decoded again.
    pub fn forget(&mut self, path: &Path) {
        self.requested.remove(path);
    }

    pub fn poll(&mut self) -> Vec<(PathBuf, Result<Thumbnail, String>)> {
        let mut results = Vec::new();
        while let Ok(result) = self.receiver.try_recv() {
            results.push(result);
        }
        self.pending = self.pending.saturating_sub(results.len());
        results
    }

    /// True while at least one requested thumbnail is still being decoded.
    pub fn has_pending(&self) -> bool {
        self.pending > 0
    }
}

/// Gallery thumbnails are shown in large 16:9 tiles (about 576 px wide in the
/// default window and up to ~900 px when maximised), so decode them big enough
/// to stay crisp instead of upscaling a tiny 240 px preview.
const THUMBNAIL_MAX_WIDTH: u32 = 768;
const THUMBNAIL_MAX_HEIGHT: u32 = 512;

fn load_thumbnail(path: &Path) -> Result<RgbaImage, String> {
    if classify(path) == Some(MediaKind::Video) {
        return video::decode_thumbnail(path, THUMBNAIL_MAX_WIDTH, THUMBNAIL_MAX_HEIGHT);
    }
    if uses_ffmpeg_image(path) {
        return video::decode_image_thumbnail(path, THUMBNAIL_MAX_WIDTH, THUMBNAIL_MAX_HEIGHT);
    }
    let image = image::open(path)
        .map_err(|error| error.to_string())?
        .to_rgba8();
    Ok(image::imageops::thumbnail(
        &image,
        THUMBNAIL_MAX_WIDTH,
        THUMBNAIL_MAX_HEIGHT,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_media_extensions_case_insensitively() {
        assert_eq!(classify(Path::new("PHOTO.JPG")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("photo.avif")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("photo.heic")), Some(MediaKind::Image));
        assert_eq!(classify(Path::new("scan.psd")), Some(MediaKind::Image));
        assert_eq!(
            classify(Path::new("loop.Gif")),
            Some(MediaKind::AnimatedImage)
        );
        assert_eq!(
            classify(Path::new("loop.APNG")),
            Some(MediaKind::AnimatedImage)
        );
        assert_eq!(classify(Path::new("clip.MKV")), Some(MediaKind::Video));
        assert_eq!(classify(Path::new("clip.3gp")), Some(MediaKind::Video));
        assert_eq!(classify(Path::new("notes.txt")), None);
        assert!(uses_ffmpeg_image(Path::new("photo.AVIF")));
        assert!(!uses_ffmpeg_image(Path::new("photo.png")));
    }

    #[test]
    fn compares_numbers_naturally() {
        assert_eq!(compare_names("image2.png", "image10.png"), Ordering::Less);
        assert_eq!(compare_names("image02.png", "image2.png"), Ordering::Equal);
    }

    #[test]
    fn formats_sizes_and_dates() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert!(format_timestamp(UNIX_EPOCH).starts_with("Jan 1, 1970"));
    }
}
