//! Chat windows: quick chat, summaries, explain, and their streaming sessions.
//!
//! A chat session mirrors `ChatSession.swift`: the transcript lives in Rust,
//! the window renders snapshots pushed on `chat:update`, and a follow-up uses
//! the stored interaction id (Gemini) or in-memory conversation (Ollama).

use inkwell_core::prompts::CHAT_SYSTEM_INSTRUCTION;
use inkwell_core::providers::{LlmRequest, ProviderError};
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tokio_util::sync::CancellationToken;

use crate::llm::{self, Provider};
use crate::state::{
    ChatMessageView, ChatSession, ChatSnapshot, INDEX_HTML, emit_chat, on_main, provider_label,
    state,
};

const CHAT_WIDTH: f64 = 560.0;
const CHAT_HEIGHT: f64 = 660.0;
const CHAT_MIN_WIDTH: f64 = 420.0;
const CHAT_MIN_HEIGHT: f64 = 420.0;

/// Opens the quick chat used when the main shortcut is pressed with nothing
/// selected.
pub async fn open_quick_chat<R: Runtime>(app: &AppHandle<R>) {
    open_chat(
        app,
        "Inkwell Chat",
        CHAT_SYSTEM_INSTRUCTION.to_string(),
        "chat",
        None,
    )
    .await;
}

/// Creates a chat window and its session. When `initial` is given (a summary
/// or an explanation), the first prompt is sent immediately; `display` is the
/// bubble text shown instead of the raw prompt.
///
/// Returns `None` when no provider can be built; like 1.6 the user is sent to
/// Settings in that case.
pub async fn open_chat<R: Runtime>(
    app: &AppHandle<R>,
    title: &str,
    system_instruction: String,
    kind: &str,
    initial: Option<(String, String)>,
) -> Option<String> {
    let st = state(app);
    let provider = match llm::make_provider(&st) {
        Ok(provider) => provider,
        Err(_) => {
            crate::navigate_main(app, "settings");
            return None;
        }
    };
    let id = uuid::Uuid::new_v4().to_string();
    let label = format!("chat-{id}");
    let label_text = provider_label(&st.inner.lock().unwrap().settings);
    {
        let mut inner = st.inner.lock().unwrap();
        inner.chats.insert(
            id.clone(),
            ChatSession {
                id: id.clone(),
                title: title.to_string(),
                kind: kind.to_string(),
                system_instruction,
                provider,
                provider_label: label_text,
                messages: Vec::new(),
                is_generating: false,
                interaction_id: None,
                active_assistant_id: None,
                last_request_input: None,
                cancel: None,
            },
        );
    }

    let window_label = label.clone();
    let window_title = title.to_string();
    let appearance = st.inner.lock().unwrap().settings.appearance.clone();
    let background = if appearance == "light" {
        tauri::window::Color(0xF5, 0xF6, 0xFA, 0xFF)
    } else {
        tauri::window::Color(0x11, 0x13, 0x18, 0xFF)
    };
    let handle = app.clone();
    let created = on_main(app, move || {
        let window =
            WebviewWindowBuilder::new(&handle, &window_label, WebviewUrl::App(INDEX_HTML.into()))
                .title(&window_title)
                .inner_size(CHAT_WIDTH, CHAT_HEIGHT)
                .min_inner_size(CHAT_MIN_WIDTH, CHAT_MIN_HEIGHT)
                .resizable(true)
                .center()
                .background_color(background)
                .build()
                .map_err(|error| error.to_string())?;
        let _ = window.show();
        let _ = window.set_focus();
        Ok::<(), String>(())
    })
    .await;
    if let Err(error) = created {
        eprintln!("Inkwell: couldn't open chat window: {error}");
        st.inner.lock().unwrap().chats.remove(&id);
        return None;
    }

    emit_chat(app, &id);
    if let Some((input, display)) = initial {
        start_generation(app, &id, input, Some(display), true);
    }
    Some(id)
}

