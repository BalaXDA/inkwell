//! Global shortcut registration, validation and display labels.

use std::collections::BTreeMap;
use std::str::FromStr;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::state;

/// A shortcut that is currently registered with the OS.
#[derive(Clone)]
pub struct Registered {
    pub shortcut: Shortcut,
    pub action_id: Option<String>,
}

/// Parses an accelerator written as `Control+Alt+Space`. Shared by the
/// settings UI, which stores accelerators in this canonical form.
pub fn parse(accelerator: &str) -> Option<Shortcut> {
    Shortcut::from_str(accelerator.trim()).ok()
}

/// True when the shortcut includes at least one of Cmd/Super, Alt or Control.
/// Shift alone is not enough to make a usable global shortcut.
pub fn is_usable(shortcut: &Shortcut) -> bool {
    let required = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    !(shortcut.mods & required).is_empty()
}

pub fn unusable_message() -> String {
    if cfg!(target_os = "macos") {
        "Add ⌘, ⌥, or ⌃ to this shortcut.".to_string()
    } else {
        "Add Ctrl, Alt, or Win to this shortcut.".to_string()
    }
}

fn key_label(code: Code) -> String {
    use Code::*;
    let mac = cfg!(target_os = "macos");
    let label = match code {
        Backquote => "`",
        Backslash => "\\",
        BracketLeft => "[",
        BracketRight => "]",
        Comma => ",",
        Equal => "=",
        Minus => "-",
        Period => ".",
        Quote => "'",
        Semicolon => ";",
        Slash => "/",
        Space => "Space",
        Enter => {
            if mac {
                "↩"
            } else {
                "Enter"
            }
        }
        Tab => {
            if mac {
                "⇥"
            } else {
                "Tab"
            }
        }
        Backspace => {
            if mac {
                "⌫"
            } else {
                "Backspace"
            }
        }
        Escape => {
            if mac {
                "⎋"
            } else {
                "Esc"
            }
        }
        Delete => {
            if mac {
                "⌦"
            } else {
                "Delete"
            }
        }
        ArrowUp => "↑",
        ArrowDown => "↓",
        ArrowLeft => "←",
        ArrowRight => "→",
        Home => {
            if mac {
                "↖"
            } else {
                "Home"
            }
        }
        End => {
            if mac {
                "↘"
            } else {
                "End"
            }
        }
        PageUp => {
            if mac {
                "⇞"
            } else {
                "PgUp"
            }
        }
        PageDown => {
            if mac {
                "⇟"
            } else {
                "PgDn"
            }
        }
        Insert => "Insert",
        CapsLock => "Caps Lock",
        NumLock => "Num Lock",
        PrintScreen => "Print Screen",
        ScrollLock => "Scroll Lock",
        Pause => "Pause",
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Digit0 => "0",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        F13 => "F13",
        F14 => "F14",
        F15 => "F15",
        F16 => "F16",
        F17 => "F17",
        F18 => "F18",
        F19 => "F19",
        F20 => "F20",
        F21 => "F21",
        F22 => "F22",
        F23 => "F23",
        F24 => "F24",
        Numpad0 => "Num 0",
        Numpad1 => "Num 1",
        Numpad2 => "Num 2",
        Numpad3 => "Num 3",
        Numpad4 => "Num 4",
        Numpad5 => "Num 5",
        Numpad6 => "Num 6",
        Numpad7 => "Num 7",
        Numpad8 => "Num 8",
        Numpad9 => "Num 9",
        NumpadAdd => "Num +",
        NumpadSubtract => "Num -",
        NumpadMultiply => "Num *",
        NumpadDivide => "Num /",
        NumpadDecimal => "Num .",
        NumpadEnter => "Num Enter",
        NumpadEqual => "Num =",
        _ => return format!("{code:?}"),
    };
    label.to_string()
}

/// Human-readable form: `⌃⌥Space` on macOS, `Ctrl+Alt+Space` elsewhere.
pub fn display_shortcut(shortcut: &Shortcut) -> String {
    let mods = shortcut.mods;
    let key = key_label(shortcut.key);
    if cfg!(target_os = "macos") {
        let mut out = String::new();
        if mods.contains(Modifiers::CONTROL) {
            out.push('⌃');
        }
        if mods.contains(Modifiers::ALT) {
            out.push('⌥');
        }
        if mods.contains(Modifiers::SHIFT) {
            out.push('⇧');
        }
        if mods.contains(Modifiers::SUPER) {
            out.push('⌘');
        }
        out.push_str(&key);
        out
    } else {
        let mut parts: Vec<&str> = Vec::new();
        if mods.contains(Modifiers::CONTROL) {
            parts.push("Ctrl");
        }
        if mods.contains(Modifiers::ALT) {
            parts.push("Alt");
        }
        if mods.contains(Modifiers::SHIFT) {
            parts.push("Shift");
        }
        if mods.contains(Modifiers::SUPER) {
            parts.push("Win");
        }
        parts.push(&key);
        parts.join("+")
    }
}

