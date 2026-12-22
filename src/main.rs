#![windows_subsystem = "windows"]
//! SaveVault: find game saves, back them up to Google Drive and restore them.

mod backup;
mod drive;
mod icon;
mod manifest;
mod paths;
mod scan;
mod store;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = egui::IconData { rgba: icon::make_icon(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SaveVault")
            .with_inner_size([1100.0, 740.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("SaveVault", options, Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx)))))
}
