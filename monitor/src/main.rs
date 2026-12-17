#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    eframe::run_ui_native(
        "agents-monitor",
        eframe::NativeOptions::default(),
        |ui, _frame| {
            ui.heading("agents-monitor");
        },
    )
}
