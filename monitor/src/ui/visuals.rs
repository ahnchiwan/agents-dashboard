//! The persisted theme choice and the egui visuals built from the agents-web
//! colors: WezTerm "my_dayfox" (light) and nightfox (dark).

use super::theme::Palette;
use eframe::egui::{self, Stroke, TextStyle, Theme, Visuals};
use serde::{Deserialize, Serialize};

/// The chosen theme. Light is the default, like the web UI on a PC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    /// The button glyph: the theme a click switches to. Both glyphs come
    /// from egui's built-in fallback fonts.
    pub fn switch_icon(self) -> &'static str {
        match self {
            Self::Light => "\u{1f319}",
            Self::Dark => "\u{2600}",
        }
    }

    fn theme(self) -> Theme {
        match self {
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
        }
    }
}

/// Install the visuals of both themes.
pub fn install(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        for (text_style, size) in [
            (TextStyle::Small, 12.5),
            (TextStyle::Body, 15.0),
            (TextStyle::Button, 15.0),
            (TextStyle::Monospace, 15.0),
            (TextStyle::Heading, 19.0),
        ] {
            if let Some(font) = style.text_styles.get_mut(&text_style) {
                font.size = size;
            }
        }
    });
    ctx.set_visuals_of(Theme::Light, build(Palette::for_dark(false)));
    ctx.set_visuals_of(Theme::Dark, build(Palette::for_dark(true)));
}

/// Switch to `mode`. The OS theme is not followed.
pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(mode.theme());
}

fn build(pal: Palette) -> Visuals {
    let mut v = if pal.is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let line = Stroke::new(1.0, pal.line());
    v.panel_fill = pal.bg();
    v.window_fill = pal.card();
    v.window_stroke = line;
    v.faint_bg_color = pal.panel();
    v.extreme_bg_color = pal.card();
    v.code.bg_color = pal.panel();
    v.hyperlink_color = pal.sel_border();
    v.weak_text_color = Some(pal.muted);
    v.error_fg_color = pal.err();
    v.warn_fg_color = pal.info();
    v.selection.bg_fill = pal.sel();
    v.selection.stroke = Stroke::new(1.0, pal.sel_border());
    v.text_cursor.stroke.color = pal.text;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = pal.panel();
    w.noninteractive.weak_bg_fill = pal.panel();
    w.noninteractive.bg_stroke = line;
    w.inactive.bg_fill = pal.sel();
    w.inactive.weak_bg_fill = pal.sel();
    w.inactive.bg_stroke = line;
    w.hovered.bg_fill = pal.line();
    w.hovered.weak_bg_fill = pal.line();
    w.hovered.bg_stroke = Stroke::new(1.0, pal.tab_border());
    w.active.bg_fill = pal.tab_border();
    w.active.weak_bg_fill = pal.tab_border();
    w.active.bg_stroke = Stroke::new(1.0, pal.sel_border());
    w.open.bg_fill = pal.sel();
    w.open.weak_bg_fill = pal.sel();
    w.open.bg_stroke = line;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.fg_stroke.color = pal.text;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_defaults_to_light_and_toggles() {
        assert_eq!(ThemeMode::default(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggled(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.toggled(), ThemeMode::Light);
    }

    #[test]
    fn theme_mode_round_trips_through_serde() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let text = serde_json::to_string(&mode).unwrap();
            assert_eq!(serde_json::from_str::<ThemeMode>(&text).unwrap(), mode);
        }
        assert_eq!(serde_json::to_string(&ThemeMode::Dark).unwrap(), "\"Dark\"");
    }

    #[test]
    fn visuals_follow_the_palette() {
        let light = build(Palette::for_dark(false));
        let dark = build(Palette::for_dark(true));
        assert!(!light.dark_mode && dark.dark_mode);
        assert_eq!(light.panel_fill, Palette::for_dark(false).bg());
        assert_eq!(dark.panel_fill, Palette::for_dark(true).bg());
    }
}
