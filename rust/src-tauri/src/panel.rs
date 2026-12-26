//! The floating action panel: capture flow, streaming, refine, options,
//! replace/copy/explain and window placement.

use inkwell_core::actions::{
    ActionKind, TRANSLATE_ACTION_ID, WritingAction, translate_action, translation_languages,
};
use inkwell_core::prompts::{
    SUMMARY_SYSTEM_INSTRUCTION, dictionary_words, explain_input, inline_input, inline_system,
    prompt_for, summary_display_text,
};
use inkwell_core::providers::{LlmRequest, ProviderError};
use inkwell_core::settings::HistoryEntry;
use inkwell_platform as platform;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tokio_util::sync::CancellationToken;

use crate::llm;
use crate::state::{
    PanelPhase, PanelSnapshot, emit_panel, emit_state, on_main, state, synthetic_action,
};

pub const PANEL_LABEL: &str = "panel";
pub const PANEL_WIDTH: f64 = 500.0;
const PANEL_MIN_HEIGHT: f64 = 120.0;
const PANEL_MAX_HEIGHT: f64 = 900.0;
/// Room below the top edge so the result view fits when the shortcut is
/// pressed near the bottom of the screen.
const PANEL_RESERVED_HEIGHT: f64 = 488.0;

// MARK: - Shortcut capture

struct CaptureGuard(AppHandle);

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        let st = state(&self.0);
        st.inner.lock().unwrap().capturing = false;
    }
}

/// Called when the main shortcut or an action shortcut is pressed.
pub async fn handle_shortcut(app: &AppHandle, action_id: Option<String>) {
    let trusted = on_main(app, || platform::is_accessibility_trusted(false))
        .await
        .unwrap_or(false);
    if !trusted {
        crate::navigate_main(app, "settings");
        return;
    }
    {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        if inner.capturing {
            return;
        }
        inner.capturing = true;
    }
    let guard = CaptureGuard(app.clone());
    cancel_and_hide(app);
    let captured = on_main(app, platform::capture_selection).await;
    drop(guard);

    match captured {
        Ok(Some(context)) => {
            let actions = { state(app).inner.lock().unwrap().settings.actions() };
            let immediately = action_id
                .as_deref()
                .and_then(|id| actions.iter().find(|action| action.id == id).cloned());
            open_panel(app, actions, context, immediately).await;
        }
        _ => {
            // With nothing selected, the main shortcut opens a quick chat.
            if action_id.is_none() {
                crate::chat::open_quick_chat(app).await;
            }
        }
    }
}

/// Hides the panel and cancels any in-flight generation.
pub fn cancel_and_hide(app: &AppHandle) {
    {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        inner.panel.reset();
    }
    hide_panel_window(app);
    emit_panel(app);
}

fn hide_panel_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let _ = window.hide();
    }
}

/// Intercepts the panel's close button / Cmd+W.
pub fn handle_close_requested(app: &AppHandle) {
    cancel_and_hide(app);
}

async fn open_panel(
    app: &AppHandle,
    actions: Vec<WritingAction>,
    context: inkwell_platform::SelectionContext,
    immediately: Option<WritingAction>,
) {
    {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        inner.panel.reset();
        inner.panel.phase = PanelPhase::Choosing;
        inner.panel.selection = context.original_text.clone();
        inner.panel.actions = actions;
        inner.panel.context = Some(context);
    }
    show_panel_window(app, 430.0);
    emit_panel(app);
    if let Some(action) = immediately {
        run_action(app, action).await;
    }
}

