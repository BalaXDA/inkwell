//! Native OS integration for Inkwell: reading and replacing the selected text
//! in other apps, the clipboard, credentials helpers and app enumeration.
//!
//! All functions here that touch the system UI should be called from the main
//! thread; the Tauri layer schedules them there explicitly.

use serde::Serialize;

pub mod secrets;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// Bundle id on macOS, lower-case process name on Windows.
    pub app_id: String,
    pub app_name: String,
}

/// The app and text that had a selection when the shortcut was pressed.
#[derive(Clone)]
pub struct SelectionContext {
    pub original_text: String,
    pub app_id: String,
    pub app_name: String,
    #[cfg(target_os = "macos")]
    pub(crate) target: mac::Target,
    #[cfg(target_os = "windows")]
    pub(crate) target: windows::Target,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub(crate) target: (),
}

pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "other"
    }
}

pub fn key_storage_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "Keychain"
    } else {
        "Credential Manager"
    }
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{
    accessibility_supported, capture_selection, context_for_process, copy_to_clipboard,
    is_accessibility_trusted, open_accessibility_settings, read_clipboard_text, replace_selection,
    running_apps, undo_last,
};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{
    accessibility_supported, capture_selection, copy_to_clipboard, is_accessibility_trusted,
    open_accessibility_settings, read_clipboard_text, replace_selection, running_apps, undo_last,
};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod fallback {
    use super::{AppInfo, SelectionContext};

    pub fn accessibility_supported() -> bool {
        false
    }
    pub fn is_accessibility_trusted(_prompt: bool) -> bool {
        true
    }
    pub fn open_accessibility_settings() {}
    pub fn capture_selection() -> Option<SelectionContext> {
        None
    }
    pub fn replace_selection(
        _context: &SelectionContext,
        _text: &str,
        _keep_formatting: bool,
    ) -> Result<(), String> {
        Err("Replacing text is not supported on this system.".into())
    }
    pub fn undo_last(_context: &SelectionContext) {}
    pub fn copy_to_clipboard(_text: &str) {}
    pub fn read_clipboard_text() -> Option<String> {
        None
    }
    pub fn running_apps() -> Vec<AppInfo> {
        Vec::new()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use fallback::{
    accessibility_supported, capture_selection, copy_to_clipboard, is_accessibility_trusted,
    open_accessibility_settings, read_clipboard_text, replace_selection, running_apps, undo_last,
};
