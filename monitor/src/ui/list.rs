//! The session card grid.

use super::fonts;
use super::format::{context_level, context_used, fmt_tok, model_short, running_agent_lines};
use super::theme::Palette;
use crate::model::{Group, Session};
use crate::transitions::Finished;
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, StrokeKind, TextStyle};

/// Two cards at the current text size fit side by side from this width.
const TWO_COLUMN_MIN_WIDTH: f32 = 660.0;
const BADGE_RADIUS: f32 = 6.0;
const BADGE_STROKE: f32 = 2.0;
const BADGE_PAD_X: f32 = 6.0;
const BADGE_PAD_Y: f32 = 3.0;
/// The widest status label; every badge is as wide as this one.
const BADGE_WIDEST_LABEL: &str = "Working";
/// Running subagent lines shown per card before "and N more".
const MAX_AGENT_LINES: usize = 5;

/// Draws the cards and returns the pid of the card clicked this frame.
pub fn show(
    ui: &mut egui::Ui,
    pal: Palette,
    sessions: &[&Session],
    finished: &Finished,
) -> Option<u32> {
    if sessions.is_empty() {
        ui.label(RichText::new("No sessions").color(pal.muted));
        return None;
    }

    // Clicks acknowledge a card; they must not start a text selection.
    ui.style_mut().interaction.selectable_labels = false;
    let columns = if ui.available_width() < TWO_COLUMN_MIN_WIDTH {
        1
    } else {
        2
    };
    let card_width = (ui.available_width() - ui.spacing().item_spacing.x * (columns - 1) as f32)
        / columns as f32;

    let mut clicked = None;
    for row in sessions.chunks(columns) {
        ui.horizontal_top(|ui| {
            for session in row {
                let response = ui
                    .allocate_ui_with_layout(
                        egui::vec2(card_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| card(ui, pal, session, finished),
                    )
                    .inner;
                if response.clicked() {
                    clicked = Some(session.pid);
                }
            }
        });
        ui.add_space(4.0);
    }
    clicked
}

/// The status text in a rounded outline, as wide as the widest label.
fn status_badge(ui: &mut egui::Ui, label: &str, color: Color32) {
    let font = egui::FontId::new(TextStyle::Body.resolve(ui.style()).size, fonts::bold());
    let widest = ui
        .painter()
        .layout_no_wrap(BADGE_WIDEST_LABEL.to_string(), font.clone(), color);
    let size = widest.size() + egui::vec2(2.0 * BADGE_PAD_X, 2.0 * BADGE_PAD_Y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_stroke(
        rect,
        BADGE_RADIUS,
        Stroke::new(BADGE_STROKE, color),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, color);
}

fn card(ui: &mut egui::Ui, pal: Palette, s: &Session, finished: &Finished) -> egui::Response {
    let key = s.key();
    let group = s.group();
    // A reply request wins over a finished marker.
    let (fill, border) = if group == Group::Reply {
        (pal.reply_bg(), pal.status(Group::Reply))
    } else if finished.contains(&key) {
        (pal.finished_bg(), pal.status(Group::Wait))
    } else if group == Group::Working {
        (pal.working_bg(), pal.status(Group::Working))
    } else {
        (pal.card(), pal.line())
    };
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                status_badge(ui, group.label(), pal.status(group));
                ui.label(RichText::new(s.display_name()).family(fonts::bold()));
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let model = if s.model.is_empty() {
                    "---".to_string()
                } else {
                    model_short(&s.model)
                };
                ui.label(RichText::new(model).color(pal.model()));
                if !s.effort.is_empty() {
                    ui.label(" | ");
                    ui.label(RichText::new(&s.effort).color(pal.effort(&s.effort)));
                }
                ui.label(RichText::new(format!(" - {}", s.agent_cli)).color(pal.muted));
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new("CONTEXT ").color(pal.muted));
                ui.label(format!(
                    "{} / {}  ",
                    fmt_tok(context_used(s.context_percent, s.context_window)),
                    fmt_tok(s.context_window)
                ));
                ui.label(
                    RichText::new(format!("{:.0}%", s.context_percent))
                        .color(pal.context(context_level(s.context_percent))),
                );
            });
            let running = s.running_subagents();
            let done = s.subagents.len() - running;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new("AGENTS ").color(pal.muted));
                ui.label(RichText::new(format!("{running}")).color(if running > 0 {
                    pal.status(Group::Working)
                } else {
                    pal.muted
                }));
                ui.label(RichText::new(format!(" running, {done} done")).color(pal.muted));
            });
            for line in running_agent_lines(&s.subagents, MAX_AGENT_LINES) {
                ui.add(egui::Label::new(RichText::new(line).color(pal.muted)).truncate());
            }
        });
    let rect = frame.response.rect;
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(("session-card", &key)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0, pal.tab_border()),
            StrokeKind::Inside,
        );
    }
    if response.clicked() {
        finished.clear(&key);
    }
    response
}
