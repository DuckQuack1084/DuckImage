use crate::library::ThemeChoice;
use egui::{
    Button, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Galley, Id, Mesh, Painter, Pos2, Response, Sense, Shadow, Shape, Stroke, StrokeKind,
    TextStyle, Ui, Vec2, epaint::Vertex, vec2,
};
use std::ops::RangeInclusive;

// Brand colour: kept for the app mark only.
pub const DUCK_YELLOW: Color32 = Color32::from_rgb(255, 205, 45);
pub const DUCK_ORANGE: Color32 = Color32::from_rgb(245, 137, 32);

// Windows 11 Photos-like palette.
pub const DARK_BG: Color32 = Color32::from_rgb(31, 31, 31);
pub const DARK_CHROME: Color32 = Color32::from_rgb(32, 32, 32);
pub const DARK_ELEVATED: Color32 = Color32::from_rgb(43, 43, 43);
pub const DARK_HOVER: Color32 = Color32::from_rgb(51, 51, 51);
pub const DARK_PRESSED: Color32 = Color32::from_rgb(39, 39, 39);
pub const DARK_BORDER: Color32 = Color32::from_rgb(58, 58, 58);
pub const DARK_RAIL: Color32 = Color32::from_rgb(77, 77, 77);
pub const DARK_TEXT: Color32 = Color32::from_rgb(243, 243, 243);
pub const DARK_MUTED: Color32 = Color32::from_rgb(176, 176, 176);
pub const DARK_SUBTLE: Color32 = Color32::from_rgb(138, 138, 138);
pub const DARK_ACCENT: Color32 = Color32::from_rgb(96, 205, 255);
pub const DARK_ACCENT_HOVER: Color32 = Color32::from_rgb(128, 216, 255);

pub const LIGHT_BG: Color32 = Color32::from_rgb(243, 243, 243);
pub const LIGHT_CHROME: Color32 = Color32::from_rgb(250, 250, 250);
pub const LIGHT_ELEVATED: Color32 = Color32::from_rgb(255, 255, 255);
pub const LIGHT_HOVER: Color32 = Color32::from_rgb(229, 229, 229);
pub const LIGHT_PRESSED: Color32 = Color32::from_rgb(219, 219, 219);
pub const LIGHT_BORDER: Color32 = Color32::from_rgb(214, 214, 214);
pub const LIGHT_RAIL: Color32 = Color32::from_rgb(198, 198, 198);
pub const LIGHT_TEXT: Color32 = Color32::from_rgb(27, 27, 27);
pub const LIGHT_MUTED: Color32 = Color32::from_rgb(95, 95, 95);
pub const LIGHT_SUBTLE: Color32 = Color32::from_rgb(122, 122, 122);
pub const LIGHT_ACCENT: Color32 = Color32::from_rgb(0, 103, 192);
pub const LIGHT_ACCENT_HOVER: Color32 = Color32::from_rgb(25, 122, 211);

