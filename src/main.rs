#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod library;
mod media;
mod pages;
mod panels;
mod theme;
mod ui;
mod video;

use app::DuckApp;
use eframe::NativeOptions;
use egui::ViewportBuilder;
use image::codecs::ico::IcoEncoder;
use image::{ExtendedColorType, ImageEncoder};
use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if initial_paths
        .iter()
        .any(|path| path == Path::new("--write-icon"))
    {
        if let Err(error) = write_app_icon() {
            eprintln!("Could not write the Duck Image icon: {error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let _ = ensure_app_icon();
    let mut viewport = ViewportBuilder::default()
        .with_title("Duck Image")
        .with_decorations(false)
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([860.0, 560.0]);
    viewport = viewport.with_icon(Arc::new(app::duck_icon()));
    let options = NativeOptions {
        viewport,
        ..NativeOptions::default()
    };
    let mut paths: VecDeque<PathBuf> = initial_paths.into();
    eframe::run_native(
        "Duck Image",
        options,
        Box::new(move |creation_context| {
            Ok(Box::new(DuckApp::new(
                &creation_context.egui_ctx,
                paths.drain(..).collect(),
            )))
        }),
    )
}

fn icon_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()?;
    let directory = executable
        .parent()
        .ok_or("Could not find the Duck Image directory")?;
    Ok(directory.join("duck-image.ico"))
}

fn ensure_app_icon() -> Result<(), Box<dyn std::error::Error>> {
    let path = icon_path()?;
    if !path.exists() {
        write_app_icon()?;
    }
    Ok(())
}

fn write_app_icon() -> Result<(), Box<dyn std::error::Error>> {
    let path = icon_path()?;
    let icon = app::duck_icon();
    let file = File::create(path)?;
    IcoEncoder::new(file).write_image(
        &icon.rgba,
        icon.width,
        icon.height,
        ExtendedColorType::Rgba8,
    )?;
    Ok(())
}
