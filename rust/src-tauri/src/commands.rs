//! Tauri commands for settings, credentials, models, permissions, updates and
//! the few small helpers the webview needs.

use std::collections::{BTreeMap, HashSet};

use inkwell_core::actions::{
    TRANSLATE_ACTION_ID, WritingAction, built_in_actions, translation_languages,
};
use inkwell_core::settings::Settings;
use inkwell_platform as platform;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::llm;
use crate::secrets;
use crate::shortcuts;
use crate::state::{AppSnapshot, emit_state, on_main, state};
use crate::updates;

#[tauri::command]
pub fn get_state(app: AppHandle) -> AppSnapshot {
    state(&app).snapshot()
}

/// Returns (and clears) the route the backend wants the main window to open.
/// Used when a navigation request is sent before the webview has finished
/// loading, and to consume a route that was delivered as an event.
#[tauri::command]
pub fn take_pending_route(app: AppHandle) -> Option<String> {
    state(&app).inner.lock().unwrap().pending_route.take()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    pub state: AppSnapshot,
    pub shortcut_error: String,
}

/// Normalizes settings sent from the UI. Backend-owned bookkeeping fields are
/// kept from `old` so a save can never race an update check or model refresh.
fn sanitize(settings: &mut Settings, old: &Settings) {
    if settings.provider != "ollama" {
        settings.provider = "gemini".to_string();
    }
    if !matches!(settings.appearance.as_str(), "system" | "light" | "dark") {
        settings.appearance = "system".to_string();
    }
    if !translation_languages().contains(&settings.translation_language) {
        settings.translation_language = "English".to_string();
    }
    settings.ollama_url = settings.ollama_url.trim().to_string();
    if settings.ollama_url.is_empty() {
        settings.ollama_url = inkwell_core::providers::OLLAMA_DEFAULT_URL.to_string();
    }
    settings.ollama_model = settings.ollama_model.trim().to_string();
    settings.model_choice = settings.model_choice.trim().to_string();

    let mut reserved: HashSet<String> = built_in_actions()
        .into_iter()
        .map(|action| action.id)
        .collect();
    reserved.insert(TRANSLATE_ACTION_ID.to_string());

    let mut seen: HashSet<String> = HashSet::new();
    let mut commands: Vec<WritingAction> = Vec::new();
    for mut command in std::mem::take(&mut settings.custom_commands) {
        command.name = command.name.trim().to_string();
        command.instruction = command.instruction.trim().to_string();
        if command.name.is_empty() || command.instruction.is_empty() {
            continue;
        }
        command.is_built_in = false;
        let id = command.id.trim().to_string();
        if id.is_empty() || reserved.contains(&id) || !seen.insert(id.clone()) {
            command.id = uuid::Uuid::new_v4().to_string();
            seen.insert(command.id.clone());
        } else {
            command.id = id;
        }
        commands.push(command);
    }
    settings.custom_commands = commands;

    // Hotkeys: trim, drop empty entries, prune shortcuts for actions that no
    // longer exist and make sure the main shortcut is always present.
    let mut hotkeys: BTreeMap<String, String> = BTreeMap::new();
    for (id, accelerator) in settings.hotkeys.iter() {
        let id = id.trim();
        let accelerator = accelerator.trim();
        if !id.is_empty() && !accelerator.is_empty() {
            hotkeys.insert(id.to_string(), accelerator.to_string());
        }
    }
    if !hotkeys.contains_key("main") {
        let main = old
            .hotkeys
            .get("main")
            .cloned()
            .unwrap_or_else(|| "Control+Alt+Space".to_string());
        hotkeys.insert("main".to_string(), main);
    }
    let action_ids: HashSet<String> = settings.actions().into_iter().map(|a| a.id).collect();
    hotkeys.retain(|id, _| id == "main" || action_ids.contains(id));
    settings.hotkeys = hotkeys;

    // Fields the backend owns.
    settings.auto_model = old.auto_model.clone();
    settings.last_update_check = old.last_update_check;
    settings.notified_version = old.notified_version.clone();
    settings.launch_at_login = old.launch_at_login;
    settings.welcome_dismissed = old.welcome_dismissed;
}

/// Checks the new shortcut set before registering anything.
fn hotkey_set_error(hotkeys: &BTreeMap<String, String>) -> Option<String> {
    let mut seen = Vec::new();
    for accelerator in hotkeys.values() {
        let Some(parsed) = shortcuts::parse(accelerator) else {
            return Some("That shortcut isn't valid. Try another.".to_string());
        };
        if !shortcuts::is_usable(&parsed) {
            return Some(shortcuts::unusable_message());
        }
        if seen
            .iter()
            .any(|other: &tauri_plugin_global_shortcut::Shortcut| {
                other.mods == parsed.mods && other.key == parsed.key
            })
        {
            return Some(format!(
                "{} is already used in Inkwell.",
                shortcuts::display(accelerator)
            ));
        }
        seen.push(parsed);
    }
    None
}

