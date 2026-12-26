use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use inkwell_core::actions::{ActionKind, OPTIONS_ACTION_ID, WritingAction};
use inkwell_core::prompts::{parse_options, snippet};
use inkwell_core::providers::ChatMessage;
use inkwell_core::settings::{HistoryStore, Settings};
use inkwell_platform::SelectionContext;
use serde::Serialize;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio_util::sync::CancellationToken;

pub const UPDATE_REPO: &str = "BalaXDA/inkwell";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const INDEX_HTML: &str = "index.html";

pub fn state<R: Runtime>(app: &AppHandle<R>) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

/// Runs a closure on the main thread and waits for its result. Native UI and
/// Accessibility calls are scheduled this way.
pub async fn on_main<R: Runtime, T: Send + 'static>(
    app: &AppHandle<R>,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .map_err(|error| format!("Main thread error: {error}"))?;
    rx.await
        .map_err(|error| format!("Main thread error: {error}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPhase {
    Idle,
    Choosing,
    Streaming,
    Done,
    Failed,
}

impl PanelPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            PanelPhase::Idle => "idle",
            PanelPhase::Choosing => "choosing",
            PanelPhase::Streaming => "streaming",
            PanelPhase::Done => "done",
            PanelPhase::Failed => "failed",
        }
    }
}

pub struct PanelSession {
    pub phase: PanelPhase,
    pub selection: String,
    pub actions: Vec<WritingAction>,
    pub active_action: Option<WritingAction>,
    pub result_text: String,
    pub selected_option: usize,
    pub error: String,
    pub needs_settings: bool,
    pub last_request: Option<(String, String)>,
    pub context: Option<SelectionContext>,
    /// Incremented whenever a new generation starts or the panel closes, so
    /// callbacks from an older task are ignored.
    pub generation: u64,
    pub cancel: Option<CancellationToken>,
}

impl Default for PanelSession {
    fn default() -> Self {
        Self {
            phase: PanelPhase::Idle,
            selection: String::new(),
            actions: Vec::new(),
            active_action: None,
            result_text: String::new(),
            selected_option: 0,
            error: String::new(),
            needs_settings: false,
            last_request: None,
            context: None,
            generation: 0,
            cancel: None,
        }
    }
}

