//! The left session list.

use super::fonts;
use super::format::{fmt_tok, model_short};
use super::theme::Palette;
use crate::model::{Group, Session};
use eframe::egui::{self, CornerRadius, Rect, RichText, Stroke, StrokeKind};

/// Width of the accent bar on the left of a card that needs a reply.
const REPLY_BAR: f32 = 4.0;

pub fn show(ui: &mut egui::Ui, pal: Palette, sessions: &[&Session], selected: &mut Option<String>) {
    if sessions.is_empty() {
        ui.label(RichText::new("No sessions").color(pal.muted));
        return;
    }
    // Clicks select a row; they must not start a text selection.
    ui.style_mut().interaction.selectable_labels = false;
    for s in sessions {
        row(ui, pal, s, selected);
    }
}

fn row(ui: &mut egui::Ui, pal: Palette, s: &Session, selected: &mut Option<String>) {
    let key = s.key();
    let is_selected = selected.as_deref() == Some(key.as_str());
    let (fill, border, meta_color) = if is_selected {
        (pal.sel(), pal.sel_border(), pal.sel_muted())
    } else {
        (pal.card(), pal.line(), pal.muted)
    };
    let group = s.group();
    let model = if s.model.is_empty() {
        "---".to_string()
    } else {
        model_short(&s.model)
    };
    let meta = format!(
        "{model} \u{b7} {:.0}% \u{b7} {}",
        s.context_percent,
        fmt_tok(s.total_tokens)
    );
    let running = s.running_subagents();
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(group.label()).color(pal.status(group)));
                ui.add(
                    egui::Label::new(RichText::new(s.display_name()).family(fonts::bold()))
                        .truncate(),
                );
            });
            ui.add(egui::Label::new(RichText::new(meta).color(meta_color)).truncate());
            if running > 0 {
                let noun = if running == 1 { "agent" } else { "agents" };
                ui.label(
                    RichText::new(format!("\u{21b3} {running} {noun} running"))
                        .color(pal.status(Group::Working)),
                );
            }
        });
    let rect = frame.response.rect;
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(("session-row", &key)),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if group == Group::Reply {
        let bar = Rect::from_min_size(rect.min, egui::vec2(REPLY_BAR, rect.height()));
        let radius = CornerRadius {
            nw: 6,
            sw: 6,
            ne: 0,
            se: 0,
        };
        ui.painter()
            .rect_filled(bar, radius, pal.status(Group::Reply));
    }
    if response.hovered() && !is_selected {
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(1.0, pal.tab_border()),
            StrokeKind::Inside,
        );
    }
    if response.clicked() {
        *selected = Some(key);
    }
    ui.add_space(4.0);
}