#[tauri::command]
pub fn save_settings(app: AppHandle, mut settings: Settings) -> Result<SaveOutcome, String> {
    let st = state(&app);
    let old = st.inner.lock().unwrap().settings.clone();
    sanitize(&mut settings, &old);

    let mut shortcut_error = String::new();
    let mut refused_after: Option<Vec<String>> = None;
    if settings.hotkeys != old.hotkeys {
        if let Some(error) = hotkey_set_error(&settings.hotkeys) {
            shortcut_error = error;
            settings.hotkeys = old.hotkeys.clone();
        } else {
            let refused = shortcuts::register_all(&app, &settings.hotkeys);
            if refused.is_empty() {
                refused_after = Some(Vec::new());
            } else {
                let refused_id = refused[0].clone();
                let display = settings
                    .hotkeys
                    .get(&refused_id)
                    .map(|accelerator| shortcuts::display(accelerator))
                    .unwrap_or_else(|| "That shortcut".to_string());
                shortcut_error = format!("{display} is already taken. Try another.");
                settings.hotkeys = old.hotkeys.clone();
                let restored = shortcuts::register_all(&app, &settings.hotkeys);
                refused_after = Some(restored);
            }
        }
    }

    {
        let mut inner = st.inner.lock().unwrap();
        inner.settings = settings;
        if let Some(refused) = refused_after {
            inner.refused_shortcuts = refused;
        }
    }
    st.persist_settings()?;
    emit_state(&app);
    Ok(SaveOutcome {
        state: st.snapshot(),
        shortcut_error,
    })
}

#[tauri::command]
pub async fn save_api_key(app: AppHandle, key: String) -> Result<AppSnapshot, String> {
    let trimmed = key.trim().to_string();
    if trimmed.is_empty() {
        return remove_api_key(app);
    }
    secrets::save_key(&trimmed)?;
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.api_key = Some(trimmed);
    }
    emit_state(&app);
    // Pick up the model list for the new key, like 1.6 does right after saving.
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = llm::refresh_gemini_models(&handle, true).await;
    });
    Ok(state(&app).snapshot())
}

#[tauri::command]
pub fn remove_api_key(app: AppHandle) -> Result<AppSnapshot, String> {
    secrets::delete_key()?;
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.api_key = None;
        inner.models.clear();
        inner.model_status.clear();
    }
    emit_state(&app);
    Ok(state(&app).snapshot())
}

#[tauri::command]
pub async fn refresh_models(app: AppHandle) -> Result<AppSnapshot, String> {
    let _ = llm::refresh_gemini_models(&app, true).await;
    Ok(state(&app).snapshot())
}

#[tauri::command]
pub async fn refresh_ollama_models(
    app: AppHandle,
    url: Option<String>,
) -> Result<AppSnapshot, String> {
    let _ = llm::refresh_ollama_models(&app, url).await;
    Ok(state(&app).snapshot())
}

#[tauri::command]
pub async fn check_accessibility(app: AppHandle, prompt: bool) -> Result<AppSnapshot, String> {
    if prompt {
        let _ = on_main(&app, || {
            let _ = platform::is_accessibility_trusted(true);
            platform::open_accessibility_settings();
        })
        .await;
    }
    let trusted = on_main(&app, || platform::is_accessibility_trusted(false))
        .await
        .unwrap_or(false);
    let st = state(&app);
    let changed = {
        let mut inner = st.inner.lock().unwrap();
        let before = inner.accessible;
        inner.accessible = trusted;
        before != trusted
    };
    if changed {
        emit_state(&app);
    }
    Ok(st.snapshot())
}

#[tauri::command]
pub fn open_accessibility_settings(app: AppHandle) {
    // Opening System Settings is quick and safe to run on the main thread.
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        platform::open_accessibility_settings();
        let trusted = platform::is_accessibility_trusted(false);
        let st = state(&handle);
        let changed = {
            let mut inner = st.inner.lock().unwrap();
            let before = inner.accessible;
            inner.accessible = trusted;
            before != trusted
        };
        if changed {
            emit_state(&handle);
        }
    });
}

#[tauri::command]
pub fn set_launch_at_login(app: AppHandle, enabled: bool) -> AppSnapshot {
    let manager = app.autolaunch();
    let outcome = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(error) = outcome {
        eprintln!("Inkwell: launch at login failed: {error}");
    }
    let actual = manager.is_enabled().unwrap_or(false);
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.settings.launch_at_login = actual;
    }
    let _ = state(&app).persist_settings();
    emit_state(&app);
    state(&app).snapshot()
}

