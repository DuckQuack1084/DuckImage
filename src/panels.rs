use crate::app::{DuckApp, Page, SnapZone};
use crate::library::{self, BackgroundChoice, MediaKind, ThemeChoice};
use crate::media::LoadedMedia;
use crate::theme::{self, Icon};
use crate::video;
use egui::{
    Align, Align2, Button, Color32, Context, CornerRadius, FontFamily, FontId, Frame, Grid, Id,
    Label, Layout, Margin, PointerButton, Popup, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) const TITLE_BAR_HEIGHT: f32 = 40.0;
const BOTTOM_BAR_HEIGHT: f32 = 44.0;

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn dot(ui: &mut Ui, theme: ThemeChoice) {
    ui.label(
        RichText::new("·")
            .size(12.0)
            .color(theme::subtle_text(theme)),
    );
}

fn meta_label(ui: &mut Ui, theme: ThemeChoice, text: &str) {
    ui.label(
        RichText::new(text)
            .size(12.0)
            .color(theme::muted_text(theme)),
    );
}

fn format_percent(percentage: f32) -> String {
    if percentage < 10.0 {
        format!("{percentage:.1}%")
    } else {
        format!("{percentage:.0}%")
    }
}

fn format_speed(speed: f64) -> String {
    if (speed - speed.round()).abs() < 0.01 {
        format!("{speed:.0}×")
    } else {
        format!("{speed}×")
    }
}

/// Elide a single-line label with an ellipsis so it fits the available width.
pub(crate) fn elided_galley(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    max_width: f32,
    color: Color32,
) -> Arc<egui::Galley> {
    let font = FontId::new(size, FontFamily::Proportional);
    if max_width <= 4.0 {
        return painter.layout_no_wrap(String::new(), font, color);
    }
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    if full.size().x <= max_width {
        return full;
    }
    let mut chars: Vec<char> = text.chars().collect();
    loop {
        chars.pop();
        if chars.is_empty() {
            return painter.layout_no_wrap("…".to_owned(), font, color);
        }
        let mut candidate: String = chars.iter().collect();
        candidate.push('…');
        let galley = painter.layout_no_wrap(candidate, font.clone(), color);
        if galley.size().x <= max_width {
            return galley;
        }
    }
}

fn menu_toggle(ui: &mut Ui, label: &str, checked: bool, shortcut: &str) -> bool {
    let prefix = if checked { "✓  " } else { "     " };
    theme::menu_action(ui, &format!("{prefix}{label}"), shortcut, true)
}

fn close_main_overlays(app: &mut DuckApp) {
    app.info_open = false;
    app.help_open = false;
    app.rename_edit = false;
    app.rename_error = None;
}

// ---------------------------------------------------------------------------
// Title bar (page aware)
// ---------------------------------------------------------------------------

pub fn title_bar(app: &mut DuckApp, ctx: &Context) {
    if !app.chrome_visible {
        return;
    }
    let theme = app.preferences.theme;
    let fullscreen = app.fullscreen;
    let mut max_rect: Option<Rect> = None;
    let mut max_hovered = false;

    egui::TopBottomPanel::top("duck-title-bar")
        .exact_height(TITLE_BAR_HEIGHT)
        .frame(
            Frame::new()
                .fill(theme::chrome_color(theme))
                .inner_margin(Margin {
                    left: 6,
                    right: 0,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            let drag = ui.interact(bar, Id::new("duck-title-drag"), Sense::click_and_drag());
            if !fullscreen {
                if drag.drag_started_by(PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    app.toggle_maximized(ctx);
                }
            }

            match app.page {
                Page::Viewer => {
                    title_bar_viewer(
                        app,
                        ui,
                        ctx,
                        bar,
                        fullscreen,
                        &mut max_rect,
                        &mut max_hovered,
                    );
                }
                Page::Gallery | Page::Settings => {
                    title_bar_pages(
                        app,
                        ui,
                        ctx,
                        bar,
                        fullscreen,
                        &mut max_rect,
                        &mut max_hovered,
                    );
                }
            }
        });

    snap_flyout(app, ctx, max_rect, max_hovered);
}

fn title_bar_viewer(
    app: &mut DuckApp,
    ui: &mut Ui,
    ctx: &Context,
    bar: Rect,
    fullscreen: bool,
    max_rect: &mut Option<Rect>,
    max_hovered: &mut bool,
) {
    let theme = app.preferences.theme;
    let left_rect = Rect::from_min_max(bar.min, pos2(bar.center().x, bar.max.y));
    let left = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.set_clip_rect(left_rect);
            if app.media.is_some() {
                let edit = theme::menu_pill_button(
                    ui,
                    "Edit",
                    Some(Icon::Pencil),
                    "Edit image (Ctrl+S saves a copy)",
                );
                Popup::menu(&edit).width(286.0).show(|ui| {
                    edit_menu_content(ui, app);
                });
                if theme::icon_button(ui, Icon::Rotate, "Rotate clockwise (R)").clicked() {
                    app.view.rotate(true);
                }
                if theme::icon_button(ui, Icon::Trash, "Move to Recycle Bin (Del)").clicked() {
                    close_main_overlays(app);
                    app.request_delete_current();
                }
                if theme::icon_button(ui, Icon::Copy, "Copy image (Ctrl+C)").clicked() {
                    app.copy_image();
                }
                if theme::icon_button(ui, Icon::Export, "Export frame as PNG").clicked() {
                    app.export_frame();
                }
            }
            more_menu(ui, app);
        },
    );
    let left_end = left.response.rect.right();

    let right_rect = Rect::from_min_max(pos2(bar.center().x, bar.top()), bar.max);
    let right = ui.scope_builder(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.set_clip_rect(right_rect);
            caption_buttons(ui, app, ctx, fullscreen, max_rect, max_hovered);
            if app.current_path.is_some() {
                let open_with =
                    theme::menu_pill_button(ui, "Open with", None, "Open this file with another app");
                Popup::menu(&open_with).width(300.0).show(|ui| {
                    open_with_content(ui, app);
                });
            }
        },
    );
    let right_start = right.response.rect.left();

    // Centered filename, elided between the two command groups.
    let title_rect = Rect::from_min_max(
        pos2(left_end + 10.0, bar.top()),
        pos2((right_start - 10.0).max(left_end + 10.0), bar.bottom()),
    );
    if title_rect.width() > 20.0 && ui.is_rect_visible(title_rect) {
        let title = app
            .current_path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Duck Image");
        let galley = elided_galley(
            ui.painter(),
            title,
            13.0,
            title_rect.width(),
            theme::text_color(theme),
        );
        let pos = pos2(
            bar.center().x - galley.size().x * 0.5,
            theme::ink_centered_y(&galley, bar.center().y),
        );
        ui.painter()
            .with_clip_rect(title_rect)
            .galley(pos, galley, theme::text_color(theme));
    }
}

