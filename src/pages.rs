use crate::app::{DuckApp, GalleryDensity, GalleryFilter, Page};
use crate::library::{self, BackgroundChoice, LibraryEntry, MediaKind, SortOrder, ThemeChoice};
use crate::media::LoadedMedia;
use crate::panels;
use crate::theme::{self, Icon};
use crate::video;
use egui::{
    Align, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Frame, Id, Label, Layout,
    Margin, Popup, Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

const GALLERY_HEADER_HEIGHT: f32 = 104.0;

fn tilde_galley_size(ui: &Ui, text: &str, size: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), color)
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("DuckSansSemibold".into()))
}

fn kind_icon(kind: MediaKind) -> Icon {
    match kind {
        MediaKind::Image => Icon::Image,
        MediaKind::AnimatedImage => Icon::Gif,
        MediaKind::Video => Icon::Video,
    }
}

// ---------------------------------------------------------------------------
// Left navigation rail (Gallery / Settings pages)
// ---------------------------------------------------------------------------

fn rail_button(
    ui: &mut Ui,
    theme: ThemeChoice,
    icon: Icon,
    tooltip: &str,
    selected: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if selected {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                theme::accent_tint(theme, 36),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    pos2(rect.left() - 4.0, rect.center().y - 10.0),
                    vec2(3.0, 20.0),
                ),
                CornerRadius::same(2),
                theme::accent_color(theme),
            );
        } else if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), theme::hover_color(theme));
        }
        let ink = if selected {
            theme::accent_color(theme)
        } else {
            theme::text_color(theme)
        };
        theme::draw_icon(ui.painter(), icon, rect.center(), 19.0, ink);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip)
}

