use crate::app::{DuckApp, Page};
use crate::library::{BackgroundChoice, ThemeChoice};
use crate::pages;
use crate::panels;
use crate::theme::{self, Icon};
use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, Frame, Id, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, ViewportCommand, pos2, vec2,
};
use egui::viewport::ResizeDirection;

pub fn draw(app: &mut DuckApp, ctx: &Context) {
    panels::title_bar(app, ctx);
    match app.page {
        Page::Viewer => {
            panels::bottom_bar(app, ctx);
            pages::info_panel(app, ctx);
            panels::filmstrip(app, ctx);
            egui::CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(theme::background_color(app.preferences.theme))
                        .inner_margin(0),
                )
                .show(ctx, |ui| {
                    let (response, _painter) =
                        ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                    let viewport = response.rect;
                    app.viewport = viewport;
                    handle_canvas_input(app, ctx, &response);
                    draw_canvas(app, ui, viewport);
                    if app.media.is_some() {
                        draw_minimap_hud(app, ui, viewport);
                        draw_edge_nav(app, ui, viewport);
                    }
                    draw_drop_overlay(app, ctx, ui, viewport);
                });
        }
        Page::Gallery => {
            pages::nav_rail(app, ctx);
            pages::gallery_page(app, ctx);
        }
        Page::Settings => {
            pages::nav_rail(app, ctx);
            pages::settings_page(app, ctx);
        }
    }
    pages::nav_drawer(app, ctx);
    panels::resize_dialog(app, ctx);
    panels::feedback_dialog(app, ctx);
    panels::help_window(app, ctx);
    panels::delete_confirm_window(app, ctx);
    draw_resize_zones(ctx, app.fullscreen);
}

fn handle_canvas_input(app: &mut DuckApp, ctx: &Context, response: &egui::Response) {
    if app.media.is_none()
        || app.help_open
        || app.feedback_open
        || app.resize_open
        || app.delete_confirm_open
        || app.preferences.show_sidebar
    {
        return;
    }
    if response.dragged() {
        app.view.pan += response.drag_delta();
    }
    if response.double_clicked() {
        app.view.reset();
    }
    if response.hovered() {
        let (scroll, pointer, pinch) = ctx.input(|input| {
            (
                input.raw_scroll_delta.y,
                input.pointer.hover_pos(),
                input.zoom_delta(),
            )
        });
        if let Some(pointer) = pointer {
            if scroll.abs() > 0.5 {
                let factor = (scroll * 0.0022).exp();
                app.view.zoom_at(factor, pointer, app.viewport);
            }
            if (pinch - 1.0).abs() > 0.001 {
                app.view.zoom_at(pinch, pointer, app.viewport);
            }
        }
    }
}

fn draw_canvas(app: &mut DuckApp, ui: &mut Ui, viewport: Rect) {
    let painter = ui.painter().clone();
    painter.rect_filled(
        viewport,
        CornerRadius::ZERO,
        theme::background_color(app.preferences.theme),
    );
    if app.preferences.background == BackgroundChoice::Grid {
        draw_grid(&painter, viewport, app.preferences.theme);
    }
    if app.loading {
        draw_loading(app, ui, viewport);
        return;
    }
    if let Some(error) = app.load_error.clone() {
        draw_error(app, ui, viewport, &error);
        return;
    }
    let Some(media) = &app.media else {
        draw_welcome(app, ui, viewport);
        return;
    };
    let dimensions = media.dimensions();
    let layout = app.view.layout(dimensions, viewport);
    let texture = media.texture().cloned();
    if let Some(texture) = texture {
        let image_rect = Rect::from_center_size(layout.center, layout.bounds);
        painter.with_clip_rect(viewport).add(theme::textured_mesh(
            texture.id(),
            layout.center,
            layout.size,
            app.view.rotation as f32 * std::f32::consts::FRAC_PI_2,
            app.view.flip_x,
            app.view.flip_y,
        ));
        if app.preferences.show_pixel_grid && layout.scale >= 4.0 {
            draw_pixel_grid(&painter, viewport, image_rect, layout.scale);
        }
        update_pixel_sampler(app, ui, viewport, image_rect, dimensions, layout.scale);
    } else {
        let center = viewport.center();
        egui::Spinner::new()
            .size(30.0)
            .color(theme::accent_color(app.preferences.theme))
            .paint_at(
                ui,
                Rect::from_center_size(center - vec2(0.0, 26.0), vec2(30.0, 30.0)),
            );
        ui.painter().text(
            center + vec2(0.0, 18.0),
            Align2::CENTER_CENTER,
            "Opening video…",
            egui::FontId::proportional(14.0),
            theme::muted_text(app.preferences.theme),
        );
    }
}