fn title_bar_pages(
    app: &mut DuckApp,
    ui: &mut Ui,
    ctx: &Context,
    bar: Rect,
    fullscreen: bool,
    max_rect: &mut Option<Rect>,
    max_hovered: &mut bool,
) {
    let theme = app.preferences.theme;
    let left_rect = Rect::from_min_max(bar.min, pos2(bar.left() + 300.0, bar.max.y));
    let left = ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_clip_rect(left_rect);
            ui.add_space(6.0);
            let (logo_rect, _) = ui.allocate_exact_size(vec2(26.0, 40.0), Sense::hover());
            theme::duck_logo(ui.painter(), logo_rect.center(), 24.0);
            ui.label(
                RichText::new("Duck Image")
                    .size(13.5)
                    .strong()
                    .color(theme::text_color(theme)),
            );
        },
    );
    let left_end = left.response.rect.right();

    let right_rect = Rect::from_min_max(pos2(bar.right() - 320.0, bar.top()), bar.max);
    let right = ui.scope_builder(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.set_clip_rect(right_rect);
            caption_buttons(ui, app, ctx, fullscreen, max_rect, max_hovered);
            if theme::icon_button(ui, Icon::Settings, "Settings").clicked() {
                app.open_settings(ctx);
            }
            let import =
                theme::menu_pill_button(ui, "Import", Some(Icon::Plus), "Open files or a folder");
            Popup::menu(&import).width(250.0).show(|ui| {
                import_menu_content(ui, app);
            });
        },
    );
    let right_start = right.response.rect.left();

    // Flexible search field, centred between the brand and page actions.
    let available_left = left_end + 16.0;
    let available_right = right_start - 16.0;
    let available = (available_right - available_left).max(0.0);
    if available > 140.0 {
        let width = available.min(560.0);
        let search_rect = Rect::from_min_size(
            pos2(available_left + (available - width) * 0.5, bar.center().y - 17.0),
            vec2(width, 34.0),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(search_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                search_field(ui, app, theme);
            },
        );
    }
}

fn search_field(ui: &mut Ui, app: &mut DuckApp, theme: ThemeChoice) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter()
        .rect_filled(rect, CornerRadius::same(17), theme::field_color(theme));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(17),
        Stroke::new(1.0_f32, theme::border_color(theme).gamma_multiply(0.65)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(14.0, 6.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            let clear_width = if app.search.is_empty() { 0.0 } else { 24.0 };
            let edit = ui.add_sized(
                [inner.width() - clear_width, inner.height()],
                TextEdit::singleline(&mut app.search)
                    .frame(false)
                    .margin(Margin::ZERO)
                    .vertical_align(Align::Center)
                    .hint_text(
                        RichText::new("Search by file name")
                            .size(13.0)
                            .color(theme::muted_text(theme)),
                    ),
            );
            if edit.changed() {
                app.prune_gallery_selection();
            }
            if !app.search.is_empty() {
                let (clear_rect, clear) =
                    ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                if clear.hovered() {
                    ui.painter()
                        .circle_filled(clear_rect.center(), 10.0, theme::hover_color(theme));
                }
                theme::draw_icon(
                    ui.painter(),
                    Icon::Close,
                    clear_rect.center(),
                    10.0,
                    theme::muted_text(theme),
                );
                if clear.clicked() {
                    app.search.clear();
                    app.prune_gallery_selection();
                }
            }
            let _ = edit;
        },
    );
    let _ = rect;
}

fn caption_buttons(
    ui: &mut Ui,
    app: &mut DuckApp,
    ctx: &Context,
    fullscreen: bool,
    max_rect: &mut Option<Rect>,
    max_hovered: &mut bool,
) {
    if fullscreen {
        ui.add_space(6.0);
        return;
    }
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    if theme::window_button(ui, theme::WindowButton::Close, false).clicked() {
        close_main_overlays(app);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    let maximize = theme::window_button(ui, theme::WindowButton::Maximize, maximized);
    *max_rect = Some(maximize.rect);
    *max_hovered = maximize.hovered();
    if maximize.clicked() {
        app.toggle_maximized(ctx);
    }
    if theme::window_button(ui, theme::WindowButton::Minimize, false).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    ui.add_space(2.0);
}

// ---------------------------------------------------------------------------
// Snap layout flyout (hover the custom Maximize button)
// ---------------------------------------------------------------------------

const SNAP_LAYOUTS: [&[(SnapZone, f32, f32, f32, f32)]; 4] = [
    &[
        (SnapZone::LeftHalf, 0.0, 0.0, 0.5, 1.0),
        (SnapZone::RightHalf, 0.5, 0.0, 0.5, 1.0),
    ],
    &[
        (SnapZone::LeftWide, 0.0, 0.0, 2.0 / 3.0, 1.0),
        (SnapZone::RightThin, 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
    ],
    &[
        (SnapZone::LeftThird, 0.0, 0.0, 1.0 / 3.0, 1.0),
        (SnapZone::CenterThird, 1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        (SnapZone::RightThird, 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
    ],
    &[
        (SnapZone::TopLeft, 0.0, 0.0, 0.5, 0.5),
        (SnapZone::TopRight, 0.5, 0.0, 0.5, 0.5),
        (SnapZone::BottomLeft, 0.0, 0.5, 0.5, 0.5),
        (SnapZone::BottomRight, 0.5, 0.5, 0.5, 0.5),
    ],
];

fn snap_flyout(app: &mut DuckApp, ctx: &Context, max_rect: Option<Rect>, max_hovered: bool) {
    if app.fullscreen {
        app.snap_hover_since = None;
        app.snap_leave_since = None;
        app.snap_open = false;
        app.snap_flyout_rect = None;
        return;
    }
    let Some(max_rect) = max_rect else {
        app.snap_hover_since = None;
        app.snap_leave_since = None;
        return;
    };
    let pointer = ctx.input(|input| input.pointer.latest_pos());
    let flyout_hovered = pointer
        .zip(app.snap_flyout_rect)
        .is_some_and(|(pointer, rect)| rect.contains(pointer));
    let now = Instant::now();
    if max_hovered || (app.snap_open && flyout_hovered) {
        app.snap_leave_since = None;
        if !app.snap_open {
            let since = *app.snap_hover_since.get_or_insert(now);
            if now.duration_since(since) >= Duration::from_millis(420) {
                app.snap_open = true;
                app.snap_hover_since = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
    } else {
        app.snap_hover_since = None;
        if app.snap_open {
            let since = *app.snap_leave_since.get_or_insert(now);
            if now.duration_since(since) >= Duration::from_millis(260) {
                app.snap_open = false;
                app.snap_leave_since = None;
                app.snap_flyout_rect = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        } else {
            app.snap_flyout_rect = None;
        }
    }
    if !app.snap_open {
        return;
    }

    let screen = ctx.screen_rect();
    const CARD_W: f32 = 142.0;
    const CARD_H: f32 = 80.0;
    const GAP: f32 = 10.0;
    const PAD: f32 = 12.0;
    let width = CARD_W * 2.0 + GAP + PAD * 2.0;
    let x = (max_rect.center().x - width * 0.5)
        .clamp(screen.left() + 8.0, (screen.right() - width - 8.0).max(screen.left() + 8.0));
    let y = max_rect.bottom() + 2.0;
    let mut clicked_zone: Option<SnapZone> = None;
    let primary_clicked = ctx.input(|input| input.pointer.primary_clicked());

    let area = egui::Area::new(Id::new("duck-snap-flyout"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(x, y))
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(43, 43, 43))
                .corner_radius(CornerRadius::same(10))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(74, 74, 74)))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                })
                .inner_margin(Margin::same(PAD as i8))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                    for row in 0..2 {
                        ui.horizontal(|ui| {
                            for column in 0..2 {
                                let layout = SNAP_LAYOUTS[row * 2 + column];
                                let (card, _) =
                                    ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::hover());
                                let diagram = Rect::from_min_max(
                                    pos2(card.left() + 10.0, card.top() + 10.0),
                                    pos2(card.right() - 10.0, card.bottom() - 10.0),
                                );
                                for &(zone, fx, fy, fw, fh) in layout {
                                    let zone_rect = Rect::from_min_max(
                                        pos2(
                                            diagram.left() + diagram.width() * fx,
                                            diagram.top() + diagram.height() * fy,
                                        ),
                                        pos2(
                                            diagram.left() + diagram.width() * (fx + fw),
                                            diagram.top() + diagram.height() * (fy + fh),
                                        ),
                                    )
                                    .shrink(1.5);
                                    let hovered = pointer
                                        .is_some_and(|pointer| zone_rect.contains(pointer));
                                    let fill = if hovered {
                                        Color32::from_rgb(96, 205, 255)
                                    } else {
                                        Color32::from_rgb(72, 72, 72)
                                    };
                                    ui.painter().rect_filled(
                                        zone_rect,
                                        CornerRadius::same(3),
                                        fill,
                                    );
                                    ui.painter().rect_stroke(
                                        zone_rect,
                                        CornerRadius::same(3),
                                        Stroke::new(
                                            1.0_f32,
                                            if hovered {
                                                Color32::from_rgb(168, 226, 255)
                                            } else {
                                                Color32::from_rgb(103, 103, 103)
                                            },
                                        ),
                                        StrokeKind::Inside,
                                    );
                                    if hovered && primary_clicked {
                                        clicked_zone = Some(zone);
                                    }
                                }
                            }
                        });
                    }
                    // Swallow clicks over the card so they never reach content below.
                    let _ = ui.interact(
                        ui.min_rect(),
                        Id::new("duck-snap-flyout-bg"),
                        Sense::click(),
                    );
                });
        });
    app.snap_flyout_rect = Some(area.response.rect);
    if let Some(zone) = clicked_zone {
        app.request_snap(zone);
    }
}

