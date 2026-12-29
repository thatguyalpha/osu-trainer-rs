#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod beatmap;
mod config;
mod diff_calc;
mod editor;
mod hotkeys;
mod osu_memory;
mod types;
mod ui;
mod updater;

use egui::ViewportBuilder;
use std::sync::Arc;

const APP_ICON_ICO: &[u8] = include_bytes!("../assets/oof.ico");

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_ICO).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    updater::cleanup_portable_update_artifacts();
    config::cleanup_temp_work_dir();

    let exe_dir = config::exe_dir();
    let config_dir = config::config_dir();
    config::migrate_legacy_config_if_needed(&exe_dir, &config_dir);
    let _ = std::fs::create_dir_all(&config_dir);
    let _ = std::env::set_current_dir(&exe_dir);
    let version = config::read_version_string();

    let mut viewport = ViewportBuilder::default()
        .with_title(format!("osu trainer {version}"))
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size([427.0, 493.0])
        .with_min_inner_size([427.0, 493.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "osu-trainer",
        options,
        Box::new(move |cc| Ok(Box::new(ui::OsuTrainerApp::new(cc, config_dir, version)))),
    )
}
