use crate::library::{
    self, LibraryEntry, MediaKind, Preferences, SortOrder, ThemeChoice, ThumbnailWorker,
};
use crate::media::{self, LoadedMedia, MediaRequest};
use crate::theme;
use crate::ui;
use egui::{Context, IconData, Rect, Vec2};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO_URL: &str = "https://github.com/DuckQuack1084/DuckImage";
pub const MAX_FEEDBACK_CHARS: usize = 4000;

fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(*byte));
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Gallery,
    Viewer,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryFilter {
    All,
    Images,
    Videos,
}

impl GalleryFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All items",
            Self::Images => "Images & animations",
            Self::Videos => "Videos",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryDensity {
    Large,
    Medium,
    Small,
}

impl GalleryDensity {
    pub fn columns(self) -> usize {
        match self {
            Self::Large => 2,
            Self::Medium => 3,
            Self::Small => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Large => "Large thumbnails",
            Self::Medium => "Medium thumbnails",
            Self::Small => "Small thumbnails",
        }
    }
}

/// Zones offered by the custom Windows 11-style snap layout flyout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapZone {
    LeftHalf,
    RightHalf,
    LeftWide,
    RightThin,
    LeftThird,
    CenterThird,
    RightThird,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl SnapZone {
    /// Fraction of the monitor work area as (x, y, width, height).
    fn fraction(self) -> (f32, f32, f32, f32) {
        match self {
            Self::LeftHalf => (0.0, 0.0, 0.5, 1.0),
            Self::RightHalf => (0.5, 0.0, 0.5, 1.0),
            Self::LeftWide => (0.0, 0.0, 2.0 / 3.0, 1.0),
            Self::RightThin => (2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            Self::LeftThird => (0.0, 0.0, 1.0 / 3.0, 1.0),
            Self::CenterThird => (1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            Self::RightThird => (2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            Self::TopLeft => (0.0, 0.0, 0.5, 0.5),
            Self::TopRight => (0.5, 0.0, 0.5, 0.5),
            Self::BottomLeft => (0.0, 0.5, 0.5, 0.5),
            Self::BottomRight => (0.5, 0.5, 0.5, 0.5),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ViewTransform {
    pub zoom: f32,
    pub pan: Vec2,
    pub rotation: u32,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for ViewTransform {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            rotation: 0,
            flip_x: false,
            flip_y: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ViewLayout {
    pub center: egui::Pos2,
    pub size: Vec2,
    pub bounds: Vec2,
    pub scale: f32,
}

impl ViewTransform {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Scale used when fitted: never enlarge a small image beyond 100%.
    fn fit_scale(dimensions: [f32; 2], viewport: Rect, rotation: u32) -> f32 {
        let quarter_turn = rotation % 2 == 1;
        let rotated = if quarter_turn {
            [dimensions[1], dimensions[0]]
        } else {
            dimensions
        };
        (viewport.width() / rotated[0].max(1.0))
            .min(viewport.height() / rotated[1].max(1.0))
            .min(1.0)
            .max(0.0001)
    }

    pub fn layout(&self, dimensions: [f32; 2], viewport: Rect) -> ViewLayout {
        let quarter_turn = self.rotation % 2 == 1;
        let base_scale = Self::fit_scale(dimensions, viewport, self.rotation);
        let scale = base_scale * self.zoom;
        let size = Vec2::new(dimensions[0] * scale, dimensions[1] * scale);
        let bounds = if quarter_turn {
            Vec2::new(size.y, size.x)
        } else {
            size
        };
        ViewLayout {
            center: viewport.center() + self.pan,
            size,
            bounds,
            scale,
        }
    }

    /// Effective pixel scale (1.0 == 100%), used by the bottom-bar zoom readout.
    pub fn effective_scale(&self, dimensions: [f32; 2], viewport: Rect) -> f32 {
        Self::fit_scale(dimensions, viewport, self.rotation) * self.zoom
    }

    pub fn percentage(&self, dimensions: [f32; 2], viewport: Rect) -> f32 {
        self.effective_scale(dimensions, viewport) * 100.0
    }

    /// Set zoom from an effective pixel scale (0.01 == 1%, 1.0 == 100%).
    pub fn set_effective_scale(&mut self, scale: f32, dimensions: [f32; 2], viewport: Rect) {
        let base = Self::fit_scale(dimensions, viewport, self.rotation);
        self.zoom = (scale / base).clamp(0.05, 100.0);
    }

    pub fn actual_size(&mut self, dimensions: [f32; 2], viewport: Rect) {
        let base = Self::fit_scale(dimensions, viewport, self.rotation);
        self.zoom = (1.0 / base).max(0.05);
        self.pan = Vec2::ZERO;
    }

    pub fn zoom_at(&mut self, factor: f32, cursor: egui::Pos2, viewport: Rect) {
        let previous = self.zoom;
        self.zoom = (self.zoom * factor).clamp(0.05, 100.0);
        let ratio = self.zoom / previous;
        if ratio.is_finite() {
            let from_center = cursor - viewport.center();
            self.pan = from_center - (from_center - self.pan) * ratio;
        }
    }

    pub fn rotate(&mut self, clockwise: bool) {
        self.rotation = (self.rotation + if clockwise { 1 } else { 3 }) % 4;
        self.pan = Vec2::ZERO;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub expires: Instant,
}

/// Minimal raw Win32 bindings used for wallpaper, snap layouts and monitor bounds.
mod win32 {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut c_void,
            f_win_ini: u32,
        ) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }

    /// Physical pixels of the work area of the monitor containing our window.
    pub fn work_area() -> Option<Rect> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let monitor = MonitorFromWindow(hwnd, 2);
            if monitor.is_null() {
                return None;
            }
            let mut info = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: Rect::default(),
                rc_work: Rect::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            Some(info.rc_work)
        }
    }

    /// Sets the desktop wallpaper (SPI_SETDESKWALLPAPER).
    pub fn set_wallpaper(path: &Path) -> bool {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            SystemParametersInfoW(
                0x0014,
                0,
                wide.as_ptr() as *mut c_void,
                0x01 | 0x02,
            ) != 0
        }
    }
}

pub struct DuckApp {
    pub preferences: Preferences,
    pub entries: Vec<LibraryEntry>,
    pub folder: Option<PathBuf>,
    pub current_path: Option<PathBuf>,
    pub media: Option<LoadedMedia>,
    pub loading: bool,
    pub load_error: Option<String>,
    pub view: ViewTransform,
    pub viewport: Rect,
    pub search: String,
    pub thumbnail_textures: HashMap<PathBuf, egui::TextureHandle>,
    thumbnail_last_used: HashMap<PathBuf, u64>,
    thumbnail_frame: u64,
    pub help_open: bool,
    pub info_open: bool,
    pub delete_confirm_open: bool,
    pub delete_targets: Vec<PathBuf>,
    pub page: Page,
    pub settings_return: Page,
    pub favorites_only: bool,
    pub gallery_filter: GalleryFilter,
    pub gallery_density: GalleryDensity,
    pub gallery_select_mode: bool,
    pub gallery_selected: HashSet<PathBuf>,
    pub resize_open: bool,
    pub resize_width: String,
    pub resize_height: String,
    pub resize_lock: bool,
    pub resize_error: Option<String>,
    pub rename_edit: bool,
    pub rename_buffer: String,
    pub rename_focus: bool,
    pub rename_error: Option<String>,
    pub feedback_open: bool,
    pub feedback_text: String,
    pub feedback_include_system: bool,
    pub feedback_error: Option<String>,
    pub sampled_pixel: Option<(u32, u32, [u8; 4])>,
    pub fullscreen: bool,
    /// In fullscreen the bars are hidden until the pointer approaches an edge.
    pub chrome_visible: bool,
    pub fullscreen_chrome_until: Option<Instant>,
    pub slideshow_active: bool,
    pub slideshow_deadline: Option<Instant>,
    pub toast: Option<Toast>,
    pub last_frame: Instant,
    pub thumbnail_worker: ThumbnailWorker,
    pub media_sender: mpsc::Sender<MediaRequest>,
    pub media_responses: mpsc::Receiver<media::MediaResponse>,
    pub load_generation: u64,
    pub snap_open: bool,
    pub snap_hover_since: Option<Instant>,
    pub snap_leave_since: Option<Instant>,
    pub snap_flyout_rect: Option<Rect>,
    pub pending_snap: Option<[f32; 4]>,
    last_window_open: Option<(PathBuf, Instant)>,
}

impl DuckApp {
    pub fn new(ctx: &Context, initial_paths: Vec<PathBuf>) -> Self {
        theme::install_fonts(ctx);
        let preferences = Preferences::load();
        theme::apply(ctx, preferences.theme);
        let (media_sender, media_responses) = media::start_worker();
        let mut app = Self {
            preferences,
            entries: Vec::new(),
            folder: None,
            current_path: None,
            media: None,
            loading: false,
            load_error: None,
            view: ViewTransform::default(),
            viewport: Rect::NOTHING,
            search: String::new(),
            thumbnail_textures: HashMap::new(),
            thumbnail_last_used: HashMap::new(),
            thumbnail_frame: 0,
            help_open: false,
            info_open: false,
            delete_confirm_open: false,
            delete_targets: Vec::new(),
            page: Page::Gallery,
            settings_return: Page::Gallery,
            favorites_only: false,
            gallery_filter: GalleryFilter::All,
            gallery_density: GalleryDensity::Large,
            gallery_select_mode: false,
            gallery_selected: HashSet::new(),
            resize_open: false,
            resize_width: String::new(),
            resize_height: String::new(),
            resize_lock: true,
            resize_error: None,
            rename_edit: false,
            rename_buffer: String::new(),
            rename_focus: false,
            rename_error: None,
            feedback_open: false,
            feedback_text: String::new(),
            feedback_include_system: true,
            feedback_error: None,
            sampled_pixel: None,
            fullscreen: false,
            chrome_visible: true,
            fullscreen_chrome_until: None,
            slideshow_active: false,
            slideshow_deadline: None,
            toast: None,
            last_frame: Instant::now(),
            thumbnail_worker: ThumbnailWorker::new(),
            media_sender,
            media_responses,
            load_generation: 0,
            snap_open: false,
            snap_hover_since: None,
            snap_leave_since: None,
            snap_flyout_rect: None,
            pending_snap: None,
            last_window_open: None,
        };
        // The navigation drawer is an overlay, never restored open on launch.
        app.preferences.show_sidebar = false;
        if let Some(path) = initial_paths.into_iter().find(|path| path.exists()) {
            if path.is_dir() {
                app.open_folder(path);
            } else {
                app.select_path(path);
            }
        } else if let Some(folder) = app.preferences.last_directory.clone()
            && folder.is_dir()
        {
            app.open_folder(folder);
        }
        app
    }

    pub fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let delta = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        self.thumbnail_frame = self.thumbnail_frame.wrapping_add(1);
        self.handle_shortcuts(ctx);
        self.handle_dropped_files(ctx);
        self.poll_media_loader(ctx);
        self.poll_thumbnails(ctx);
        self.update_slideshow();
        self.apply_pending_snap(ctx);
        if let Some(media) = &mut self.media {
            media.poll(ctx, delta);
        }
        if self.slideshow_active || self.media.as_ref().is_some_and(LoadedMedia::is_playing) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self
            .media
            .as_ref()
            .is_some_and(LoadedMedia::waiting_for_video_frame)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.fullscreen {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        self.update_fullscreen_chrome(ctx);
        ui::draw(self, ctx);
        self.draw_toast(ctx);
        // New requests are sent while drawing. Repaint so their thumbnails show up
        // in the viewer filmstrip without needing mouse movement.
        if self.thumbnail_worker.has_pending()
            && (self.page == Page::Gallery
                || (self.page == Page::Viewer
                    && self.preferences.show_filmstrip
                    && self.chrome_visible))
        {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    fn update_fullscreen_chrome(&mut self, ctx: &Context) {
        if !self.fullscreen {
            self.chrome_visible = true;
            self.fullscreen_chrome_until = None;
            return;
        }
        let now = Instant::now();
        let screen = ctx.screen_rect();
        let pointer = ctx.input(|input| input.pointer.latest_pos());
        let moved = ctx.input(|input| input.pointer.delta().length_sq() > 0.01);
        let popup_open = egui::Popup::is_any_open(ctx);
        let panel_open = self.info_open
            || self.page == Page::Settings
            || self.help_open
            || self.delete_confirm_open
            || self.feedback_open
            || self.resize_open;
        let near_edge = pointer.is_some_and(|p| {
            p.y <= 3.0
                || p.y >= screen.bottom() - 3.0
                || p.x <= 3.0
                || p.x >= screen.right() - 3.0
        });
        let over_chrome_zone = pointer.is_some_and(|p| {
            p.y <= 44.0 || p.y >= screen.bottom() - 48.0
        });
        if moved && near_edge {
            self.fullscreen_chrome_until = Some(now + Duration::from_millis(2400));
        } else if self.chrome_visible && over_chrome_zone {
            let until = now + Duration::from_millis(1800);
            self.fullscreen_chrome_until = Some(
                self.fullscreen_chrome_until
                    .map_or(until, |current| current.max(until)),
            );
        }
        self.chrome_visible = popup_open
            || panel_open
            || self
                .fullscreen_chrome_until
                .is_some_and(|until| now < until);
    }

    pub fn open_dialog(&mut self) {
        let mut extensions: Vec<String> = library::IMAGE_EXTENSIONS
            .iter()
            .chain(library::VIDEO_EXTENSIONS)
            .map(|extension| (*extension).to_owned())
            .collect();
        extensions.sort();
        let dialog = rfd::FileDialog::new()
            .set_title("Open with Duck Image")
            .add_filter("Images, animations, and videos", &extensions);
        let mut dialog = dialog;
        if let Some(folder) = self.current_path.as_ref().and_then(|path| path.parent()) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(path) = dialog.pick_file() {
            self.select_path(path);
        }
    }

    pub fn open_folder_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Open a folder in Duck Image");
        if let Some(folder) = &self.folder {
            dialog = dialog.set_directory(folder);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.open_folder(folder);
        }
    }

    pub fn open_folder(&mut self, folder: PathBuf) {
        if let Err(error) = self.set_folder(folder.clone()) {
            self.show_toast(error, ToastKind::Error);
            return;
        }
        self.preferences.last_directory = Some(folder);
        self.save_preferences();
        self.normalize_gallery_selection();
        self.exit_gallery_select();
        self.stop_slideshow();
        self.page = Page::Gallery;
    }

    pub fn set_folder(&mut self, folder: PathBuf) -> Result<(), String> {
        let mut entries = library::scan_directory(&folder)?;
        library::sort_entries(&mut entries, self.preferences.sort_order);
        self.folder = Some(folder);
        self.entries = entries;
        self.search.clear();
        Ok(())
    }

    /// Rescans the current folder while keeping the active search query.
    pub fn rescan_library(&mut self) -> Result<(), String> {
        let Some(folder) = self.folder.clone() else {
            return Ok(());
        };
        let mut entries = library::scan_directory(&folder)?;
        library::sort_entries(&mut entries, self.preferences.sort_order);
        self.entries = entries;
        Ok(())
    }

    pub fn refresh_library(&mut self) {
        if self.folder.is_none() {
            return;
        }
        match self.rescan_library() {
            Ok(()) => self.show_toast("Library refreshed.", ToastKind::Success),
            Err(error) => self.show_toast(error, ToastKind::Error),
        }
    }

    /// Opens `path` in a separate Duck Image window (a new process) so the gallery
    /// stays open and several pictures can be viewed side by side.
    pub fn open_in_new_window(&mut self, path: &Path) {
        let now = Instant::now();
        if let Some((last_path, at)) = &self.last_window_open
            && last_path == path
            && now.duration_since(*at) < Duration::from_millis(800)
        {
            return;
        }
        let executable = match std::env::current_exe() {
            Ok(executable) => executable,
            Err(error) => {
                self.show_toast(
                    format!("Could not open a new window: {error}"),
                    ToastKind::Error,
                );
                return;
            }
        };
        match Command::new(executable)
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(_) => self.last_window_open = Some((path.to_path_buf(), now)),
            Err(error) => self.show_toast(
                format!("Could not open a new window: {error}"),
                ToastKind::Error,
            ),
        }
    }

    pub fn select_path(&mut self, path: PathBuf) {
        let path = path.canonicalize().unwrap_or(path);
        if !library::is_supported(&path) {
            self.show_toast(
                "That file is not a supported image or video.",
                ToastKind::Error,
            );
            return;
        }
        if let Some(parent) = path.parent() {
            if self.folder.as_deref() != Some(parent)
                && let Err(error) = self.set_folder(parent.to_path_buf())
            {
                self.show_toast(error, ToastKind::Error);
                return;
            }
            self.preferences.last_directory = Some(parent.to_path_buf());
        }
        self.stop_slideshow();
        self.load_generation += 1;
        self.loading = true;
        self.load_error = None;
        self.media = None;
        self.current_path = Some(path.clone());
        self.view.reset();
        self.rename_edit = false;
        self.rename_error = None;
        self.page = Page::Viewer;
        self.preferences.remember(&path);
        self.save_preferences();
        let _ = self.media_sender.send(MediaRequest {
            generation: self.load_generation,
            path,
        });
    }

    pub fn visible_indices(&self) -> Vec<usize> {
        let query = self.search.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let matches_query =
                    query.is_empty() || entry.name.to_ascii_lowercase().contains(&query);
                let matches_fav = !self.favorites_only || self.preferences.is_favorite(&entry.path);
                (matches_query && matches_fav).then_some(index)
            })
            .collect()
    }

    /// Entries shown on the Gallery page (search + favorites + media filter).
    pub fn gallery_indices(&self) -> Vec<usize> {
        let query = self.search.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let matches_query =
                    query.is_empty() || entry.name.to_ascii_lowercase().contains(&query);
                let matches_fav = !self.favorites_only || self.preferences.is_favorite(&entry.path);
                let matches_filter = match self.gallery_filter {
                    GalleryFilter::All => true,
                    GalleryFilter::Images => entry.kind != MediaKind::Video,
                    GalleryFilter::Videos => entry.kind == MediaKind::Video,
                };
                (matches_query && matches_fav && matches_filter).then_some(index)
            })
            .collect()
    }

    pub fn select_index(&mut self, index: usize) {
        if let Some(entry) = self.entries.get(index) {
            self.select_path(entry.path.clone());
        }
    }

    pub fn navigate(&mut self, direction: i32) {
        let visible = self.visible_indices();
        if visible.is_empty() {
            return;
        }
        let current = self
            .current_path
            .as_ref()
            .and_then(|path| self.entries.iter().position(|entry| &entry.path == path));
        let selected_position =
            current.and_then(|index| visible.iter().position(|item| *item == index));
        let next = match selected_position {
            Some(position) => {
                let count = visible.len() as i64;
                (position as i64 + direction as i64).rem_euclid(count) as usize
            }
            None if direction >= 0 => 0,
            None => visible.len() - 1,
        };
        self.select_index(visible[next]);
    }

    pub fn first_last(&mut self, last: bool) {
        let visible = self.visible_indices();
        if let Some(index) = if last {
            visible.last()
        } else {
            visible.first()
        } {
            self.select_index(*index);
        }
    }

    pub fn toggle_slideshow(&mut self) {
        if self.slideshow_active {
            self.stop_slideshow();
        } else if self.media.is_some() {
            self.slideshow_active = true;
            self.slideshow_deadline =
                Some(Instant::now() + Duration::from_secs_f32(self.preferences.slideshow_seconds));
            self.show_toast("Slideshow started. Press Space to stop.", ToastKind::Info);
        }
    }

    pub fn stop_slideshow(&mut self) {
        self.slideshow_active = false;
        self.slideshow_deadline = None;
    }

    fn update_slideshow(&mut self) {
        if self
            .slideshow_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            let keep_running = self.slideshow_active;
            self.navigate(1);
            if keep_running {
                self.slideshow_active = true;
                self.slideshow_deadline = Some(
                    Instant::now() + Duration::from_secs_f32(self.preferences.slideshow_seconds),
                );
            }
        }
    }

    pub fn toggle_playback_or_slideshow(&mut self) {
        match self.media.as_ref().map(LoadedMedia::kind) {
            Some(MediaKind::Image) => self.toggle_slideshow(),
            Some(_) => {
                if let Some(media) = &mut self.media {
                    media.toggle_playback();
                }
            }
            None => {}
        }
    }

    pub fn set_theme(&mut self, ctx: &Context, theme: ThemeChoice) {
        self.preferences.theme = theme;
        theme::apply(ctx, theme);
        self.save_preferences();
    }

    pub fn set_sort_order(&mut self, order: SortOrder) {
        self.preferences.sort_order = order;
        library::sort_entries(&mut self.entries, order);
        self.save_preferences();
    }

    pub fn set_fullscreen(&mut self, ctx: &Context, fullscreen: bool) {
        self.fullscreen = fullscreen;
        self.chrome_visible = !fullscreen;
        self.fullscreen_chrome_until = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(fullscreen));
    }

    pub fn toggle_maximized(&mut self, ctx: &Context) {
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }

    pub fn toggle_sidebar(&mut self) {
        self.preferences.show_sidebar = !self.preferences.show_sidebar;
        if self.preferences.show_sidebar {
            self.info_open = false;
        }
    }

    pub fn close_drawer(&mut self) {
        self.preferences.show_sidebar = false;
    }

    /// Switches to the Gallery (or Favorites view) and closes transient overlays.
    pub fn show_gallery(&mut self, favorites_only: bool) {
        self.favorites_only = favorites_only;
        self.page = Page::Gallery;
        self.preferences.show_sidebar = false;
        self.stop_slideshow();
        self.exit_gallery_select();
    }

    pub fn open_settings(&mut self, ctx: &Context) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        if self.page != Page::Settings {
            self.settings_return = self.page;
        }
        self.page = Page::Settings;
        self.preferences.show_sidebar = false;
        self.info_open = false;
        self.help_open = false;
        self.feedback_open = false;
        self.rename_edit = false;
        self.stop_slideshow();
        self.exit_gallery_select();
    }

    pub fn leave_settings(&mut self) {
        if self.page == Page::Settings {
            self.page = match self.settings_return {
                Page::Viewer => Page::Viewer,
                _ => Page::Gallery,
            };
            self.settings_return = Page::Gallery;
        }
    }

    pub fn toggle_gallery_select_mode(&mut self) {
        self.gallery_select_mode = !self.gallery_select_mode;
        self.gallery_selected.clear();
    }

    pub fn exit_gallery_select(&mut self) {
        self.gallery_select_mode = false;
        self.gallery_selected.clear();
    }

    pub fn prune_gallery_selection(&mut self) {
        let visible: HashSet<PathBuf> = self
            .gallery_indices()
            .into_iter()
            .filter_map(|index| self.entries.get(index).map(|entry| entry.path.clone()))
            .collect();
        self.gallery_selected.retain(|path| visible.contains(path));
    }

    fn normalize_gallery_selection(&mut self) {
        if self.gallery_select_mode {
            self.prune_gallery_selection();
        }
    }

    pub fn toggle_gallery_selected(&mut self, path: &Path) {
        if !self.gallery_selected.remove(path) {
            self.gallery_selected.insert(path.to_path_buf());
        }
    }

    pub fn select_all_gallery(&mut self) {
        for index in self.gallery_indices() {
            if let Some(entry) = self.entries.get(index) {
                self.gallery_selected.insert(entry.path.clone());
            }
        }
    }

    pub fn start_slideshow_from_gallery(&mut self) {
        let visible = self.gallery_indices();
        let Some(&first) = visible.first() else {
            return;
        };
        let current_visible = self.current_path.as_ref().is_some_and(|current| {
            visible
                .iter()
                .any(|index| self.entries.get(*index).is_some_and(|entry| &entry.path == current))
        });
        if !current_visible || self.media.is_none() {
            self.select_index(first);
        }
        self.page = Page::Viewer;
        self.exit_gallery_select();
        if !self.slideshow_active {
            self.slideshow_active = true;
            self.slideshow_deadline = Some(
                Instant::now() + Duration::from_secs_f32(self.preferences.slideshow_seconds),
            );
            self.show_toast("Slideshow started. Press Space to stop.", ToastKind::Info);
        }
    }

    /// Requests a Windows-style snap to one of the flyout zones.
    pub fn request_snap(&mut self, zone: SnapZone) {
        let Some(work) = win32::work_area() else {
            self.show_toast("Could not read the display work area.", ToastKind::Error);
            return;
        };
        let width = (work.right - work.left) as f32;
        let height = (work.bottom - work.top) as f32;
        let (fx, fy, fw, fh) = zone.fraction();
        self.pending_snap = Some([
            work.left as f32 + width * fx,
            work.top as f32 + height * fy,
            width * fw,
            height * fh,
        ]);
        self.snap_open = false;
        self.snap_hover_since = None;
        self.snap_leave_since = None;
        self.snap_flyout_rect = None;
    }

    fn apply_pending_snap(&mut self, ctx: &Context) {
        let Some([x, y, width, height]) = self.pending_snap else {
            return;
        };
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        }
        let maximized = ctx.input(|input| input.viewport().maximized);
        if maximized == Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        }
        let ppp = ctx.pixels_per_point().max(0.1);
        self.pending_snap = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            x / ppp,
            y / ppp,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            width / ppp,
            height / ppp,
        )));
        ctx.request_repaint_after(Duration::from_millis(40));
    }

    pub fn toggle_filmstrip(&mut self) {
        self.preferences.show_filmstrip = !self.preferences.show_filmstrip;
        self.save_preferences();
    }

    pub fn show_toast(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            message: message.into(),
            kind,
            expires: Instant::now()
                + Duration::from_secs(if kind == ToastKind::Error { 8 } else { 4 }),
        });
    }

    pub fn copy_image(&mut self) {
        let Some(media) = &self.media else {
            self.show_toast("No frame is available to copy yet.", ToastKind::Info);
            return;
        };
        let (width, height, pixels) = match media.copy_pixels() {
            Ok(frame) => frame,
            Err(error) => {
                self.show_toast(error, ToastKind::Error);
                return;
            }
        };
        match arboard::Clipboard::new() {
            Ok(mut clipboard) => match clipboard.set_image(arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: std::borrow::Cow::Owned(pixels),
            }) {
                Ok(()) => {
                    self.show_toast("Current frame copied to the clipboard.", ToastKind::Success)
                }
                Err(error) => self.show_toast(
                    format!("Could not copy the image: {error}"),
                    ToastKind::Error,
                ),
            },
            Err(error) => self.show_toast(
                format!("Could not open the clipboard: {error}"),
                ToastKind::Error,
            ),
        }
    }

    pub fn copy_path(&mut self) {
        if let Some(path) = &self.current_path {
            match arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(Preferences::display_path(path)))
            {
                Ok(()) => self.show_toast("File path copied.", ToastKind::Success),
                Err(error) => self.show_toast(
                    format!("Could not copy the path: {error}"),
                    ToastKind::Error,
                ),
            }
        }
    }

    pub fn export_frame(&mut self) {
        let Some(media) = &self.media else { return };
        if !media.has_frame() {
            self.show_toast(
                "Wait for the first frame before exporting.",
                ToastKind::Info,
            );
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save current frame")
            .add_filter("PNG image", &["png"]);
        if let Some(path) = &self.current_path {
            dialog = dialog.set_file_name(format!(
                "{}-frame.png",
                path.file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Duck Image")
            ));
        }
        if let Some(path) = dialog.save_file() {
            match media.export_png(&path) {
                Ok(()) => self.show_toast("Frame saved as PNG.", ToastKind::Success),
                Err(error) => self.show_toast(error, ToastKind::Error),
            }
        }
    }

    pub fn show_in_explorer(&self) {
        if let Some(path) = &self.current_path {
            let argument = format!("/select,{}", Preferences::display_path(path));
            let _ = Command::new("explorer.exe").arg(argument).spawn();
        } else if let Some(folder) = &self.folder {
            let _ = Command::new("explorer.exe").arg(folder).spawn();
        }
    }

    pub fn toggle_favorite(&mut self) {
        if let Some(path) = self.current_path.clone() {
            let added = self.preferences.toggle_favorite(&path);
            self.save_preferences();
            self.show_toast(
                if added {
                    "Added to favorites"
                } else {
                    "Removed from favorites"
                },
                ToastKind::Success,
            );
        }
    }

    pub fn request_delete_current(&mut self) {
        if let Some(path) = self.current_path.clone() {
            self.delete_targets = vec![path];
            self.delete_confirm_open = true;
        }
    }

    pub fn request_delete_selected(&mut self) {
        if self.gallery_selected.is_empty() {
            return;
        }
        self.delete_targets = self.gallery_selected.iter().cloned().collect();
        self.delete_confirm_open = true;
    }

    pub fn delete_targets_to_recycle_bin(&mut self) {
        let mut targets = std::mem::take(&mut self.delete_targets);
        if targets.is_empty() {
            if let Some(path) = self.current_path.clone() {
                targets.push(path);
            } else {
                return;
            }
        }
        let escaped = targets
            .iter()
            .map(|path| format!("'{}'", path.display().to_string().replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "$ErrorActionPreference='Stop'; Add-Type -AssemblyName Microsoft.VisualBasic; foreach ($p in @({escaped})) {{ [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin') }}"
        );
        let result = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match result {
            Ok(output) if output.status.success() => {
                self.delete_confirm_open = false;
                let current_deleted = self
                    .current_path
                    .as_ref()
                    .is_some_and(|current| targets.iter().any(|path| path == current));
                for path in &targets {
                    self.gallery_selected.remove(path);
                    self.preferences.recent_files.retain(|item| item != path);
                    self.preferences.favorites.remove(path);
                }
                if current_deleted {
                    self.media = None;
                    self.current_path = None;
                    self.info_open = false;
                    self.rename_edit = false;
                    self.loading = false;
                    self.load_generation += 1;
                }
                self.prune_gallery_selection();
                self.save_preferences();
                if let Err(error) = self.rescan_library() {
                    self.show_toast(format!("Deleted, but could not refresh the folder: {error}"), ToastKind::Error);
                    return;
                }
                if current_deleted && self.page == Page::Viewer {
                    if self.entries.is_empty() {
                        self.page = Page::Gallery;
                    } else {
                        self.select_index(0);
                    }
                }
                if self.gallery_select_mode && self.gallery_selected.is_empty() {
                    self.exit_gallery_select();
                }
                let count = targets.len();
                self.show_toast(
                    if count == 1 {
                        "Moved to Recycle Bin".to_owned()
                    } else {
                        format!("Moved {count} items to the Recycle Bin")
                    },
                    ToastKind::Success,
                );
            }
            Ok(output) => {
                let err = String::from_utf8_lossy(&output.stderr);
                self.show_toast(
                    format!("Could not delete file: {}", err.trim()),
                    ToastKind::Error,
                );
            }
            Err(error) => {
                self.show_toast(format!("Could not delete file: {error}"), ToastKind::Error);
            }
        }
    }

    fn replace_remembered_path(&mut self, old: &Path, new: &Path) {
        for item in &mut self.preferences.recent_files {
            if item == old {
                *item = new.to_path_buf();
            }
        }
        if self.preferences.favorites.remove(old) {
            self.preferences.favorites.insert(new.to_path_buf());
        }
    }

    /// Renames the current file in place from the Info panel editor.
    pub fn commit_rename(&mut self, ctx: &Context) -> bool {
        let Some(old_path) = self.current_path.clone() else {
            self.rename_edit = false;
            return true;
        };
        let new_name = self.rename_buffer.trim().to_owned();
        if new_name.is_empty() {
            self.rename_error = Some("Enter a file name.".into());
            return false;
        }
        if new_name == "." || new_name == ".."
            || new_name.chars().any(|character| {
                character.is_control()
                    || matches!(character, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
        {
            self.rename_error = Some("A file name can't contain \\ / : * ? \" < > |".into());
            return false;
        }
        let current_name = old_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if new_name == current_name {
            self.rename_edit = false;
            self.rename_error = None;
            return true;
        }
        let Some(parent) = old_path.parent() else {
            self.rename_error = Some("This file has no parent folder.".into());
            return false;
        };
        let target = parent.join(&new_name);
        if target.exists() {
            self.rename_error = Some(format!(
                "A file named \"{new_name}\" already exists in this folder."
            ));
            return false;
        }
        if let Err(error) = std::fs::rename(&old_path, &target) {
            self.rename_error = Some(format!("Could not rename the file: {error}"));
            return false;
        }
        self.replace_remembered_path(&old_path, &target);
        self.current_path = Some(target.clone());
        self.rename_edit = false;
        self.rename_focus = false;
        self.rename_error = None;
        let _ = self.rescan_library();
        self.save_preferences();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{new_name} — Duck Image"
        )));
        self.show_toast(format!("Renamed to {new_name}"), ToastKind::Success);
        true
    }

    /// Moves the current file to another folder (used by the Info panel pencil).
    pub fn move_current_to(&mut self, folder: PathBuf) {
        let Some(old_path) = self.current_path.clone() else {
            return;
        };
        let Some(name) = old_path.file_name().map(|name| name.to_os_string()) else {
            return;
        };
        let target_dir = folder.canonicalize().unwrap_or(folder);
        if old_path.parent() == Some(target_dir.as_path()) {
            return;
        }
        let target = target_dir.join(&name);
        if target.exists() {
            self.show_toast(
                format!(
                    "A file named \"{}\" already exists in that folder.",
                    name.to_string_lossy()
                ),
                ToastKind::Error,
            );
            return;
        }
        if let Err(error) = std::fs::rename(&old_path, &target) {
            self.show_toast(format!("Could not move the file: {error}"), ToastKind::Error);
            return;
        }
        self.replace_remembered_path(&old_path, &target);
        self.current_path = Some(target);
        let mut moved = false;
        if let Err(error) = self.set_folder(target_dir.clone()) {
            self.show_toast(
                format!("File moved, but the folder could not be refreshed: {error}"),
                ToastKind::Error,
            );
        } else {
            moved = true;
            self.preferences.last_directory = Some(target_dir.clone());
        }
        self.save_preferences();
        if moved {
            let folder_name = target_dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("the new folder");
            self.show_toast(format!("Moved to {folder_name}"), ToastKind::Success);
        }
    }

    /// Saves a copy of the current file next to the original (Edit > Save as).
    pub fn save_copy_as(&mut self) {
        let Some(source) = self.current_path.clone() else {
            self.show_toast("Open a photo first to save a copy.", ToastKind::Info);
            return;
        };
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let stem = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Duck Image");
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save a copy")
            .set_file_name(format!("{stem}-copy.{extension}"))
            .add_filter(format!("{} file", extension.to_ascii_uppercase()), &[extension.as_str()]);
        if let Some(parent) = source.parent() {
            dialog = dialog.set_directory(parent);
        }
        let Some(target) = dialog.save_file() else {
            return;
        };
        if target == source {
            self.show_toast(
                "Choose a different name to save a copy.",
                ToastKind::Info,
            );
            return;
        }
        match std::fs::copy(&source, &target) {
            Ok(_) => {
                let name = target
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("the copy");
                self.show_toast(format!("Saved a copy as {name}"), ToastKind::Success);
            }
            Err(error) => self.show_toast(
                format!("Could not save a copy: {error}"),
                ToastKind::Error,
            ),
        }
    }

    pub fn open_resize_dialog(&mut self) {
        let Some(media) = &self.media else {
            self.show_toast("Open a photo first to resize it.", ToastKind::Info);
            return;
        };
        let dimensions = media.dimensions();
        self.resize_width = format!("{}", dimensions[0].round() as u32);
        self.resize_height = format!("{}", dimensions[1].round() as u32);
        self.resize_lock = true;
        self.resize_error = None;
        self.resize_open = true;
    }

    /// Resizes the current frame and writes it to a new file.
    pub fn export_resized_copy(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
            let message = "Width and height must be between 1 and 16384 pixels.";
            self.resize_error = Some(message.into());
            self.show_toast(message, ToastKind::Error);
            return;
        }
        let Some(source) = self.current_path.clone() else {
            return;
        };
        let Some(media) = &self.media else {
            self.show_toast(
                "Wait for the frame to finish loading before resizing.",
                ToastKind::Info,
            );
            return;
        };
        let (pixel_width, pixel_height, pixels) = match media.copy_pixels() {
            Ok(frame) => frame,
            Err(error) => {
                self.show_toast(error, ToastKind::Error);
                return;
            }
        };
        let stem = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Duck Image");
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save resized image")
            .set_file_name(format!("{stem}-{width}x{height}.png"))
            .add_filter("PNG image", &["png"])
            .add_filter("JPEG image", &["jpg", "jpeg"]);
        if let Some(parent) = source.parent() {
            dialog = dialog.set_directory(parent);
        }
        let Some(target) = dialog.save_file() else {
            return;
        };
        let extension = target
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let result = (|| -> Result<(), String> {
            let source_image = image::RgbaImage::from_raw(pixel_width, pixel_height, pixels)
                .ok_or_else(|| "Could not read the current frame.".to_owned())?;
            let resized = image::imageops::resize(
                &source_image,
                width,
                height,
                image::imageops::FilterType::CatmullRom,
            );
            let dynamic = image::DynamicImage::ImageRgba8(resized);
            match extension.as_str() {
                "png" => dynamic.save(&target).map_err(|error| error.to_string()),
                "jpg" | "jpeg" => dynamic
                    .to_rgb8()
                    .save(&target)
                    .map_err(|error| error.to_string()),
                _ => Err("Choose a .png or .jpg file name.".to_owned()),
            }
        })();
        match result {
            Ok(()) => {
                self.resize_open = false;
                self.resize_error = None;
                let name = target
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("the resized image");
                self.show_toast(
                    format!("Resized image saved as {name}"),
                    ToastKind::Success,
                );
            }
            Err(error) => {
                self.resize_error = Some(error.clone());
                self.show_toast(error, ToastKind::Error);
            }
        }
    }

    pub fn set_as_desktop_background(&mut self) {
        let Some(media) = &self.media else {
            self.show_toast("Open a photo first to set it as your background.", ToastKind::Info);
            return;
        };
        let wallpaper = std::env::temp_dir().join("duck-image-wallpaper.png");
        match media.export_png(&wallpaper) {
            Ok(()) => {
                if win32::set_wallpaper(&wallpaper) {
                    self.show_toast("Desktop background updated.", ToastKind::Success);
                } else {
                    self.show_toast(
                        "Windows could not update the desktop background.",
                        ToastKind::Error,
                    );
                }
            }
            Err(error) => self.show_toast(error, ToastKind::Error),
        }
    }

    pub fn open_with_photos(&self) {
        if let Some(path) = &self.current_path {
            let uri = format!("ms-photos:viewer?fileName={}", Preferences::display_path(path));
            let _ = Command::new("cmd.exe")
                .args(["/C", "start", "", &uri])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }

    pub fn open_with_clipchamp(&self) {
        let _ = Command::new("cmd.exe")
            .args(["/C", "start", "", "https://app.clipchamp.com/"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    pub fn open_with_chooser(&self) {
        if let Some(path) = &self.current_path {
            let _ = Command::new("rundll32.exe")
                .args(["shell32.dll,OpenAs_RunDLL", &Preferences::display_path(path)])
                .spawn();
        }
    }

    pub fn open_feedback(&mut self) {
        self.feedback_open = true;
        self.feedback_error = None;
        self.help_open = false;
        self.resize_open = false;
    }

    fn windows_build() -> String {
        Command::new("cmd.exe")
            .args(["/C", "ver"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .map(|build| {
                build
                    .trim_start_matches("Microsoft Windows [Version ")
                    .trim_end_matches(']')
                    .to_owned()
            })
            .unwrap_or_default()
    }

    fn sanitized_error(&self, message: &str) -> String {
        let mut text = message.to_owned();
        if let Some(path) = &self.current_path {
            text = text.replace(&Preferences::display_path(path), "<file>");
            if let Some(parent) = path.parent() {
                text = text.replace(&Preferences::display_path(parent), "<folder>");
            }
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                text = text.replace(name, "<file>");
            }
        }
        text.replace(['\r', '\n'], " ")
    }

    fn feedback_report(&self) -> String {
        let mut body = self.feedback_text.trim().to_owned();
        if !self.feedback_include_system {
            return body;
        }
        body.push_str("\n\n---\nDuck Image ");
        body.push_str(APP_VERSION);
        body.push('\n');
        body.push_str(&format!(
            "System: {} ({})\n",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        let build = Self::windows_build();
        if !build.is_empty() {
            body.push_str(&format!("Windows build: {build}\n"));
        }
        body.push_str(&format!(
            "Theme: {}\n",
            match self.preferences.theme {
                ThemeChoice::Dark => "Dark",
                ThemeChoice::Light => "Light",
            }
        ));
        if let Some(media) = &self.media {
            let dimensions = media.dimensions();
            body.push_str(&format!(
                "Media: {} {}x{} ({})\n",
                media.format_label(),
                dimensions[0].round() as u32,
                dimensions[1].round() as u32,
                media.kind().label()
            ));
        }
        if let Some(error) = &self.load_error {
            body.push_str(&format!("Last error: {}\n", self.sanitized_error(error)));
        }
        body
    }

    fn validate_feedback(&mut self) -> Option<String> {
        let message = self.feedback_text.trim().to_owned();
        if message.is_empty() {
            let error = "Write a short message first.".to_owned();
            self.feedback_error = Some(error.clone());
            return None;
        }
        self.feedback_error = None;
        Some(message)
    }

    pub fn copy_feedback_to_clipboard(&mut self) {
        if self.validate_feedback().is_none() {
            return;
        }
        let body = self.feedback_report();
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(body)) {
            Ok(()) => {
                self.feedback_open = false;
                self.feedback_text.clear();
                self.feedback_error = None;
                self.show_toast("Feedback copied to the clipboard.", ToastKind::Success);
            }
            Err(error) => {
                let message = format!("Could not copy feedback: {error}");
                self.feedback_error = Some(message.clone());
                self.show_toast(message, ToastKind::Error);
            }
        }
    }

    pub fn open_feedback_issue(&mut self, ctx: &Context) {
        let Some(message) = self.validate_feedback() else {
            return;
        };
        let report = self.feedback_report();
        let summary: String = message
            .lines()
            .next()
            .unwrap_or("Feedback")
            .trim()
            .chars()
            .take(72)
            .collect();
        let title = format!("Feedback: {summary}");
        let mut url = format!(
            "{GITHUB_REPO_URL}/issues/new?title={}&body={}",
            percent_encode(&title),
            percent_encode(&report)
        );
        let body_prefilled = url.len() <= 7500;
        if !body_prefilled {
            url = format!(
                "{GITHUB_REPO_URL}/issues/new?title={}",
                percent_encode(&title)
            );
        }
        let copied = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(report));
        ctx.open_url(egui::OpenUrl::new_tab(url));
        match copied {
            Ok(()) => {
                self.feedback_open = false;
                self.feedback_text.clear();
                self.feedback_error = None;
                self.show_toast(
                    if body_prefilled {
                        "Report copied and the GitHub issue page opened. Review it, then submit the issue."
                    } else {
                        "Report copied and the GitHub issue page opened. Paste the report into the issue, then submit it."
                    },
                    ToastKind::Success,
                );
            }
            Err(error) => {
                self.feedback_error = Some(format!("Could not copy the report: {error}"));
            }
        }
    }

    pub fn register_file_types(&mut self) {
        let Some(script) = windows_integration_script() else {
            self.show_toast(
                "The Windows registration helper is missing from this package.",
                ToastKind::Error,
            );
            return;
        };
        let result = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .arg("-Register")
            .creation_flags(0x0800_0000)
            .output();
        match result {
            Ok(output) if output.status.success() => self.show_toast(
                "Duck Image is registered. Choose your defaults in Windows Settings.",
                ToastKind::Success,
            ),
            Ok(output) => {
                let error = String::from_utf8_lossy(&output.stderr);
                self.show_toast(
                    format!("Could not register Duck Image: {}", error.trim()),
                    ToastKind::Error,
                );
            }
            Err(error) => self.show_toast(
                format!("Could not start Windows registration: {error}"),
                ToastKind::Error,
            ),
        }
    }

    pub fn open_default_app_settings(&mut self) {
        let result = Command::new("explorer.exe")
            .arg("ms-settings:defaultapps")
            .creation_flags(0x0800_0000)
            .spawn();
        if let Err(error) = result {
            self.show_toast(
                format!("Could not open Windows app settings: {error}"),
                ToastKind::Error,
            );
        }
    }

    fn poll_media_loader(&mut self, ctx: &Context) {
        while let Ok(response) = self.media_responses.try_recv() {
            if response.generation != self.load_generation {
                continue;
            }
            self.loading = false;
            match response.result {
                Ok(decoded) => {
                    self.media = Some(LoadedMedia::new(decoded, &response.path, ctx));
                    self.load_error = None;
                    let name = response
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("Duck Image");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                        "{name} — Duck Image"
                    )));
                }
                Err(error) => {
                    self.media = None;
                    self.load_error = Some(error.clone());
                    self.show_toast(error, ToastKind::Error);
                }
            }
        }
    }

    /// Returns the cached thumbnail for `path`, marking it as recently used.
    pub fn thumbnail_texture(&mut self, path: &Path) -> Option<egui::TextureHandle> {
        let texture = self.thumbnail_textures.get(path).cloned()?;
        self.thumbnail_last_used
            .insert(path.to_path_buf(), self.thumbnail_frame);
        Some(texture)
    }

    pub fn request_thumbnail(&mut self, path: &Path) {
        if !self.thumbnail_textures.contains_key(path) {
            self.thumbnail_worker.request(path);
        }
    }

    fn poll_thumbnails(&mut self, ctx: &Context) {
        let options =
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        for (path, result) in self.thumbnail_worker.poll() {
            if let Ok(thumbnail) = result {
                self.thumbnail_textures
                    .entry(path.clone())
                    .or_insert_with(|| {
                        ctx.load_texture("duck-thumbnail", thumbnail.color_image(), options)
                    });
                self.thumbnail_last_used
                    .insert(path, self.thumbnail_frame);
            }
        }
        self.prune_thumbnail_cache();
        if self.page == Page::Gallery {
            let missing = self.gallery_indices().into_iter().any(|index| {
                self.entries
                    .get(index)
                    .is_some_and(|entry| !self.thumbnail_textures.contains_key(&entry.path))
            });
            if missing {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
    }

    fn prune_thumbnail_cache(&mut self) {
        // Crisp 768 px thumbnails cost roughly 1–1.5 MB each, so keep the cache
        // bounded and evict the least recently drawn ones first.
        const MAX_TEXTURES: usize = 120;
        const TARGET_TEXTURES: usize = 90;
        const MAX_BYTES: usize = 128 * 1024 * 1024;
        const TARGET_BYTES: usize = 96 * 1024 * 1024;
        let bytes: usize = self
            .thumbnail_textures
            .values()
            .map(|texture| {
                let [width, height] = texture.size();
                width * height * 4
            })
            .sum();
        if self.thumbnail_textures.len() <= MAX_TEXTURES && bytes <= MAX_BYTES {
            return;
        }
        let mut order: Vec<(PathBuf, u64, usize)> = self
            .thumbnail_textures
            .iter()
            .map(|(path, texture)| {
                let [width, height] = texture.size();
                let used = self
                    .thumbnail_last_used
                    .get(path)
                    .copied()
                    .unwrap_or(0);
                (path.clone(), used, width * height * 4)
            })
            .collect();
        order.sort_by_key(|(_, used, _)| *used);
        let mut count = self.thumbnail_textures.len();
        let mut total = bytes;
        for (path, _, size) in order {
            if count <= TARGET_TEXTURES && total <= TARGET_BYTES {
                break;
            }
            self.thumbnail_textures.remove(&path);
            self.thumbnail_last_used.remove(&path);
            self.thumbnail_worker.forget(&path);
            count -= 1;
            total = total.saturating_sub(size);
        }
    }

    fn handle_dropped_files(&mut self, ctx: &Context) {
        let paths: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if let Some(path) = paths.into_iter().next() {
            if path.is_dir() {
                self.open_folder(path);
            } else {
                self.select_path(path);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (control, shift, alt) = ctx.input(|input| {
            (
                input.modifiers.command,
                input.modifiers.shift,
                input.modifiers.alt,
            )
        });
        let editing = ctx.memory(|memory| memory.focused().is_some());
        let pressed = |key| ctx.input(|input| input.key_pressed(key));
        if pressed(egui::Key::Escape) {
            let popup_open = egui::Popup::is_any_open(ctx);
            if self.fullscreen {
                self.set_fullscreen(ctx, false);
            } else if self.resize_open {
                self.resize_open = false;
                self.resize_error = None;
            } else if self.feedback_open {
                self.feedback_open = false;
                self.feedback_error = None;
            } else if self.delete_confirm_open {
                self.delete_confirm_open = false;
                self.delete_targets.clear();
            } else if self.help_open {
                self.help_open = false;
            } else if self.rename_edit {
                self.rename_edit = false;
                self.rename_error = None;
            } else if self.info_open {
                self.info_open = false;
            } else if self.page == Page::Settings {
                self.leave_settings();
            } else if self.gallery_select_mode {
                self.exit_gallery_select();
            } else if !popup_open && self.preferences.show_sidebar {
                self.close_drawer();
            } else if !popup_open {
                self.stop_slideshow();
            }
            return;
        }
        // Menus, dialogs, the help window and the navigation drawer own the keyboard
        // while they are open; viewer shortcuts must not change the picture behind them.
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        if self.resize_open || self.feedback_open || self.delete_confirm_open || self.help_open {
            return;
        }
        if self.preferences.show_sidebar {
            if pressed(egui::Key::B) {
                self.close_drawer();
            }
            return;
        }
        if pressed(egui::Key::F11) && (self.page == Page::Viewer || self.fullscreen) {
            self.set_fullscreen(ctx, !self.fullscreen);
            return;
        }
        if pressed(egui::Key::F5) {
            self.refresh_library();
            return;
        }
        if editing {
            return;
        }
        if control && !alt {
            if pressed(egui::Key::O) {
                if shift {
                    self.open_folder_dialog();
                } else {
                    self.open_dialog();
                }
                return;
            }
            if pressed(egui::Key::S) {
                self.save_copy_as();
                return;
            }
            if self.page == Page::Viewer && pressed(egui::Key::C) {
                self.copy_image();
                return;
            }
            if self.page == Page::Viewer && pressed(egui::Key::L) {
                self.copy_path();
                return;
            }
            if control && pressed(egui::Key::A) && self.page == Page::Gallery && self.gallery_select_mode {
                self.select_all_gallery();
                return;
            }
        }
        if pressed(egui::Key::B) {
            self.toggle_sidebar();
            return;
        }
        if pressed(egui::Key::Slash) && shift {
            self.help_open = !self.help_open;
            return;
        }
        if self.page == Page::Gallery {
            if self.gallery_select_mode
                && !control
                && pressed(egui::Key::Delete)
            {
                self.request_delete_selected();
            }
            return;
        }
        if self.page == Page::Settings {
            return;
        }
        if pressed(egui::Key::ArrowRight) || pressed(egui::Key::PageDown) {
            self.navigate(1);
        } else if pressed(egui::Key::ArrowLeft) || pressed(egui::Key::PageUp) {
            self.navigate(-1);
        } else if pressed(egui::Key::Home) {
            self.first_last(false);
        } else if pressed(egui::Key::End) {
            self.first_last(true);
        } else if pressed(egui::Key::Space) {
            self.toggle_playback_or_slideshow();
        } else if pressed(egui::Key::F) {
            self.toggle_filmstrip();
        } else if pressed(egui::Key::I) {
            self.info_open = !self.info_open;
        } else if pressed(egui::Key::S) {
            self.toggle_favorite();
        } else if pressed(egui::Key::Delete) && self.current_path.is_some() {
            self.request_delete_current();
        } else if pressed(egui::Key::R) {
            self.view.rotate(!shift);
        } else if pressed(egui::Key::H) {
            self.view.flip_x = !self.view.flip_x;
        } else if pressed(egui::Key::V) {
            self.view.flip_y = !self.view.flip_y;
        } else if self.media.is_some() {
            if (pressed(egui::Key::Plus) || pressed(egui::Key::Equals))
                && let Some(pointer) = ctx.input(|input| input.pointer.latest_pos())
            {
                self.view.zoom_at(1.2, pointer, self.viewport);
            } else if pressed(egui::Key::Minus)
                && let Some(pointer) = ctx.input(|input| input.pointer.latest_pos())
            {
                self.view.zoom_at(1.0 / 1.2, pointer, self.viewport);
            } else if pressed(egui::Key::Num0) {
                self.view.reset();
            } else if pressed(egui::Key::Num1)
                && let Some(media) = &self.media
            {
                self.view.actual_size(media.dimensions(), self.viewport);
            }
        }
    }

    fn save_preferences(&mut self) {
        if let Err(error) = self.preferences.save() {
            self.show_toast(
                format!("Could not save preferences: {error}"),
                ToastKind::Error,
            );
        }
    }

    fn draw_toast(&mut self, ctx: &Context) {
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| Instant::now() >= toast.expires)
        {
            self.toast = None;
        }
        let Some(toast) = self.toast.clone() else {
            return;
        };
        let theme = self.preferences.theme;
        let color = match toast.kind {
            ToastKind::Info => theme::accent_color(theme),
            ToastKind::Success => theme::success_text(theme),
            ToastKind::Error => theme::error_text(theme),
        };
        let bottom_offset = if self.page == Page::Viewer && self.chrome_visible && self.media.is_some() {
            -58.0
        } else {
            -16.0
        };
        egui::Area::new(egui::Id::new("duck-toast"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, bottom_offset))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::card_color(theme))
                    .corner_radius(8)
                    .stroke(egui::Stroke::new(1.0_f32, theme::border_color(theme)))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(90),
                    })
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("●").size(9.0).color(color));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&toast.message)
                                        .size(13.0)
                                        .color(theme::text_color(theme)),
                                )
                                .wrap(),
                            );
                            if theme::icon_button_small(ui, theme::Icon::Close, "Dismiss").clicked() {
                                self.toast = None;
                            }
                        });
                    });
            });
    }
}