// ---------------------------------------------------------------------------
// Title-bar menus
// ---------------------------------------------------------------------------

fn icon_submenu(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    width: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    let theme = theme::theme_of(ui);
    let ink = theme::text_color(theme);
    let button = match theme::icon_texture(ui.ctx(), icon) {
        Some(texture) => {
            let image = egui::Image::new(egui::load::SizedTexture::new(texture, vec2(16.0, 16.0)))
                .tint(ink);
            Button::image_and_text(image, RichText::new(label).size(13.0).color(ink))
        }
        None => Button::new(RichText::new(label).size(13.0).color(ink)),
    }
    .right_text("›")
    .min_size(vec2(ui.available_width(), 32.0));
    let _ = egui::containers::menu::SubMenuButton::from_button(button).ui(ui, |ui| {
        ui.set_min_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        add_contents(ui);
    });
}

/// Shared Edit menu, also shown by the floating canvas toolbar.
pub(crate) fn edit_menu_content(ui: &mut Ui, app: &mut DuckApp) {
    let ctx = ui.ctx().clone();
    let has_media = app.media.is_some();
    let has_path = app.current_path.is_some();
    ui.spacing_mut().item_spacing.y = 2.0;
    if theme::menu_icon_action(ui, Icon::Save, "Save as…", "Ctrl+S", has_path) {
        app.save_copy_as();
    }
    if theme::menu_icon_action(ui, Icon::Copy, "Copy", "Ctrl+C", has_media) {
        app.copy_image();
    }
    if theme::menu_icon_action(ui, Icon::Resize, "Resize image…", "", has_media) {
        app.open_resize_dialog();
    }
    ui.separator();
    icon_submenu(ui, Icon::Transform, "Transform", 240.0, |ui| {
        transform_menu_content(ui, app);
    });
    icon_submenu(ui, Icon::Monitor, "Set as", 256.0, |ui| {
        set_as_menu_content(ui, app);
    });
    ui.separator();
    if theme::menu_icon_action(ui, Icon::Feedback, "Send feedback…", "", true) {
        app.open_feedback();
    }
    if theme::menu_icon_action(ui, Icon::Settings, "Settings", "", true) {
        app.open_settings(&ctx);
    }
}

fn transform_menu_content(ui: &mut Ui, app: &mut DuckApp) {
    if theme::menu_action(ui, "Rotate clockwise", "R", true) {
        app.view.rotate(true);
    }
    if theme::menu_action(ui, "Rotate counterclockwise", "Shift+R", true) {
        app.view.rotate(false);
    }
    ui.separator();
    let flip_h = app.view.flip_x;
    let flip_v = app.view.flip_y;
    if menu_toggle(ui, "Flip horizontally", flip_h, "H") {
        app.view.flip_x = !flip_h;
    }
    if menu_toggle(ui, "Flip vertically", flip_v, "V") {
        app.view.flip_y = !flip_v;
    }
    ui.separator();
    if theme::menu_action(ui, "Fit to window", "0", true) {
        app.view.reset();
    }
    if theme::menu_action(ui, "Actual size (100%)", "1", true)
        && let Some(media) = &app.media
    {
        let dimensions = media.dimensions();
        app.view.actual_size(dimensions, app.viewport);
    }
}

fn set_as_menu_content(ui: &mut Ui, app: &mut DuckApp) {
    let has_media = app.media.is_some();
    let _ = theme::menu_icon_action(ui, Icon::Lock, "Lock screen", "Ctrl+L", false);
    if theme::menu_icon_action(ui, Icon::Monitor, "Desktop background", "Ctrl+B", has_media) {
        app.set_as_desktop_background();
    }
    let _ = theme::menu_icon_action(ui, Icon::LayoutGrid, "App tile", "", false);
    ui.add_space(2.0);
    ui.add(
        Label::new(
            RichText::new("Lock screen and app tile aren't available in Duck Image.")
                .size(11.0)
                .color(theme::muted_text(theme::theme_of(ui))),
        )
        .wrap(),
    );
}