#[allow(dead_code)]
pub const TEXT_LIGHT_MUTED: Color32 = DARK_MUTED;
pub const SUCCESS: Color32 = Color32::from_rgb(108, 203, 95);
pub const SUCCESS_LIGHT: Color32 = Color32::from_rgb(15, 123, 15);
pub const ERROR: Color32 = Color32::from_rgb(255, 153, 164);
pub const ERROR_LIGHT: Color32 = Color32::from_rgb(196, 43, 28);
pub const DANGER: Color32 = Color32::from_rgb(196, 43, 28);

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        ("DuckSans", r"C:\Windows\Fonts\segoeui.ttf"),
        ("DuckSansSemibold", r"C:\Windows\Fonts\segoeuib.ttf"),
        ("DuckSymbols", r"C:\Windows\Fonts\seguisym.ttf"),
    ];
    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.into(), std::sync::Arc::new(FontData::from_owned(bytes)));
        }
    }
    if fonts.font_data.contains_key("DuckSans") {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "DuckSans".into());
    }
    if fonts.font_data.contains_key("DuckSymbols") {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("DuckSymbols".into());
    }
    let semibold_family = FontFamily::Name("DuckSansSemibold".into());
    fonts
        .families
        .entry(semibold_family.clone())
        .or_insert_with(|| vec!["Ubuntu-Light".into()]);
    if fonts.font_data.contains_key("DuckSansSemibold") {
        fonts
            .families
            .get_mut(&semibold_family)
            .unwrap()
            .insert(0, "DuckSansSemibold".into());
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &Context, theme: ThemeChoice) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = vec2(6.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.slider_width = 120.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.0, FontFamily::Proportional)),
        (
            TextStyle::Heading,
            FontId::new(18.0, FontFamily::Name("DuckSansSemibold".into())),
        ),
        (
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        ),
    ]
    .into_iter()
    .collect();

    let mut visuals = match theme {
        ThemeChoice::Dark => egui::Visuals::dark(),
        ThemeChoice::Light => egui::Visuals::light(),
    };
    let accent = accent_text(theme);
    visuals.panel_fill = chrome_color(theme);
    visuals.window_fill = card_color(theme);
    visuals.extreme_bg_color = background_color(theme);
    visuals.faint_bg_color = hover_color(theme);
    visuals.code_bg_color = card_color(theme);
    visuals.override_text_color = Some(text_color(theme));
    visuals.selection.bg_fill = accent.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);
    visuals.hyperlink_color = accent;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, border_color(theme));
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if theme == ThemeChoice::Dark { 130 } else { 36 }),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 5],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if theme == ThemeChoice::Dark { 120 } else { 30 }),
    };
    visuals.slider_trailing_fill = true;

    for state in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(6);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0_f32, text_color(theme));
        state.expansion = 0.0;
    }
    visuals.widgets.noninteractive.bg_fill = card_color(theme);
    visuals.widgets.noninteractive.weak_bg_fill = card_color(theme);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border_color(theme));
    visuals.widgets.inactive.bg_fill = rail_color(theme);
    visuals.widgets.inactive.weak_bg_fill = card_color(theme);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.bg_fill = hover_color(theme);
    visuals.widgets.hovered.weak_bg_fill = hover_color(theme);
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, text_color(theme));
    visuals.widgets.active.bg_fill = accent.gamma_multiply(0.32);
    visuals.widgets.active.weak_bg_fill = accent.gamma_multiply(0.18);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, text_color(theme));
    visuals.widgets.open.bg_fill = hover_color(theme);
    visuals.widgets.open.weak_bg_fill = hover_color(theme);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, text_color(theme));
    visuals.interact_cursor = Some(CursorIcon::PointingHand);

    style.visuals = visuals;
    ctx.set_theme(match theme {
        ThemeChoice::Dark => egui::Theme::Dark,
        ThemeChoice::Light => egui::Theme::Light,
    });
    ctx.set_style(style);
}

pub fn background_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_BG,
        ThemeChoice::Light => LIGHT_BG,
    }
}

/// The title bar, bottom bar and canvas share one seamless surface.
pub fn chrome_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_CHROME,
        ThemeChoice::Light => LIGHT_CHROME,
    }
}

pub fn panel_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_ELEVATED,
        ThemeChoice::Light => LIGHT_ELEVATED,
    }
}

pub fn card_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_ELEVATED,
        ThemeChoice::Light => LIGHT_ELEVATED,
    }
}

pub fn hover_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_HOVER,
        ThemeChoice::Light => LIGHT_HOVER,
    }
}

pub fn pressed_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_PRESSED,
        ThemeChoice::Light => LIGHT_PRESSED,
    }
}

pub fn border_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_BORDER,
        ThemeChoice::Light => LIGHT_BORDER,
    }
}

pub fn rail_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_RAIL,
        ThemeChoice::Light => LIGHT_RAIL,
    }
}

/// Background of gallery/settings pages.
pub fn page_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => Color32::from_rgb(32, 32, 32),
        ThemeChoice::Light => Color32::from_rgb(243, 243, 243),
    }
}

/// Background of the slim navigation rail.
pub fn rail_bg(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => Color32::from_rgb(27, 27, 27),
        ThemeChoice::Light => Color32::from_rgb(236, 236, 236),
    }
}

/// Background of cards on gallery/settings pages (slightly lifted from the page).
pub fn surface_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => Color32::from_rgb(43, 43, 43),
        ThemeChoice::Light => Color32::from_rgb(255, 255, 255),
    }
}

/// Fill for text inputs and dropdown pills.
pub fn field_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => Color32::from_rgb(58, 58, 58),
        ThemeChoice::Light => Color32::from_rgb(232, 232, 232),
    }
}

pub fn accent_tint(theme: ThemeChoice, alpha: u8) -> Color32 {
    let accent = accent_color(theme);
    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha)
}

pub fn text_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_TEXT,
        ThemeChoice::Light => LIGHT_TEXT,
    }
}

pub fn muted_text(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_MUTED,
        ThemeChoice::Light => LIGHT_MUTED,
    }
}

pub fn subtle_text(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_SUBTLE,
        ThemeChoice::Light => LIGHT_SUBTLE,
    }
}

pub fn accent_text(theme: ThemeChoice) -> Color32 {
    accent_color(theme)
}

