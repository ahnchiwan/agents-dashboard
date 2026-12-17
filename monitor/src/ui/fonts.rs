//! The embedded fonts, the same ones agents-web serves: CaskaydiaMono Nerd
//! Font for English and symbols, Noto Sans Mono CJK KR for Korean, and egui's
//! built-in fonts for everything else.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

const LATIN_REGULAR: &[u8] = include_bytes!("../../fonts/caskaydia-mono-regular.ttf");
const LATIN_BOLD: &[u8] = include_bytes!("../../fonts/caskaydia-mono-bold.ttf");
const HANGUL_REGULAR: &[u8] = include_bytes!("../../fonts/noto-sans-mono-cjk-kr-regular.otf");
const HANGUL_BOLD: &[u8] = include_bytes!("../../fonts/noto-sans-mono-cjk-kr-bold.otf");

/// The family for bold text (session names, headings).
pub fn bold() -> FontFamily {
    FontFamily::Name("Bold".into())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("latin", LATIN_REGULAR),
        ("latin-bold", LATIN_BOLD),
        ("hangul", HANGUL_REGULAR),
        ("hangul-bold", HANGUL_BOLD),
    ] {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .splice(0..0, ["latin".to_string(), "hangul".to_string()]);
    }
    let mut bold_fonts = vec!["latin-bold".to_string(), "hangul-bold".to_string()];
    bold_fonts.extend(defaults);
    fonts.families.insert(bold(), bold_fonts);
    ctx.set_fonts(fonts);
}