fn draw_grid(painter: &egui::Painter, viewport: Rect, theme: ThemeChoice) {
    let color = match theme {
        ThemeChoice::Dark => Color32::from_rgb(36, 36, 36),
        ThemeChoice::Light => Color32::from_rgb(230, 230, 230),
    };
    let spacing = 24.0;
    let mut x = viewport.left() - viewport.left().rem_euclid(spacing);
    while x <= viewport.right() {
        painter.line_segment(
            [
                Pos2::new(x, viewport.top()),
                Pos2::new(x, viewport.bottom()),
            ],
            Stroke::new(1.0_f32, color),
        );
        x += spacing;
    }
    let mut y = viewport.top() - viewport.top().rem_euclid(spacing);
    while y <= viewport.bottom() {
        painter.line_segment(
            [
                Pos2::new(viewport.left(), y),
                Pos2::new(viewport.right(), y),
            ],
            Stroke::new(1.0_f32, color),
        );
        y += spacing;
    }
}

fn draw_pixel_grid(painter: &egui::Painter, viewport: Rect, image_rect: Rect, scale: f32) {
    let visible = viewport.intersect(image_rect);
    if !visible.is_positive() {
        return;
    }
    let color = Color32::from_white_alpha(26);
    let mut x = image_rect.left()
        + ((visible.left() - image_rect.left()) / scale).floor() * scale;
    while x <= visible.right() {
        painter.line_segment(
            [Pos2::new(x, visible.top()), Pos2::new(x, visible.bottom())],
            Stroke::new(1.0_f32, color),
        );
        x += scale;
    }
    let mut y = image_rect.top()
        + ((visible.top() - image_rect.top()) / scale).floor() * scale;
    while y <= visible.bottom() {
        painter.line_segment(
            [Pos2::new(visible.left(), y), Pos2::new(visible.right(), y)],
            Stroke::new(1.0_f32, color),
        );
        y += scale;
    }
}

fn update_pixel_sampler(
    app: &mut DuckApp,
    ui: &Ui,
    viewport: Rect,
    image_rect: Rect,
    dimensions: [f32; 2],
    scale: f32,
) {
    app.sampled_pixel = None;
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    if !viewport.contains(pointer) || !image_rect.contains(pointer) {
        return;
    }
    let u = (pointer.x - image_rect.left()) / scale;
    let v = (pointer.y - image_rect.top()) / scale;
    let ix = (u.floor() as i32).clamp(0, (dimensions[0] as i32 - 1).max(0)) as u32;
    let iy = (v.floor() as i32).clamp(0, (dimensions[1] as i32 - 1).max(0)) as u32;
    if let Some(media) = &app.media {
        if let Some(rgba) = media.sample_pixel(ix, iy) {
            app.sampled_pixel = Some((ix, iy, rgba));
        }
    }
}