pub fn accent_color(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_ACCENT,
        ThemeChoice::Light => LIGHT_ACCENT,
    }
}

pub fn accent_hover(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => DARK_ACCENT_HOVER,
        ThemeChoice::Light => LIGHT_ACCENT_HOVER,
    }
}

/// Text/icon colour placed on top of a filled accent button.
pub fn accent_ink(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => Color32::from_rgb(0, 18, 30),
        ThemeChoice::Light => Color32::WHITE,
    }
}

pub fn success_text(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => SUCCESS,
        ThemeChoice::Light => SUCCESS_LIGHT,
    }
}

pub fn error_text(theme: ThemeChoice) -> Color32 {
    match theme {
        ThemeChoice::Dark => ERROR,
        ThemeChoice::Light => ERROR_LIGHT,
    }
}

pub fn theme_of(ui: &Ui) -> ThemeChoice {
    if ui.visuals().dark_mode {
        ThemeChoice::Dark
    } else {
        ThemeChoice::Light
    }
}

pub fn dialog_frame(theme: ThemeChoice) -> egui::Frame {
    egui::Frame::new()
        .fill(card_color(theme))
        .corner_radius(10)
        .stroke(Stroke::new(1.0_f32, border_color(theme)))
        .inner_margin(18)
        .shadow(Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if theme == ThemeChoice::Dark { 130 } else { 36 }),
        })
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    OpenFolder,
    Sidebar,
    Filmstrip,
    Info,
    Settings,
    Play,
    Pause,
    Previous,
    Next,
    Plus,
    Minus,
    Fit,
    ActualSize,
    Rotate,
    RotateCcw,
    FlipHorizontal,
    FlipVertical,
    Fullscreen,
    Loop,
    Export,
    Help,
    Refresh,
    Image,
    Video,
    Gif,
    Slideshow,
    StepBack,
    StepForward,
    Star,
    StarFilled,
    Trash,
    Grid,
    Map,
    Transform,
    More,
    Copy,
    ChevronDown,
    ChevronRight,
    Close,
    Menu,
    Heart,
    HeartFilled,
    Monitor,
    LayoutGrid,
    Sort,
    Filter,
    Check,
    Save,
    Resize,
    Lock,
    Feedback,
    Palette,
    Folder,
    Pencil,
    Link,
}

fn icon_asset(icon: Icon) -> &'static [u8] {
    match icon {
        Icon::OpenFolder => include_bytes!("../assets/icons/png/folder-open.png"),
        Icon::Sidebar => include_bytes!("../assets/icons/png/panel-left.png"),
        Icon::Filmstrip => include_bytes!("../assets/icons/png/film.png"),
        Icon::Info => include_bytes!("../assets/icons/png/info.png"),
        Icon::Settings => include_bytes!("../assets/icons/png/settings.png"),
        Icon::Play => include_bytes!("../assets/icons/png/play.png"),
        Icon::Pause => include_bytes!("../assets/icons/png/pause.png"),
        Icon::Previous => include_bytes!("../assets/icons/png/skip-back.png"),
        Icon::Next => include_bytes!("../assets/icons/png/skip-forward.png"),
        Icon::Plus => include_bytes!("../assets/icons/png/plus.png"),
        Icon::Minus => include_bytes!("../assets/icons/png/minus.png"),
        Icon::Fit => include_bytes!("../assets/icons/png/maximize.png"),
        Icon::ActualSize => include_bytes!("../assets/icons/png/expand.png"),
        Icon::Rotate => include_bytes!("../assets/icons/png/rotate-cw.png"),
        Icon::RotateCcw => include_bytes!("../assets/icons/png/rotate-ccw.png"),
        Icon::FlipHorizontal => include_bytes!("../assets/icons/png/flip-horizontal.png"),
        Icon::FlipVertical => include_bytes!("../assets/icons/png/flip-vertical.png"),
        Icon::Fullscreen => include_bytes!("../assets/icons/png/maximize-2.png"),
        Icon::Loop => include_bytes!("../assets/icons/png/repeat.png"),
        Icon::Export => include_bytes!("../assets/icons/png/download.png"),
        Icon::Help => include_bytes!("../assets/icons/png/circle-help.png"),
        Icon::Refresh => include_bytes!("../assets/icons/png/refresh-cw.png"),
        Icon::Image => include_bytes!("../assets/icons/png/image.png"),
        Icon::Video => include_bytes!("../assets/icons/png/video.png"),
        Icon::Gif => include_bytes!("../assets/icons/png/file-image.png"),
        Icon::Slideshow => include_bytes!("../assets/icons/png/presentation.png"),
        Icon::StepBack => include_bytes!("../assets/icons/png/step-back.png"),
        Icon::StepForward => include_bytes!("../assets/icons/png/step-forward.png"),
        Icon::Star => include_bytes!("../assets/icons/png/star.png"),
        Icon::StarFilled => include_bytes!("../assets/icons/png/star-filled.png"),
        Icon::Trash => include_bytes!("../assets/icons/png/trash-2.png"),
        Icon::Grid => include_bytes!("../assets/icons/png/grid-3x3.png"),
        Icon::Map => include_bytes!("../assets/icons/png/map.png"),
        Icon::Transform => include_bytes!("../assets/icons/png/sliders-horizontal.png"),
        Icon::More => include_bytes!("../assets/icons/png/ellipsis.png"),
        Icon::Copy => include_bytes!("../assets/icons/png/copy.png"),
        Icon::ChevronDown => include_bytes!("../assets/icons/png/chevron-down.png"),
        Icon::ChevronRight => include_bytes!("../assets/icons/png/chevron-right.png"),
        Icon::Close => include_bytes!("../assets/icons/png/x.png"),
        Icon::Menu => include_bytes!("../assets/icons/png/menu.png"),
        Icon::Heart => include_bytes!("../assets/icons/png/heart.png"),
        Icon::HeartFilled => include_bytes!("../assets/icons/png/heart-filled.png"),
        Icon::Monitor => include_bytes!("../assets/icons/png/monitor.png"),
        Icon::LayoutGrid => include_bytes!("../assets/icons/png/layout-grid.png"),
        Icon::Sort => include_bytes!("../assets/icons/png/arrow-up-down.png"),
        Icon::Filter => include_bytes!("../assets/icons/png/filter.png"),
        Icon::Check => include_bytes!("../assets/icons/png/check.png"),
        Icon::Save => include_bytes!("../assets/icons/png/save.png"),
        Icon::Resize => include_bytes!("../assets/icons/png/resize.png"),
        Icon::Lock => include_bytes!("../assets/icons/png/lock.png"),
        Icon::Feedback => include_bytes!("../assets/icons/png/message.png"),
        Icon::Palette => include_bytes!("../assets/icons/png/palette.png"),
        Icon::Folder => include_bytes!("../assets/icons/png/folder.png"),
        Icon::Pencil => include_bytes!("../assets/icons/png/pencil.png"),
        Icon::Link => include_bytes!("../assets/icons/png/link.png"),
    }
}

