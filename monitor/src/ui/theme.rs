//! Colors picked per light/dark theme. The values are the agents-web CSS
//! variables: WezTerm "my_dayfox" (light) and nightfox (dark).

use super::format::{Level, Tone};
use crate::model::Group;
use eframe::egui::{self, Color32};

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The window's colors for one theme.
#[derive(Clone, Copy)]
pub struct Palette {
    dark: bool,
    pub text: Color32,
    pub muted: Color32,
}

impl Palette {
    pub fn new(ui: &egui::Ui) -> Self {
        Self::for_dark(ui.visuals().dark_mode)
    }

    pub fn for_dark(dark: bool) -> Self {
        let (text, muted) = if dark {
            (rgb(0xcdcecf), rgb(0x8193ab))
        } else {
            (rgb(0x3D2B5A), rgb(0x837a72))
        };
        Self { dark, text, muted }
    }

    pub fn is_dark(self) -> bool {
        self.dark
    }

    fn pick(self, light: u32, dark: u32) -> Color32 {
        rgb(if self.dark { dark } else { light })
    }

    /// Window and detail background.
    pub fn bg(self) -> Color32 {
        self.pick(0xF0F2EE, 0x192330)
    }

    /// Side and top panels, code blocks.
    pub fn panel(self) -> Color32 {
        self.pick(0xe8e0d8, 0x131a24)
    }

    pub fn card(self) -> Color32 {
        self.pick(0xF6F2EE, 0x212e3f)
    }

    /// Card background while the session needs a reply.
    pub fn reply_bg(self) -> Color32 {
        self.pick(0xfbe9ea, 0x3a2530)
    }

    /// Card background while the session is working.
    pub fn working_bg(self) -> Color32 {
        self.pick(0xe3f3e6, 0x23362e)
    }

    /// Card background of a finished session that was not acknowledged yet.
    pub fn finished_bg(self) -> Color32 {
        self.pick(0xfbf0cf, 0x3b3522)
    }

    pub fn line(self) -> Color32 {
        self.pick(0xd8cec4, 0x29394f)
    }

    /// Selected card fill and selection background.
    pub fn sel(self) -> Color32 {
        self.pick(0xE7D2BE, 0x2b3b51)
    }

    pub fn sel_border(self) -> Color32 {
        self.pick(0x824d5b, 0x719cd6)
    }

    pub fn tab_border(self) -> Color32 {
        self.pick(0xb8936f, 0x39506d)
    }

    pub fn err(self) -> Color32 {
        self.pick(0xa5222f, 0xc94f6d)
    }

    pub fn info(self) -> Color32 {
        self.pick(0xac5402, 0xf4a261)
    }

    pub fn status(self, group: Group) -> Color32 {
        match group {
            Group::Reply => self.pick(0xcf222e, 0xd16983),
            Group::Working => self.pick(0x1a7f37, 0x81b29a),
            Group::Wait => self.pick(0xbf8700, 0xdbc074),
            Group::Unknown | Group::Done => self.pick(0x8c959f, 0x71839b),
        }
    }

    pub fn quota_label(self, claude: bool) -> Color32 {
        if claude {
            self.pick(0xd75f00, 0xf4a261)
        } else {
            self.pick(0x005faf, 0x719cd6)
        }
    }

    pub fn tone(self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.text,
            Tone::Good => self.status(Group::Working),
            Tone::Ok => self.pick(0xac5402, 0xdbc074),
            Tone::Low => self.err(),
            Tone::Muted => self.muted,
        }
    }

    pub fn model(self) -> Color32 {
        self.pick(0x287980, 0x63cdcf)
    }

    pub fn effort(self, effort: &str) -> Color32 {
        match effort {
            "medium" => self.pick(0x396847, 0x81b29a),
            "high" => self.pick(0xac5402, 0xf4a261),
            "xhigh" => self.pick(0xa5222f, 0xc94f6d),
            _ => self.text,
        }
    }

    pub fn context(self, level: Level) -> Color32 {
        match level {
            Level::Normal => self.text,
            Level::Mid => self.effort("high"),
            Level::High => self.effort("xhigh"),
        }
    }
}