pub fn nav_rail(app: &mut DuckApp, ctx: &Context) {
    let theme = app.preferences.theme;
    let gallery_selected = app.page == Page::Gallery && !app.favorites_only;
    let favorites_selected = app.page == Page::Gallery && app.favorites_only;
    let favorites_icon = if favorites_selected {
        Icon::HeartFilled
    } else {
        Icon::Heart
    };
    egui::SidePanel::left("duck-nav-rail")
        .exact_width(48.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(theme::rail_bg(theme))
                .inner_margin(Margin {
                    left: 0,
                    right: 0,
                    top: 10,
                    bottom: 10,
                }),
        )
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(rect.right() - 0.5, rect.top()),
                    pos2(rect.right() - 0.5, rect.bottom()),
                ],
                Stroke::new(1.0_f32, theme::border_color(theme).gamma_multiply(0.45)),
            );
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if rail_button(ui, theme, Icon::Menu, "Browse folders (B)", false).clicked() {
                    app.toggle_sidebar();
                }
                ui.add_space(4.0);
                if rail_button(ui, theme, Icon::Image, "Gallery", gallery_selected).clicked() {
                    app.show_gallery(false);
                }
                if rail_button(ui, theme, favorites_icon, "Favorites", favorites_selected).clicked()
                {
                    app.show_gallery(true);
                }
                ui.add_space(5.0);
                let (divider, _) = ui.allocate_exact_size(vec2(22.0, 1.0), Sense::hover());
                ui.painter().rect_filled(
                    divider,
                    CornerRadius::same(1),
                    theme::border_color(theme),
                );
                ui.add_space(5.0);
                if rail_button(
                    ui,
                    theme,
                    Icon::Monitor,
                    "This PC — browse folders",
                    app.preferences.show_sidebar,
                )
                .clicked()
                    && !app.preferences.show_sidebar
                {
                    app.toggle_sidebar();
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Navigation drawer (slide-over from the left, matches the expanded Photos nav)
// ---------------------------------------------------------------------------

fn drawer_row(
    ui: &mut Ui,
    theme: ThemeChoice,
    icon: Icon,
    label: &str,
    selected: bool,
    trailing: Option<&str>,
    accent_text: bool,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if selected {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                theme::accent_tint(theme, 30),
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    pos2(rect.left(), rect.center().y - 11.0),
                    vec2(3.0, 22.0),
                ),
                CornerRadius::same(2),
                theme::accent_color(theme),
            );
        } else if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), theme::hover_color(theme));
        }
        let ink = if accent_text {
            theme::accent_color(theme)
        } else if selected {
            theme::text_color(theme)
        } else {
            theme::text_color(theme)
        };
        theme::draw_icon(
            ui.painter(),
            icon,
            pos2(rect.left() + 21.0, rect.center().y),
            19.0,
            if selected { theme::accent_color(theme) } else { ink },
        );
        let galley = tilde_galley_size(ui, label, 13.5, ink);
        let max_width = rect.width() - 52.0 - if trailing.is_some() { 40.0 } else { 12.0 };
        let galley = if galley.size().x > max_width {
            panels::elided_galley(ui.painter(), label, 13.5, max_width, ink)
        } else {
            galley
        };
        ui.painter().galley(
            pos2(
                rect.left() + 46.0,
                theme::ink_centered_y(&galley, rect.center().y),
            ),
            galley,
            ink,
        );
        if let Some(trailing) = trailing {
            let color = theme::muted_text(theme);
            let hint = tilde_galley_size(ui, trailing, 12.0, color);
            ui.painter().galley(
                pos2(
                    rect.right() - 12.0 - hint.size().x,
                    theme::ink_centered_y(&hint, rect.center().y),
                ),
                hint,
                color,
            );
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn nav_drawer(app: &mut DuckApp, ctx: &Context) {
    if !app.preferences.show_sidebar {
        return;
    }
    let theme = app.preferences.theme;
    let screen = ctx.screen_rect();
    let top = if app.chrome_visible {
        screen.top() + panels::TITLE_BAR_HEIGHT
    } else {
        screen.top()
    };
    let width = 324.0_f32.min(screen.width() - 80.0).max(264.0);
    let backdrop = Rect::from_min_max(pos2(screen.left(), top), screen.max);
    let drawer_rect = Rect::from_min_size(pos2(screen.left(), top), vec2(width, backdrop.height()));
    let mut close = false;

    egui::Area::new(Id::new("duck-nav-drawer"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(screen.size(), Sense::hover());
            let scrim = ui.interact(backdrop, Id::new("duck-drawer-scrim"), Sense::click());
            if scrim.clicked() {
                close = true;
            }
            ui.painter().rect_filled(
                backdrop,
                CornerRadius::ZERO,
                Color32::from_black_alpha(if theme == ThemeChoice::Dark { 22 } else { 10 }),
            );
            let shadow = egui::epaint::Shadow {
                offset: [6, 0],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(if theme == ThemeChoice::Dark { 120 } else { 30 }),
            };
            ui.painter()
                .add(shadow.as_shape(drawer_rect, CornerRadius::ZERO));
            let drawer_bg = match theme {
                ThemeChoice::Dark => Color32::from_rgb(43, 43, 43),
                ThemeChoice::Light => Color32::from_rgb(252, 252, 252),
            };
            ui.painter()
                .rect_filled(drawer_rect, CornerRadius::ZERO, drawer_bg);
            ui.painter().line_segment(
                [drawer_rect.right_top(), drawer_rect.right_bottom()],
                Stroke::new(1.0_f32, theme::border_color(theme)),
            );

            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(drawer_rect.shrink2(vec2(12.0, 10.0)))
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    let _ = ui.interact(drawer_rect, Id::new("duck-drawer-swallow"), Sense::click());
                    ui.set_clip_rect(drawer_rect);
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);

                    // Top row: hamburger (closes the drawer).
                    ui.horizontal(|ui| {
                        if rail_plain_button(ui, theme, Icon::Menu, "Close navigation (B)").clicked()
                        {
                            close = true;
                        }
                    });
                    ui.add_space(6.0);

                    let folder_count = app.entries.len();
                    let favorite_count = app
                        .entries
                        .iter()
                        .filter(|entry| app.preferences.is_favorite(&entry.path))
                        .count();
                    let gallery_selected = app.page == Page::Gallery && !app.favorites_only;
                    let favorites_selected = app.page == Page::Gallery && app.favorites_only;
                    let gallery_trailing = if folder_count > 0 {
                        Some(folder_count.to_string())
                    } else {
                        None
                    };
                    let favorites_trailing = if favorite_count > 0 {
                        Some(favorite_count.to_string())
                    } else {
                        None
                    };
                    if drawer_row(
                        ui,
                        theme,
                        Icon::Image,
                        "Gallery",
                        gallery_selected,
                        gallery_trailing.as_deref(),
                        false,
                    )
                    .clicked()
                    {
                        app.show_gallery(false);
                        close = true;
                    }
                    if drawer_row(
                        ui,
                        theme,
                        if favorites_selected {
                            Icon::HeartFilled
                        } else {
                            Icon::Heart
                        },
                        "Favorites",
                        favorites_selected,
                        favorites_trailing.as_deref(),
                        false,
                    )
                    .clicked()
                    {
                        app.show_gallery(true);
                        close = true;
                    }

                    ui.add_space(4.0);
                    let (divider, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(
                        divider,
                        CornerRadius::same(1),
                        theme::border_color(theme),
                    );
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        theme::draw_icon(
                            ui.painter(),
                            Icon::Monitor,
                            icon_rect.center(),
                            18.0,
                            theme::text_color(theme),
                        );
                        ui.label(
                            RichText::new("This PC")
                                .size(13.5)
                                .strong()
                                .color(theme::text_color(theme)),
                        );
                    });
                    ui.add_space(2.0);

                    let footer_height = 42.0;
                    let list_height = (ui.available_height() - footer_height - 8.0).max(90.0);
                    let mut chosen_folder: Option<std::path::PathBuf> = None;
                    let current_folder = app.folder.clone();
                    let current_folder_key = current_folder
                        .as_deref()
                        .map(library::Preferences::display_path);
                    let mut recent_folders: Vec<(std::path::PathBuf, String)> = Vec::new();
                    for path in &app.preferences.recent_files {
                        if let Some(parent) = path.parent() {
                            let key = library::Preferences::display_path(parent);
                            if parent.is_dir()
                                && current_folder_key.as_deref() != Some(key.as_str())
                                && !recent_folders.iter().any(|(_, item)| *item == key)
                            {
                                recent_folders.push((parent.to_path_buf(), key));
                            }
                        }
                        if recent_folders.len() >= 6 {
                            break;
                        }
                    }
                    ScrollArea::vertical()
                        .id_salt("duck-drawer-folders")
                        .auto_shrink([false, false])
                        .max_height(list_height)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if let Some(folder) = &current_folder {
                                let name = folder
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| folder.display().to_string());
                                let response = drawer_row(
                                    ui,
                                    theme,
                                    Icon::Folder,
                                    &name,
                                    true,
                                    None,
                                    false,
                                )
                                .on_hover_text(library::Preferences::display_path(folder));
                                if response.clicked() {
                                    chosen_folder = Some(folder.clone());
                                }
                            }
                            for (folder, _) in &recent_folders {
                                let name = folder
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| folder.display().to_string());
                                let response = drawer_row(
                                    ui,
                                    theme,
                                    Icon::Folder,
                                    &name,
                                    false,
                                    None,
                                    false,
                                )
                                .on_hover_text(library::Preferences::display_path(folder));
                                if response.clicked() {
                                    chosen_folder = Some(folder.clone());
                                }
                            }
                            if current_folder.is_none() && recent_folders.is_empty() {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.add(
                                        Label::new(
                                            RichText::new("No folder open yet.")
                                                .size(12.0)
                                                .color(theme::muted_text(theme)),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                            ui.add_space(4.0);
                            if drawer_row(
                                ui,
                                theme,
                                Icon::OpenFolder,
                                "Open folder…",
                                false,
                                None,
                                true,
                            )
                            .clicked()
                            {
                                app.open_folder_dialog();
                                close = true;
                            }
                            if drawer_row(
                                ui,
                                theme,
                                Icon::OpenFolder,
                                "Open files…",
                                false,
                                None,
                                false,
                            )
                            .clicked()
                            {
                                app.open_dialog();
                                close = true;
                            }
                            if drawer_row(
                                ui,
                                theme,
                                Icon::Refresh,
                                "Refresh folder",
                                false,
                                None,
                                false,
                            )
                            .clicked()
                            {
                                app.refresh_library();
                                close = true;
                            }
                        });

                    if let Some(folder) = chosen_folder {
                        app.open_folder(folder);
                        close = true;
                    }

                    // Footer pinned to the bottom of the drawer.
                    let footer_rect = Rect::from_min_max(
                        pos2(drawer_rect.left() + 14.0, drawer_rect.bottom() - 34.0),
                        pos2(drawer_rect.right() - 14.0, drawer_rect.bottom() - 10.0),
                    );
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(footer_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.label(
                                RichText::new("Duck Image")
                                    .size(11.5)
                                    .color(theme::muted_text(theme)),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Local & private")
                                        .size(11.0)
                                        .color(theme::subtle_text(theme)),
                                );
                            });
                        },
                    );
                },
            );
        });

    if close {
        app.close_drawer();
    }
}

fn rail_plain_button(
    ui: &mut Ui,
    theme: ThemeChoice,
    icon: Icon,
    tooltip: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), theme::hover_color(theme));
        }
        theme::draw_icon(
            ui.painter(),
            icon,
            rect.center(),
            19.0,
            theme::text_color(theme),
        );
    }
    response.on_hover_text(tooltip)
}

// ---------------------------------------------------------------------------
// Gallery page
// ---------------------------------------------------------------------------