fn show_panel_window(app: &AppHandle, height: f64) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };
    let _ = window.set_size(LogicalSize::new(PANEL_WIDTH, height));
    if let Ok(cursor) = app.cursor_position() {
        let monitor = app
            .monitor_from_point(cursor.x, cursor.y)
            .ok()
            .flatten()
            .or_else(|| app.primary_monitor().ok().flatten());
        if let Some(monitor) = monitor {
            let scale = monitor.scale_factor();
            let work = monitor.work_area();
            let wx = work.position.x as f64 / scale;
            let wy = work.position.y as f64 / scale;
            let ww = work.size.width as f64 / scale;
            let wh = work.size.height as f64 / scale;
            let mx = cursor.x / scale;
            let my = cursor.y / scale;
            let x = (mx - PANEL_WIDTH / 2.0)
                .clamp(wx + 8.0, (wx + ww - PANEL_WIDTH - 8.0).max(wx + 8.0));
            let top = (my - 12.0).clamp(wy + 8.0, (wy + wh - PANEL_RESERVED_HEIGHT).max(wy + 8.0));
            let _ = window.set_position(LogicalPosition::new(x, top));
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

// MARK: - Running actions

async fn run_action(app: &AppHandle, action: WritingAction) {
    if action.kind == ActionKind::Summary {
        let selection = { state(app).inner.lock().unwrap().panel.selection.clone() };
        cancel_and_hide(app);
        let input = prompt_for(&action, &selection);
        let display = summary_display_text(&action, &selection);
        crate::chat::open_chat(
            app,
            &action.name,
            SUMMARY_SYSTEM_INSTRUCTION.to_string(),
            "summary",
            Some((input, display)),
        )
        .await;
        return;
    }

    let mut language_changed = false;
    let (system, input) = {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        let selection = inner.panel.selection.clone();
        let app_id = inner
            .panel
            .context
            .as_ref()
            .map(|context| context.app_id.clone())
            .unwrap_or_default();
        if action.id == TRANSLATE_ACTION_ID
            && let Some(language) = action.name.strip_prefix("Translate to ")
            && inner.settings.translation_language != language
        {
            inner.settings.translation_language = language.to_string();
            language_changed = true;
        }
        let tone = inner.settings.tone_for(&app_id).map(str::to_string);
        let dictionary = dictionary_words(&inner.settings.dictionary_text);
        let system = inline_system(&dictionary, tone.as_deref(), &action);
        let input = prompt_for(&action, &selection);
        (system, input)
    };
    if language_changed {
        let _ = state(app).persist_settings();
        emit_state(app);
    }
    // For the translate chip, keep the panel's own action (which carries the
    // current language) as the active action.
    let active = if action.id == TRANSLATE_ACTION_ID {
        state(app)
            .inner
            .lock()
            .unwrap()
            .panel
            .actions
            .iter()
            .find(|candidate| candidate.id == TRANSLATE_ACTION_ID)
            .cloned()
            .or(Some(action))
    } else {
        Some(action)
    };
    start_generation(app, active, system, input);
}

/// Starts a streaming generation. The caller passes the system instruction and
/// user input; `active_action` replaces the header action when set.
pub fn start_generation(
    app: &AppHandle,
    active_action: Option<WritingAction>,
    system: String,
    input: String,
) {
    let token;
    let generation;
    {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        inner.panel.generation = inner.panel.generation.wrapping_add(1);
        if let Some(previous) = inner.panel.cancel.take() {
            previous.cancel();
        }
        token = CancellationToken::new();
        inner.panel.cancel = Some(token.clone());
        generation = inner.panel.generation;
        inner.panel.phase = PanelPhase::Streaming;
        if active_action.is_some() {
            inner.panel.active_action = active_action;
        }
        inner.panel.result_text.clear();
        inner.panel.selected_option = 0;
        inner.panel.error.clear();
        inner.panel.needs_settings = false;
        inner.panel.last_request = Some((system.clone(), input.clone()));
    }
    emit_panel(app);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        run_generation(app, system, input, token, generation).await;
    });
}

async fn run_generation(
    app: AppHandle,
    system: String,
    input: String,
    token: CancellationToken,
    generation: u64,
) {
    let st = state(&app);
    let provider = match llm::make_provider(&st) {
        Ok(provider) => provider,
        Err(error) => {
            finish_failure(
                &app,
                generation,
                error.user_message(),
                error.needs_settings(),
            );
            return;
        }
    };
    let request = LlmRequest {
        system_instruction: Some(system),
        input,
        previous_interaction_id: None,
        store: false,
    };
    let result = llm::stream_request(&app, &st, &provider, request, &token, &|delta| {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        if inner.panel.generation == generation
            && matches!(inner.panel.phase, PanelPhase::Streaming)
        {
            inner.panel.result_text.push_str(delta);
            drop(inner);
            emit_panel(&app);
        }
    })
    .await;
    finish_generation(&app, generation, result);
}