/// Loads (and caches) the tintable white texture for a Lucide icon.
pub fn icon_texture(ctx: &Context, icon: Icon) -> Option<egui::TextureId> {
    let id = Id::new(("duck-lucide-icon-v2", icon));
    let cached = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id));
    if let Some(texture) = cached {
        return Some(texture.id());
    }
    let image = image::load_from_memory(icon_asset(icon)).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let colors: Vec<Color32> = rgba
        .into_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| Color32::from_rgba_unmultiplied(255, 255, 255, pixel[3]))
        .collect();
    let pixels = egui::ColorImage::new([width as usize, height as usize], colors);
    // Mipmaps keep the 96 px source crisp and even when drawn at 12–20 px.
    let texture = ctx.load_texture(
        format!("duck-icon-{icon:?}"),
        pixels,
        egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
    );
    let texture_id = texture.id();
    ctx.data_mut(|data| data.insert_temp(id, texture));
    Some(texture_id)
}

pub fn draw_icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    // Tiny stroked glyphs are drawn as vectors so they stay crisp at any size.
    match icon {
        Icon::Plus => {
            let k = size / 24.0;
            let stroke = Stroke::new((2.0 * k).max(1.2), color);
            let arm = 7.0 * k;
            painter.line_segment(
                [center - vec2(arm, 0.0), center + vec2(arm, 0.0)],
                stroke,
            );
            painter.line_segment(
                [center - vec2(0.0, arm), center + vec2(0.0, arm)],
                stroke,
            );
            return;
        }
        Icon::ChevronDown => {
            let k = size / 24.0;
            let stroke = Stroke::new((2.0 * k).max(1.2), color);
            painter.line(
                vec![
                    center + vec2(-6.0 * k, -3.0 * k),
                    center + vec2(0.0, 3.0 * k),
                    center + vec2(6.0 * k, -3.0 * k),
                ],
                stroke,
            );
            return;
        }
        _ => {}
    }
    let Some(texture_id) = icon_texture(painter.ctx(), icon) else {
        painter.circle_stroke(center, size * 0.4, Stroke::new(1.2_f32, color));
        return;
    };
    let rect = egui::Rect::from_center_size(center, vec2(size, size));
    painter.image(
        texture_id,
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        color,
    );
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    icon_button_selected(ui, icon, tooltip, false)
}