fn rich_menu_row(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str, enabled: bool) -> bool {
    let theme = theme::theme_of(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    let hovered = enabled && response.hovered();
    if ui.is_rect_visible(rect) {
        if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), theme::hover_color(theme));
        }
        let ink = if enabled {
            theme::text_color(theme)
        } else {
            theme::subtle_text(theme).gamma_multiply(0.7)
        };
        let tile = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.center().y - 16.0),
            vec2(32.0, 32.0),
        );
        ui.painter()
            .rect_filled(tile, CornerRadius::same(6), theme::card_color(theme));
        ui.painter().rect_stroke(
            tile,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, theme::border_color(theme).gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
        theme::draw_icon(ui.painter(), icon, tile.center(), 18.0, ink);
        let title_galley = ui.painter().layout_no_wrap(
            title.to_owned(),
            FontId::new(13.5, FontFamily::Proportional),
            ink,
        );
        let subtitle_galley = elided_galley(
            ui.painter(),
            subtitle,
            11.5,
            rect.width() - 62.0,
            theme::muted_text(theme),
        );
        ui.painter().galley(
            pos2(rect.left() + 50.0, rect.center().y - 17.0),
            title_galley,
            ink,
        );
        ui.painter().galley(
            pos2(rect.left() + 50.0, rect.center().y + 3.0),
            subtitle_galley,
            theme::muted_text(theme),
        );
    }
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked() && enabled
}

fn open_with_content(ui: &mut Ui, app: &mut DuckApp) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let has_path = app.current_path.is_some();
    if rich_menu_row(
        ui,
        Icon::Folder,
        "File Explorer",
        "Show this file in its folder",
        has_path,
    ) {
        app.show_in_explorer();
    }
    if rich_menu_row(
        ui,
        Icon::Image,
        "Photos",
        "Open in the Windows Photos app",
        has_path,
    ) {
        app.open_with_photos();
    }
    if rich_menu_row(
        ui,
        Icon::Video,
        "Clipchamp",
        "Edit this media in Clipchamp",
        has_path,
    ) {
        app.open_with_clipchamp();
    }
    if rich_menu_row(
        ui,
        Icon::More,
        "Choose another app",
        "Pick from apps installed on this PC",
        has_path,
    ) {
        app.open_with_chooser();
    }
}

fn import_menu_content(ui: &mut Ui, app: &mut DuckApp) {
    ui.spacing_mut().item_spacing.y = 2.0;
    if theme::menu_icon_action(ui, Icon::OpenFolder, "Open files…", "Ctrl+O", true) {
        app.open_dialog();
    }
    if theme::menu_icon_action(ui, Icon::Folder, "Open folder…", "Ctrl+Shift+O", true) {
        app.open_folder_dialog();
    }
    let recent = app
        .preferences
        .recent_files
        .iter()
        .filter(|path| path.is_file())
        .take(5)
        .cloned()
        .collect::<Vec<_>>();
    if !recent.is_empty() {
        ui.separator();
        ui.label(
            RichText::new("RECENT")
                .size(10.5)
                .strong()
                .color(theme::muted_text(theme::theme_of(ui))),
        );
        for path in recent {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Recent file");
            let button = Button::new(RichText::new(name).size(13.0))
                .frame(false)
                .min_size(vec2(ui.available_width(), 28.0));
            if ui
                .add(button)
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                app.select_path(path.clone());
            }
        }
    }
    if app.folder.is_some() {
        ui.separator();
        if theme::menu_action(ui, "Refresh folder", "F5", true) {
            app.refresh_library();
        }
    }
}

fn more_menu(ui: &mut Ui, app: &mut DuckApp) {
    let response = theme::icon_button(ui, Icon::More, "More options");
    Popup::menu(&response).width(272.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let has_path = app.current_path.is_some();
        if theme::menu_action(ui, "Copy file path", "Ctrl+L", has_path) {
            app.copy_path();
        }
        if theme::menu_action(ui, "Browse folders", "B", true) {
            app.toggle_sidebar();
        }
        if theme::menu_action(ui, "Show in File Explorer", "", has_path) {
            app.show_in_explorer();
        }
        ui.separator();
        let favorite = app
            .current_path
            .as_ref()
            .is_some_and(|path| app.preferences.is_favorite(path));
        let fav_label = if favorite {
            "Remove from favorites"
        } else {
            "Add to favorites"
        };
        if theme::menu_action(ui, fav_label, "S", has_path) {
            app.toggle_favorite();
        }
        if theme::menu_action(ui, "Refresh folder", "F5", app.folder.is_some()) {
            app.refresh_library();
        }
        ui.separator();
        let grid = app.preferences.background == BackgroundChoice::Grid;
        if menu_toggle(ui, "Grid background", grid, "") {
            app.preferences.background = if grid {
                BackgroundChoice::Solid
            } else {
                BackgroundChoice::Grid
            };
            let _ = app.preferences.save();
        }
        let minimap = app.preferences.show_minimap;
        if menu_toggle(ui, "Minimap when zoomed", minimap, "") {
            app.preferences.show_minimap = !minimap;
            let _ = app.preferences.save();
        }
        let pixel_grid = app.preferences.show_pixel_grid;
        if menu_toggle(ui, "Pixel grid at high zoom", pixel_grid, "") {
            app.preferences.show_pixel_grid = !pixel_grid;
            let _ = app.preferences.save();
        }
        ui.separator();
        if theme::menu_icon_action(ui, Icon::Settings, "Settings", "", true) {
            let ctx = ui.ctx().clone();
            app.open_settings(&ctx);
        }
        if theme::menu_icon_action(ui, Icon::Help, "Keyboard shortcuts", "?", true) {
            app.help_open = !app.help_open;
        }
    });
}

// ---------------------------------------------------------------------------
// Bottom control bar
// ---------------------------------------------------------------------------

pub fn bottom_bar(app: &mut DuckApp, ctx: &Context) {
    if !app.chrome_visible || app.media.is_none() {
        return;
    }
    let theme = app.preferences.theme;
    egui::TopBottomPanel::bottom("duck-bottom-bar")
        .exact_height(BOTTOM_BAR_HEIGHT)
        .frame(
            Frame::new()
                .fill(theme::chrome_color(theme))
                .inner_margin(Margin::symmetric(8, 0)),
        )
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            let Some(media) = &app.media else {
                return;
            };
            let kind = media.kind();
            let slider_width = if bar.width() >= 1080.0 { 92.0 } else { 64.0 };
            let timeline_width = (bar.width() - 600.0).clamp(150.0, 380.0);
            let center_width = if kind == MediaKind::Image {
                76.0
            } else {
                timeline_width
            };

            // Left group
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.set_clip_rect(bar);
                    match kind {
                        MediaKind::Image => bottom_left_still(app, ui),
                        MediaKind::AnimatedImage => bottom_left_animated(app, ui),
                        MediaKind::Video => bottom_left_video(app, ui),
                    }
                },
            );

            // Right group
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.set_clip_rect(bar);
                    match kind {
                        MediaKind::Image | MediaKind::AnimatedImage => {
                            bottom_right_zoom(app, ui, slider_width)
                        }
                        MediaKind::Video => bottom_right_video(app, ui),
                    }
                },
            );

            // Center group
            let center_rect = Rect::from_center_size(bar.center(), vec2(center_width, bar.height()));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(center_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    if kind == MediaKind::Image {
                        bottom_center_still(app, ui);
                    } else {
                        bottom_center_timeline(app, ui, kind, timeline_width);
                    }
                },
            );
        });
}