/// Starts a streaming reply. Returns `false` when the chat no longer exists,
/// is already generating, or the input is empty.
pub fn start_generation<R: Runtime>(
    app: &AppHandle<R>,
    chat_id: &str,
    input: String,
    display: Option<String>,
    allow_new_turn: bool,
) -> bool {
    let trimmed = input.trim().to_string();
    if trimmed.is_empty() {
        return false;
    }
    let shown = match display {
        Some(text) if !text.trim().is_empty() => text.trim().to_string(),
        _ => trimmed.clone(),
    };

    let prepared = {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        let label_text = provider_label(&inner.settings);
        let Some(session) = inner.chats.get_mut(chat_id) else {
            return false;
        };
        if session.is_generating || !allow_new_turn {
            return false;
        }
        let assistant_id = uuid::Uuid::new_v4().to_string();
        session.provider_label = label_text;
        session.last_request_input = Some(trimmed.clone());
        session.messages.push(ChatMessageView {
            id: uuid::Uuid::new_v4().to_string(),
            role: "user".to_string(),
            text: shown,
            is_streaming: false,
            error: None,
        });
        session.messages.push(ChatMessageView {
            id: assistant_id.clone(),
            role: "assistant".to_string(),
            text: String::new(),
            is_streaming: true,
            error: None,
        });
        session.is_generating = true;
        session.active_assistant_id = Some(assistant_id.clone());
        if let Some(previous) = session.cancel.take() {
            previous.cancel();
        }
        let token = CancellationToken::new();
        session.cancel = Some(token.clone());
        (
            token,
            session.provider.clone(),
            session.system_instruction.clone(),
            session.interaction_id.clone(),
            assistant_id,
        )
    };
    let (token, provider, system, previous, assistant_id) = prepared;
    emit_chat(app, chat_id);

    let app = app.clone();
    let chat_id = chat_id.to_string();
    tauri::async_runtime::spawn(async move {
        let st = state(&app);
        let request = LlmRequest {
            system_instruction: Some(system),
            input: trimmed,
            previous_interaction_id: previous,
            store: true,
        };
        let result = llm::stream_request(&app, &st, &provider, request, &token, &|delta| {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            let Some(session) = inner.chats.get_mut(&chat_id) else {
                return;
            };
            if session.active_assistant_id.as_deref() != Some(assistant_id.as_str()) {
                return;
            }
            if let Some(message) = session
                .messages
                .iter_mut()
                .find(|message| message.id == assistant_id)
            {
                message.text.push_str(delta);
            }
            drop(inner);
            emit_chat(&app, &chat_id);
        })
        .await;
        finish_generation(&app, &chat_id, &assistant_id, result);
    });
    true
}

fn finish_generation<R: Runtime>(
    app: &AppHandle<R>,
    chat_id: &str,
    assistant_id: &str,
    result: Result<Option<String>, ProviderError>,
) {
    let st = state(app);
    let mut inner = st.inner.lock().unwrap();
    let Some(session) = inner.chats.get_mut(chat_id) else {
        return;
    };
    // A cancelled turn has already cleared the active id; late events from it
    // are ignored.
    if session.active_assistant_id.as_deref() != Some(assistant_id) {
        return;
    }
    session.active_assistant_id = None;
    session.cancel = None;
    session.is_generating = false;
    match result {
        Ok(interaction_id) => {
            if interaction_id.is_some() {
                session.interaction_id = interaction_id;
            }
            if let Some(message) = session
                .messages
                .iter_mut()
                .find(|message| message.id == assistant_id)
            {
                message.is_streaming = false;
            }
        }
        Err(error) => {
            if let Some(message) = session
                .messages
                .iter_mut()
                .find(|message| message.id == assistant_id)
            {
                message.is_streaming = false;
                message.error = Some(error.user_message());
            }
        }
    }
    drop(inner);
    emit_chat(app, chat_id);
}

/// Stops the current generation, keeping any text received so far.
pub fn cancel_chat<R: Runtime>(app: &AppHandle<R>, chat_id: &str) {
    let changed = {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        let Some(session) = inner.chats.get_mut(chat_id) else {
            return;
        };
        if !session.is_generating {
            return;
        }
        if let Some(token) = session.cancel.take() {
            token.cancel();
        }
        if let Some(active) = session.active_assistant_id.take()
            && let Some(message) = session.messages.iter_mut().find(|m| m.id == active)
        {
            message.is_streaming = false;
            if message.text.is_empty() {
                message.error = Some("Stopped.".to_string());
            }
        }
        session.is_generating = false;
        true
    };
    if changed {
        emit_chat(app, chat_id);
    }
}