fn gallery_action_pill(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    tooltip: &str,
) -> Response {
    let theme = theme::theme_of(ui);
    let enabled = ui.is_enabled();
    let font = FontId::new(13.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme::text_color(theme));
    let mut width = 12.0 + galley.size().x + 12.0;
    if icon.is_some() {
        width += 16.0 + 6.0;
    }
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            theme::card_color(theme).gamma_multiply(0.6)
        } else if response.is_pointer_button_down_on() {
            theme::pressed_color(theme)
        } else if response.hovered() {
            theme::hover_color(theme)
        } else {
            theme::card_color(theme)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        let ink = if enabled {
            theme::text_color(theme)
        } else {
            theme::subtle_text(theme).gamma_multiply(0.7)
        };
        let content_width = width - if icon.is_some() { 22.0 } else { 0.0 };
        let content_left = rect.center().x - content_width * 0.5;
        let mut x = content_left;
        if let Some(icon) = icon {
            theme::draw_icon(
                ui.painter(),
                icon,
                pos2(x + 8.0, rect.center().y),
                16.0,
                ink,
            );
            x += 22.0;
        }
        ui.painter().galley(
            pos2(x, theme::ink_centered_y(&galley, rect.center().y)),
            galley,
            ink,
        );
    }
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

pub fn gallery_page(app: &mut DuckApp, ctx: &Context) {
    let theme = app.preferences.theme;
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(theme::page_color(theme))
                .inner_margin(Margin::ZERO),
        )
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let header_rect = Rect::from_min_size(
                full.min,
                vec2(full.width(), GALLERY_HEADER_HEIGHT),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(header_rect.shrink2(vec2(36.0, 0.0)))
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.add_space(26.0);
                    gallery_header(app, ui, theme);
                },
            );
            ScrollArea::vertical()
                .id_salt("duck-gallery-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.horizontal(|ui| {
                        ui.add_space(36.0);
                        ui.vertical(|ui| {
                            ui.set_width((width - 72.0).max(240.0));
                            ui.add_space(4.0);
                            gallery_groups(app, ui, theme);
                            ui.add_space(30.0);
                        });
                    });
                });
        });
}

fn gallery_header(app: &mut DuckApp, ui: &mut Ui, theme: ThemeChoice) {
    let total_entries = app.entries.len();
    let visible_count = app.gallery_indices().len();
    let favorites = app.favorites_only;
    let select_mode = app.gallery_select_mode;
    let selected_count = app.gallery_selected.len();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 58.0), Sense::hover());

    // Icon tile + big title + subtitle.
    let tile = Rect::from_min_size(rect.min, vec2(46.0, 46.0));
    ui.painter().rect_filled(
        tile,
        CornerRadius::same(9),
        theme::card_color(theme),
    );
    ui.painter().rect_stroke(
        tile,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, theme::border_color(theme)),
        StrokeKind::Inside,
    );
    theme::draw_icon(
        ui.painter(),
        if favorites {
            Icon::HeartFilled
        } else {
            Icon::Image
        },
        tile.center(),
        23.0,
        theme::text_color(theme),
    );
    ui.painter().text(
        pos2(rect.left() + 46.0 + 16.0, rect.top() - 2.0),
        Align2::LEFT_TOP,
        if favorites { "Favorites" } else { "Gallery" },
        semibold(28.0),
        theme::text_color(theme),
    );
    let subtitle = if select_mode {
        format!("{selected_count} selected")
    } else if favorites {
        format!(
            "{} {}",
            visible_count,
            if visible_count == 1 { "favorite" } else { "favorites" }
        )
    } else if app.search.trim().is_empty() && app.gallery_filter == GalleryFilter::All {
        format!(
            "{} {}",
            total_entries,
            if total_entries == 1 { "item" } else { "items" }
        )
    } else {
        format!("{visible_count} of {total_entries} items")
    };
    ui.painter().text(
        pos2(rect.left() + 46.0 + 16.0, rect.top() + 37.0),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(13.0),
        theme::muted_text(theme),
    );

    // Right-aligned action row.
    let actions_rect = Rect::from_min_max(
        pos2(rect.left() + 210.0, rect.top() + 6.0),
        pos2(rect.right(), rect.top() + 46.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if select_mode {
                if gallery_action_pill(ui, "Done", None, "Finish selecting").clicked() {
                    app.exit_gallery_select();
                    return;
                }
                ui.add_enabled_ui(selected_count > 0, |ui| {
                    if gallery_action_pill(
                        ui,
                        &format!("Delete ({selected_count})"),
                        Some(Icon::Trash),
                        "Move selected items to the Recycle Bin (Del)",
                    )
                    .clicked()
                    {
                        app.request_delete_selected();
                    }
                });
                let all_selected = visible_count > 0 && selected_count >= visible_count;
                let label = if all_selected {
                    "Clear selection"
                } else {
                    "Select all"
                };
                if gallery_action_pill(ui, label, Some(Icon::Check), "Select every item").clicked() {
                    if all_selected {
                        app.gallery_selected.clear();
                    } else {
                        app.select_all_gallery();
                    }
                }
                return;
            }

            // More (…)
            let more = theme::icon_button(ui, Icon::More, "More options");
            Popup::menu(&more).width(236.0).show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if theme::menu_action(ui, "Refresh folder", "F5", app.folder.is_some()) {
                    app.refresh_library();
                }
                if theme::menu_action(ui, "Open folder…", "", true) {
                    app.open_folder_dialog();
                }
                if theme::menu_action(ui, "Open files…", "Ctrl+O", true) {
                    app.open_dialog();
                }
                if theme::menu_action(ui, "Clear search & filters", "", !app.search.is_empty() || app.favorites_only || app.gallery_filter != GalleryFilter::All) {
                    app.search.clear();
                    app.favorites_only = false;
                    app.gallery_filter = GalleryFilter::All;
                    app.prune_gallery_selection();
                }
                ui.separator();
                if theme::menu_action(ui, "Keyboard shortcuts", "?", true) {
                    app.help_open = true;
                }
                if theme::menu_action(ui, "Settings", "", true) {
                    let ctx = ui.ctx().clone();
                    app.open_settings(&ctx);
                }
            });

            // Layout / density
            let layout = theme::icon_chevron_button(
                ui,
                Icon::LayoutGrid,
                &format!("Layout: {}", app.gallery_density.label()),
                false,
                true,
            );
            Popup::menu(&layout).width(210.0).show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for density in [
                    GalleryDensity::Large,
                    GalleryDensity::Medium,
                    GalleryDensity::Small,
                ] {
                    let prefix = if density == app.gallery_density {
                        "✓  "
                    } else {
                        "     "
                    };
                    if theme::menu_action(ui, &format!("{prefix}{}", density.label()), "", true) {
                        app.gallery_density = density;
                    }
                }
            });

            // Filter
            let filter_active = app.gallery_filter != GalleryFilter::All;
            let filter = theme::icon_chevron_button(
                ui,
                Icon::Filter,
                &format!("Filter: {}", app.gallery_filter.label()),
                filter_active,
                true,
            );
            Popup::menu(&filter).width(200.0).show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for filter in [GalleryFilter::All, GalleryFilter::Images, GalleryFilter::Videos] {
                    let prefix = if filter == app.gallery_filter {
                        "✓  "
                    } else {
                        "     "
                    };
                    if theme::menu_action(ui, &format!("{prefix}{}", filter.label()), "", true) {
                        app.gallery_filter = filter;
                        app.prune_gallery_selection();
                    }
                }
            });

            // Sort
            let sort = theme::icon_chevron_button(
                ui,
                Icon::Sort,
                &format!("Sort: {}", app.preferences.sort_order.label()),
                false,
                true,
            );
            Popup::menu(&sort).width(200.0).show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for order in [
                    SortOrder::Newest,
                    SortOrder::Oldest,
                    SortOrder::Name,
                    SortOrder::Largest,
                    SortOrder::Smallest,
                ] {
                    let prefix = if order == app.preferences.sort_order {
                        "✓  "
                    } else {
                        "     "
                    };
                    if theme::menu_action(ui, &format!("{prefix}{}", order.label()), "", true) {
                        app.set_sort_order(order);
                    }
                }
            });

            // Slideshow
            if theme::icon_button(ui, Icon::Slideshow, "Play slideshow").clicked() {
                app.start_slideshow_from_gallery();
            }

            // Select
            if gallery_action_pill(ui, "Select", Some(Icon::Check), "Select multiple items").clicked() {
                app.toggle_gallery_select_mode();
            }
        },
    );
}

