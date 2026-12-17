#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod connection;
mod model;

use eframe::egui;
use std::time::Duration;

struct MonitorApp {
    /// Why there is no connection (bad or missing settings).
    config_error: Option<String>,
    conn: Option<connection::Handle>,
}

impl MonitorApp {
    fn new(ctx: egui::Context) -> Self {
        match config::load() {
            Ok(cfg) => Self {
                config_error: None,
                conn: Some(connection::start(cfg.command(), move || {
                    ctx.request_repaint()
                })),
            },
            Err(e) => Self {
                config_error: Some(e),
                conn: None,
            },
        }
    }
}

impl eframe::App for MonitorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Keep "updated Xs ago" and the retry countdown ticking.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("agents-monitor");
            if let Some(err) = &self.config_error {
                ui.colored_label(egui::Color32::LIGHT_RED, err);
                return;
            }
            let Some(conn) = &self.conn else { return };
            let (state, snapshot, last, unparseable) = {
                let shared = conn.shared();
                let shared = connection::lock(&shared);
                (
                    shared.state.clone(),
                    shared.snapshot.clone(),
                    shared.last_snapshot,
                    shared.unparseable,
                )
            };
            let sessions = snapshot.as_deref().map_or(&[][..], |s| &s.sessions[..]);
            ui.label(match state {
                connection::ConnState::Connecting => "Connecting".to_string(),
                connection::ConnState::Connected => format!(
                    "Connected \u{b7} {} sessions \u{b7} updated {}s ago",
                    sessions.len(),
                    last.map_or(0, |t| t.elapsed().as_secs())
                ),
                connection::ConnState::Retrying { reason, retry_in } => {
                    format!("Retrying in {}s: {reason}", retry_in.as_secs_f64().ceil())
                }
            });
            if unparseable > 0 {
                ui.label(format!("{unparseable} unparseable lines"));
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for s in model::ordered(sessions) {
                    ui.label(format!(
                        "{:<8} {}  {}",
                        s.group().label(),
                        s.display_name(),
                        s.model
                    ));
                }
            });
        });
    }

    fn on_exit(&mut self) {
        if let Some(conn) = &self.conn {
            conn.stop();
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "agents-monitor",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(MonitorApp::new(cc.egui_ctx.clone())))),
    )
}