fn bottom_left_still(app: &mut DuckApp, ui: &mut Ui) {
    let theme = app.preferences.theme;
    bottom_left_toggles(app, ui, true);

    let (format, dimensions) = match &app.media {
        Some(media) => (media.format_label(), media.dimensions()),
        None => return,
    };
    let size = app
        .current_path
        .as_ref()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|metadata| library::format_size(metadata.len()));
    meta_label(ui, theme, &format);
    dot(ui, theme);
    meta_label(
        ui,
        theme,
        &format!(
            "{} × {}",
            dimensions[0].round() as u32,
            dimensions[1].round() as u32
        ),
    );
    if let Some(size) = size {
        dot(ui, theme);
        meta_label(ui, theme, &size);
    }
}

/// Library / filmstrip toggles shared by every media type.
fn bottom_left_toggles(app: &mut DuckApp, ui: &mut Ui, slideshow: bool) {
    if theme::icon_button_selected(
        ui,
        Icon::Sidebar,
        "Browse folders (B)",
        app.preferences.show_sidebar,
    )
    .clicked()
    {
        app.toggle_sidebar();
    }
    if theme::icon_button_selected(
        ui,
        Icon::Filmstrip,
        "Filmstrip (F)",
        app.preferences.show_filmstrip,
    )
    .clicked()
    {
        app.toggle_filmstrip();
    }
    if slideshow
        && theme::icon_button_selected(
            ui,
            Icon::Slideshow,
            "Slideshow (Space)",
            app.slideshow_active,
        )
        .clicked()
    {
        app.toggle_slideshow();
    }
    ui.add_space(2.0);
    ui.separator();
    ui.add_space(2.0);
}

fn bottom_left_animated(app: &mut DuckApp, ui: &mut Ui) {
    let theme = app.preferences.theme;
    bottom_left_toggles(app, ui, false);
    let playing = app.media.as_ref().is_some_and(LoadedMedia::is_playing);
    if theme::icon_button_selected(
        ui,
        if playing { Icon::Pause } else { Icon::Play },
        "Play / pause (Space)",
        playing,
    )
    .clicked()
        && let Some(media) = &mut app.media
    {
        media.toggle_playback();
    }
    if theme::icon_button(ui, Icon::StepBack, "Previous frame").clicked()
        && let Some(media) = &mut app.media
    {
        media.step_frame(-1);
    }
    if theme::icon_button(ui, Icon::StepForward, "Next frame").clicked()
        && let Some(media) = &mut app.media
    {
        media.step_frame(1);
    }
    if let Some(media) = &app.media {
        if let Some(description) = media.frame_description() {
            let compact = description.replace("Frame ", "");
            meta_label(ui, theme, &compact);
        }
    }
    let looped = app.media.as_ref().is_some_and(LoadedMedia::loop_playback);
    if theme::icon_button_selected(ui, Icon::Loop, "Loop animation", looped).clicked()
        && let Some(media) = &mut app.media
    {
        media.set_loop(!looped);
    }
}

fn bottom_left_video(app: &mut DuckApp, ui: &mut Ui) {
    let theme = app.preferences.theme;
    bottom_left_toggles(app, ui, false);
    let playing = app.media.as_ref().is_some_and(LoadedMedia::is_playing);
    if theme::icon_button_selected(
        ui,
        if playing { Icon::Pause } else { Icon::Play },
        "Play / pause (Space)",
        playing,
    )
    .clicked()
        && let Some(media) = &mut app.media
    {
        media.toggle_playback();
    }
    if theme::icon_button(ui, Icon::StepBack, "Previous frame").clicked()
        && let Some(media) = &mut app.media
    {
        media.step_frame(-1);
    }
    if theme::icon_button(ui, Icon::StepForward, "Next frame").clicked()
        && let Some(media) = &mut app.media
    {
        media.step_frame(1);
    }
    if let Some(LoadedMedia::Video(player)) = &app.media {
        let time = format!(
            "{} / {}",
            video::format_time(player.current_position()),
            video::format_time(player.metadata.duration)
        );
        meta_label(ui, theme, &time);
        if player.error.is_some() {
            ui.label(
                RichText::new("Decode error")
                    .size(12.0)
                    .color(theme::error_text(theme)),
            );
        }
    }
}

fn bottom_center_still(app: &mut DuckApp, ui: &mut Ui) {
    let info = theme::icon_button_selected(ui, Icon::Info, "Info (I)", app.info_open);
    if info.clicked() {
        app.info_open = !app.info_open;
        app.help_open = false;
        if !app.info_open {
            app.rename_edit = false;
            app.rename_error = None;
        }
    }
    let favorite = app
        .current_path
        .as_ref()
        .is_some_and(|path| app.preferences.is_favorite(path));
    let star = theme::icon_button_selected(
        ui,
        if favorite {
            Icon::StarFilled
        } else {
            Icon::Star
        },
        "Favorite (S)",
        favorite,
    );
    if star.clicked() {
        app.toggle_favorite();
    }
}

fn bottom_center_timeline(app: &mut DuckApp, ui: &mut Ui, kind: MediaKind, width: f32) {
    let Some(media) = &app.media else {
        return;
    };
    let mut fraction = media.progress().unwrap_or(0.0);
    let id = match kind {
        MediaKind::AnimatedImage => "duck-gif-seek",
        _ => "duck-video-seek",
    };
    let response = theme::track_slider(ui, id, &mut fraction, 0.0..=1.0, width, false);
    if response.changed()
        && let Some(media) = &mut app.media
    {
        media.seek_fraction(fraction);
    }
}

fn bottom_right_zoom(app: &mut DuckApp, ui: &mut Ui, slider_width: f32) {
    let ctx = ui.ctx().clone();
    let Some(media) = &app.media else {
        return;
    };
    let dimensions = media.dimensions();

    if theme::icon_button_selected(ui, Icon::Fullscreen, "Fullscreen (F11)", app.fullscreen)
        .clicked()
    {
        app.set_fullscreen(&ctx, !app.fullscreen);
    }
    if theme::icon_button(ui, Icon::Plus, "Zoom in (+)").clicked()
        && let Some(pointer) = ui.ctx().input(|input| input.pointer.latest_pos())
    {
        app.view.zoom_at(1.2, pointer, app.viewport);
    }
    let mut scale = app
        .view
        .effective_scale(dimensions, app.viewport)
        .clamp(0.01, 16.0);
    let slider = theme::zoom_slider(ui, &mut scale, slider_width);
    if slider.changed() {
        app.view.set_effective_scale(scale, dimensions, app.viewport);
    }
    if theme::icon_button(ui, Icon::Minus, "Zoom out (−)").clicked()
        && let Some(pointer) = ui.ctx().input(|input| input.pointer.latest_pos())
    {
        app.view.zoom_at(1.0 / 1.2, pointer, app.viewport);
    }
    let percentage = app.view.percentage(dimensions, app.viewport);
    let zoom_button = theme::menu_pill_button(
        ui,
        &format_percent(percentage),
        None,
        "Zoom presets",
    );
    zoom_presets_menu(app, &zoom_button, dimensions);
    if theme::icon_button(ui, Icon::Fit, "Fit to window (0)").clicked() {
        app.view.reset();
    }
}

