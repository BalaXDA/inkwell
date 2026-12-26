//! Provider runtime: turns saved settings into a streaming request, handles
//! the Auto Flash-Lite fallback and keeps Ollama's in-memory conversations.

use std::sync::atomic::{AtomicBool, Ordering};

use inkwell_core::providers::{
    self, ChatMessage, GEMINI_API_REVISION, GEMINI_BASE_URL, LlmRequest, OLLAMA_DEFAULT_URL,
    ProviderError, model_catalog,
};
use tauri::{AppHandle, Runtime};
use tokio_util::sync::CancellationToken;

use crate::state::{AppState, emit_state, state};

#[derive(Clone)]
pub enum Provider {
    Gemini {
        api_key: String,
        model: String,
        /// True when the user picked Auto, which enables the 404 fallback.
        auto: bool,
    },
    Ollama {
        base_url: String,
        model: String,
    },
}

/// Builds a provider from the current settings, or the error to show.
pub fn make_provider(state: &AppState) -> Result<Provider, ProviderError> {
    let inner = state.inner.lock().unwrap();
    let settings = &inner.settings;
    if settings.use_ollama() {
        let base_url = if settings.ollama_url.trim().is_empty() {
            OLLAMA_DEFAULT_URL.to_string()
        } else {
            settings.ollama_url.trim().trim_end_matches('/').to_string()
        };
        Ok(Provider::Ollama {
            base_url,
            model: settings.ollama_model.trim().to_string(),
        })
    } else {
        let api_key = inner
            .api_key
            .clone()
            .filter(|key| !key.trim().is_empty())
            .ok_or(ProviderError::MissingApiKey)?;
        Ok(Provider::Gemini {
            api_key,
            model: settings.gemini_model(),
            auto: settings.model_choice.trim().is_empty(),
        })
    }
}

/// Streams one request. `on_delta` receives text as it arrives.
///
/// Returns the interaction id for stored conversations (Gemini interactions
/// and Ollama's in-memory history). Inline requests return `None`.
pub async fn stream_request<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    provider: &Provider,
    request: LlmRequest,
    cancel: &CancellationToken,
    on_delta: &(dyn Fn(&str) + Send + Sync),
) -> Result<Option<String>, ProviderError> {
    match provider {
        Provider::Ollama { base_url, model } => {
            let mut messages: Vec<ChatMessage> = request
                .previous_interaction_id
                .as_deref()
                .and_then(|previous| {
                    state
                        .ollama_conversations
                        .lock()
                        .unwrap()
                        .get(previous)
                        .cloned()
                })
                .unwrap_or_default();
            if messages.is_empty()
                && let Some(system) = request
                    .system_instruction
                    .as_deref()
                    .filter(|system| !system.is_empty())
            {
                messages.push(ChatMessage {
                    role: "system".to_string(),
                    content: system.to_string(),
                });
            }
            messages.push(ChatMessage {
                role: "user".to_string(),
                content: request.input.clone(),
            });
            let reply =
                providers::ollama_chat(&state.http, base_url, model, &messages, cancel, |delta| {
                    on_delta(delta)
                })
                .await?;
            if request.store {
                let id = uuid::Uuid::new_v4().to_string();
                let mut conversation = messages;
                conversation.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: reply,
                });
                state
                    .ollama_conversations
                    .lock()
                    .unwrap()
                    .insert(id.clone(), conversation);
                Ok(Some(id))
            } else {
                Ok(None)
            }
        }
        Provider::Gemini {
            api_key,
            model,
            auto,
        } => {
            let received = AtomicBool::new(false);
            let first = providers::gemini_stream(
                &state.http,
                api_key,
                model,
                GEMINI_BASE_URL,
                GEMINI_API_REVISION,
                request.clone(),
                cancel,
                |delta| {
                    received.store(true, Ordering::SeqCst);
                    on_delta(delta);
                },
            )
            .await;
            match first {
                Ok(completion) => Ok(completion.interaction_id),
                Err(ProviderError::Http { status: 404, .. })
                    if *auto && !received.load(Ordering::SeqCst) && !cancel.is_cancelled() =>
                {
                    // The remembered model is gone: refresh the catalog, pick the
                    // newest Flash-Lite and retry once (nothing was streamed yet).
                    let models =
                        model_catalog::fetch(&state.http, api_key, GEMINI_BASE_URL).await?;
                    let picked = model_catalog::pick_lite(&models);
                    if let Some(model) = picked.clone() {
                        {
                            let mut inner = state.inner.lock().unwrap();
                            inner.settings.auto_model = model;
                        }
                        let _ = state.persist_settings();
                        emit_state(app);
                    }
                    let next = match picked {
                        Some(model) => model,
                        None => {
                            let inner = state.inner.lock().unwrap();
                            let remembered = inner.settings.auto_model.trim().to_string();
                            if remembered.is_empty() {
                                model_catalog::FALLBACK.to_string()
                            } else {
                                remembered
                            }
                        }
                    };
                    let completion = providers::gemini_stream(
                        &state.http,
                        api_key,
                        &next,
                        GEMINI_BASE_URL,
                        GEMINI_API_REVISION,
                        request,
                        cancel,
                        |delta| on_delta(delta),
                    )
                    .await?;
                    Ok(completion.interaction_id)
                }
                Err(error) => Err(error),
            }
        }
    }
}

