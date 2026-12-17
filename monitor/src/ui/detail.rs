//! The right detail pane: header, context, subagents and chat.

use super::fonts;
use super::format::{context_level, context_used, fmt_tok, is_web_url, model_short};
use super::theme::Palette;
use crate::model::{Group, Session};
use eframe::egui::{self, FontId, RichText, TextStyle};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

const CHAT_TEXT_SIZE: f32 = 15.0;

pub fn show(ui: &mut egui::Ui, pal: Palette, s: &Session, cache: &mut CommonMarkCache) {
    let key = s.key();
    let group = s.group();
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(s.display_name())
                .heading()
                .family(fonts::bold()),
        );
        ui.label(RichText::new(group.label()).color(pal.status(group)));
    });
    status_line(ui, pal, s);
    context_line(ui, pal, s);
    agents(ui, pal, s, &key);
    ui.separator();
    chat(ui, s, &key, cache);
}

fn status_line(ui: &mut egui::Ui, pal: Palette, s: &Session) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(RichText::new(model_short(&s.model)).color(pal.model()));
        if !s.effort.is_empty() {
            ui.label(" | ");
            ui.label(RichText::new(&s.effort).color(pal.effort(&s.effort)));
        }
        ui.label(
            RichText::new(format!(" - {} \u{b7} pid {}", s.agent_cli, s.pid)).color(pal.muted),
        );
    });
}

fn context_line(ui: &mut egui::Ui, pal: Palette, s: &Session) {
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
}

fn agents(ui: &mut egui::Ui, pal: Palette, s: &Session, key: &str) {
    if s.subagents.is_empty() {
        return;
    }
    let running = s.running_subagents();
    let title = format!(
        "AGENTS {running} running \u{b7} {} done",
        s.subagents.len() - running
    );
    egui::CollapsingHeader::new(title)
        .id_salt(format!("agents-{key}"))
        .default_open(false)
        .show(ui, |ui| {
            for a in &s.subagents {
                ui.horizontal(|ui| {
                    if a.is_running() {
                        ui.label(RichText::new("\u{25cf}").color(pal.status(Group::Working)));
                    } else {
                        ui.label(RichText::new("\u{2713}").color(pal.muted));
                    }
                    ui.label(&a.name);
                    ui.label(RichText::new(fmt_tok(a.tokens)).color(pal.muted));
                });
            }
        });
}

fn chat(ui: &mut egui::Ui, s: &Session, key: &str, cache: &mut CommonMarkCache) {
    egui::ScrollArea::vertical()
        .id_salt(format!("chat-{key}"))
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            let styles = &mut ui.style_mut().text_styles;
            styles.insert(TextStyle::Body, FontId::proportional(CHAT_TEXT_SIZE));
            styles.insert(
                TextStyle::Monospace,
                FontId::monospace(CHAT_TEXT_SIZE - 1.0),
            );
            ui.set_width(ui.available_width());
            for (i, m) in s.chat_messages.iter().enumerate() {
                if m.role == "user" {
                    user_message(ui, &m.text);
                } else {
                    ui.push_id(format!("msg-{key}-{i}"), |ui| {
                        CommonMarkViewer::new().show(ui, cache, &m.text);
                    });
                }
                ui.add_space(8.0);
            }
        });
    // The viewer opens any link it renders; only web links may leave the app.
    ui.ctx().output_mut(|out| {
        out.commands
            .retain(|c| !matches!(c, egui::OutputCommand::OpenUrl(u) if !is_web_url(&u.url)));
    });
}

fn user_message(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(ui.visuals().selection.bg_fill.gamma_multiply(0.3))
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("You").small().family(fonts::bold()));
            ui.label(text);
        });
}