/// Human-readable form of an accelerator string, falling back to the raw
/// string when it can't be parsed.
pub fn display(accelerator: &str) -> String {
    match parse(accelerator) {
        Some(shortcut) => display_shortcut(&shortcut),
        None => accelerator.trim().to_string(),
    }
}

/// Unregisters every Inkwell shortcut and registers the given set.
///
/// `hotkeys` maps "main" to the panel shortcut and action ids to their direct
/// shortcuts. Returns the ids the OS refused. Always updates the registry, so
/// the handler only sees shortcuts that are actually live.
pub fn register_all(app: &AppHandle, hotkeys: &BTreeMap<String, String>) -> Vec<String> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    let mut registered: Vec<Registered> = Vec::new();
    let mut refused: Vec<String> = Vec::new();

    let register_one = |id: Option<String>,
                        accelerator: &str,
                        registered: &mut Vec<Registered>,
                        refused: &mut Vec<String>| {
        let Some(shortcut) = parse(accelerator) else {
            refused.push(id.unwrap_or_else(|| "main".to_string()));
            return;
        };
        if !is_usable(&shortcut) {
            refused.push(id.unwrap_or_else(|| "main".to_string()));
            return;
        }
        match manager.register(shortcut) {
            Ok(()) => registered.push(Registered {
                shortcut,
                action_id: id,
            }),
            Err(_) => refused.push(id.unwrap_or_else(|| "main".to_string())),
        }
    };

    if let Some(main) = hotkeys.get("main") {
        register_one(None, main, &mut registered, &mut refused);
    }
    let mut actions: Vec<(&String, &String)> = hotkeys
        .iter()
        .filter(|(id, _)| id.as_str() != "main")
        .collect();
    actions.sort_by(|a, b| a.0.cmp(b.0));
    for (id, accelerator) in actions {
        register_one(Some(id.clone()), accelerator, &mut registered, &mut refused);
    }

    state(app)
        .registered
        .lock()
        .unwrap()
        .clone_from(&registered);
    refused
}

/// Entry point used by the plugin's handler closure. Only key presses open the
/// panel; the matching release is ignored.
pub fn handle_event(app: &AppHandle, shortcut: &Shortcut, shortcut_state: ShortcutState) {
    if shortcut_state != ShortcutState::Pressed {
        return;
    }
    let action = {
        let st = state(app);
        let registered = st.registered.lock().unwrap();
        registered
            .iter()
            .find(|entry| {
                entry.shortcut.mods == shortcut.mods && entry.shortcut.key == shortcut.key
            })
            .map(|entry| entry.action_id.clone())
    };
    // `None` here means "not one of ours"; `Some(None)` is the main panel
    // shortcut and `Some(Some(id))` is an action shortcut.
    let Some(action_id) = action else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        crate::panel::handle_shortcut(&app, action_id).await;
    });
}

/// Suspends global shortcuts while the settings UI records a new combination,
/// then restores the saved set. Without this, pressing an existing shortcut
/// while recording would trigger its action instead.
#[tauri::command]
pub fn shortcut_recording(app: AppHandle, active: bool) {
    if active {
        let _ = app.global_shortcut().unregister_all();
        state(&app).registered.lock().unwrap().clear();
    } else {
        let hotkeys = state(&app).inner.lock().unwrap().settings.hotkeys.clone();
        let refused = register_all(&app, &hotkeys);
        let st = state(&app);
        let changed = {
            let mut inner = st.inner.lock().unwrap();
            let changed = inner.refused_shortcuts != refused;
            inner.refused_shortcuts = refused;
            changed
        };
        if changed {
            crate::state::emit_state(&app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_displays_default() {
        let shortcut = parse("Control+Alt+Space").unwrap();
        assert!(is_usable(&shortcut));
        let display = display_shortcut(&shortcut);
        if cfg!(target_os = "macos") {
            assert_eq!(display, "⌃⌥Space");
        } else {
            assert_eq!(display, "Ctrl+Alt+Space");
        }
    }

    #[test]
    fn rejects_shift_only_shortcuts() {
        let shortcut = parse("Shift+KeyK").unwrap();
        assert!(!is_usable(&shortcut));
        assert!(parse("NotAKey").is_none());
    }

    #[test]
    fn letter_and_digit_labels() {
        let shortcut = parse("Control+Shift+KeyK").unwrap();
        let display = display_shortcut(&shortcut);
        assert!(display.ends_with('K'), "{display}");
        let digit = parse("Alt+Digit1").unwrap();
        assert!(display_shortcut(&digit).ends_with('1'));
    }
}