fn gallery_groups(app: &mut DuckApp, ui: &mut Ui, theme: ThemeChoice) {
    let visible = app.gallery_indices();
    if visible.is_empty() {
        gallery_empty_state(app, ui, theme);
        return;
    }

    let gap = 8.0;
    let content_width = ui.available_width();
    let desired = app.gallery_density.columns();
    let fit = ((content_width + gap) / 190.0).floor().max(1.0) as usize;
    let columns = desired.min(fit).max(1);
    let tile_width = ((content_width - gap * (columns as f32 - 1.0)) / columns as f32).floor();
    let tile_height = (tile_width * 0.5625).clamp(118.0, 520.0).floor();
    let tile_size = vec2(tile_width.max(80.0), tile_height);

    // Group entries by the calendar day they were modified (UTC, like the rest of the app).
    let mut groups: Vec<(Option<i64>, Vec<usize>)> = Vec::new();
    let mut group_index: std::collections::HashMap<Option<i64>, usize> =
        std::collections::HashMap::new();
    for index in visible {
        let day = app
            .entries
            .get(index)
            .and_then(|entry| entry.modified)
            .map(library::day_number);
        if let Some(&position) = group_index.get(&day) {
            groups[position].1.push(index);
        } else {
            group_index.insert(day, groups.len());
            groups.push((day, vec![index]));
        }
    }
    let oldest_first = app.preferences.sort_order == SortOrder::Oldest;
    groups.sort_by(|left, right| match (left.0, right.0) {
        (Some(a), Some(b)) => {
            if oldest_first {
                a.cmp(&b)
            } else {
                b.cmp(&a)
            }
        }
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });

    for (day, indices) in groups {
        let heading = day
            .map(library::format_day_heading)
            .unwrap_or_else(|| "Unknown date".to_owned());
        ui.add_space(14.0);
        ui.label(
            RichText::new(heading)
                .size(14.5)
                .strong()
                .color(theme::text_color(theme)),
        );
        ui.add_space(8.0);
        for chunk in indices.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                for index in chunk {
                    if let Some(entry) = app.entries.get(*index).cloned() {
                        gallery_tile(app, ui, &entry, tile_size);
                    }
                }
            });
            ui.add_space(gap);
        }
    }
}

fn gallery_tile(app: &mut DuckApp, ui: &mut Ui, entry: &LibraryEntry, size: Vec2) -> Response {
    let theme = theme::theme_of(ui);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let select_mode = app.gallery_select_mode;
    let selected = app.gallery_selected.contains(&entry.path);
    let favorite = app.preferences.is_favorite(&entry.path);
    let hovered = response.hovered();
    let tile_bg = if theme == ThemeChoice::Dark {
        Color32::from_rgb(16, 16, 16)
    } else {
        Color32::from_rgb(224, 224, 224)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), tile_bg);

    if let Some(texture) = app.thumbnail_texture(&entry.path) {
        let texture_size = texture.size();
        let image_aspect = texture_size[0] as f32 / (texture_size[1] as f32).max(1.0);
        let tile_aspect = size.x / size.y.max(1.0);
        let uv = if image_aspect > tile_aspect {
            let fraction = tile_aspect / image_aspect;
            let margin = (1.0 - fraction) * 0.5;
            Rect::from_min_max(pos2(margin, 0.0), pos2(1.0 - margin, 1.0))
        } else {
            let fraction = image_aspect / tile_aspect;
            let margin = (1.0 - fraction) * 0.5;
            Rect::from_min_max(pos2(0.0, margin), pos2(1.0, 1.0 - margin))
        };
        painter.image(texture.id(), rect.shrink(0.5), uv, Color32::WHITE);
    } else {
        app.request_thumbnail(&entry.path);
        theme::draw_icon(
            &painter,
            kind_icon(entry.kind),
            rect.center(),
            30.0,
            theme::muted_text(theme),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, theme::border_color(theme).gamma_multiply(0.6)),
        StrokeKind::Inside,
    );

    // Media-type badge (top-left) for animations and videos, like Photos.
    let badge = match entry.kind {
        MediaKind::Video => Some(("VIDEO", Icon::Video)),
        MediaKind::AnimatedImage => {
            let extension = entry
                .name
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase())
                .unwrap_or_default();
            let label = match extension.as_str() {
                "apng" => "APNG",
                "webp" => "WEBP",
                _ => "GIF",
            };
            Some((label, Icon::Gif))
        }
        MediaKind::Image => None,
    };
    if let Some((label, icon)) = badge
        && !select_mode
    {
        let text_galley = painter.layout_no_wrap(
            label.to_owned(),
            FontId::new(10.5, FontFamily::Proportional),
            Color32::WHITE,
        );
        let pill_w = 8.0 + 13.0 + 4.0 + text_galley.size().x + 8.0;
        let pill_rect = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.top() + 8.0),
            vec2(pill_w, 22.0),
        );
        painter.rect_filled(
            pill_rect,
            CornerRadius::same(11),
            Color32::from_black_alpha(150),
        );
        theme::draw_icon(
            &painter,
            icon,
            pos2(pill_rect.left() + 8.0 + 6.5, pill_rect.center().y),
            13.0,
            Color32::WHITE,
        );
        painter.galley(
            pos2(
                pill_rect.left() + 8.0 + 13.0 + 4.0,
                theme::ink_centered_y(&text_galley, pill_rect.center().y),
            ),
            text_galley,
            Color32::WHITE,
        );
    }

    // Favorite star (top-right).
    if favorite && !select_mode {
        let center = pos2(rect.right() - 20.0, rect.top() + 20.0);
        painter.circle_filled(center, 12.0, Color32::from_black_alpha(140));
        theme::draw_icon(&painter, Icon::StarFilled, center, 14.0, theme::DUCK_YELLOW);
    }

    // Selection checkbox.
    if select_mode {
        let center = pos2(rect.left() + 22.0, rect.top() + 22.0);
        if selected {
            painter.circle_filled(center, 11.0, theme::accent_color(theme));
            theme::draw_icon(&painter, Icon::Check, center, 13.0, theme::accent_ink(theme));
        } else {
            painter.circle_filled(center, 11.0, Color32::from_black_alpha(120));
            painter.circle_stroke(center, 10.0, Stroke::new(1.5_f32, Color32::WHITE));
        }
    }

    // Hover / selection filename label.
    if hovered && (!select_mode || !selected) || selected {
        if hovered || select_mode {
            let max_text = (size.x - 24.0).max(40.0);
            let galley = panels::elided_galley(&painter, &entry.name, 12.5, max_text, Color32::WHITE);
            let label_rect = Rect::from_min_size(
                pos2(
                    rect.left() + 10.0,
                    rect.bottom() - 10.0 - (galley.size().y + 10.0),
                ),
                vec2(galley.size().x + 16.0, galley.size().y + 10.0),
            );
            painter.rect_filled(
                label_rect,
                CornerRadius::same(6),
                Color32::from_black_alpha(165),
            );
            painter.galley(
                pos2(
                    label_rect.left() + 8.0,
                    theme::ink_centered_y(&galley, label_rect.center().y),
                ),
                galley,
                Color32::WHITE,
            );
        }
    }

    if selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(2.0_f32, theme::accent_color(theme)),
            StrokeKind::Inside,
        );
    }
    if hovered {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(
                1.0_f32,
                theme::text_color(theme).gamma_multiply(0.35),
            ),
            StrokeKind::Inside,
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if response.clicked() {
        if select_mode {
            app.toggle_gallery_selected(&entry.path);
        } else {
            app.open_in_new_window(&entry.path);
        }
    }
    response
}