/// Removes the last failed exchange and sends it again.
pub fn retry_chat<R: Runtime>(app: &AppHandle<R>, chat_id: &str) {
    let prepared = {
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        let Some(session) = inner.chats.get_mut(chat_id) else {
            return;
        };
        if session.is_generating {
            return;
        }
        let Some(input) = session.last_request_input.clone() else {
            return;
        };
        if session
            .messages
            .last()
            .is_some_and(|message| message.role == "assistant")
        {
            session.messages.pop();
        }
        let mut display = None;
        if session
            .messages
            .last()
            .is_some_and(|message| message.role == "user")
        {
            display = session.messages.pop().map(|message| message.text);
        }
        (input, display)
    };
    start_generation(app, chat_id, prepared.0, prepared.1, true);
}

/// Drops a session and any Ollama conversation kept for it.
fn remove_session<R: Runtime>(app: &AppHandle<R>, chat_id: &str) {
    let st = state(app);
    let removed = {
        let mut inner = st.inner.lock().unwrap();
        inner.chats.remove(chat_id)
    };
    if let Some(session) = removed {
        if let Some(token) = session.cancel {
            token.cancel();
        }
        if matches!(session.provider, Provider::Ollama { .. })
            && let Some(interaction) = session.interaction_id
        {
            st.ollama_conversations.lock().unwrap().remove(&interaction);
        }
    }
}

/// Window is closing: stop generation right away so no request keeps running.
pub fn handle_close_requested<R: Runtime>(app: &AppHandle<R>, label: &str) {
    if let Some(id) = label.strip_prefix("chat-") {
        cancel_chat(app, id);
    }
}

/// Window is gone: forget the transcript.
pub fn handle_window_destroyed<R: Runtime>(app: &AppHandle<R>, label: &str) {
    if let Some(id) = label.strip_prefix("chat-") {
        remove_session(app, id);
    }
}

// MARK: - Commands

#[tauri::command]
pub fn chat_get<R: Runtime>(app: AppHandle<R>, chat_id: String) -> Result<ChatSnapshot, String> {
    let st = state(&app);
    let inner = st.inner.lock().unwrap();
    inner
        .chats
        .get(&chat_id)
        .map(ChatSession::snapshot)
        .ok_or_else(|| "This chat has closed.".to_string())
}

#[tauri::command]
pub fn chat_send<R: Runtime>(
    app: AppHandle<R>,
    chat_id: String,
    input: String,
    display_text: Option<String>,
) -> Result<(), String> {
    {
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        if !inner.chats.contains_key(&chat_id) {
            return Err("This chat has closed.".to_string());
        }
    }
    start_generation(&app, &chat_id, input, display_text, true);
    Ok(())
}

#[tauri::command]
pub fn chat_stop<R: Runtime>(app: AppHandle<R>, chat_id: String) {
    cancel_chat(&app, &chat_id);
}

#[tauri::command]
pub fn chat_retry<R: Runtime>(app: AppHandle<R>, chat_id: String) {
    retry_chat(&app, &chat_id);
}