pub fn icon_button_selected(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    selected: bool,
) -> Response {
    icon_button_full(ui, icon, tooltip, selected, vec2(34.0, 32.0), 18.0)
}

pub fn icon_button_small(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    icon_button_full(ui, icon, tooltip, false, vec2(28.0, 28.0), 15.0)
}

fn icon_button_full(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    selected: bool,
    size: Vec2,
    icon_size: f32,
) -> Response {
    let theme = theme_of(ui);
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let accent = accent_color(theme);
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let fill = if selected {
            accent.gamma_multiply(if hovered { 0.28 } else { 0.18 })
        } else if pressed {
            pressed_color(theme)
        } else if hovered {
            hover_color(theme)
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect.shrink(1.0), CornerRadius::same(6), fill);
        }
        let color = if !enabled {
            subtle_text(theme).gamma_multiply(0.65)
        } else if selected {
            accent
        } else {
            text_color(theme)
        };
        draw_icon(ui.painter(), icon, rect.center(), icon_size, color);
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// Y position that optically centres a single-line galley's actual glyph ink on `center_y`.
///
/// A galley's box includes ascent, descent and line gap, so centring the box makes text
/// look a pixel or two too low next to icons and chevrons. Centring the inked mesh bounds
/// keeps labels visually aligned with vector icons at any font size.
pub fn ink_centered_y(galley: &Galley, center_y: f32) -> f32 {
    let ink = galley.mesh_bounds;
    let ink_center = if ink.is_positive() {
        ink.center().y
    } else {
        galley.size().y * 0.5
    };
    center_y - ink_center
}

/// Compact labelled button used for the top bar pills ("Transform", "Open").
pub fn menu_pill_button(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    tooltip: &str,
) -> Response {
    pill_button_inner(ui, label, icon, true, tooltip)
}

fn pill_button_inner(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    chevron: bool,
    tooltip: &str,
) -> Response {
    let theme = theme_of(ui);
    let font = FontId::new(13.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color(theme));
    let mut width = 12.0 + galley.size().x + 12.0;
    if icon.is_some() {
        width += 18.0 + 5.0;
    }
    if chevron {
        width += 4.0 + 14.0;
    }
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let fill = if pressed {
            pressed_color(theme)
        } else if hovered {
            hover_color(theme)
        } else {
            card_color(theme)
        };
        let corner = CornerRadius::same(6);
        ui.painter().rect_filled(rect, corner, fill);
        let content_left = rect.left() + 12.0;
        let mut x = content_left;
        if let Some(icon) = icon {
            draw_icon(
                ui.painter(),
                icon,
                Pos2::new(x + 9.0, rect.center().y),
                18.0,
                text_color(theme),
            );
            x += 18.0 + 5.0;
        }
        ui.painter().galley(
            Pos2::new(x, ink_centered_y(&galley, rect.center().y)),
            galley.clone(),
            text_color(theme),
        );
        if chevron {
            draw_icon(
                ui.painter(),
                Icon::ChevronDown,
                Pos2::new(x + galley.size().x + 4.0 + 7.0, rect.center().y),
                16.0,
                muted_text(theme),
            );
        }
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

/// Custom caption button for the borderless title bar.
pub fn window_button(ui: &mut Ui, kind: WindowButton, maximized: bool) -> Response {
    let theme = theme_of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, 40.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let (fill, color) = if hovered && kind == WindowButton::Close {
            (
                if pressed {
                    Color32::from_rgb(180, 38, 25)
                } else {
                    DANGER
                },
                Color32::WHITE,
            )
        } else if hovered {
            (
                if theme == ThemeChoice::Dark {
                    Color32::from_rgb(45, 45, 45)
                } else {
                    Color32::from_rgb(225, 225, 225)
                },
                text_color(theme),
            )
        } else {
            (Color32::TRANSPARENT, text_color(theme))
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
        }
        let c = rect.center();
        let stroke = Stroke::new(1.0_f32, color);
        match kind {
            WindowButton::Minimize => {
                ui.painter()
                    .line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
            }
            WindowButton::Maximize if maximized => {
                let back = egui::Rect::from_min_size(c + vec2(-3.0, -5.0), vec2(8.0, 8.0));
                ui.painter().rect_stroke(
                    back,
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
                let front = egui::Rect::from_min_size(c + vec2(-5.0, -3.0), vec2(8.0, 8.0));
                ui.painter().rect_filled(front, CornerRadius::same(1), fill);
                ui.painter().rect_stroke(
                    front,
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
            }
            WindowButton::Maximize => {
                let box_rect = egui::Rect::from_center_size(c, vec2(10.0, 10.0));
                ui.painter().rect_stroke(
                    box_rect,
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
            }
            WindowButton::Close => {
                ui.painter()
                    .line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], stroke);
                ui.painter()
                    .line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], stroke);
            }
        }
    }
    response
}