fn gallery_empty_state(app: &mut DuckApp, ui: &mut Ui, theme: ThemeChoice) {
    let content_width = ui.available_width();
    let content_left = ui.cursor().left();
    let area = Rect::from_min_size(
        pos2(content_left + (content_width - 460.0).max(0.0) * 0.5, ui.cursor().top() + 70.0),
        vec2(460.0, 280.0),
    );
    let has_folder = app.folder.is_some();
    let has_entries = !app.entries.is_empty();
    let has_filters =
        !app.search.trim().is_empty() || app.gallery_filter != GalleryFilter::All;
    let searching = has_filters || app.favorites_only;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::top_down(Align::Center)),
        |ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            let icon = if !has_folder {
                Icon::Image
            } else if app.favorites_only {
                Icon::Heart
            } else if searching {
                Icon::Filter
            } else {
                Icon::Folder
            };
            theme::draw_icon(
                ui.painter(),
                icon,
                icon_rect.center(),
                44.0,
                theme::muted_text(theme),
            );
            ui.add_space(8.0);
            let (heading, description) = if !has_folder {
                (
                    "Your gallery is empty",
                    "Open photos, animations, or videos from your PC to start browsing.".to_owned(),
                )
            } else if !has_entries {
                (
                    "No media in this folder",
                    "Try another folder or add images and videos to this one.".to_owned(),
                )
            } else if app.favorites_only && has_filters {
                (
                    "No matching favorites",
                    "Try a different search or clear the filters.".to_owned(),
                )
            } else if app.favorites_only {
                (
                    "No favorites yet",
                    "Open a photo and press S, or tap the star, to save it here.".to_owned(),
                )
            } else if searching {
                (
                    "No items match your search",
                    "Try a different file name or clear the search and filters.".to_owned(),
                )
            } else {
                ("Nothing to show", "Try refreshing the folder.".to_owned())
            };
            ui.label(
                RichText::new(heading)
                    .size(18.0)
                    .strong()
                    .color(theme::text_color(theme)),
            );
            ui.add_space(4.0);
            ui.add(
                Label::new(
                    RichText::new(description)
                        .size(13.0)
                        .color(theme::muted_text(theme)),
                )
                .wrap(),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if !has_folder {
                    if theme::primary_button(ui, "Open files", Some(Icon::OpenFolder)).clicked() {
                        app.open_dialog();
                    }
                    if theme::secondary_button(ui, "Open folder").clicked() {
                        app.open_folder_dialog();
                    }
                } else if app.favorites_only && !has_filters {
                    if theme::primary_button(ui, "Browse gallery", Some(Icon::Image)).clicked() {
                        app.favorites_only = false;
                    }
                    if theme::secondary_button(ui, "Open folder").clicked() {
                        app.open_folder_dialog();
                    }
                } else if searching {
                    if theme::primary_button(ui, "Clear search & filters", None).clicked() {
                        app.search.clear();
                        app.favorites_only = false;
                        app.gallery_filter = GalleryFilter::All;
                        app.prune_gallery_selection();
                    }
                    if theme::secondary_button(ui, "Open folder").clicked() {
                        app.open_folder_dialog();
                    }
                } else {
                    if theme::primary_button(ui, "Open folder", Some(Icon::OpenFolder)).clicked() {
                        app.open_folder_dialog();
                    }
                    if theme::secondary_button(ui, "Refresh").clicked() {
                        app.refresh_library();
                    }
                }
            });
        },
    );
}

// ---------------------------------------------------------------------------
// Settings page
// ---------------------------------------------------------------------------

fn settings_card<R>(ui: &mut Ui, theme: ThemeChoice, add_rows: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::surface_color(theme))
        .corner_radius(8)
        .stroke(Stroke::new(1.0_f32, theme::border_color(theme)))
        .inner_margin(Margin::symmetric(0, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_rows(ui)
        })
        .inner
}

fn settings_card_divider(ui: &mut Ui, theme: ThemeChoice) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, theme::border_color(theme).gamma_multiply(0.7));
}