#[tauri::command]
pub fn dismiss_welcome(app: AppHandle) -> AppSnapshot {
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.settings.welcome_dismissed = true;
    }
    let _ = state(&app).persist_settings();
    emit_state(&app);
    state(&app).snapshot()
}

#[tauri::command]
pub fn clear_history(app: AppHandle) -> AppSnapshot {
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.history.clear();
    }
    emit_state(&app);
    state(&app).snapshot()
}

#[tauri::command]
pub async fn running_apps(app: AppHandle) -> Result<Vec<inkwell_platform::AppInfo>, String> {
    on_main(&app, platform::running_apps).await
}

/// Opens a blank quick-chat window (the main window's "Quick Chat" button).
#[tauri::command]
pub async fn open_chat(app: AppHandle) {
    crate::chat::open_quick_chat(&app).await;
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<AppSnapshot, String> {
    Ok(updates::check_for_updates(&app).await)
}

#[tauri::command]
pub async fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    on_main(&app, move || platform::copy_to_clipboard(&text)).await
}

/// Opens an http(s) link in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened.".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
        Err("Opening links is not supported on this system.".to_string())
    }
}

#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    open_url(&url)
}

/// Undoes the most recent replacement in the app it was made in.
pub fn undo_last_replacement(app: &AppHandle) {
    let context = {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        inner.last_replaced.take()
    };
    let Some(context) = context else {
        return;
    };
    crate::set_undo_enabled(app, false);
    emit_state(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = on_main(&app, move || platform::undo_last(&context)).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts;
    use inkwell_core::actions::ActionKind;
    use inkwell_core::settings::Settings;

    #[test]
    fn sanitize_normalizes_provider_appearance_language_and_ollama() {
        let old = Settings::default();
        let mut settings = Settings {
            provider: "openai".into(),
            appearance: "neon".into(),
            translation_language: "Klingon".into(),
            ollama_url: "  http://192.168.1.5:11434/  ".into(),
            ollama_model: "  llama3.2  ".into(),
            model_choice: "  gemini-4.0-pro  ".into(),
            ..Settings::default()
        };
        sanitize(&mut settings, &old);
        assert_eq!(settings.provider, "gemini");
        assert_eq!(settings.appearance, "system");
        assert_eq!(settings.translation_language, "English");
        assert_eq!(settings.ollama_url, "http://192.168.1.5:11434/");
        assert_eq!(settings.ollama_model, "llama3.2");
        assert_eq!(settings.model_choice, "gemini-4.0-pro");

        let mut blank = Settings {
            ollama_url: "   ".into(),
            provider: "ollama".into(),
            appearance: "dark".into(),
            translation_language: "Hindi".into(),
            ..Settings::default()
        };
        sanitize(&mut blank, &old);
        assert_eq!(blank.provider, "ollama");
        assert_eq!(blank.appearance, "dark");
        assert_eq!(blank.translation_language, "Hindi");
        assert_eq!(blank.ollama_url, "http://localhost:11434");
    }

    #[test]
    fn sanitize_custom_commands_drops_blanks_fixes_ids_and_marks_custom() {
        let old = Settings::default();
        let mut settings = Settings::default();
        let mut spoofed = WritingAction::custom("  ", "instruction", ActionKind::Inline);
        spoofed.id = "keep-me".into();
        let mut good = WritingAction::custom("  Shorten ", "  Shorten it.  ", ActionKind::Inline);
        good.id = "  custom-1  ".into();
        good.is_built_in = true;
        let mut duplicate = WritingAction::custom("Again", "Do it again.", ActionKind::Summary);
        duplicate.id = "custom-1".into();
        let mut reserved = WritingAction::custom("Proof", "Proof it.", ActionKind::Inline);
        reserved.id = "builtin.proofread".into();
        let mut reserved_translate = WritingAction::custom("Say", "Say it.", ActionKind::Inline);
        reserved_translate.id = TRANSLATE_ACTION_ID.into();
        let blank_instruction = WritingAction::custom("Name", "   ", ActionKind::Inline);
        settings.custom_commands = vec![
            spoofed,
            good,
            duplicate,
            reserved,
            reserved_translate,
            blank_instruction,
        ];
        sanitize(&mut settings, &old);

        let names: Vec<&str> = settings
            .custom_commands
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, vec!["Shorten", "Again", "Proof", "Say"]);
        assert!(settings.custom_commands.iter().all(|c| !c.is_built_in));
        assert!(
            settings
                .custom_commands
                .iter()
                .all(|c| c.id != "builtin.proofread")
        );
        assert!(
            settings
                .custom_commands
                .iter()
                .all(|c| c.id != TRANSLATE_ACTION_ID)
        );
        assert_eq!(settings.custom_commands[0].name, "Shorten");
        assert_eq!(settings.custom_commands[0].instruction, "Shorten it.");
        assert_eq!(settings.custom_commands[0].id, "custom-1");
        let mut ids: Vec<&str> = settings
            .custom_commands
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), settings.custom_commands.len());
        assert_eq!(settings.custom_commands.last().unwrap().name, "Say");
    }

    #[test]
    fn sanitize_hotkeys_keeps_main_prunes_deleted_actions_and_trusts_backend_fields() {
        let mut old = Settings {
            auto_model: "gemini-3.5-flash-lite".into(),
            last_update_check: Some(1234),
            notified_version: "1.9.0".into(),
            launch_at_login: true,
            welcome_dismissed: true,
            ..Settings::default()
        };
        old.hotkeys
            .insert("main".into(), "Control+Shift+Space".into());

        let custom = WritingAction::custom("Shorten", "Shorten it.", ActionKind::Inline);
        let custom_id = custom.id.clone();
        let mut settings = Settings::default();
        settings.custom_commands.push(custom);
        settings.hotkeys.clear();
        settings.hotkeys.insert("main".into(), "   ".into()); // dropped, falls back to old
        settings
            .hotkeys
            .insert("builtin.rewrite".into(), " Control+Shift+KeyR ".into());
        settings.hotkeys.insert("builtin.concise".into(), "".into()); // empty, dropped
        settings
            .hotkeys
            .insert("gone.action".into(), "Control+Shift+KeyG".into());
        settings
            .hotkeys
            .insert("  ".into(), "Control+Shift+KeyX".into());
        settings
            .hotkeys
            .insert(custom_id.clone(), "Control+Shift+KeyS".into());
        settings
            .hotkeys
            .insert("builtin.proofread".into(), "Control+Shift+KeyP".into());
        settings.auto_model = "stale".into();
        settings.last_update_check = None;
        settings.notified_version = "stale".into();
        settings.launch_at_login = false;
        settings.welcome_dismissed = false;

        sanitize(&mut settings, &old);

        assert_eq!(
            settings.hotkeys.get("main").map(String::as_str),
            Some("Control+Shift+Space")
        );
        assert_eq!(
            settings.hotkeys.get("builtin.rewrite").map(String::as_str),
            Some("Control+Shift+KeyR")
        );
        assert_eq!(
            settings
                .hotkeys
                .get("builtin.proofread")
                .map(String::as_str),
            Some("Control+Shift+KeyP")
        );
        assert_eq!(
            settings.hotkeys.get(&custom_id).map(String::as_str),
            Some("Control+Shift+KeyS")
        );
        assert!(!settings.hotkeys.contains_key("builtin.concise"));
        assert!(!settings.hotkeys.contains_key("gone.action"));
        assert_eq!(settings.hotkeys.len(), 4);

        assert_eq!(settings.auto_model, "gemini-3.5-flash-lite");
        assert_eq!(settings.last_update_check, Some(1234));
        assert_eq!(settings.notified_version, "1.9.0");
        assert!(settings.launch_at_login);
        assert!(settings.welcome_dismissed);
    }

    #[test]
    fn sanitize_keeps_default_main_shortcut_when_old_has_none() {
        let old = Settings::default();
        let mut settings = Settings::default();
        settings.hotkeys.clear();
        sanitize(&mut settings, &old);
        assert_eq!(
            settings.hotkeys.get("main").map(String::as_str),
            Some("Control+Alt+Space")
        );
    }

    #[test]
    fn hotkey_set_error_catches_invalid_weak_and_duplicate_shortcuts() {
        let mut hotkeys = BTreeMap::new();
        hotkeys.insert("main".into(), "Control+Alt+Space".into());
        assert_eq!(hotkey_set_error(&hotkeys), None);

        let mut weak = BTreeMap::new();
        weak.insert("main".into(), "Shift+KeyK".into());
        assert_eq!(hotkey_set_error(&weak), Some(shortcuts::unusable_message()));

        let mut invalid = BTreeMap::new();
        invalid.insert("main".into(), "NotAKey".into());
        assert_eq!(
            hotkey_set_error(&invalid),
            Some("That shortcut isn't valid. Try another.".to_string())
        );

        let mut duplicate = BTreeMap::new();
        duplicate.insert("main".into(), "Control+Alt+Space".into());
        duplicate.insert("builtin.rewrite".into(), "Alt+Control+Space".into());
        let error = hotkey_set_error(&duplicate).unwrap();
        assert!(error.ends_with("is already used in Inkwell."), "{error}");
        assert_eq!(
            hotkey_set_error(&BTreeMap::new()),
            None,
            "an empty set has no conflicts to report"
        );
    }
}