impl eframe::App for DuckApp {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        DuckApp::update(self, ctx, frame);
    }
}

impl Drop for DuckApp {
    fn drop(&mut self) {
        let _ = self.preferences.save();
    }
}

pub fn duck_icon() -> IconData {
    const SIZE: u32 = 64;
    let mut pixels = vec![0_u8; (SIZE * SIZE * 4) as usize];
    let mut blend = |x: u32, y: u32, fill: [u8; 4], coverage: f32| {
        let offset = ((y * SIZE + x) * 4) as usize;
        let old: [u8; 4] = pixels[offset..offset + 4].try_into().unwrap();
        let source_alpha = coverage * fill[3] as f32 / 255.0;
        let old_alpha = old[3] as f32 / 255.0;
        let alpha = source_alpha + old_alpha * (1.0 - source_alpha);
        if alpha <= 0.0 {
            return;
        }
        for channel in 0..3 {
            let value = (fill[channel] as f32 * source_alpha
                + old[channel] as f32 * old_alpha * (1.0 - source_alpha))
                / alpha;
            pixels[offset + channel] = value.round().clamp(0.0, 255.0) as u8;
        }
        pixels[offset + 3] = (alpha * 255.0).round() as u8;
    };
    let pad = 4.0_f32;
    let min_b = pad;
    let max_b = SIZE as f32 - pad;
    let corner_r = 14.0_f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            // Rounded squircle SDF
            let cx = px.clamp(min_b + corner_r, max_b - corner_r);
            let cy = py.clamp(min_b + corner_r, max_b - corner_r);
            let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - corner_r;
            if dist <= 0.5 && px >= min_b && px <= max_b && py >= min_b && py <= max_b {
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if dist >= -2.5 {
                    blend(x, y, [255, 205, 45, 255], cov);
                } else {
                    blend(x, y, [28, 34, 44, 255], cov);
                }
            }
            // Inner mountains & sun
            if px >= 12.0 && px <= 52.0 && py >= 12.0 && py <= 52.0 {
                if point_in_triangle((px, py), (13.0, 49.0), (27.0, 25.0), (39.0, 49.0)) {
                    blend(x, y, [255, 205, 45, 255], 1.0);
                }
                if point_in_triangle((px, py), (29.0, 49.0), (41.0, 31.0), (51.0, 49.0)) {
                    blend(x, y, [245, 137, 32, 255], 1.0);
                }
                let sun_d = ((px - 42.0).powi(2) + (py - 21.0).powi(2)).sqrt();
                if sun_d <= 5.0 {
                    blend(x, y, [255, 205, 45, 255], (5.0 - sun_d).clamp(0.0, 1.0));
                }
            }
        }
    }
    IconData {
        rgba: pixels,
        width: SIZE,
        height: SIZE,
    }
}