fn zoom_presets_menu(app: &mut DuckApp, response: &egui::Response, dimensions: [f32; 2]) {
    let viewport = app.viewport;
    Popup::menu(response).width(190.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if theme::menu_action(ui, "Fit to window", "0", true) {
            app.view.reset();
        }
        if theme::menu_action(ui, "Actual size (100%)", "1", true) {
            app.view.actual_size(dimensions, viewport);
        }
        ui.separator();
        for (label, scale) in [("50%", 0.5_f32), ("100%", 1.0), ("200%", 2.0)] {
            if theme::menu_action(ui, label, "", true) {
                app.view.set_effective_scale(scale, dimensions, viewport);
                app.view.pan = Vec2::ZERO;
            }
        }
    });
}

fn bottom_right_video(app: &mut DuckApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if theme::icon_button_selected(ui, Icon::Fullscreen, "Fullscreen (F11)", app.fullscreen)
        .clicked()
    {
        app.set_fullscreen(&ctx, !app.fullscreen);
    }
    let looped = app.media.as_ref().is_some_and(LoadedMedia::loop_playback);
    if theme::icon_button_selected(ui, Icon::Loop, "Loop video", looped).clicked()
        && let Some(media) = &mut app.media
    {
        media.set_loop(!looped);
    }
    let speed = match &app.media {
        Some(LoadedMedia::Video(player)) => player.speed,
        _ => 1.0,
    };
    let speed_button = theme::menu_pill_button(ui, &format_speed(speed), None, "Playback speed");
    Popup::menu(&speed_button).width(110.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for option in [0.5_f64, 0.75, 1.0, 1.25, 1.5, 2.0] {
            if theme::menu_action(ui, &format_speed(option), "", true)
                && let Some(LoadedMedia::Video(player)) = &mut app.media
            {
                player.set_speed(option);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Filmstrip overlay strip
// ---------------------------------------------------------------------------

pub fn filmstrip(app: &mut DuckApp, ctx: &Context) {
    if !app.chrome_visible
        || !app.preferences.show_filmstrip
        || app.entries.len() <= 1
        || app.page != Page::Viewer
    {
        return;
    }
    let theme = app.preferences.theme;
    egui::TopBottomPanel::bottom("duck-filmstrip")
        .exact_height(92.0)
        .frame(
            Frame::new()
                .fill(theme::panel_color(theme))
                .inner_margin(Margin::symmetric(10, 12)),
        )
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            ui.painter().line_segment(
                [bar.left_top(), bar.right_top()],
                Stroke::new(1.0_f32, theme::border_color(theme)),
            );
            let scroll_key = Id::new("duck-filmstrip-last-selection");
            let previous_selection = ctx.data(|data| data.get_temp::<PathBuf>(scroll_key));
            let selection_changed = previous_selection.as_ref() != app.current_path.as_ref();
            let current_path = app.current_path.clone();

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().item_spacing.y = 0.0;
                if theme::icon_button(ui, Icon::Previous, "Previous (←)").clicked() {
                    app.navigate(-1);
                }
                if theme::icon_button(ui, Icon::Next, "Next (→)").clicked() {
                    app.navigate(1);
                }
                ui.add_space(4.0);
                let mut clicked: Option<PathBuf> = None;
                // Move the list out while drawing so the loop can call `&mut app`
                // helpers without cloning every entry on every frame.
                let entries = std::mem::take(&mut app.entries);
                let count = entries.len();
                const ITEM: f32 = 68.0;
                const GAP: f32 = 6.0;
                const STEP: f32 = ITEM + GAP;
                ScrollArea::horizontal()
                    .id_salt("duck-filmstrip-scroll")
                    .auto_shrink([false, false])
                    .max_height(68.0)
                    .show_viewport(ui, |ui, viewport| {
                        // Build tiles only for the on-screen part of the strip. A folder
                        // can hold thousands of files, and laying out every tile each
                        // frame makes the viewer slow.
                        let first = ((viewport.min.x / STEP).floor() as usize).min(count);
                        let last = (((viewport.max.x / STEP).ceil() as usize) + 1).min(count);
                        let total_width = (count as f32 * STEP - GAP).max(0.0);
                        let row = ui.max_rect();
                        ui.allocate_space(vec2(total_width, ITEM));
                        // The selected tile may be off-screen when the selection changed
                        // with a key or a button. Scroll to it before drawing.
                        if selection_changed
                            && let Some(selected_index) = current_path
                                .as_ref()
                                .and_then(|path| entries.iter().position(|entry| &entry.path == path))
                            && (selected_index < first || selected_index >= last)
                        {
                            let item_rect = Rect::from_min_size(
                                pos2(row.left() + selected_index as f32 * STEP, row.top()),
                                vec2(ITEM, ITEM),
                            );
                            ui.scroll_to_rect(item_rect, Some(Align::Center));
                        }
                        for index in first..last {
                            let entry = &entries[index];
                            let item_rect = Rect::from_min_size(
                                pos2(row.left() + index as f32 * STEP, row.top()),
                                vec2(ITEM, ITEM),
                            );
                            let response = ui.interact(
                                item_rect,
                                ui.id().with(("duck-filmstrip-item", index)),
                                Sense::click(),
                            );
                            let selected = app.current_path.as_ref() == Some(&entry.path);
                            let thumb =
                                Rect::from_center_size(item_rect.center(), vec2(64.0, 64.0));
                            if ui.is_rect_visible(item_rect) {
                                let painter = ui.painter();
                                if response.hovered() {
                                    painter.rect_filled(
                                        item_rect,
                                        CornerRadius::same(6),
                                        theme::hover_color(theme),
                                    );
                                }
                                painter.rect_filled(
                                    thumb,
                                    CornerRadius::same(4),
                                    theme::background_color(theme),
                                );
                                if let Some(texture) = app.thumbnail_texture(&entry.path) {
                                    let size = texture.size();
                                    let fitted = fit_rect(
                                        thumb,
                                        [size[0] as f32, size[1] as f32],
                                    );
                                    painter.image(
                                        texture.id(),
                                        fitted,
                                        Rect::from_min_max(
                                            pos2(0.0, 0.0),
                                            pos2(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                } else {
                                    app.request_thumbnail(&entry.path);
                                    let icon = match entry.kind {
                                        MediaKind::Image => Icon::Image,
                                        MediaKind::AnimatedImage => Icon::Gif,
                                        MediaKind::Video => Icon::Video,
                                    };
                                    theme::draw_icon(
                                        painter,
                                        icon,
                                        thumb.center(),
                                        24.0,
                                        theme::muted_text(theme),
                                    );
                                }
                                if selected {
                                    painter.rect_stroke(
                                        thumb,
                                        CornerRadius::same(4),
                                        Stroke::new(2.0_f32, theme::accent_color(theme)),
                                        StrokeKind::Outside,
                                    );
                                    if selection_changed {
                                        ui.scroll_to_rect(item_rect, Some(Align::Center));
                                    }
                                }
                            }
                            if response.clicked() {
                                clicked = Some(entry.path.clone());
                            }
                        }
                    });
                app.entries = entries;
                if let Some(path) = clicked
                    && app.current_path.as_ref() != Some(&path)
                {
                    app.select_path(path);
                }
            });
            ctx.data_mut(|data| {
                if let Some(path) = current_path {
                    data.insert_temp(scroll_key, path);
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Resize and feedback dialogs
// ---------------------------------------------------------------------------

fn compact_chip(ui: &mut Ui, label: &str) -> egui::Response {
    let theme = theme::theme_of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            theme::pressed_color(theme)
        } else if response.hovered() {
            theme::hover_color(theme)
        } else {
            theme::card_color(theme)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, theme::border_color(theme)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.5),
            theme::text_color(theme),
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn resize_dialog(app: &mut DuckApp, ctx: &Context) {
    if !app.resize_open {
        return;
    }
    let theme = app.preferences.theme;
    let mut open = true;
    let original = app.media.as_ref().map(LoadedMedia::dimensions);
    let prev_width = app.resize_width.clone();
    let prev_height = app.resize_height.clone();

    egui::Window::new("Resize image")
        .id(Id::new("duck-resize-dialog"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(theme::dialog_frame(theme))
        .show(ctx, |ui| {
            ui.set_width(392.0);
            dialog_header(
                ui,
                "Resize image",
                "Save a resized copy. The original file stays unchanged.",
                theme,
                &mut open,
            );
            ui.add_space(10.0);
            if let Some(original) = original {
                ui.label(
                    RichText::new(format!(
                        "Original  ·  {} × {} px",
                        original[0].round() as u32,
                        original[1].round() as u32
                    ))
                    .size(12.0)
                    .color(theme::muted_text(theme)),
                );
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Width (px)")
                            .size(11.5)
                            .color(theme::muted_text(theme)),
                    );
                    ui.add_space(3.0);
                    ui.add(
                        TextEdit::singleline(&mut app.resize_width)
                            .desired_width(120.0)
                            .horizontal_align(Align::RIGHT)
                            .margin(Margin::symmetric(10, 7)),
                    );
                });
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Height (px)")
                            .size(11.5)
                            .color(theme::muted_text(theme)),
                    );
                    ui.add_space(3.0);
                    ui.add(
                        TextEdit::singleline(&mut app.resize_height)
                            .desired_width(120.0)
                            .horizontal_align(Align::RIGHT)
                            .margin(Margin::symmetric(10, 7)),
                    );
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                theme::toggle_switch(ui, &mut app.resize_lock);
                ui.label(
                    RichText::new("Keep aspect ratio")
                        .size(12.5)
                        .color(theme::text_color(theme)),
                );
            });
            if app.resize_lock
                && let Some(original) = original
            {
                let ratio = (original[0] / original[1].max(1.0)).max(0.0001);
                if app.resize_width != prev_width {
                    if let Ok(width) = app.resize_width.trim().parse::<f32>()
                        && width > 0.0
                    {
                        let height = (width / ratio).round().clamp(1.0, 16_384.0);
                        app.resize_height = format!("{height:.0}");
                    }
                } else if app.resize_height != prev_height
                    && let Ok(height) = app.resize_height.trim().parse::<f32>()
                    && height > 0.0
                {
                    let width = (height * ratio).round().clamp(1.0,16_384.0);
                    app.resize_width = format!("{width:.0}");
                }
            }
            ui.add_space(12.0);
            ui.label(
                RichText::new("Presets")
                    .size(11.5)
                    .color(theme::muted_text(theme)),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(original) = original {
                    for (label, factor) in [
                        ("25%", 0.25_f32),
                        ("50%", 0.5),
                        ("75%", 0.75),
                        ("100%", 1.0),
                        ("150%", 1.5),
                        ("200%", 2.0),
                    ] {
                        if compact_chip(ui, label).clicked() {
                            let width = (original[0] * factor).round().clamp(1.0, 16_384.0);
                            let height = (original[1] * factor).round().clamp(1.0, 16_384.0);
                            app.resize_width = format!("{width:.0}");
                            app.resize_height = format!("{height:.0}");
                            app.resize_error = None;
                        }
                    }
                }
            });
            if let Some(error) = &app.resize_error {
                ui.add_space(8.0);
                ui.add(
                    Label::new(
                        RichText::new(error)
                            .size(11.5)
                            .color(theme::error_text(theme)),
                    )
                    .wrap(),
                );
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary_button(ui, "Save a copy…", Some(Icon::Save)).clicked() {
                        let width = app.resize_width.trim().parse::<u32>().unwrap_or(0);
                        let height = app.resize_height.trim().parse::<u32>().unwrap_or(0);
                        if width == 0 || height == 0 {
                            app.resize_error =
                                Some("Enter a whole number for width and height.".into());
                        } else {
                            app.export_resized_copy(width, height);
                        }
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        open = false;
                    }
                });
            });
        });
    if !open {
        app.resize_open = false;
        app.resize_error = None;
    }
}

pub fn feedback_dialog(app: &mut DuckApp, ctx: &Context) {
    if !app.feedback_open {
        return;
    }
    let theme = app.preferences.theme;
    let mut open = true;
    egui::Window::new("Send feedback")
        .id(Id::new("duck-feedback-dialog"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(theme::dialog_frame(theme))
        .show(ctx, |ui| {
            ui.set_width(460.0);
            dialog_header(
                ui,
                "Send feedback",
                "Share a bug, a format request, or an idea. Nothing is sent automatically.",
                theme,
                &mut open,
            );
            ui.add_space(10.0);
            let field = Frame::new()
                .fill(theme::field_color(theme))
                .corner_radius(6)
                .stroke(Stroke::new(1.0_f32, theme::border_color(theme)))
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut app.feedback_text)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .desired_rows(7)
                            .char_limit(crate::app::MAX_FEEDBACK_CHARS)
                            .hint_text(
                                "What happened? What did you expect? Add steps or a sample format if useful.",
                            ),
                    )
                    .changed()
                });
            if field.inner && app.feedback_error.is_some() {
                app.feedback_error = None;
            }
            ui.add_space(8.0);
            ui.add(
                Label::new(
                    RichText::new(
                        "Your report is copied to the clipboard and a GitHub issue page opens. Review it before submitting.",
                    )
                    .size(11.5)
                    .color(theme::muted_text(theme)),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            let mut include = app.feedback_include_system;
            if ui
                .checkbox(
                    &mut include,
                    RichText::new("Include diagnostics (version, Windows build, theme, media format)")
                        .size(12.5)
                        .color(theme::muted_text(theme)),
                )
                .changed()
            {
                app.feedback_include_system = include;
            }
            ui.add(
                Label::new(
                    RichText::new("Diagnostics never include file names, paths, or image contents.")
                        .size(11.5)
                        .color(theme::subtle_text(theme)),
                )
                .wrap(),
            );
            if let Some(error) = &app.feedback_error {
                ui.add_space(6.0);
                ui.add(
                    Label::new(
                        RichText::new(error)
                            .size(11.5)
                            .color(theme::error_text(theme)),
                    )
                    .wrap(),
                );
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ctx = ui.ctx().clone();
                    if theme::primary_button(ui, "Open GitHub issue", Some(Icon::Feedback)).clicked() {
                        app.open_feedback_issue(&ctx);
                    }
                    if theme::secondary_button(ui, "Copy report").clicked() {
                        app.copy_feedback_to_clipboard();
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        open = false;
                    }
                });
            });
        });
    if !open {
        app.feedback_open = false;
        app.feedback_error = None;
    }
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts and shared dialog chrome
// ---------------------------------------------------------------------------

