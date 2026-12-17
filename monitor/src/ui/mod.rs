//! The monitor window: top bar with connection and quota lines, a session
//! list on the left and the selected session's detail on the right.

mod detail;
mod fonts;
mod format;
mod list;
mod theme;
mod visuals;

use crate::{config, connection, model};
use eframe::egui::{self, text::LayoutJob, text::TextFormat, RichText, TextStyle};
use egui_commonmark::CommonMarkCache;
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
    /// `Session::key` of the selected session.
    selected: Option<String>,
    markdown: CommonMarkCache,
    settings: Settings,
    /// The saved always-on-top flag still has to be sent to the window.
    level_pending: bool,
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
        let (config_error, conn) = match config::load() {
            Ok(cfg) => (
                None,
                Some(connection::start(cfg.command(), move || {
                    ctx.request_repaint()
                })),
            ),
            Err(e) => (Some(e), None),
        };
        Self {
            config_error,
            conn,
            selected: None,
            markdown: CommonMarkCache::default(),
            level_pending: settings.always_on_top,
            settings,
        }
    }
}

impl eframe::App for MonitorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.level_pending) {
            window_level(ui.ctx(), true);
        }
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
        // Forget a selection whose session is gone.
        if let Some(key) = &self.selected {
            if !sessions.iter().any(|s| &s.key() == key) {
                self.selected = None;
            }
        }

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

        egui::Panel::left("sessions")
            .resizable(true)
            .default_size(320.0)
            .min_size(200.0)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(pal.panel())
                    .inner_margin(8.0),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        list::show(ui, pal, &model::ordered(sessions), &mut self.selected);
                    });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            let session = self
                .selected
                .as_ref()
                .and_then(|key| sessions.iter().find(|s| &s.key() == key));
            match session {
                Some(s) => detail::show(ui, pal, s, &mut self.markdown),
                None => {
                    ui.label(RichText::new("Select a session").color(pal.muted));
                }
            }
        });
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
        let mut push = |text: &str, color| {
            let format = TextFormat::simple(font.clone(), color);
            job.append(text, 0.0, format);
        };
        push(label, pal.quota_label(source == "claude"));
        push(" ", pal.text);
        for (text, tone) in format::quota_segments(limit, now, &chrono::Local) {
            push(&text, pal.tone(tone));
        }
        ui.label(job);
    }
}