fn finish_generation(
    app: &AppHandle,
    generation: u64,
    result: Result<Option<String>, ProviderError>,
) {
    let st = state(app);
    let mut inner = st.inner.lock().unwrap();
    if inner.panel.generation != generation || !matches!(inner.panel.phase, PanelPhase::Streaming) {
        return;
    }
    match result {
        Ok(_) => {
            inner.panel.phase = PanelPhase::Done;
            inner.panel.error.clear();
            inner.panel.cancel = None;
            let mut history_added = false;
            if inner.settings.history_enabled {
                let action = inner
                    .panel
                    .active_action
                    .as_ref()
                    .map(|action| action.name.clone())
                    .unwrap_or_else(|| "Custom".to_string());
                let selection = inner.panel.selection.clone();
                let result_text = inner.panel.result_text.clone();
                inner
                    .history
                    .add(HistoryEntry::new(&action, &selection, &result_text));
                history_added = true;
            }
            drop(inner);
            emit_panel(app);
            if history_added {
                emit_state(app);
            }
        }
        Err(error) => {
            let (message, needs_settings) = match error {
                ProviderError::Cancelled => ("Stopped.".to_string(), false),
                other => (other.user_message(), other.needs_settings()),
            };
            inner.panel.phase = PanelPhase::Failed;
            inner.panel.error = message;
            inner.panel.needs_settings = needs_settings;
            inner.panel.cancel = None;
            drop(inner);
            emit_panel(app);
        }
    }
}

fn finish_failure(app: &AppHandle, generation: u64, message: String, needs_settings: bool) {
    let st = state(app);
    let mut inner = st.inner.lock().unwrap();
    if inner.panel.generation != generation || !matches!(inner.panel.phase, PanelPhase::Streaming) {
        return;
    }
    inner.panel.phase = PanelPhase::Failed;
    inner.panel.error = message;
    inner.panel.needs_settings = needs_settings;
    inner.panel.cancel = None;
    drop(inner);
    emit_panel(app);
}

// MARK: - Commands

#[tauri::command]
pub fn panel_get_state(app: AppHandle) -> PanelSnapshot {
    state(&app).panel_snapshot()
}

#[tauri::command]
pub async fn panel_action(app: AppHandle, action_id: String) -> Result<PanelSnapshot, String> {
    let action = {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        inner
            .panel
            .actions
            .iter()
            .find(|action| action.id == action_id)
            .cloned()
            .ok_or_else(|| "That action isn't available.".to_string())?
    };
    run_action(&app, action).await;
    Ok(state(&app).panel_snapshot())
}

#[tauri::command]
pub async fn panel_translate(app: AppHandle, language: String) -> Result<PanelSnapshot, String> {
    let languages = translation_languages();
    let Some(language) = languages.into_iter().find(|item| *item == language) else {
        return Err("Unknown language.".to_string());
    };
    run_action(&app, translate_action(&language)).await;
    Ok(state(&app).panel_snapshot())
}

#[tauri::command]
pub async fn panel_custom(app: AppHandle, instruction: String) -> Result<PanelSnapshot, String> {
    let trimmed = instruction.trim().to_string();
    if trimmed.is_empty() {
        return Ok(state(&app).panel_snapshot());
    }
    let action = synthetic_action("custom", "Custom", &trimmed);
    run_action(&app, action).await;
    Ok(state(&app).panel_snapshot())
}

#[tauri::command]
pub fn panel_refine(app: AppHandle, change: String) -> PanelSnapshot {
    let change = change.trim().to_string();
    if change.is_empty() {
        return state(&app).panel_snapshot();
    }
    let prepared = {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        if !matches!(inner.panel.phase, PanelPhase::Done) {
            None
        } else {
            inner.panel.last_request.clone().map(|(system, _)| {
                let current = inner.panel.final_text();
                let input = inline_input(&change, &current);
                let action = synthetic_action("refined", "Refined", &change);
                (system, input, action)
            })
        }
    };
    if let Some((system, input, action)) = prepared {
        start_generation(&app, Some(action), system, input);
    }
    state(&app).panel_snapshot()
}