#[allow(clippy::too_many_arguments)]
fn settings_row<F: FnOnce(&mut Ui)>(
    ui: &mut Ui,
    theme: ThemeChoice,
    icon: Option<Icon>,
    title: &str,
    description: &str,
    control_width: f32,
    control_height: f32,
    add_control: F,
) {
    let width = ui.available_width();
    let inner_left = 20.0;
    let icon_size = 22.0;
    let icon_gap = 16.0;
    let text_x = inner_left + icon_size + icon_gap;
    let control_right = 16.0;
    let text_width = (width - text_x - control_width - 32.0 - control_right).max(140.0);
    let title_font = FontId::proportional(14.0);
    let desc_font = FontId::proportional(11.5);
    let title_color = theme::text_color(theme);
    let desc_color = theme::muted_text(theme);
    let (title_galley, desc_galley) = {
        let painter = ui.painter();
        let title_galley = if title.is_empty() {
            None
        } else {
            Some(painter.layout_no_wrap(title.to_owned(), title_font, title_color))
        };
        let desc_galley = painter.layout(description.to_owned(), desc_font, desc_color, text_width);
        (title_galley, desc_galley)
    };
    let title_height = title_galley.as_ref().map_or(0.0, |galley| galley.size().y + 3.0);
    let text_height = title_height + desc_galley.size().y;
    let height = (text_height + 26.0)
        .max(66.0)
        .max(control_height + 22.0)
        .ceil();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    {
        let painter = ui.painter();
        if let Some(icon) = icon {
            theme::draw_icon(
                painter,
                icon,
                pos2(rect.left() + inner_left + icon_size * 0.5, rect.center().y),
                icon_size,
                title_color,
            );
        }
        let text_top = rect.center().y - text_height * 0.5;
        if let Some(galley) = title_galley {
            painter.galley(
                pos2(rect.left() + text_x, text_top),
                galley,
                title_color,
            );
        }
        painter.galley(
            pos2(rect.left() + text_x, text_top + title_height),
            desc_galley,
            desc_color,
        );
    }
    let control_rect = Rect::from_min_max(
        pos2(
            rect.right() - control_right - control_width,
            rect.top() + 6.0,
        ),
        pos2(
            rect.right() - control_right,
            rect.bottom() - 6.0,
        ),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(control_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            add_control(ui);
        },
    );
}

fn dropdown_row(
    ui: &mut Ui,
    label: &str,
    min_width: f32,
    options: &[(&str, bool)],
) -> Option<usize> {
    let response = theme::dropdown_button(ui, label, min_width);
    let mut chosen = None;
    Popup::menu(&response)
        .width(response.rect.width().max(150.0))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, (name, selected)) in options.iter().enumerate() {
                let prefix = if *selected { "✓  " } else { "     " };
                if theme::menu_action(ui, &format!("{prefix}{name}"), "", true) {
                    chosen = Some(index);
                }
            }
        });
    chosen
}

