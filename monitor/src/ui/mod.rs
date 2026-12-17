//! The monitor window: top bar with connection and quota lines, and a session card grid.

mod fonts;
mod format;
mod list;
mod theme;
mod visuals;

use crate::{
    command::Command,
    config, connection, model,
    transitions::{Finished, Observed, Summary, Tracker},
    tray::Tray,
};
use eframe::egui::{self, text::LayoutJob, text::TextFormat, RichText, TextStyle};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use theme::Palette;
use visuals::ThemeMode;

/// Storage key of the persisted [`Settings`].
const SETTINGS_KEY: &str = "settings";

/// What is kept across restarts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: ThemeMode,
    always_on_top: bool,
}

pub struct MonitorApp {
    /// Why there is no connection (bad or missing settings).
    config_error: Option<String>,
    conn: Option<connection::Handle>,
    /// Sessions that finished and were not clicked yet.
    finished: Finished,
    settings: Settings,
    /// The saved always-on-top flag still has to be sent to the window.
    level_pending: bool,
    command_rx: std::sync::mpsc::Receiver<Command>,
    tray: Option<Tray>,
    quit_requested: bool,
}

impl MonitorApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let settings: Settings = cc
            .storage
            .and_then(|storage| eframe::get_value(storage, SETTINGS_KEY))
            .unwrap_or_default();
        fonts::install(&ctx);
        visuals::install(&ctx);
        visuals::apply(&ctx, settings.theme);
        let (command_tx, command_rx) = std::sync::mpsc::channel();
        let tray = Tray::new(command_tx, ctx.clone(), settings.always_on_top);
        let mut finished = Finished::default();
        let (config_error, conn) = match config::load() {
            Ok(cfg) => {
                let update_ctx = ctx.clone();
                let mut tracker = Tracker::new();
                finished = tracker.finished();
                (
                    None,
                    Some(connection::start(
                        cfg.command(),
                        move || update_ctx.request_repaint(),
                        move |event| match event {
                            connection::Event::Snapshot(snapshot) => {
                                let sessions: Vec<_> =
                                    snapshot.sessions.iter().map(Observed::of).collect();
                                tracker.observe(&sessions);
                            }
                            connection::Event::Disconnected => tracker.reset(),
                        },
                    )),
                )
            }
            Err(e) => (Some(e), None),
        };
        Self {
            config_error,
            conn,
            finished,
            level_pending: settings.always_on_top,
            settings,
            command_rx,
            tray,
            quit_requested: false,
        }
    }
}

impl MonitorApp {
    /// Recolor the tray icon and refresh its tooltip from the latest snapshot.
    fn update_tray(&mut self) {
        let Some(tray) = &mut self.tray else { return };
        let (connected, snapshot) = match &self.conn {
            Some(conn) => {
                let shared = conn.shared();
                let shared = connection::lock(&shared);
                (
                    shared.state == connection::ConnState::Connected,
                    shared.snapshot.clone(),
                )
            }
            None => (false, None),
        };
        let sessions = snapshot.as_deref().map_or(&[][..], |s| &s.sessions[..]);
        let mut summary = Summary {
            total: sessions.len(),
            ..Summary::default()
        };
        for session in sessions {
            match session.group() {
                model::Group::Reply => summary.reply += 1,
                model::Group::Working => summary.working += 1,
                model::Group::Wait => summary.wait += 1,
                model::Group::Unknown | model::Group::Done => {}
            }
        }
        tray.update(summary, connected, self.settings.always_on_top);
    }
}

impl eframe::App for MonitorApp {
    /// Runs before every `ui` call and also while the window is hidden, so
    /// tray commands, the close-to-tray rule and the tray icon keep working.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(command) = self.command_rx.try_recv() {
            match command {
                Command::Open => show_window(ctx),
                Command::ToggleAlwaysOnTop => {
                    self.settings.always_on_top = !self.settings.always_on_top;
                    window_level(ctx, self.settings.always_on_top);
                }
                Command::Quit => {
                    self.quit_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if std::mem::take(&mut self.level_pending) {
            window_level(ctx, true);
        }
        self.update_tray();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let pal = Palette::new(ui);
        let (state, snapshot, unparseable) = match &self.conn {
            Some(conn) => {
                let shared = conn.shared();
                let shared = connection::lock(&shared);
                (
                    Some(shared.state.clone()),
                    shared.snapshot.clone(),
                    shared.unparseable,
                )
            }
            None => (None, None, 0),
        };
        // Keep the retry countdown ticking.
        if matches!(state, Some(connection::ConnState::Retrying { .. })) {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let snapshot = snapshot.as_deref();
        let sessions = snapshot.map_or(&[][..], |s| &s.sessions[..]);

        egui::Panel::top("top")
            .frame(egui::Frame::side_top_panel(ui.style()).fill(pal.panel()))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(err) = &self.config_error {
                        ui.colored_label(ui.visuals().error_fg_color, err);
                    } else if let Some(state) = &state {
                        ui.label(format::connection_text(state, sessions.len()));
                        if unparseable > 0 {
                            ui.label(
                                RichText::new(format!("{unparseable} unparseable lines"))
                                    .color(pal.muted),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .checkbox(&mut self.settings.always_on_top, "Always on top")
                            .changed()
                        {
                            window_level(ui.ctx(), self.settings.always_on_top);
                        }
                        let toggle = ui
                            .small_button(self.settings.theme.switch_icon())
                            .on_hover_text("Switch light/dark theme");
                        if toggle.clicked() {
                            self.settings.theme = self.settings.theme.toggled();
                            visuals::apply(ui.ctx(), self.settings.theme);
                        }
                    });
                });
                quota_block(ui, pal, snapshot);
                ui.add_space(2.0);
            });

        let mut clicked = None;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    clicked = list::show(ui, pal, &model::ordered(sessions), &self.finished);
                });
        });
        if let (Some(pid), Some(conn)) = (clicked, &self.conn) {
            conn.send_line(&jump_command(pid));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
    }

    fn on_exit(&mut self) {
        if let Some(conn) = &self.conn {
            conn.stop();
        }
    }
}

/// The line that asks the server to switch tmux to a session's window.
fn jump_command(pid: u32) -> String {
    format!("jump {pid}")
}

fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

fn window_level(ctx: &egui::Context, always_on_top: bool) {
    let level = if always_on_top {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
}

/// The two monospace quota lines, one per agent CLI.
fn quota_block(ui: &mut egui::Ui, pal: Palette, snapshot: Option<&model::Snapshot>) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let font = TextStyle::Monospace.resolve(ui.style());
    for (label, source) in [("CLAUDE", "claude"), ("CODEX ", "codex")] {
        let limit = snapshot.and_then(|s| s.rate_limits.iter().find(|l| l.source == source));
        let mut job = LayoutJob::default();
        let bold_font = egui::FontId::new(font.size, fonts::bold());
        let mut push = |text: &str, color, bold: bool| {
            let font = if bold {
                bold_font.clone()
            } else {
                font.clone()
            };
            job.append(text, 0.0, TextFormat::simple(font, color));
        };
        push(label, pal.quota_label(source == "claude"), false);
        push(" ", pal.text, false);
        for (text, tone) in format::quota_segments(limit, now, &chrono::Local) {
            push(&text, pal.tone(tone), tone == format::Tone::Low);
        }
        ui.label(job);
    }
}

#[cfg(test)]
mod tests {
    use super::jump_command;

    #[test]
    fn jump_command_is_the_pid_in_decimal() {
        assert_eq!(jump_command(4242), "jump 4242");
    }
}