#[tauri::command]
pub fn panel_stop(app: AppHandle) -> PanelSnapshot {
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        if matches!(inner.panel.phase, PanelPhase::Streaming) {
            inner.panel.generation = inner.panel.generation.wrapping_add(1);
            if let Some(token) = inner.panel.cancel.take() {
                token.cancel();
            }
            inner.panel.phase = PanelPhase::Choosing;
            inner.panel.result_text.clear();
            inner.panel.error.clear();
            inner.panel.selected_option = 0;
        }
    }
    emit_panel(&app);
    state(&app).panel_snapshot()
}

#[tauri::command]
pub fn panel_retry(app: AppHandle) -> PanelSnapshot {
    let prepared = {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        if matches!(inner.panel.phase, PanelPhase::Streaming) {
            None
        } else {
            inner.panel.last_request.clone()
        }
    };
    if let Some((system, input)) = prepared {
        start_generation(&app, None, system, input);
    }
    state(&app).panel_snapshot()
}

#[tauri::command]
pub fn panel_option(app: AppHandle, index: usize) -> PanelSnapshot {
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        let count = inner.panel.options().len();
        if index < count {
            inner.panel.selected_option = index;
        }
    }
    emit_panel(&app);
    state(&app).panel_snapshot()
}

#[tauri::command]
pub async fn panel_copy(app: AppHandle) -> Result<(), String> {
    let text = {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        if matches!(inner.panel.phase, PanelPhase::Done) {
            inner.panel.final_text()
        } else {
            String::new()
        }
    };
    if text.is_empty() {
        return Ok(());
    }
    on_main(&app, move || platform::copy_to_clipboard(&text)).await
}

#[tauri::command]
pub async fn panel_replace(app: AppHandle) -> Result<(), String> {
    let (context, text, keep_formatting) = {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        let text = inner.panel.final_text();
        if !matches!(inner.panel.phase, PanelPhase::Done)
            || text.is_empty()
            || inner.panel.context.is_none()
        {
            return Ok(());
        }
        let context = inner.panel.context.clone().unwrap();
        let keep = inner.settings.keep_formatting;
        inner.panel.reset();
        (context, text, keep)
    };
    hide_panel_window(&app);
    emit_panel(&app);

    let target = context.clone();
    let replacement = text.clone();
    let outcome = on_main(&app, move || {
        platform::replace_selection(&target, &replacement, keep_formatting)
    })
    .await
    .unwrap_or_else(Err);

    match outcome {
        Ok(()) => {
            state(&app).inner.lock().unwrap().last_replaced = Some(context);
            crate::set_undo_enabled(&app, true);
            emit_state(&app);
            Ok(())
        }
        Err(message) => {
            app.dialog()
                .message(message)
                .title("Couldn't replace the text")
                .kind(MessageDialogKind::Error)
                .buttons(MessageDialogButtons::Ok)
                .show(|_| {});
            Ok(())
        }
    }
}

#[tauri::command]
pub async fn panel_explain(app: AppHandle) -> Result<(), String> {
    let prepared = {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        if !matches!(inner.panel.phase, PanelPhase::Done) {
            None
        } else {
            let original = inner.panel.selection.clone();
            let result = inner.panel.final_text();
            if result.is_empty() {
                None
            } else {
                Some((explain_input(&original, &result),))
            }
        }
    };
    if let Some((input,)) = prepared {
        cancel_and_hide(&app);
        crate::chat::open_chat(
            &app,
            "Explain Changes",
            SUMMARY_SYSTEM_INSTRUCTION.to_string(),
            "explain",
            Some((input, "Explain the changes".to_string())),
        )
        .await;
    }
    Ok(())
}

#[tauri::command]
pub fn panel_close(app: AppHandle) {
    cancel_and_hide(&app);
}

#[tauri::command]
pub fn panel_open_settings(app: AppHandle) {
    cancel_and_hide(&app);
    crate::navigate_main(&app, "settings");
}