#[tauri::command]
pub fn chat_close<R: Runtime>(app: AppHandle<R>, chat_id: String) {
    let label = format!("chat-{chat_id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    } else {
        remove_session(&app, &chat_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ChatMessageView, ChatSession, PanelPhase, state};
    use inkwell_core::providers::ChatMessage;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

    /// A headless Tauri app with the real state and the chat commands, so the
    /// generation pipeline (commands, state, provider, local Ollama server)
    /// can be exercised without a webview or a window.
    fn test_app() -> (tauri::AppHandle<MockRuntime>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("inkwell-chat-test-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        let state = crate::state::AppState::new(
            dir.join("settings.json"),
            dir.join("history.json"),
            inkwell_core::settings::Settings::default(),
            None,
            true,
        );
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![
                chat_get, chat_send, chat_stop, chat_retry, chat_close,
            ])
            .manage(state)
            .build(mock_context(noop_assets()))
            .expect("mock app");
        (app.handle().clone(), dir)
    }

    fn chat_session(label: &str, provider: Provider) -> ChatSession {
        ChatSession {
            id: "c1".into(),
            title: "Inkwell Chat".into(),
            kind: "chat".into(),
            system_instruction: "Be brief.".into(),
            provider,
            provider_label: label.into(),
            messages: Vec::new(),
            is_generating: false,
            interaction_id: None,
            active_assistant_id: None,
            last_request_input: None,
            cancel: None,
        }
    }

    /// Starts a chat against a scripted local Ollama server, waits for the
    /// generation to finish and returns the final snapshot.
    async fn run_ollama_turn(app: &tauri::AppHandle<MockRuntime>, body: &str) -> ChatSnapshot {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let body = body.to_string();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 4096];
            let _ = socket.read(&mut buffer).await.unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.flush().await;
        });
        {
            let st = state(app);
            let mut inner = st.inner.lock().unwrap();
            inner.settings.provider = "ollama".into();
            inner.settings.ollama_url = format!("http://{address}");
            inner.settings.ollama_model = "llama3.2".into();
            inner.chats.insert(
                "c1".into(),
                chat_session(
                    "Ollama · llama3.2",
                    Provider::Ollama {
                        base_url: format!("http://{address}"),
                        model: "llama3.2".into(),
                    },
                ),
            );
        }
        let id = "c1".to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let started = start_generation(&handle, &id, "  Hello  ".into(), None, true);
            let _ = tx.send(started);
        })
        .unwrap();
        assert!(rx.await.unwrap());
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let snapshot = {
                let st = state(app);
                let inner = st.inner.lock().unwrap();
                inner.chats.get("c1").map(ChatSession::snapshot)
            };
            match snapshot {
                Some(snapshot) if !snapshot.is_generating => {
                    server.abort();
                    return snapshot;
                }
                _ if tokio::time::Instant::now() >= deadline => panic!("generation did not finish"),
                _ => tokio::time::sleep(std::time::Duration::from_millis(20)).await,
            }
        }
    }

    #[tokio::test]
    async fn generation_streams_deltas_and_updates_history() {
        let (app, dir) = test_app();
        let body = [
            r#"{"message":{"content":"Hi "},"done":false}"#,
            r#"{"message":{"content":"there"},"done":false}"#,
            r#"{"message":{"content":""},"done":true,"done_reason":"stop"}"#,
        ]
        .join("\n");
        let snapshot = run_ollama_turn(&app, &body).await;
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(snapshot.messages[0].role, "user");
        assert_eq!(
            snapshot.messages[0].text, "Hello",
            "input is trimmed for display"
        );
        assert!(snapshot.messages[0].error.is_none());
        assert_eq!(snapshot.messages[1].role, "assistant");
        assert_eq!(snapshot.messages[1].text, "Hi there");
        assert!(!snapshot.messages[1].is_streaming);
        assert!(snapshot.messages[1].error.is_none());
        assert!(!snapshot.is_generating);

        let st = state(&app);
        let (session_interaction, last_input) = {
            let inner = st.inner.lock().unwrap();
            let session = inner.chats.get("c1").unwrap();
            (
                session.interaction_id.clone(),
                session.last_request_input.clone(),
            )
        };
        assert!(session_interaction.is_some());
        assert_eq!(last_input.as_deref(), Some("Hello"));
        {
            let conversations = st.ollama_conversations.lock().unwrap();
            let history = conversations.get(&session_interaction.unwrap()).unwrap();
            assert_eq!(
                history.len(),
                3,
                "system, user and assistant messages are kept"
            );
            assert_eq!(history[0].role, "system");
            assert_eq!(history[0].content, "Be brief.");
            assert_eq!(history[1].content, "Hello");
            assert_eq!(history[2].content, "Hi there");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_generation_keeps_the_error_and_retry_starts_over() {
        let (app, dir) = test_app();
        let body = r#"{"error":"model 'llama3.2' not found"}"#;
        let snapshot = run_ollama_turn(&app, body).await;
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(
            snapshot.messages[1].error.as_deref(),
            Some("Ollama reported an error: model 'llama3.2' not found")
        );
        assert_eq!(snapshot.messages[1].text, "");
        assert!(!snapshot.is_generating);

        // Retry removes the failed pair and asks again; point the server at a
        // dead port so the second attempt fails differently but proves it ran.
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            inner.settings.ollama_url = "http://127.0.0.1:9".into();
            let session = inner.chats.get_mut("c1").unwrap();
            session.provider = Provider::Ollama {
                base_url: "http://127.0.0.1:9".into(),
                model: "llama3.2".into(),
            };
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            retry_chat(&handle, "c1");
            let _ = tx.send(());
        })
        .unwrap();
        rx.await.unwrap();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let (messages, generating) = {
                let st = state(&app);
                let inner = st.inner.lock().unwrap();
                let session = inner.chats.get("c1").unwrap();
                (session.messages.clone(), session.is_generating)
            };
            if !generating {
                assert_eq!(messages.len(), 2, "retry does not stack a second user turn");
                assert_eq!(messages[0].role, "user");
                assert_eq!(messages[0].text, "Hello");
                assert_eq!(messages[1].role, "assistant");
                let error = messages[1].error.clone().unwrap_or_default();
                assert!(error.contains("Ollama isn't running"), "{error}");
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                panic!("retry did not finish");
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn display_text_replaces_the_user_bubble_but_not_the_request() {
        let (app, dir) = test_app();
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            let mut buffer = [0u8; 4096];
            // Read headers and the whole body.
            loop {
                let count = socket.read(&mut buffer).await.unwrap();
                if count == 0 {
                    break;
                }
                data.extend_from_slice(&buffer[..count]);
                if let Some(position) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..position]).to_ascii_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.trim()
                                .eq("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if data.len() >= position + 4 + length {
                        break;
                    }
                }
            }
            let body = r#"{"message":{"content":"Done"},"done":true,"done_reason":"stop"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.flush().await;
            let text = String::from_utf8_lossy(&data).into_owned();
            let (_, request_body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            serde_json::from_str::<serde_json::Value>(request_body).ok()
        });
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            inner.settings.provider = "ollama".into();
            inner.settings.ollama_url = format!("http://{address}");
            inner.settings.ollama_model = "llama3.2".into();
            inner.chats.insert(
                "c1".into(),
                chat_session(
                    "Ollama · llama3.2",
                    Provider::Ollama {
                        base_url: format!("http://{address}"),
                        model: "llama3.2".into(),
                    },
                ),
            );
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let started = start_generation(
                &handle,
                "c1",
                "Prompt: summarize this".into(),
                Some("Summarize the selected text".into()),
                true,
            );
            let _ = tx.send(started);
        })
        .unwrap();
        assert!(rx.await.unwrap());
        let request = server.await.unwrap().expect("a JSON request body");
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let (messages, generating) = {
                let st = state(&app);
                let inner = st.inner.lock().unwrap();
                let session = inner.chats.get("c1").unwrap();
                (session.messages.clone(), session.is_generating)
            };
            if !generating {
                assert_eq!(messages[0].text, "Summarize the selected text");
                assert_eq!(messages[1].text, "Done");
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                panic!("generation did not finish");
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(request["messages"][1]["role"], "user");
        assert_eq!(request["messages"][1]["content"], "Prompt: summarize this");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn chat_commands_and_cancel_reject_unknown_or_stopped_sessions() {
        let (app, dir) = test_app();
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            inner.chats.insert(
                "c1".into(),
                chat_session(
                    "Ollama · llama3.2",
                    Provider::Ollama {
                        base_url: "http://127.0.0.1:9".into(),
                        model: "llama3.2".into(),
                    },
                ),
            );
        }
        assert!(chat_get(app.clone(), "missing".into()).is_err());
        assert!(chat_send(app.clone(), "missing".into(), "hi".into(), None).is_err());
        // An empty prompt is refused even for a live session.
        assert_eq!(
            chat_send(app.clone(), "c1".into(), "   ".into(), None),
            Ok(())
        );
        let snapshot = chat_get(app.clone(), "c1".into()).unwrap();
        assert!(snapshot.messages.is_empty());
        assert!(!snapshot.is_generating);
        // Stop and retry on an idle chat are no-ops.
        chat_stop(app.clone(), "c1".into());
        chat_retry(app.clone(), "c1".into());
        let snapshot = chat_get(app.clone(), "c1".into()).unwrap();
        assert!(snapshot.messages.is_empty());

        // Cancelling a streaming session marks it stopped and late results are ignored.
        let token = CancellationToken::new();
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            let session = inner.chats.get_mut("c1").unwrap();
            session.is_generating = true;
            session.cancel = Some(token.clone());
            session.active_assistant_id = Some("a1".into());
            session.last_request_input = Some("Hello".into());
            session.messages = vec![
                ChatMessageView {
                    id: "u1".into(),
                    role: "user".into(),
                    text: "Hello".into(),
                    is_streaming: false,
                    error: None,
                },
                ChatMessageView {
                    id: "a1".into(),
                    role: "assistant".into(),
                    text: "".into(),
                    is_streaming: true,
                    error: None,
                },
            ];
        }
        cancel_chat(&app, "c1");
        assert!(token.is_cancelled());
        let snapshot = chat_get(app.clone(), "c1".into()).unwrap();
        assert!(!snapshot.is_generating);
        assert!(!snapshot.messages[1].is_streaming);
        assert_eq!(snapshot.messages[1].error.as_deref(), Some("Stopped."));
        // Late completion after a stop is ignored.
        finish_generation(&app, "c1", "a1", Ok(Some("int_late".into())));
        let snapshot = chat_get(app.clone(), "c1".into()).unwrap();
        assert_eq!(snapshot.messages[1].text, "");
        assert_eq!(snapshot.messages[1].error.as_deref(), Some("Stopped."));
        // A stop after some text keeps it and does not show an error.
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            let session = inner.chats.get_mut("c1").unwrap();
            session.is_generating = true;
            session.cancel = Some(CancellationToken::new());
            session.active_assistant_id = Some("a2".into());
            session.messages.push(ChatMessageView {
                id: "a2".into(),
                role: "assistant".into(),
                text: "Partial".into(),
                is_streaming: true,
                error: None,
            });
            let _ = session;
        }
        cancel_chat(&app, "c1");
        let snapshot = chat_get(app.clone(), "c1".into()).unwrap();
        let last = snapshot.messages.last().unwrap();
        assert_eq!(last.text, "Partial");
        assert!(last.error.is_none());
        assert!(!last.is_streaming);

        // Closing a window with no live webview drops the session directly.
        chat_close(app.clone(), "c1".into());
        assert!(chat_get(app.clone(), "c1".into()).is_err());
        // Paths without the chat- prefix and unknown ids are ignored safely.
        handle_close_requested(&app, "main");
        handle_window_destroyed(&app, "panel");
        cancel_chat(&app, "nope");
        retry_chat(&app, "nope");
        handle_window_destroyed(&app, "chat-nope");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn closed_chat_cleanup_drops_ollama_history() {
        let (app, dir) = test_app();
        let token = CancellationToken::new();
        {
            let st = state(&app);
            st.ollama_conversations.lock().unwrap().insert(
                "conv-1".into(),
                vec![ChatMessage {
                    role: "user".into(),
                    content: "hi".into(),
                }],
            );
            let mut inner = st.inner.lock().unwrap();
            let mut session = chat_session(
                "Ollama · llama3.2",
                Provider::Ollama {
                    base_url: "http://127.0.0.1:9".into(),
                    model: "llama3.2".into(),
                },
            );
            session.interaction_id = Some("conv-1".into());
            session.cancel = Some(token.clone());
            session.is_generating = true;
            inner.chats.insert("c1".into(), session);
        }
        handle_window_destroyed(&app, "chat-c1");
        assert!(token.is_cancelled());
        let st = state(&app);
        assert!(st.inner.lock().unwrap().chats.is_empty());
        assert!(st.ollama_conversations.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn panel_sessions_are_unaffected_by_chat_cleanup() {
        let (app, dir) = test_app();
        {
            let st = state(&app);
            let mut inner = st.inner.lock().unwrap();
            inner.panel.phase = PanelPhase::Choosing;
            inner.chats.insert(
                "c1".into(),
                chat_session(
                    "Gemini · gemini-3.5-flash-lite",
                    Provider::Gemini {
                        api_key: "k".into(),
                        model: "gemini-3.5-flash-lite".into(),
                        auto: true,
                    },
                ),
            );
        }
        handle_window_destroyed(&app, "chat-c1");
        let st = state(&app);
        let inner = st.inner.lock().unwrap();
        assert_eq!(inner.panel.phase, PanelPhase::Choosing);
        let _ = std::fs::remove_dir_all(dir);
    }
}