/// Filled accent button used for primary actions and the welcome screen.
pub fn primary_button(ui: &mut Ui, label: &str, icon: Option<Icon>) -> Response {
    let theme = theme_of(ui);
    let font = FontId::new(13.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, accent_ink(theme));
    let width = (galley.size().x + 26.0 + if icon.is_some() { 24.0 } else { 0.0 }).max(88.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let fill = if pressed {
            accent_color(theme).gamma_multiply(0.85)
        } else if hovered {
            accent_hover(theme)
        } else {
            accent_color(theme)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        let ink = accent_ink(theme);
        let content_width = galley.size().x + if icon.is_some() { 22.0 } else { 0.0 };
        let content_left = rect.center().x - content_width * 0.5;
        if let Some(icon) = icon {
            draw_icon(
                ui.painter(),
                icon,
                Pos2::new(content_left + 8.0, rect.center().y),
                16.0,
                ink,
            );
            ui.painter().galley(
                Pos2::new(content_left + 22.0, ink_centered_y(&galley, rect.center().y)),
                galley.clone(),
                ink,
            );
        } else {
            ui.painter().galley(
                Pos2::new(content_left, ink_centered_y(&galley, rect.center().y)),
                galley.clone(),
                ink,
            );
        }
    }
    response
}

/// Neutral filled button for dialogs and secondary actions.
pub fn secondary_button(ui: &mut Ui, label: &str) -> Response {
    let theme = theme_of(ui);
    let fill = if theme == ThemeChoice::Dark {
        Color32::from_rgb(58, 58, 58)
    } else {
        Color32::from_rgb(236, 236, 236)
    };
    ui.add(
        Button::new(egui::RichText::new(label).size(13.0).color(text_color(theme)))
            .fill(fill)
            .min_size(vec2(0.0, 32.0)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        Button::new(egui::RichText::new(label).size(13.0).color(Color32::WHITE))
            .fill(DANGER)
            .min_size(vec2(0.0, 32.0)),
    )
}

/// Full-width command row for popup menus.
pub fn menu_action(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    let button = Button::new(egui::RichText::new(label).size(13.0))
        .shortcut_text(egui::RichText::new(shortcut).size(12.0))
        .min_size(vec2(width, 30.0));
    ui.add_enabled(enabled, button).clicked()
}

/// Menu row with a leading icon, label and optional shortcut.
pub fn menu_icon_action(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    shortcut: &str,
    enabled: bool,
) -> bool {
    let theme = theme_of(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let hovered = enabled && response.hovered();
    if ui.is_rect_visible(rect) {
        if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), hover_color(theme));
        }
        let ink = if enabled {
            text_color(theme)
        } else {
            subtle_text(theme).gamma_multiply(0.7)
        };
        draw_icon(
            ui.painter(),
            icon,
            Pos2::new(rect.left() + 18.0, rect.center().y),
            16.0,
            ink,
        );
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::new(13.0, FontFamily::Proportional),
            ink,
        );
        ui.painter().galley(
            Pos2::new(rect.left() + 40.0, ink_centered_y(&galley, rect.center().y)),
            galley,
            ink,
        );
        if !shortcut.is_empty() {
            let hint = ui.painter().layout_no_wrap(
                shortcut.to_owned(),
                FontId::new(12.0, FontFamily::Proportional),
                muted_text(theme),
            );
            ui.painter().galley(
                Pos2::new(
                    rect.right() - 10.0 - hint.size().x,
                    ink_centered_y(&hint, rect.center().y),
                ),
                hint,
                muted_text(theme),
            );
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked() && enabled
}

/// Windows Photos-style dropdown pill: label plus a chevron.
pub fn dropdown_button(ui: &mut Ui, label: &str, min_width: f32) -> Response {
    let theme = theme_of(ui);
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::new(13.0, FontFamily::Proportional),
        text_color(theme),
    );
    let width = (galley.size().x + 16.0 + 16.0 + 14.0).max(min_width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            pressed_color(theme)
        } else if response.hovered() {
            hover_color(theme)
        } else {
            field_color(theme)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        ui.painter().galley(
            Pos2::new(rect.left() + 14.0, ink_centered_y(&galley, rect.center().y)),
            galley,
            text_color(theme),
        );
        draw_icon(
            ui.painter(),
            Icon::ChevronDown,
            Pos2::new(rect.right() - 18.0, rect.center().y),
            16.0,
            muted_text(theme),
        );
    }
    response
}