fn dialog_header(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    theme: ThemeChoice,
    open: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(18.0)
                .strong()
                .color(theme::text_color(theme)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(ui, Icon::Close, "Close (Esc)").clicked() {
                *open = false;
            }
        });
    });
    if !subtitle.is_empty() {
        ui.label(
            RichText::new(subtitle)
                .size(12.0)
                .color(theme::muted_text(theme)),
        );
    }
}

fn section_title(ui: &mut Ui, theme: ThemeChoice, title: &str) {
    ui.label(
        RichText::new(title)
            .size(12.0)
            .strong()
            .color(theme::muted_text(theme)),
    );
    ui.add_space(2.0);
}

pub fn help_window(app: &mut DuckApp, ctx: &Context) {
    if !app.help_open {
        return;
    }
    let theme = app.preferences.theme;
    let mut open = true;
    egui::Window::new("Duck Image guide")
        .id(Id::new("duck-help-window"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(theme::dialog_frame(theme))
        .show(ctx, |ui| {
            ui.set_width(480.0);
            dialog_header(
                ui,
                "Keyboard shortcuts",
                "A few simple controls. No learning curve required.",
                theme,
                &mut open,
            );
            ui.add_space(12.0);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(480.0)
                .show(ui, |ui| {
                    shortcut_section(
                        ui,
                        theme,
                        "NAVIGATE",
                        &[
                            ("Ctrl + O", "Open a file"),
                            ("Ctrl + Shift + O", "Open a folder"),
                            ("← / →", "Previous / next item"),
                            ("Space", "Play, pause, or start slideshow"),
                            ("B", "Browse folders"),
                            ("F", "Toggle filmstrip"),
                            ("F5", "Refresh folder"),
                        ],
                    );
                    shortcut_section(
                        ui,
                        theme,
                        "EDIT AND VIEW",
                        &[
                            ("Ctrl + S", "Save a copy"),
                            ("Ctrl + C", "Copy the current frame"),
                            ("Ctrl + L", "Copy the file path"),
                            ("0 / 1", "Fit / actual size"),
                            ("+ / −", "Zoom in / out"),
                            ("R / Shift + R", "Rotate clockwise / counterclockwise"),
                            ("H / V", "Flip horizontally / vertically"),
                            ("I", "Info panel"),
                            ("S", "Toggle favorite"),
                            ("F11 / Esc", "Fullscreen / close overlay"),
                        ],
                    );
                    shortcut_section(
                        ui,
                        theme,
                        "SUPPORTED MEDIA",
                        &[
                            (
                                "Images",
                                "JPG, PNG, WebP, AVIF, HEIC, GIF/APNG, BMP, TIFF, ICO, TGA, PNM, DDS, HDR, EXR, QOI, PSD, JP2, PCX",
                            ),
                            ("Video", "MP4, MKV, MOV, WebM, AVI, WMV, MPEG, 3GP, and more"),
                            ("Privacy", "Everything opens locally. No uploads, accounts, or telemetry."),
                        ],
                    );
                });
        });
    app.help_open = open;
}

fn shortcut_section(ui: &mut Ui, theme: ThemeChoice, heading: &str, rows: &[(&str, &str)]) {
    section_title(ui, theme, heading);
    Grid::new(Id::new(("duck-shortcut-grid", heading)))
        .num_columns(2)
        .spacing([18.0, 7.0])
        .show(ui, |ui| {
            for (keys, action) in rows {
                let key_text = RichText::new(*keys)
                    .size(12.5)
                    .strong()
                    .color(theme::accent_color(theme));
                ui.label(key_text);
                ui.add(
                    Label::new(
                        RichText::new(*action)
                            .size(12.5)
                            .color(theme::text_color(theme)),
                    )
                    .wrap(),
                );
                ui.end_row();
            }
        });
    ui.add_space(12.0);
}

// ---------------------------------------------------------------------------
// Delete confirmation
// ---------------------------------------------------------------------------

pub fn delete_confirm_window(app: &mut DuckApp, ctx: &Context) {
    if !app.delete_confirm_open {
        return;
    }
    let theme = app.preferences.theme;
    let mut open = true;
    let targets = if app.delete_targets.is_empty() {
        app.current_path.clone().into_iter().collect::<Vec<_>>()
    } else {
        app.delete_targets.clone()
    };
    let message = if targets.len() > 1 {
        format!(
            "{} items will be moved to the Recycle Bin.",
            targets.len()
        )
    } else {
        let name = targets
            .first()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("this file")
            .to_owned();
        format!("\"{name}\" will be moved to the Recycle Bin.")
    };
    egui::Window::new("Move to Recycle Bin")
        .id(Id::new("duck-delete-confirm"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .frame(theme::dialog_frame(theme))
        .show(ctx, |ui| {
            ui.set_width(390.0);
            dialog_header(
                ui,
                "Move to Recycle Bin?",
                "",
                theme,
                &mut open,
            );
            ui.add_space(10.0);
            ui.add(
                Label::new(
                    RichText::new(message)
                        .size(13.0)
                        .color(theme::text_color(theme)),
                )
                .wrap(),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::danger_button(ui, "Move to Recycle Bin").clicked() {
                        app.delete_targets_to_recycle_bin();
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        open = false;
                    }
                });
            });
        });
    if app.delete_confirm_open {
        app.delete_confirm_open = open;
    }
    if !open {
        app.delete_targets.clear();
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

pub(crate) fn fit_rect(container: Rect, dimensions: [f32; 2]) -> Rect {
    let scale = (container.width() / dimensions[0].max(1.0))
        .min(container.height() / dimensions[1].max(1.0));
    Rect::from_center_size(
        container.center(),
        vec2(dimensions[0] * scale, dimensions[1] * scale),
    )
}