/// Fetches the Gemini model list and remembers the newest Flash-Lite for Auto.
/// With `announce` the status is shown in the UI (manual refresh); background
/// refreshes stay quiet unless something changed.
pub async fn refresh_gemini_models<R: Runtime>(
    app: &AppHandle<R>,
    announce: bool,
) -> Result<Vec<String>, ProviderError> {
    let state = state(app);
    let api_key = state.inner.lock().unwrap().api_key.clone();
    let Some(api_key) = api_key.filter(|key| !key.trim().is_empty()) else {
        let error = ProviderError::MissingApiKey;
        if announce {
            state.inner.lock().unwrap().model_status = error.user_message();
            emit_state(app);
        }
        return Err(error);
    };
    if announce {
        state.inner.lock().unwrap().model_status = "Fetching models…".to_string();
        emit_state(app);
    }
    match model_catalog::fetch(&state.http, &api_key, GEMINI_BASE_URL).await {
        Ok(models) => {
            let mut inner = state.inner.lock().unwrap();
            inner.models = models.clone();
            if let Some(lite) = model_catalog::pick_lite(&models) {
                inner.settings.auto_model = lite;
            }
            inner.model_status.clear();
            drop(inner);
            let _ = state.persist_settings();
            emit_state(app);
            Ok(models)
        }
        Err(error) => {
            if announce {
                state.inner.lock().unwrap().model_status = error.user_message();
                emit_state(app);
            }
            Err(error)
        }
    }
}

/// Lists the models installed in Ollama. Updates the saved model when the
/// current one is gone.
pub async fn refresh_ollama_models<R: Runtime>(
    app: &AppHandle<R>,
    url_override: Option<String>,
) -> Result<Vec<String>, ProviderError> {
    let state = state(app);
    let mut url_changed = false;
    if let Some(url) = url_override {
        let clean = url.trim().trim_end_matches('/').to_string();
        let clean = if clean.is_empty() {
            OLLAMA_DEFAULT_URL.to_string()
        } else {
            clean
        };
        let mut inner = state.inner.lock().unwrap();
        if inner.settings.ollama_url != clean {
            inner.settings.ollama_url = clean;
            url_changed = true;
        }
    }
    if url_changed {
        let _ = state.persist_settings();
    }
    let base_url = {
        let inner = state.inner.lock().unwrap();
        let url = inner
            .settings
            .ollama_url
            .trim()
            .trim_end_matches('/')
            .to_string();
        if url.is_empty() {
            OLLAMA_DEFAULT_URL.to_string()
        } else {
            url
        }
    };
    match providers::ollama_tags(&state.http, &base_url).await {
        Ok(models) => {
            let mut changed = false;
            {
                let mut inner = state.inner.lock().unwrap();
                inner.ollama_models = models.clone();
                if !models.contains(&inner.settings.ollama_model) {
                    inner.settings.ollama_model = models.first().cloned().unwrap_or_default();
                    changed = true;
                }
                inner.ollama_status = if models.is_empty() {
                    "No models yet. Run: ollama pull llama3.2".to_string()
                } else {
                    String::new()
                };
            }
            if changed {
                let _ = state.persist_settings();
            }
            emit_state(app);
            Ok(models)
        }
        Err(error) => {
            state.inner.lock().unwrap().ollama_status = "Ollama isn't running.".to_string();
            emit_state(app);
            Err(error)
        }
    }
}
