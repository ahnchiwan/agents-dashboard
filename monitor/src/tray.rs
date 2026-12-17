#[cfg(windows)]
mod platform {
    use crate::{command::Command, transitions::Summary};
    use eframe::egui;
    use std::sync::mpsc::Sender;
    use tray_icon::{
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
        Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    const OPEN: &str = "open";
    const ALWAYS_ON_TOP: &str = "always_on_top";
    const QUIT: &str = "quit";

    pub struct Tray {
        icon: TrayIcon,
        always_on_top: CheckMenuItem,
        last_icon: Option<[u8; 4]>,
        last_tooltip: Option<String>,
    }

    impl Tray {
        pub fn new(
            commands: Sender<Command>,
            ctx: egui::Context,
            always_on_top: bool,
        ) -> Option<Self> {
            let menu = Menu::new();
            let open = MenuItem::with_id(OPEN, "Open", true, None);
            let top =
                CheckMenuItem::with_id(ALWAYS_ON_TOP, "Always on top", true, always_on_top, None);
            let quit = MenuItem::with_id(QUIT, "Quit", true, None);
            let _ = menu.append_items(&[&open, &top, &PredefinedMenuItem::separator(), &quit]);

            let icon = TrayIconBuilder::new()
                .with_tooltip("agents-monitor · 0 sessions")
                .with_icon(make_icon([0x8c, 0x95, 0x9f, 0xff]))
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;

            let menu_commands = commands.clone();
            let menu_ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
                match event.id.0.as_str() {
                    OPEN => {
                        let _ = menu_commands.send(Command::Open);
                    }
                    ALWAYS_ON_TOP => {
                        let _ = menu_commands.send(Command::ToggleAlwaysOnTop);
                    }
                    QUIT => {
                        let _ = menu_commands.send(Command::Quit);
                    }
                    _ => return,
                }
                menu_ctx.request_repaint();
            })));

            TrayIconEvent::set_event_handler(Some(move |event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    }
                ) {
                    let _ = commands.send(Command::Open);
                    ctx.request_repaint();
                }
            }));

            Some(Self {
                icon,
                always_on_top: top,
                last_icon: Some([0x8c, 0x95, 0x9f, 0xff]),
                last_tooltip: Some("agents-monitor · 0 sessions".to_string()),
            })
        }

        pub fn update(&mut self, summary: Summary, connected: bool, always_on_top: bool) {
            self.always_on_top.set_checked(always_on_top);
            let color = if !connected {
                [0x8c, 0x95, 0x9f, 0xff]
            } else {
                match summary.urgent() {
                    Some(crate::model::Group::Reply) => [0xcf, 0x22, 0x2e, 0xff],
                    Some(crate::model::Group::Working) => [0x1a, 0x7f, 0x37, 0xff],
                    Some(crate::model::Group::Wait) => [0xbf, 0x87, 0x00, 0xff],
                    _ => [0x8c, 0x95, 0x9f, 0xff],
                }
            };
            if self.last_icon != Some(color) {
                let _ = self.icon.set_icon(Some(make_icon(color)));
                self.last_icon = Some(color);
            }
            let needs_reply = if connected { summary.reply } else { 0 };
            let mut tooltip = format!("agents-monitor · {} sessions", summary.total);
            if needs_reply > 0 {
                tooltip.push_str(&format!(" · {needs_reply} need a reply"));
            }
            if self.last_tooltip.as_deref() != Some(&tooltip) {
                let _ = self.icon.set_tooltip(Some(&tooltip));
                self.last_tooltip = Some(tooltip);
            }
        }
    }

    fn make_icon(color: [u8; 4]) -> Icon {
        let mut rgba = vec![0; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let dx = x as i32 - 15;
                let dy = y as i32 - 15;
                if dx * dx + dy * dy <= 14 * 14 {
                    let offset = (y * 32 + x) * 4;
                    rgba[offset..offset + 4].copy_from_slice(&color);
                }
            }
        }
        Icon::from_rgba(rgba, 32, 32).expect("valid 32x32 RGBA tray icon")
    }
}

#[cfg(not(windows))]
mod platform {
    use crate::{command::Command, transitions::Summary};
    use eframe::egui;
    use std::sync::mpsc::Sender;

    pub struct Tray;

    impl Tray {
        pub fn new(_: Sender<Command>, _: egui::Context, _: bool) -> Option<Self> {
            None
        }
        pub fn update(&mut self, _: Summary, _: bool, _: bool) {}
    }
}

pub use platform::Tray;