impl PanelSession {
    /// Clears history for a fresh panel. Bumps the generation and cancels any
    /// in-flight request.
    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(token) = self.cancel.take() {
            token.cancel();
        }
        self.phase = PanelPhase::Idle;
        self.selection.clear();
        self.actions.clear();
        self.active_action = None;
        self.result_text.clear();
        self.selected_option = 0;
        self.error.clear();
        self.needs_settings = false;
        self.last_request = None;
        self.context = None;
    }

    pub fn options(&self) -> Vec<String> {
        if self
            .active_action
            .as_ref()
            .is_some_and(|action| action.id == OPTIONS_ACTION_ID)
        {
            parse_options(&self.result_text)
        } else {
            Vec::new()
        }
    }

    pub fn final_text(&self) -> String {
        let options = self.options();
        if let Some(option) = options.get(self.selected_option) {
            option.clone()
        } else {
            self.result_text.clone()
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelSnapshot {
    /// "idle" | "choosing" | "streaming" | "done" | "failed"
    pub phase: String,
    pub selection: String,
    pub snippet: String,
    pub actions: Vec<WritingAction>,
    pub active_action: Option<WritingAction>,
    pub result_text: String,
    pub final_text: String,
    pub options: Vec<String>,
    pub selected_option: usize,
    pub error: String,
    pub needs_settings: bool,
    pub provider_label: String,
    pub app_name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageView {
    pub id: String,
    pub role: String,
    pub text: String,
    pub is_streaming: bool,
    pub error: Option<String>,
}

pub struct ChatSession {
    pub id: String,
    pub title: String,
    /// "chat" | "summary" | "explain"
    pub kind: String,
    pub system_instruction: String,
    pub provider: crate::llm::Provider,
    pub provider_label: String,
    pub messages: Vec<ChatMessageView>,
    pub is_generating: bool,
    pub interaction_id: Option<String>,
    pub active_assistant_id: Option<String>,
    pub last_request_input: Option<String>,
    pub cancel: Option<CancellationToken>,
}

impl ChatSession {
    pub fn snapshot(&self) -> ChatSnapshot {
        ChatSnapshot {
            id: self.id.clone(),
            title: self.title.clone(),
            kind: self.kind.clone(),
            messages: self.messages.clone(),
            is_generating: self.is_generating,
            provider_label: self.provider_label.clone(),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSnapshot {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub messages: Vec<ChatMessageView>,
    pub is_generating: bool,
    pub provider_label: String,
}

/// State of the most recent update check.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// "" | "checking" | "available" | "up_to_date" | "error"
    pub status: String,
    pub version: String,
    pub page: String,
    pub message: String,
}

/// Everything the UI needs to render. Never includes the API key.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub version: String,
    pub platform: String,
    pub key_storage_name: String,
    pub settings: Settings,
    /// All actions in panel order, including the translate action for the
    /// current language and custom commands.
    pub actions: Vec<WritingAction>,
    pub has_key: bool,
    pub models: Vec<String>,
    pub model_status: String,
    pub ollama_models: Vec<String>,
    pub ollama_status: String,
    pub accessible: bool,
    pub accessibility_supported: bool,
    pub refused_shortcuts: Vec<String>,
    pub history: Vec<inkwell_core::settings::HistoryEntry>,
    pub can_undo: bool,
    pub update: UpdateInfo,
    pub translation_languages: Vec<String>,
    pub current_model: String,
    pub provider_label: String,
}

pub struct Inner {
    pub settings: Settings,
    pub history: HistoryStore,
    /// In-memory copy of the Gemini key. Never serialized to the UI.
    pub api_key: Option<String>,
    pub accessible: bool,
    pub refused_shortcuts: Vec<String>,
    pub models: Vec<String>,
    pub model_status: String,
    pub ollama_models: Vec<String>,
    pub ollama_status: String,
    pub update: UpdateInfo,
    pub panel: PanelSession,
    pub chats: HashMap<String, ChatSession>,
    pub last_replaced: Option<SelectionContext>,
    pub pending_route: Option<String>,
    pub quitting: bool,
    pub capturing: bool,
}

pub struct AppState {
    pub inner: Mutex<Inner>,
    pub settings_path: PathBuf,
    pub http: reqwest::Client,
    /// Conversation history for local Ollama chats, keyed by interaction id.
    pub ollama_conversations: Mutex<HashMap<String, Vec<ChatMessage>>>,
    /// Shortcuts currently registered with the OS, used to route key presses.
    pub registered: Mutex<Vec<crate::shortcuts::Registered>>,
    pub undo_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

impl AppState {
    pub fn new(
        settings_path: PathBuf,
        history_path: PathBuf,
        settings: Settings,
        api_key: Option<String>,
        accessible: bool,
    ) -> Self {
        let has_key = api_key.as_deref().is_some_and(|key| !key.trim().is_empty());
        Self {
            inner: Mutex::new(Inner {
                settings,
                history: HistoryStore::new(history_path),
                api_key: if has_key { api_key } else { None },
                accessible,
                refused_shortcuts: Vec::new(),
                models: Vec::new(),
                model_status: String::new(),
                ollama_models: Vec::new(),
                ollama_status: String::new(),
                update: UpdateInfo::default(),
                panel: PanelSession::default(),
                chats: HashMap::new(),
                last_replaced: None,
                pending_route: None,
                quitting: false,
                capturing: false,
            }),
            settings_path,
            http: inkwell_core::providers::http_client(),
            ollama_conversations: Mutex::new(HashMap::new()),
            registered: Mutex::new(Vec::new()),
            undo_item: Mutex::new(None),
        }
    }

    /// Writes the current settings to disk. Call without holding the lock.
    pub fn persist_settings(&self) -> Result<(), String> {
        let settings = self.inner.lock().unwrap().settings.clone();
        inkwell_core::settings::save_settings(&self.settings_path, &settings)
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let inner = self.inner.lock().unwrap();
        let settings = inner.settings.clone();
        let actions = settings.actions();
        AppSnapshot {
            version: APP_VERSION.to_string(),
            platform: inkwell_platform::platform_name().to_string(),
            key_storage_name: inkwell_platform::key_storage_name().to_string(),
            has_key: inner.api_key.is_some(),
            models: inner.models.clone(),
            model_status: inner.model_status.clone(),
            ollama_models: inner.ollama_models.clone(),
            ollama_status: inner.ollama_status.clone(),
            accessible: inner.accessible,
            accessibility_supported: inkwell_platform::accessibility_supported(),
            refused_shortcuts: inner.refused_shortcuts.clone(),
            history: inner.history.entries.clone(),
            can_undo: inner.last_replaced.is_some(),
            update: inner.update.clone(),
            translation_languages: inkwell_core::actions::translation_languages(),
            current_model: current_model(&settings),
            provider_label: provider_label(&settings),
            settings,
            actions,
        }
    }

    pub fn panel_snapshot(&self) -> PanelSnapshot {
        let inner = self.inner.lock().unwrap();
        panel_snapshot(&inner)
    }
}

/// The model name shown for the chosen provider.
pub fn current_model(settings: &Settings) -> String {
    if settings.use_ollama() {
        if settings.ollama_model.trim().is_empty() {
            "No model chosen".to_string()
        } else {
            settings.ollama_model.clone()
        }
    } else {
        settings.gemini_model()
    }
}

pub fn provider_label(settings: &Settings) -> String {
    if settings.use_ollama() {
        format!("Ollama · {}", current_model(settings))
    } else {
        format!("Gemini · {}", current_model(settings))
    }
}

pub fn panel_snapshot(inner: &Inner) -> PanelSnapshot {
    let panel = &inner.panel;
    let options = panel.options();
    let final_text = panel.final_text();
    PanelSnapshot {
        phase: panel.phase.as_str().to_string(),
        selection: panel.selection.clone(),
        snippet: snippet(&panel.selection, 160),
        actions: panel.actions.clone(),
        active_action: panel.active_action.clone(),
        result_text: panel.result_text.clone(),
        final_text,
        options,
        selected_option: panel.selected_option,
        error: panel.error.clone(),
        needs_settings: panel.needs_settings,
        provider_label: provider_label(&inner.settings),
        app_name: panel
            .context
            .as_ref()
            .map(|context| context.app_name.clone())
            .unwrap_or_default(),
    }
}

pub fn emit_state<R: Runtime>(app: &AppHandle<R>) {
    let snapshot = state(app).snapshot();
    let _ = app.emit("state:update", snapshot);
}

pub fn emit_panel<R: Runtime>(app: &AppHandle<R>) {
    let snapshot = state(app).panel_snapshot();
    let _ = app.emit_to("panel", "panel:state", snapshot);
}

pub fn emit_chat<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let snapshot = {
        let state = state(app);
        let inner = state.inner.lock().unwrap();
        inner.chats.get(id).map(ChatSession::snapshot)
    };
    if let Some(snapshot) = snapshot {
        let _ = app.emit_to(format!("chat-{id}"), "chat:update", snapshot);
    }
}

/// Action metadata used when a synthetic action (custom typed instruction or a
/// refinement) is shown in the result header.
pub fn synthetic_action(id: &str, name: &str, instruction: &str) -> WritingAction {
    WritingAction {
        id: id.to_string(),
        name: name.to_string(),
        instruction: instruction.to_string(),
        kind: ActionKind::Inline,
        is_built_in: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell_core::actions::TRANSLATE_ACTION_ID;

    fn state_in(dir: &std::path::Path, settings: Settings, key: Option<&str>) -> AppState {
        AppState::new(
            dir.join("settings.json"),
            dir.join("history.json"),
            settings,
            key.map(str::to_string),
            true,
        )
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("inkwell-state-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn snapshot_hides_the_api_key_and_lists_actions() {
        let dir = temp_dir();
        let settings = Settings {
            translation_language: "French".into(),
            ..Settings::default()
        };
        let state = state_in(&dir, settings, Some("  secret-key  "));
        assert!(state.inner.lock().unwrap().api_key.is_some());
        let snapshot = state.snapshot();
        assert!(snapshot.has_key);
        assert_eq!(snapshot.version, APP_VERSION);
        assert_eq!(snapshot.platform, inkwell_platform::platform_name());
        assert_eq!(
            snapshot.key_storage_name,
            inkwell_platform::key_storage_name()
        );
        assert_eq!(snapshot.actions.len(), 11);
        assert_eq!(
            snapshot
                .actions
                .iter()
                .find(|a| a.id == TRANSLATE_ACTION_ID)
                .unwrap()
                .name,
            "Translate to French"
        );
        assert_eq!(snapshot.translation_languages.len(), 16);
        assert_eq!(snapshot.current_model, "gemini-3.5-flash-lite");
        assert_eq!(snapshot.provider_label, "Gemini · gemini-3.5-flash-lite");
        assert!(!snapshot.can_undo);
        assert!(snapshot.history.is_empty());
        assert!(snapshot.refused_shortcuts.is_empty());
        assert_eq!(snapshot.update.status, "");
        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(
            !json.contains("secret-key"),
            "the API key must never reach the UI"
        );
        assert!(json.contains("\"hasKey\":true"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snapshot_treats_blank_keys_as_missing() {
        let dir = temp_dir();
        for key in [None, Some(""), Some("   ")] {
            let state = state_in(&dir, Settings::default(), key);
            assert!(!state.snapshot().has_key);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snapshot_reflects_ollama_provider_and_persists_settings() {
        let dir = temp_dir();
        let settings = Settings {
            provider: "ollama".into(),
            ollama_model: "llama3.2".into(),
            ..Settings::default()
        };
        assert_eq!(
            settings.ollama_url,
            inkwell_core::providers::OLLAMA_DEFAULT_URL
        );
        let state = state_in(&dir, settings, None);
        let snapshot = state.snapshot();
        assert_eq!(snapshot.current_model, "llama3.2");
        assert_eq!(snapshot.provider_label, "Ollama · llama3.2");
        // The UI snapshot carries an empty key flag even for Ollama.
        assert!(!snapshot.has_key);

        state.inner.lock().unwrap().settings.dictionary_text = "Inkwell".into();
        state.persist_settings().unwrap();
        let saved = inkwell_core::settings::load_settings(&dir.join("settings.json"));
        assert_eq!(saved.dictionary_text, "Inkwell");
        assert_eq!(saved.provider, "ollama");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snapshot_reports_undo_availability_and_history_entries() {
        let dir = temp_dir();
        let state = state_in(&dir, Settings::default(), None);
        {
            let mut inner = state.inner.lock().unwrap();
            inner.history.add(inkwell_core::settings::HistoryEntry::new(
                "Rewrite", "a", "b",
            ));
        }
        let snapshot = state.snapshot();
        assert_eq!(snapshot.history.len(), 1);
        assert_eq!(snapshot.history[0].action, "Rewrite");
        assert!(!snapshot.can_undo);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn synthetic_action_is_inline_and_custom() {
        let action = synthetic_action("refined", "Refined", "Make it shorter");
        assert_eq!(action.id, "refined");
        assert_eq!(action.name, "Refined");
        assert_eq!(action.instruction, "Make it shorter");
        assert_eq!(action.kind, ActionKind::Inline);
        assert!(!action.is_built_in);
    }

    #[test]
    fn chat_session_snapshot_copies_transcript_and_generation_flag() {
        let session = ChatSession {
            id: "c1".into(),
            title: "Inkwell Chat".into(),
            kind: "chat".into(),
            system_instruction: "system".into(),
            provider: crate::llm::Provider::Ollama {
                base_url: "http://localhost:11434".into(),
                model: "llama3.2".into(),
            },
            provider_label: "Ollama · llama3.2".into(),
            messages: vec![
                ChatMessageView {
                    id: "u1".into(),
                    role: "user".into(),
                    text: "Hi".into(),
                    is_streaming: false,
                    error: None,
                },
                ChatMessageView {
                    id: "a1".into(),
                    role: "assistant".into(),
                    text: "Hello".into(),
                    is_streaming: true,
                    error: None,
                },
            ],
            is_generating: true,
            interaction_id: None,
            active_assistant_id: Some("a1".into()),
            last_request_input: None,
            cancel: None,
        };
        let snapshot = session.snapshot();
        assert_eq!(snapshot.id, "c1");
        assert_eq!(snapshot.kind, "chat");
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(snapshot.messages[1].text, "Hello");
        assert!(snapshot.messages[1].is_streaming);
        assert!(snapshot.is_generating);
        assert_eq!(snapshot.provider_label, "Ollama · llama3.2");
        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["isGenerating"], true);
        assert_eq!(json["providerLabel"], "Ollama · llama3.2");
        assert_eq!(json["messages"][0]["text"], "Hi");
    }
}