fn draw_minimap_hud(app: &mut DuckApp, ui: &mut Ui, viewport: Rect) {
    if !app.preferences.show_minimap || app.view.zoom <= 1.35 {
        return;
    }
    let theme = app.preferences.theme;
    let Some(media) = &app.media else {
        return;
    };
    // A video can be zoomed before its first frame is decoded.
    let Some(texture) = media.texture() else {
        return;
    };
    let dimensions = media.dimensions();
    let max_size = 136.0;
    let aspect = (dimensions[0] / dimensions[1].max(1.0)).max(0.01);
    let map_size = if aspect >= 1.0 {
        vec2(max_size, (max_size / aspect).max(40.0))
    } else {
        vec2((max_size * aspect).max(40.0), max_size)
    };
    let map_rect = Rect::from_min_size(
        Pos2::new(viewport.right() - map_size.x - 16.0, viewport.top() + 16.0),
        map_size,
    );
    let painter = ui.painter();
    painter.rect_filled(
        map_rect.expand(4.0),
        CornerRadius::same(8),
        Color32::from_black_alpha(170),
    );
    painter.rect_stroke(
        map_rect.expand(4.0),
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_white_alpha(36)),
        StrokeKind::Inside,
    );
    painter.image(
        texture.id(),
        map_rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let layout = app.view.layout(dimensions, viewport);
    let image_rect = Rect::from_center_size(layout.center, layout.bounds);
    let vis_left = ((viewport.left() - image_rect.left()) / image_rect.width()).clamp(0.0, 1.0);
    let vis_right = ((viewport.right() - image_rect.left()) / image_rect.width()).clamp(0.0, 1.0);
    let vis_top = ((viewport.top() - image_rect.top()) / image_rect.height()).clamp(0.0, 1.0);
    let vis_bottom = ((viewport.bottom() - image_rect.top()) / image_rect.height()).clamp(0.0, 1.0);
    let indicator = Rect::from_min_max(
        Pos2::new(
            map_rect.left() + vis_left * map_rect.width(),
            map_rect.top() + vis_top * map_rect.height(),
        ),
        Pos2::new(
            map_rect.left() + vis_right * map_rect.width(),
            map_rect.top() + vis_bottom * map_rect.height(),
        ),
    );
    painter.rect_stroke(
        indicator,
        CornerRadius::same(2),
        Stroke::new(1.5_f32, theme::accent_color(theme)),
        StrokeKind::Inside,
    );
    let response = ui.interact(map_rect, Id::new("duck-minimap"), Sense::click_and_drag());
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let nx = ((pos.x - map_rect.left()) / map_rect.width()).clamp(0.0, 1.0) - 0.5;
            let ny = ((pos.y - map_rect.top()) / map_rect.height()).clamp(0.0, 1.0) - 0.5;
            app.view.pan = vec2(-nx * image_rect.width(), -ny * image_rect.height());
        }
    }
}