fn clamp_height(height: f64) -> f64 {
    height.clamp(PANEL_MIN_HEIGHT, PANEL_MAX_HEIGHT)
}

#[tauri::command]
pub fn panel_resize(app: AppHandle, height: f64) {
    let height = clamp_height(height);
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let _ = window.set_size(LogicalSize::new(PANEL_WIDTH, height));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ChatMessageView, Inner, PanelSession, panel_snapshot, provider_label};
    use inkwell_core::actions::{OPTIONS_ACTION_ID, built_in_inline};
    use inkwell_core::settings::{HistoryStore, Settings};
    use std::collections::HashMap;

    fn empty_inner(settings: Settings) -> Inner {
        Inner {
            settings,
            history: HistoryStore::new(
                std::env::temp_dir().join("inkwell-test-history-unused.json"),
            ),
            api_key: None,
            accessible: false,
            refused_shortcuts: Vec::new(),
            models: Vec::new(),
            model_status: String::new(),
            ollama_models: Vec::new(),
            ollama_status: String::new(),
            update: Default::default(),
            panel: PanelSession::default(),
            chats: HashMap::new(),
            last_replaced: None,
            pending_route: None,
            quitting: false,
            capturing: false,
        }
    }

    fn action(id: &str) -> WritingAction {
        built_in_inline()
            .into_iter()
            .chain([translate_action("English")])
            .find(|a| a.id == id)
            .unwrap()
    }

    #[test]
    fn panel_reset_clears_state_and_cancels_the_token() {
        let mut panel = PanelSession::default();
        let token = CancellationToken::new();
        panel.phase = PanelPhase::Streaming;
        panel.selection = "old text".into();
        panel.actions = vec![action("builtin.rewrite")];
        panel.active_action = Some(action("builtin.rewrite"));
        panel.result_text = "partial".into();
        panel.selected_option = 2;
        panel.error = "boom".into();
        panel.needs_settings = true;
        panel.last_request = Some(("s".into(), "u".into()));
        panel.cancel = Some(token.clone());
        let before = panel.generation;
        panel.reset();
        assert!(token.is_cancelled());
        assert_eq!(panel.generation, before.wrapping_add(1));
        assert_eq!(panel.phase, PanelPhase::Idle);
        assert!(panel.selection.is_empty());
        assert!(panel.actions.is_empty());
        assert!(panel.active_action.is_none());
        assert!(panel.result_text.is_empty());
        assert_eq!(panel.selected_option, 0);
        assert!(panel.error.is_empty());
        assert!(!panel.needs_settings);
        assert!(panel.last_request.is_none());
        assert!(panel.context.is_none());
        assert!(panel.cancel.is_none());
    }

    #[test]
    fn options_split_only_for_the_options_action() {
        let mut panel = PanelSession {
            active_action: Some(action("builtin.rewrite")),
            result_text: "One\n---\nTwo".into(),
            ..PanelSession::default()
        };
        assert!(panel.options().is_empty());
        assert_eq!(panel.final_text(), "One\n---\nTwo");

        panel.active_action = Some(action(OPTIONS_ACTION_ID));
        assert_eq!(panel.options(), vec!["One", "Two"]);
        assert_eq!(panel.final_text(), "One");
        panel.selected_option = 1;
        assert_eq!(panel.final_text(), "Two");
        // An out-of-range or stale selection falls back to the whole reply.
        panel.result_text = "Single".into();
        panel.selected_option = 3;
        assert_eq!(panel.final_text(), "Single");
        panel.selected_option = 0;
        assert_eq!(panel.final_text(), "Single");

        panel.result_text = "  ".into();
        assert!(panel.options().is_empty());
        assert_eq!(panel.final_text(), "  ");
    }

    #[test]
    fn phase_names_match_the_frontend_contract() {
        assert_eq!(PanelPhase::Idle.as_str(), "idle");
        assert_eq!(PanelPhase::Choosing.as_str(), "choosing");
        assert_eq!(PanelPhase::Streaming.as_str(), "streaming");
        assert_eq!(PanelPhase::Done.as_str(), "done");
        assert_eq!(PanelPhase::Failed.as_str(), "failed");
    }

    #[test]
    fn snapshot_shows_snippet_options_and_provider_label() {
        let settings = Settings {
            auto_model: "gemini-3.5-flash-lite".into(),
            ..Settings::default()
        };
        let mut inner = empty_inner(settings);
        inner.panel.phase = PanelPhase::Done;
        inner.panel.selection = "  lots   of\nwhitespace  ".into();
        inner.panel.active_action = Some(action(OPTIONS_ACTION_ID));
        inner.panel.result_text = "First\n---\nSecond".into();
        inner.panel.selected_option = 1;
        inner.panel.error = "hidden".into();
        inner.panel.needs_settings = true;
        inner.panel.actions = vec![action("builtin.rewrite")];
        let snapshot = panel_snapshot(&inner);
        assert_eq!(snapshot.phase, "done");
        assert_eq!(snapshot.selection, "  lots   of\nwhitespace  ");
        assert_eq!(snapshot.snippet, "lots of whitespace");
        assert_eq!(snapshot.options, vec!["First", "Second"]);
        assert_eq!(snapshot.selected_option, 1);
        assert_eq!(snapshot.final_text, "Second");
        assert_eq!(snapshot.result_text, "First\n---\nSecond");
        assert_eq!(snapshot.provider_label, "Gemini · gemini-3.5-flash-lite");
        assert_eq!(snapshot.app_name, "");
        assert_eq!(snapshot.actions.len(), 1);
        assert!(snapshot.active_action.is_some());
        assert_eq!(snapshot.error, "hidden");
        assert!(snapshot.needs_settings);
    }

    #[test]
    fn provider_labels_cover_gemini_auto_ollama_and_missing_model() {
        let mut settings = Settings::default();
        assert_eq!(provider_label(&settings), "Gemini · gemini-3.5-flash-lite");
        settings.model_choice = "gemini-4.0-pro".into();
        assert_eq!(provider_label(&settings), "Gemini · gemini-4.0-pro");
        settings.provider = "ollama".into();
        assert_eq!(provider_label(&settings), "Ollama · No model chosen");
        settings.ollama_model = "qwen2.5:7b".into();
        assert_eq!(provider_label(&settings), "Ollama · qwen2.5:7b");
        assert_eq!(
            crate::state::current_model(&settings),
            "qwen2.5:7b",
            "current_model mirrors the selected provider"
        );
    }

    #[test]
    fn panel_shape_constants_are_sane() {
        assert_eq!(PANEL_WIDTH, 500.0);
        assert_eq!(PANEL_LABEL, "panel");
        assert_eq!(clamp_height(12.0), PANEL_MIN_HEIGHT);
        assert_eq!(clamp_height(430.0), 430.0);
        assert_eq!(clamp_height(5000.0), PANEL_MAX_HEIGHT);
        const { assert!(PANEL_MIN_HEIGHT < 430.0) };
        const { assert!(430.0 < PANEL_RESERVED_HEIGHT) };
        const { assert!(PANEL_RESERVED_HEIGHT <= PANEL_MAX_HEIGHT) };
    }

    #[test]
    fn panel_snapshot_is_camel_case_for_the_ui() {
        let inner = empty_inner(Settings::default());
        let json = serde_json::to_value(panel_snapshot(&inner)).unwrap();
        for key in [
            "phase",
            "selection",
            "snippet",
            "actions",
            "activeAction",
            "resultText",
            "finalText",
            "options",
            "selectedOption",
            "needsSettings",
            "providerLabel",
            "appName",
        ] {
            assert!(json.get(key).is_some(), "missing {key} in {json}");
        }
        assert!(json.get("result_text").is_none());
        assert_eq!(json["phase"], "idle");
        assert_eq!(json["needsSettings"], false);
        assert_eq!(json["appName"], "");

        let view = ChatMessageView {
            id: "m1".into(),
            role: "assistant".into(),
            text: "hello".into(),
            is_streaming: true,
            error: None,
        };
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["isStreaming"], true);
        assert!(json.get("is_streaming").is_none());
        let settings_json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(settings_json["keepFormatting"], true);
        assert!(settings_json.get("apiKey").is_none());
    }
}