pub fn settings_page(app: &mut DuckApp, ctx: &Context) {
    let theme = app.preferences.theme;
    let previous_theme = theme;
    let mut new_theme = theme;
    let mut background = app.preferences.background;
    let mut filmstrip = app.preferences.show_filmstrip;
    let mut minimap = app.preferences.show_minimap;
    let mut pixel_grid = app.preferences.show_pixel_grid;
    let mut seconds = app.preferences.slideshow_seconds;

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(theme::page_color(theme))
                .inner_margin(Margin::ZERO),
        )
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .id_salt("duck-settings-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let available = ui.available_width();
                    let content_width = (available - 96.0).clamp(420.0, 920.0);
                    let padding = ((available - content_width) * 0.5).max(36.0);
                    ui.horizontal(|ui| {
                        ui.add_space(padding);
                        ui.vertical(|ui| {
                            ui.set_width(content_width);
                            ui.add_space(28.0);

                            // Page heading.
                            let (heading_rect, _) = ui.allocate_exact_size(
                                vec2(content_width, 48.0),
                                Sense::hover(),
                            );
                            theme::draw_icon(
                                ui.painter(),
                                Icon::Settings,
                                pos2(heading_rect.left() + 15.0, heading_rect.center().y),
                                28.0,
                                theme::text_color(theme),
                            );
                            ui.painter().text(
                                pos2(heading_rect.left() + 58.0, heading_rect.top() + 5.0),
                                Align2::LEFT_TOP,
                                "Settings",
                                semibold(28.0),
                                theme::text_color(theme),
                            );
                            ui.add_space(22.0);

                            // Personalization
                            ui.label(
                                RichText::new("Personalization")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::text_color(theme)),
                            );
                            ui.add_space(8.0);
                            settings_card(ui, theme, |ui| {
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Palette),
                                    "App theme",
                                    "Select which app theme to display",
                                    160.0,
                                    32.0,
                                    |ui| {
                                        let label = match new_theme {
                                            ThemeChoice::Dark => "Dark",
                                            ThemeChoice::Light => "Light",
                                        };
                                        let options = [
                                            ("Dark", new_theme == ThemeChoice::Dark),
                                            ("Light", new_theme == ThemeChoice::Light),
                                        ];
                                        if let Some(choice) = dropdown_row(ui, label, 118.0, &options)
                                        {
                                            new_theme = if choice == 0 {
                                                ThemeChoice::Dark
                                            } else {
                                                ThemeChoice::Light
                                            };
                                        }
                                    },
                                );
                                settings_card_divider(ui, theme);
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Image),
                                    "Canvas background",
                                    "Choose the fill behind images, animations and videos",
                                    190.0,
                                    32.0,
                                    |ui| {
                                        let label = match background {
                                            BackgroundChoice::Solid => "Solid",
                                            BackgroundChoice::Grid => "Subtle grid",
                                        };
                                        let options = [
                                            ("Solid", background == BackgroundChoice::Solid),
                                            ("Subtle grid", background == BackgroundChoice::Grid),
                                        ];
                                        if let Some(choice) = dropdown_row(ui, label, 148.0, &options)
                                        {
                                            background = if choice == 0 {
                                                BackgroundChoice::Solid
                                            } else {
                                                BackgroundChoice::Grid
                                            };
                                        }
                                    },
                                );
                                settings_card_divider(ui, theme);
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Filmstrip),
                                    "Filmstrip",
                                    "Show the thumbnail strip below the viewer",
                                    110.0,
                                    22.0,
                                    |ui| {
                                        if theme::toggle_switch(ui, &mut filmstrip).changed() {
                                            let _ = &mut filmstrip;
                                        }
                                        ui.label(
                                            RichText::new(if filmstrip { "On" } else { "Off" })
                                                .size(12.5)
                                                .color(theme::text_color(theme)),
                                        );
                                    },
                                );
                                settings_card_divider(ui, theme);
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Map),
                                    "Minimap",
                                    "Show a navigator when zoomed in",
                                    110.0,
                                    22.0,
                                    |ui| {
                                        let _ = theme::toggle_switch(ui, &mut minimap).changed();
                                        ui.label(
                                            RichText::new(if minimap { "On" } else { "Off" })
                                                .size(12.5)
                                                .color(theme::text_color(theme)),
                                        );
                                    },
                                );
                                settings_card_divider(ui, theme);
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Grid),
                                    "Pixel grid",
                                    "Show pixel boundaries at high zoom",
                                    110.0,
                                    22.0,
                                    |ui| {
                                        let _ = theme::toggle_switch(ui, &mut pixel_grid).changed();
                                        ui.label(
                                            RichText::new(if pixel_grid { "On" } else { "Off" })
                                                .size(12.5)
                                                .color(theme::text_color(theme)),
                                        );
                                    },
                                );
                            });

                            // Playback
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new("Playback")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::text_color(theme)),
                            );
                            ui.add_space(8.0);
                            settings_card(ui, theme, |ui| {
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Slideshow),
                                    "Slideshow speed",
                                    "Seconds each photo stays on screen during a slideshow",
                                    250.0,
                                    24.0,
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!("{seconds:.0} sec"))
                                                .size(12.5)
                                                .color(theme::text_color(theme)),
                                        );
                                        theme::track_slider(
                                            ui,
                                            "duck-settings-slideshow",
                                            &mut seconds,
                                            1.0..=30.0,
                                            190.0,
                                            false,
                                        );
                                    },
                                );
                            });

                            // Windows integration
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new("Windows integration")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::text_color(theme)),
                            );
                            ui.add_space(8.0);
                            settings_card(ui, theme, |ui| {
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Link),
                                    "File associations",
                                    "Register Duck Image for supported image, GIF and video types on this Windows account. Windows still decides the default app for each type.",
                                    196.0,
                                    36.0,
                                    |ui| {
                                        if theme::primary_button(ui, "Register Duck Image", None)
                                            .clicked()
                                        {
                                            app.register_file_types();
                                        }
                                    },
                                );
                                settings_card_divider(ui, theme);
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Monitor),
                                    "Default apps",
                                    "Open Windows Settings to choose which app opens each file type",
                                    180.0,
                                    36.0,
                                    |ui| {
                                        if theme::primary_button(ui, "Choose default apps", None)
                                            .clicked()
                                        {
                                            app.open_default_app_settings();
                                        }
                                    },
                                );
                            });

                            // Video
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new("Video")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::text_color(theme)),
                            );
                            ui.add_space(8.0);
                            settings_card(ui, theme, |ui| {
                                let ffmpeg = video::find_tool("ffmpeg.exe").is_ok();
                                settings_row(
                                    ui,
                                    theme,
                                    Some(Icon::Video),
                                    "FFmpeg playback",
                                    "Videos play locally without audio; use Export to save the current frame as PNG.",
                                    120.0,
                                    24.0,
                                    |ui| {
                                        let (status, color) = if ffmpeg {
                                            ("Ready", theme::success_text(theme))
                                        } else {
                                            ("Missing", theme::error_text(theme))
                                        };
                                        ui.label(
                                            RichText::new(status)
                                                .size(12.5)
                                                .color(color),
                                        );
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            vec2(10.0, 10.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_rect.center(), 4.0, color);
                                    },
                                );
                            });

                            // Links
                            ui.add_space(20.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 22.0;
                                if theme::link_button(ui, "Get help").clicked() {
                                    app.help_open = true;
                                }
                                if theme::link_button(ui, "Send feedback").clicked() {
                                    app.open_feedback();
                                }
                            });

                            // About
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new("About")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::text_color(theme)),
                            );
                            ui.add_space(8.0);
                            settings_card(ui, theme, |ui| {
                                let row_width = ui.available_width();
                                let (row_rect, _) = ui.allocate_exact_size(
                                    vec2(row_width, 74.0),
                                    Sense::hover(),
                                );
                                theme::duck_logo(
                                    ui.painter(),
                                    pos2(row_rect.left() + 32.0, row_rect.center().y),
                                    34.0,
                                );
                                ui.painter().text(
                                    pos2(row_rect.left() + 62.0, row_rect.center().y - 17.0),
                                    Align2::LEFT_TOP,
                                    "Duck Image",
                                    FontId::proportional(14.0),
                                    theme::text_color(theme),
                                );
                                let description = format!(
                                    "Version {} - A fast, private viewer for images, animations and videos on Windows.",
                                    env!("CARGO_PKG_VERSION")
                                );
                                let galley = ui.painter().layout(
                                    description,
                                    FontId::proportional(11.5),
                                    theme::muted_text(theme),
                                    (row_width - 180.0).max(160.0),
                                );
                                ui.painter().galley(
                                    pos2(
                                        row_rect.left() + 62.0,
                                        row_rect.center().y - 17.0 + 20.0,
                                    ),
                                    galley,
                                    theme::muted_text(theme),
                                );
                                ui.painter().text(
                                    pos2(row_rect.right() - 20.0, row_rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    env!("CARGO_PKG_VERSION"),
                                    FontId::proportional(12.0),
                                    theme::muted_text(theme),
                                );
                            });

                            ui.add_space(36.0);
                        });
                    });
                });
        });

    let changed = new_theme != previous_theme
        || background != app.preferences.background
        || filmstrip != app.preferences.show_filmstrip
        || minimap != app.preferences.show_minimap
        || pixel_grid != app.preferences.show_pixel_grid
        || (seconds - app.preferences.slideshow_seconds).abs() > 0.001;
    let theme_changed = new_theme != previous_theme;
    app.preferences.background = background;
    app.preferences.show_filmstrip = filmstrip;
    app.preferences.show_minimap = minimap;
    app.preferences.show_pixel_grid = pixel_grid;
    app.preferences.slideshow_seconds = seconds;
    if theme_changed {
        app.set_theme(ctx, new_theme);
    } else if changed {
        let _ = app.preferences.save();
    }
}

// ---------------------------------------------------------------------------
// Right-hand Info panel (viewer)
// ---------------------------------------------------------------------------

fn info_action_button(
    ui: &mut Ui,
    theme: ThemeChoice,
    width: f32,
    icon: Icon,
    label: &str,
    tooltip: &str,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 68.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let content = rect.shrink2(vec2(2.0, 2.0));
        if response.hovered() {
            ui.painter().rect_filled(
                content,
                CornerRadius::same(6),
                theme::hover_color(theme),
            );
        }
        theme::draw_icon(
            ui.painter(),
            icon,
            pos2(content.center().x, content.top() + 22.0),
            22.0,
            theme::text_color(theme),
        );
        let color = theme::text_color(theme);
        let galley = tilde_galley_size(ui, label, 11.5, color);
        ui.painter().galley(
            pos2(
                content.center().x - galley.size().x * 0.5,
                content.top() + 42.0,
            ),
            galley,
            color,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip).clicked()
}

