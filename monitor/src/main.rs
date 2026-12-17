#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod command;
mod config;
mod connection;
mod model;
mod transitions;
mod tray;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("agents-monitor")
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([500.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "agents-monitor",
        options,
        Box::new(|cc| Ok(Box::new(ui::MonitorApp::new(cc)))),
    )
}