fn point_in_triangle(point: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let cross = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let ab = cross(a, b, point);
    let bc = cross(b, c, point);
    let ca = cross(c, a, point);
    (ab >= 0.0 && bc >= 0.0 && ca >= 0.0) || (ab <= 0.0 && bc <= 0.0 && ca <= 0.0)
}

fn windows_integration_script() -> Option<PathBuf> {
    let packaged = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .map(|directory| directory.join("tools").join("register-file-types.ps1"));
    if packaged.as_ref().is_some_and(|path| path.is_file()) {
        return packaged;
    }
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tools")
        .join("register-file-types.ps1");
    development.is_file().then_some(development)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_layout_separates_texture_size_from_bounds() {
        let viewport = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 800.0));
        let mut view = ViewTransform::default();
        let layout = view.layout([1000.0, 500.0], viewport);
        assert!((layout.size.x - 800.0).abs() < 0.001);
        assert!((layout.size.y - 400.0).abs() < 0.001);
        assert_eq!(layout.bounds, layout.size);

        view.rotation = 1;
        let layout = view.layout([1000.0, 500.0], viewport);
        assert!((layout.size.x - 800.0).abs() < 0.001);
        assert!((layout.size.y - 400.0).abs() < 0.001);
        assert!((layout.bounds.x - 400.0).abs() < 0.001);
        assert!((layout.bounds.y - 800.0).abs() < 0.001);
    }

    #[test]
    fn feedback_url_encoding_escapes_reserved_characters() {
        assert_eq!(
            percent_encode("Duck Image 0.2.0? a&b=c\n"),
            "Duck%20Image%200.2.0%3F%20a%26b%3Dc%0A"
        );
        assert_eq!(percent_encode("a-b_c.d~"), "a-b_c.d~");
    }
}