fn info_heading(ui: &mut Ui, theme: ThemeChoice, label: &str) {
    ui.label(
        RichText::new(label)
            .size(13.0)
            .strong()
            .color(theme::text_color(theme)),
    );
}

fn info_value(ui: &mut Ui, theme: ThemeChoice, value: &str, muted: bool) {
    let color = if muted {
        theme::muted_text(theme)
    } else {
        theme::text_color(theme)
    };
    ui.add(
        Label::new(RichText::new(value).size(13.0).color(color))
            .wrap()
            .selectable(true),
    );
}

fn info_separator(ui: &mut Ui, theme: ThemeChoice) {
    ui.add_space(2.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, theme::border_color(theme).gamma_multiply(0.7));
    ui.add_space(2.0);
}

fn format_clock_utc(time: std::time::SystemTime) -> String {
    library::format_clock(time)
}

pub fn info_panel(app: &mut DuckApp, ctx: &Context) {
    if !app.info_open || app.page != Page::Viewer {
        return;
    }
    let theme = app.preferences.theme;
    egui::SidePanel::right("duck-info-panel")
        .exact_width(336.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::panel_color(theme))
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 14,
                    bottom: 12,
                }),
        )
        .show(ctx, |ui| {
            // Header row.
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Info")
                        .size(21.0)
                        .strong()
                        .color(theme::text_color(theme)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, Icon::Close, "Close info (I)").clicked() {
                        app.info_open = false;
                        app.rename_edit = false;
                        app.rename_error = None;
                    }
                });
            });
            ui.add_space(6.0);

            let Some(path) = app.current_path.clone() else {
                ui.label(
                    RichText::new("Open a photo to see its details.")
                        .size(13.0)
                        .color(theme::muted_text(theme)),
                );
                return;
            };
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Media")
                .to_owned();

            ScrollArea::vertical()
                .id_salt("duck-info-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Quick actions.
                    let action_width = (ui.available_width() / 4.0).floor();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if info_action_button(
                            ui,
                            theme,
                            action_width,
                            Icon::Resize,
                            "Resize image",
                            "Resize and save a copy",
                        ) {
                            app.open_resize_dialog();
                        }
                        if info_action_button(
                            ui,
                            theme,
                            action_width,
                            Icon::Copy,
                            "Copy image",
                            "Copy the current frame (Ctrl+C)",
                        ) {
                            app.copy_image();
                        }
                        if info_action_button(
                            ui,
                            theme,
                            action_width,
                            Icon::Link,
                            "Copy path",
                            "Copy the file path (Ctrl+L)",
                        ) {
                            app.copy_path();
                        }
                        if info_action_button(
                            ui,
                            theme,
                            action_width,
                            Icon::Folder,
                            "Open location",
                            "Show in File Explorer",
                        ) {
                            app.show_in_explorer();
                        }
                    });
                    ui.add_space(8.0);
                    info_separator(ui, theme);

                    // File name (editable inline).
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        info_heading(ui, theme, "File name");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !app.rename_edit
                                && theme::icon_button_small(ui, Icon::Pencil, "Rename file")
                                    .clicked()
                            {
                                app.rename_edit = true;
                                app.rename_buffer = file_name.clone();
                                app.rename_focus = true;
                                app.rename_error = None;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if app.rename_edit {
                        let response = ui.add(
                            TextEdit::singleline(&mut app.rename_buffer)
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(8, 6)),
                        );
                        if app.rename_focus {
                            response.request_focus();
                            app.rename_focus = false;
                        }
                        let submitted = response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if submitted {
                            app.commit_rename(ui.ctx());
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, "Rename", None).clicked() {
                                app.commit_rename(ui.ctx());
                            }
                            if theme::secondary_button(ui, "Cancel").clicked() {
                                app.rename_edit = false;
                                app.rename_error = None;
                            }
                        });
                        if let Some(error) = &app.rename_error {
                            ui.add_space(2.0);
                            ui.add(
                                Label::new(
                                    RichText::new(error)
                                        .size(11.5)
                                        .color(theme::error_text(theme)),
                                )
                                .wrap(),
                            );
                        }
                    } else {
                        info_value(ui, theme, &file_name, false);
                    }

                    ui.add_space(16.0);
                    info_heading(ui, theme, "Date and time");
                    ui.add_space(4.0);
                    match std::fs::metadata(&path).ok().and_then(|meta| meta.modified().ok()) {
                        Some(modified) => {
                            info_value(ui, theme, &library::format_long_date(modified), false);
                            info_value(ui, theme, &format_clock_utc(modified), false);
                        }
                        None => info_value(ui, theme, "Unavailable", true),
                    }

                    ui.add_space(16.0);
                    info_heading(ui, theme, "Size info");
                    ui.add_space(4.0);
                    match &app.media {
                        Some(media) => {
                            let dimensions = media.dimensions();
                            info_value(
                                ui,
                                theme,
                                &format!(
                                    "{} × {}",
                                    dimensions[0].round() as u32,
                                    dimensions[1].round() as u32
                                ),
                                false,
                            );
                            let mut detail = media.format_label();
                            if let Ok(metadata) = std::fs::metadata(&path) {
                                detail.push_str(&format!(
                                    "  ·  {}",
                                    library::format_size(metadata.len())
                                ));
                            }
                            let duration = media.duration();
                            if duration > 0.0 {
                                detail.push_str(&format!(
                                    "  ·  {}",
                                    video::format_time(duration as f64)
                                ));
                            }
                            info_value(ui, theme, &detail, false);
                        }
                        None => {
                            if let Ok(metadata) = std::fs::metadata(&path) {
                                info_value(
                                    ui,
                                    theme,
                                    &library::format_size(metadata.len()),
                                    false,
                                );
                            }
                            if app.loading {
                                info_value(ui, theme, "Loading details…", true);
                            }
                        }
                    }

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        info_heading(ui, theme, "Source and folder location");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::icon_button_small(ui, Icon::Pencil, "Move to another folder")
                                .clicked()
                            {
                                let mut dialog =
                                    rfd::FileDialog::new().set_title("Move file to folder");
                                if let Some(parent) = path.parent() {
                                    dialog = dialog.set_directory(parent);
                                }
                                if let Some(folder) = dialog.pick_folder() {
                                    app.move_current_to(folder);
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                    info_value(ui, theme, "This PC", false);
                    let folder_text = path
                        .parent()
                        .map(library::Preferences::display_path)
                        .unwrap_or_default();
                    info_value(ui, theme, &folder_text, true);
                    if let Some(kind) = app
                        .media
                        .as_ref()
                        .map(LoadedMedia::kind)
                        .or_else(|| library::classify(&path))
                    {
                        ui.add_space(16.0);
                        info_heading(ui, theme, "Type");
                        ui.add_space(4.0);
                        info_value(ui, theme, kind.label(), false);
                    }
                });
        });
}
