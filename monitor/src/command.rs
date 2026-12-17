//! Requests from the tray menu to the window.

#[allow(dead_code)] // Variants are constructed only by the Windows-only tray callbacks.
pub enum Command {
    /// Show and focus the window.
    Open,
    ToggleAlwaysOnTop,
    /// Really exit instead of hiding to the tray.
    Quit,
}