/// Blue pill toggle switch, 42 x 22.
pub fn toggle_switch(ui: &mut Ui, value: &mut bool) -> Response {
    let theme = theme_of(ui);
    let enabled = ui.is_enabled();
    let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    if enabled && response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let accent = accent_color(theme);
        let track = egui::Rect::from_center_size(rect.center(), vec2(40.0, 20.0));
        if *value {
            let fill = if !enabled {
                accent.gamma_multiply(0.45)
            } else if response.hovered() {
                accent_hover(theme)
            } else {
                accent
            };
            ui.painter().rect_filled(track, CornerRadius::same(10), fill);
        } else {
            ui.painter().rect_filled(
                track,
                CornerRadius::same(10),
                if response.hovered() {
                    hover_color(theme)
                } else {
                    Color32::TRANSPARENT
                },
            );
            ui.painter().rect_stroke(
                track,
                CornerRadius::same(10),
                Stroke::new(
                    1.5_f32,
                    if enabled {
                        muted_text(theme)
                    } else {
                        subtle_text(theme).gamma_multiply(0.6)
                    },
                ),
                StrokeKind::Inside,
            );
        }
        let knob_x = if *value {
            track.right() - 10.0
        } else {
            track.left() + 10.0
        };
        let knob_color = if *value {
            Color32::WHITE
        } else if enabled {
            muted_text(theme)
        } else {
            subtle_text(theme).gamma_multiply(0.6)
        };
        ui.painter()
            .circle_filled(Pos2::new(knob_x, track.center().y), 6.0, knob_color);
    }
    response
}