fn draw_edge_nav(app: &mut DuckApp, ui: &mut Ui, viewport: Rect) {
    if app.entries.len() <= 1
        || app.help_open
        || app.feedback_open
        || app.resize_open
        || app.delete_confirm_open
        || app.preferences.show_sidebar
    {
        return;
    }
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    // Show the navigation arrows anywhere over the window instead of only
    // after the pointer reaches the outer edge. They stay hidden while the
    // pointer is outside the app (or while a dialog/drawer is open).
    if !ui.ctx().screen_rect().contains(pointer) {
        return;
    }
    let theme = app.preferences.theme;
    let fill = if theme == ThemeChoice::Dark {
        Color32::from_white_alpha(30)
    } else {
        Color32::from_black_alpha(36)
    };
    let ink = if theme == ThemeChoice::Dark {
        Color32::WHITE
    } else {
        Color32::from_rgb(24, 24, 24)
    };
    {
        let rect = Rect::from_center_size(
            Pos2::new(viewport.left() + 28.0, viewport.center().y),
            vec2(38.0, 38.0),
        );
        let response = ui.interact(rect, Id::new("duck-edge-prev"), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        ui.painter().circle_filled(rect.center(), 19.0, fill);
        theme::draw_icon(ui.painter(), Icon::Previous, rect.center(), 16.0, ink);
        if response.clicked() {
            app.navigate(-1);
        }
    }
    {
        let rect = Rect::from_center_size(
            Pos2::new(viewport.right() - 28.0, viewport.center().y),
            vec2(38.0, 38.0),
        );
        let response = ui.interact(rect, Id::new("duck-edge-next"), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        ui.painter().circle_filled(rect.center(), 19.0, fill);
        theme::draw_icon(ui.painter(), Icon::Next, rect.center(), 16.0, ink);
        if response.clicked() {
            app.navigate(1);
        }
    }
}

fn draw_loading(app: &DuckApp, ui: &mut Ui, viewport: Rect) {
    let center = viewport.center();
    let theme = app.preferences.theme;
    egui::Spinner::new()
        .size(34.0)
        .color(theme::accent_color(theme))
        .paint_at(
            ui,
            Rect::from_center_size(center - vec2(0.0, 24.0), vec2(34.0, 34.0)),
        );
    ui.painter().text(
        center + vec2(0.0, 20.0),
        Align2::CENTER_CENTER,
        "Preparing your media…",
        egui::FontId::proportional(14.0),
        theme::muted_text(theme),
    );
}

fn draw_welcome(app: &mut DuckApp, ui: &mut Ui, viewport: Rect) {
    let theme = app.preferences.theme;
    let width = (viewport.width() - 40.0).clamp(280.0, 500.0);
    let height = (viewport.height() - 50.0).clamp(300.0, 430.0);
    let area = Rect::from_center_size(viewport.center() - vec2(0.0, 10.0), vec2(width, height));
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_width(width);
        ui.vertical_centered(|ui| {
            ui.add_space((height - 300.0).max(12.0) * 0.5);
            let (logo_rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            theme::duck_logo(ui.painter(), logo_rect.center(), 58.0);
            ui.add_space(6.0);
            ui.add(egui::Label::new(
                egui::RichText::new("See every detail.")
                    .size(26.0)
                    .strong()
                    .color(theme::text_color(theme)),
            ));
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new("A fast, quiet home for your images, animations, and videos.")
                        .size(13.5)
                        .color(theme::muted_text(theme)),
                )
                .wrap(),
            );
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, "Open media", Some(Icon::OpenFolder)).clicked() {
                    app.open_dialog();
                }
                if theme::secondary_button(ui, "Open folder").clicked() {
                    app.open_folder_dialog();
                }
            });
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("or drop files anywhere in this window")
                    .size(12.0)
                    .color(theme::muted_text(theme)),
            );
            ui.add_space(18.0);
            ui.label(
                egui::RichText::new(
                    "PNG  ·  JPG  ·  WEBP  ·  AVIF  ·  HEIC  ·  GIF  ·  TIFF  ·  MP4",
                )
                .size(11.0)
                .color(theme::subtle_text(theme)),
            );
            let recent = app
                .preferences
                .recent_files
                .iter()
                .filter(|path| path.is_file())
                .take(3)
                .cloned()
                .collect::<Vec<_>>();
            if !recent.is_empty() {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("RECENT")
                        .size(10.5)
                        .strong()
                        .color(theme::muted_text(theme)),
                );
                for path in recent {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("Recent file")
                        .to_owned();
                    let response = ui.add(
                        egui::Button::new(
                            egui::RichText::new(name)
                                .size(12.5)
                                .color(theme::text_color(theme)),
                        )
                        .frame(false),
                    );
                    if response.on_hover_text(path.display().to_string()).clicked() {
                        app.select_path(path);
                    }
                }
            }
        });
    });
}

fn draw_error(app: &mut DuckApp, ui: &mut Ui, viewport: Rect, error: &str) {
    let theme = app.preferences.theme;
    let area = Rect::from_center_size(
        viewport.center(),
        vec2((viewport.width() - 50.0).min(480.0), 220.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        Frame::new()
            .fill(theme::card_color(theme))
            .corner_radius(10)
            .stroke(Stroke::new(1.0_f32, theme::border_color(theme)))
            .inner_margin(22)
            .show(ui, |ui| {
                ui.set_width(area.width() - 44.0);
                ui.vertical_centered(|ui| {
                    theme::draw_icon(
                        ui.painter(),
                        Icon::Info,
                        ui.max_rect().center() - vec2(0.0, 68.0),
                        32.0,
                        theme::error_text(theme),
                    );
                    ui.add_space(44.0);
                    ui.label(
                        egui::RichText::new("Duck Image could not open this file")
                            .size(17.0)
                            .strong()
                            .color(theme::text_color(theme)),
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(error)
                                .size(12.5)
                                .color(theme::muted_text(theme)),
                        )
                        .wrap(),
                    );
                    ui.add_space(14.0);
                    if theme::primary_button(ui, "Choose another file", None).clicked() {
                        app.open_dialog();
                    }
                });
            });
    });
}