/// Accent-colored text link (used on the Settings page).
pub fn link_button(ui: &mut Ui, label: &str) -> Response {
    let theme = theme_of(ui);
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::new(13.0, FontFamily::Proportional),
        accent_color(theme),
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 2.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let color = if response.hovered() {
            accent_hover(theme)
        } else {
            accent_color(theme)
        };
        ui.painter().galley(
            Pos2::new(rect.left(), ink_centered_y(&galley, rect.center().y)),
            galley,
            color,
        );
        if response.hovered() {
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), rect.bottom() - 3.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 3.0),
                ],
                Stroke::new(1.0_f32, color),
            );
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Compact pill with an icon and a trailing chevron (gallery sort/layout menus).
pub fn icon_chevron_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    selected: bool,
    show_chevron: bool,
) -> Response {
    let theme = theme_of(ui);
    let width = if show_chevron { 50.0 } else { 36.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            accent_tint(theme, if response.hovered() { 56 } else { 38 })
        } else if response.is_pointer_button_down_on() {
            pressed_color(theme)
        } else if response.hovered() {
            hover_color(theme)
        } else {
            card_color(theme)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        let icon_x = if show_chevron {
            rect.left() + 17.0
        } else {
            rect.center().x
        };
        draw_icon(
            ui.painter(),
            icon,
            Pos2::new(icon_x, rect.center().y),
            16.0,
            if selected {
                accent_color(theme)
            } else {
                text_color(theme)
            },
        );
        if show_chevron {
            draw_icon(
                ui.painter(),
                Icon::ChevronDown,
                Pos2::new(rect.right() - 13.5, rect.center().y),
                14.0,
                muted_text(theme),
            );
        }
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// A generic horizontal slider with the blue Photos-style fill and thumb.
/// When `logarithmic` is true the value is interpolated exponentially.
pub fn track_slider(
    ui: &mut Ui,
    _id_salt: impl std::hash::Hash,
    value: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    logarithmic: bool,
) -> Response {
    let theme = theme_of(ui);
    let enabled = ui.is_enabled();
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let lo = *range.start();
    let hi = *range.end();
    let safe_lo = if logarithmic { lo.max(0.000_001) } else { lo };
    let safe_hi = if logarithmic { hi.max(0.000_002) } else { hi };
    let pad = 7.0;
    let track_left = rect.left() + pad;
    let track_right = rect.right() - pad;
    let track_width = (track_right - track_left).max(1.0);

    let to_fraction = |v: f32| -> f32 {
        let v = v.clamp(lo, hi);
        if logarithmic {
            (v.max(0.000_001).ln() - safe_lo.ln()) / (safe_hi.ln() - safe_lo.ln())
        } else {
            (v - lo) / (hi - lo).max(0.000_001)
        }
        .clamp(0.0, 1.0)
    };
    let from_fraction = |t: f32| -> f32 {
        let t = t.clamp(0.0, 1.0);
        if logarithmic {
            (safe_lo.ln() + t * (safe_hi.ln() - safe_lo.ln())).exp()
        } else {
            lo + t * (hi - lo)
        }
        .clamp(lo, hi)
    };

    if enabled && (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - track_left) / track_width).clamp(0.0, 1.0);
        let next = from_fraction(fraction);
        if (next - *value).abs() > 0.000_001 {
            *value = next;
            response.mark_changed();
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fraction = to_fraction(*value);
        let rail = egui::Rect::from_min_max(
            Pos2::new(track_left, rect.center().y - 2.0),
            Pos2::new(track_right, rect.center().y + 2.0),
        );
        let accent = accent_color(theme);
        let (rail_color, accent_color_used) = if enabled {
            (rail_color(theme), accent)
        } else {
            (
                rail_color(theme).gamma_multiply(0.6),
                accent.gamma_multiply(0.5),
            )
        };
        painter.rect_filled(rail, CornerRadius::same(2), rail_color);
        let thumb_x = track_left + fraction * track_width;
        let filled = egui::Rect::from_min_max(
            rail.min,
            Pos2::new(thumb_x.max(rail.left()), rail.max.y),
        );
        painter.rect_filled(filled, CornerRadius::same(2), accent_color_used);
        let hovered = response.hovered() || response.dragged();
        let radius = if hovered && enabled { 6.5 } else { 6.0 };
        let thumb = Pos2::new(thumb_x, rect.center().y);
        painter.circle_filled(thumb, radius, accent_color_used);
        painter.circle_filled(thumb, if hovered && enabled { 2.6 } else { 2.2 }, Color32::WHITE);
    }
    if !enabled {
        response = response.on_hover_text("Open media to use this control");
    }
    response
}

/// Logarithmic zoom slider over the effective scale (0.01x .. 16x).
pub fn zoom_slider(ui: &mut Ui, effective_scale: &mut f32, width: f32) -> Response {
    let mut scale = (*effective_scale).clamp(0.01, 16.0);
    let response = track_slider(ui, "duck-zoom-slider", &mut scale, 0.01..=16.0, width, true);
    if response.changed() {
        *effective_scale = scale;
    }
    response
}

pub fn duck_logo(painter: &Painter, center: Pos2, size: f32) {
    let r = size * 0.46;
    let card = egui::Rect::from_center_size(center, vec2(r * 2.0, r * 2.0));
    painter.rect_filled(
        card,
        CornerRadius::same((size * 0.24) as u8),
        Color32::from_rgb(28, 34, 44),
    );
    painter.rect_stroke(
        card,
        CornerRadius::same((size * 0.24) as u8),
        Stroke::new((size * 0.04).max(1.0), DUCK_YELLOW),
        StrokeKind::Inside,
    );
    let inner = card.shrink(size * 0.16);
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(inner.left(), inner.bottom()),
            Pos2::new(inner.left() + inner.width() * 0.36, inner.top() + inner.height() * 0.35),
            Pos2::new(inner.left() + inner.width() * 0.65, inner.bottom()),
        ],
        DUCK_YELLOW,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(inner.left() + inner.width() * 0.42, inner.bottom()),
            Pos2::new(inner.left() + inner.width() * 0.72, inner.top() + inner.height() * 0.48),
            Pos2::new(inner.right(), inner.bottom()),
        ],
        DUCK_ORANGE,
        Stroke::NONE,
    ));
    painter.circle_filled(
        Pos2::new(inner.right() - inner.width() * 0.22, inner.top() + inner.height() * 0.22),
        (size * 0.09).max(2.0),
        DUCK_YELLOW,
    );
}

pub fn textured_mesh(
    texture: egui::TextureId,
    center: Pos2,
    size: Vec2,
    angle: f32,
    flip_x: bool,
    flip_y: bool,
) -> Shape {
    let corners = [
        (-size.x / 2.0, -size.y / 2.0),
        (size.x / 2.0, -size.y / 2.0),
        (size.x / 2.0, size.y / 2.0),
        (-size.x / 2.0, size.y / 2.0),
    ];
    let uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let (sin, cos) = angle.sin_cos();
    let vertices = corners
        .into_iter()
        .zip(uvs)
        .map(|((x, y), (u, v))| {
            let rotated = vec2(x * cos - y * sin, x * sin + y * cos);
            let u = if flip_x { 1.0 - u } else { u };
            let v = if flip_y { 1.0 - v } else { v };
            Vertex {
                pos: center + rotated,
                uv: Pos2::new(u, v),
                color: Color32::WHITE,
            }
        })
        .collect();
    Shape::Mesh(std::sync::Arc::new(Mesh {
        vertices,
        texture_id: texture,
        indices: vec![0, 1, 2, 0, 2, 3],
    }))
}