fn draw_drop_overlay(app: &DuckApp, ctx: &Context, ui: &mut Ui, viewport: Rect) {
    let hovering = ctx.input(|input| !input.raw.hovered_files.is_empty());
    if !hovering {
        return;
    }
    let theme = app.preferences.theme;
    ui.painter()
        .rect_filled(viewport, CornerRadius::ZERO, Color32::from_black_alpha(190));
    ui.painter().rect_stroke(
        viewport.shrink(14.0),
        CornerRadius::same(12),
        Stroke::new(2.0_f32, theme::accent_color(theme)),
        StrokeKind::Inside,
    );
    let center = viewport.center();
    theme::duck_logo(ui.painter(), center - vec2(0.0, 50.0), 72.0);
    ui.painter().text(
        center + vec2(0.0, 28.0),
        Align2::CENTER_CENTER,
        "Drop to open in Duck Image",
        egui::FontId::proportional(21.0),
        Color32::WHITE,
    );
    ui.painter().text(
        center + vec2(0.0, 60.0),
        Align2::CENTER_CENTER,
        "Images, animations, videos, or a whole folder",
        egui::FontId::proportional(13.0),
        Color32::from_rgb(176, 176, 176),
    );
}

/// Invisible border hit zones for resizing the borderless window.
fn draw_resize_zones(ctx: &Context, fullscreen: bool) {
    if fullscreen {
        return;
    }
    let screen = ctx.screen_rect();
    let edge = 5.0;
    let corner = 10.0;
    let left = screen.left();
    let right = screen.right();
    let top = screen.top();
    let bottom = screen.bottom();
    let zones: [(Rect, ResizeDirection, CursorIcon); 8] = [
        (
            Rect::from_min_max(pos2(left, top), pos2(left + corner, top + corner)),
            ResizeDirection::NorthWest,
            CursorIcon::ResizeNwSe,
        ),
        (
            Rect::from_min_max(pos2(right - corner, top), pos2(right, top + corner)),
            ResizeDirection::NorthEast,
            CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_max(pos2(left, bottom - corner), pos2(left + corner, bottom)),
            ResizeDirection::SouthWest,
            CursorIcon::ResizeNeSw,
        ),
        (
            Rect::from_min_max(pos2(right - corner, bottom - corner), pos2(right, bottom)),
            ResizeDirection::SouthEast,
            CursorIcon::ResizeNwSe,
        ),
        (
            Rect::from_min_max(pos2(left, top + corner), pos2(left + edge, bottom - corner)),
            ResizeDirection::West,
            CursorIcon::ResizeHorizontal,
        ),
        (
            Rect::from_min_max(
                pos2(right - edge, top + corner),
                pos2(right, bottom - corner),
            ),
            ResizeDirection::East,
            CursorIcon::ResizeHorizontal,
        ),
        (
            Rect::from_min_max(pos2(left + corner, top), pos2(right - corner, top + edge)),
            ResizeDirection::North,
            CursorIcon::ResizeVertical,
        ),
        (
            Rect::from_min_max(
                pos2(left + corner, bottom - edge),
                pos2(right - corner, bottom),
            ),
            ResizeDirection::South,
            CursorIcon::ResizeVertical,
        ),
    ];
    let pressed = ctx.input(|input| input.pointer.primary_pressed());
    egui::Area::new(Id::new("duck-window-resize-zones"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .movable(false)
        .sense(Sense::hover())
        .show(ctx, |ui| {
            for (index, (rect, direction, cursor)) in zones.into_iter().enumerate() {
                let response = ui.interact(
                    rect,
                    Id::new(("duck-window-resize", index)),
                    Sense::click_and_drag(),
                );
                if response.hovered() || response.is_pointer_button_down_on() {
                    ctx.set_cursor_icon(cursor);
                }
                if pressed && response.is_pointer_button_down_on() {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
                }
            }
        });
}
