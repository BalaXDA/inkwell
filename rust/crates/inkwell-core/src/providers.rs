use std::time::Duration;

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::sse::SseParser;

pub const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const GEMINI_API_REVISION: &str = "2026-05-20";
pub const OLLAMA_DEFAULT_URL: &str = "http://localhost:11434";

/// A single request to a model provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmRequest {
    pub system_instruction: Option<String>,
    pub input: String,
    pub previous_interaction_id: Option<String>,
    /// Whether the provider may store the interaction for server-side follow-ups.
    pub store: bool,
}

impl LlmRequest {
    pub fn inline(system_instruction: String, input: String) -> Self {
        Self {
            system_instruction: Some(system_instruction),
            input,
            previous_interaction_id: None,
            store: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub interaction_id: Option<String>,
}

/// Errors already phrased for display.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ProviderError {
    #[error("No Gemini API key yet. Add one in Settings to start writing.")]
    MissingApiKey,
    #[error("Couldn't build the request. Check the model name in Settings.")]
    InvalidUrl,
    #[error("Request failed ({status}): {message}")]
    Http { status: u16, message: String },
    #[error("Gemini reported an error: {0}")]
    GeminiServer(String),
    #[error("{0}")]
    OllamaServer(String),
    #[error("Couldn't reach Gemini. Check your connection. ({0})")]
    Network(String),
    #[error("The model returned an empty response. Try again.")]
    EmptyResponse,
    #[error("The reply was cut off before it finished. Try again.")]
    Incomplete,
    #[error("Stopped.")]
    Cancelled,
}

impl ProviderError {
    pub fn user_message(&self) -> String {
        match self {
            ProviderError::Http { status, message } => match *status {
                400 => format!("Gemini rejected the request: {message}"),
                401 | 403 => "That API key isn't valid. Check it in Settings.".to_string(),
                404 => "That model wasn't found. Check the model name in Settings.".to_string(),
                429 => "Rate limit reached. Wait a moment and try again.".to_string(),
                500..=599 => {
                    "Gemini is having trouble right now. Try again in a moment.".to_string()
                }
                _ => format!("Request failed ({status}): {message}"),
            },
            other => other.to_string(),
        }
    }

    /// Errors that are fixed in Settings.
    pub fn needs_settings(&self) -> bool {
        match self {
            ProviderError::MissingApiKey | ProviderError::InvalidUrl => true,
            ProviderError::Http { status, .. } => [400, 401, 403, 404].contains(status),
            _ => false,
        }
    }
}

pub fn http_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| Client::new())
}

/// Pulls a readable message out of a Gemini error body.
pub fn extract_error_message(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body)
        && let Some(message) = value.pointer("/error/message").and_then(Value::as_str)
    {
        return message.to_string();
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "Request failed".to_string()
    } else {
        trimmed.chars().take(300).collect()
    }
}

fn json_error_message(object: &Value) -> Option<String> {
    if let Some(message) = object.pointer("/error/message").and_then(Value::as_str) {
        return Some(message.to_string());
    }
    if let Some(interaction) = object.get("interaction") {
        if let Some(message) = interaction
            .pointer("/error/message")
            .and_then(Value::as_str)
        {
            return Some(message.to_string());
        }
        if let Some(message) = interaction.get("error").and_then(Value::as_str) {
            return Some(message.to_string());
        }
    }
    object
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Streams text from Gemini through the Interactions API
/// (`POST /v1beta/interactions?alt=sse`).
#[allow(clippy::too_many_arguments)]
pub async fn gemini_stream(
    client: &Client,
    api_key: &str,
    model: &str,
    base_url: &str,
    revision: &str,
    request: LlmRequest,
    cancel: &CancellationToken,
    mut on_delta: impl FnMut(&str) + Send,
) -> Result<Completion, ProviderError> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return Err(ProviderError::MissingApiKey);
    }
    let model = model.trim();
    if model.is_empty() {
        return Err(ProviderError::InvalidUrl);
    }
    let url = format!("{}/interactions?alt=sse", base_url.trim_end_matches('/'));

    let mut body = json!({
        "model": model,
        "input": request.input,
        "stream": true,
        "store": request.store,
    });
    if let Some(system) = request
        .system_instruction
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        body["system_instruction"] = json!(system);
    }
    if let Some(previous) = request
        .previous_interaction_id
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        body["previous_interaction_id"] = json!(previous);
    }

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
        result = client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .header("Content-Type", "application/json")
            .header("Api-Revision", revision)
            .header("Accept", "text/event-stream")
            .json(&body)
            .send() => result.map_err(|error| ProviderError::Network(error.to_string()))?,
    };

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(ProviderError::Http {
            status: status.as_u16(),
            message: extract_error_message(&text),
        });
    }

    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    let mut parser = SseParser::new();
    let mut received_text = false;
    let mut completed = false;
    let mut interaction_id: Option<String> = None;

    fn handle_event(
        event: crate::sse::SseEvent,
        received_text: &mut bool,
        completed: &mut bool,
        interaction_id: &mut Option<String>,
        on_delta: &mut impl FnMut(&str),
    ) -> Result<(), ProviderError> {
        let Ok(object) = serde_json::from_str::<Value>(&event.data) else {
            return Ok(());
        };
        let event_type = object
            .get("event_type")
            .and_then(Value::as_str)
            .or(event.event.as_deref())
            .unwrap_or("");
        match event_type {
            "interaction.created" => {
                if let Some(id) = object.pointer("/interaction/id").and_then(Value::as_str) {
                    *interaction_id = Some(id.to_string());
                }
            }
            "step.delta" => {
                if object.pointer("/delta/type").and_then(Value::as_str) == Some("text")
                    && let Some(text) = object.pointer("/delta/text").and_then(Value::as_str)
                    && !text.is_empty()
                {
                    *received_text = true;
                    on_delta(text);
                }
            }
            "interaction.completed" => {
                if let Some(interaction) = object.get("interaction") {
                    if let Some(id) = interaction.get("id").and_then(Value::as_str) {
                        *interaction_id = Some(id.to_string());
                    }
                    if let Some(status) = interaction.get("status").and_then(Value::as_str)
                        && status != "completed"
                    {
                        return Err(ProviderError::Incomplete);
                    }
                }
                *completed = true;
            }
            "interaction.failed" | "error" => {
                let message =
                    json_error_message(&object).unwrap_or_else(|| "Generation failed.".to_string());
                return Err(ProviderError::GeminiServer(message));
            }
            _ => {}
        }
        Ok(())
    }

    'read: loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            next = stream.next() => next,
        };
        let Some(chunk) = next else { break };
        let bytes = chunk.map_err(|error| ProviderError::Network(error.to_string()))?;
        for byte in bytes {
            if byte != b'\n' {
                buffer.push(byte);
                continue;
            }
            if buffer.last() == Some(&b'\r') {
                buffer.pop();
            }
            let line = String::from_utf8_lossy(&buffer).into_owned();
            buffer.clear();
            if let Some(event) = parser.consume(&line) {
                handle_event(
                    event,
                    &mut received_text,
                    &mut completed,
                    &mut interaction_id,
                    &mut on_delta,
                )?;
                if completed {
                    break 'read;
                }
            }
        }
    }
    if !completed {
        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        if !buffer.is_empty() {
            let line = String::from_utf8_lossy(&buffer).into_owned();
            if let Some(event) = parser.consume(&line) {
                handle_event(
                    event,
                    &mut received_text,
                    &mut completed,
                    &mut interaction_id,
                    &mut on_delta,
                )?;
            }
        }
        if !completed && let Some(event) = parser.finish() {
            handle_event(
                event,
                &mut received_text,
                &mut completed,
                &mut interaction_id,
                &mut on_delta,
            )?;
        }
    }
    if !received_text {
        return Err(ProviderError::EmptyResponse);
    }
    if !completed {
        return Err(ProviderError::Incomplete);
    }
    Ok(Completion { interaction_id })
}

/// Lists models available to a Gemini API key and picks a Flash-Lite one.
pub mod model_catalog {
    use super::*;

    pub const FALLBACK: &str = "gemini-3.5-flash-lite";

    const EXCLUDED: [&str; 10] = [
        "image",
        "tts",
        "live",
        "audio",
        "embedding",
        "transcribe",
        "robotics",
        "omni",
        "computer",
        "veo",
    ];

    /// Reads one page of `GET /v1beta/models`.
    pub fn parse_page(data: &[u8]) -> Result<(Vec<String>, Option<String>), ProviderError> {
        let page: Value = serde_json::from_slice(data)
            .map_err(|error| ProviderError::Network(error.to_string()))?;
        let mut names = Vec::new();
        if let Some(models) = page.get("models").and_then(Value::as_array) {
            for model in models {
                let supports = model
                    .get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                    .map(|methods| {
                        methods
                            .iter()
                            .any(|m| m.as_str() == Some("generateContent"))
                    })
                    .unwrap_or(false);
                if !supports {
                    continue;
                }
                let Some(name) = model.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let name = name.strip_prefix("models/").unwrap_or(name);
                if name.starts_with("gemini-") && !EXCLUDED.iter().any(|word| name.contains(word)) {
                    names.push(name.to_string());
                }
            }
        }
        let next = page
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok((names, next))
    }

    /// The highest-versioned stable `gemini-X.Y-flash-lite`. Versions compare
    /// part by part, so 3.10 is newer than 3.9.
    pub fn pick_lite(names: &[String]) -> Option<String> {
        fn compare(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
            for index in 0..a.len().max(b.len()) {
                let left = a.get(index).copied().unwrap_or(0);
                let right = b.get(index).copied().unwrap_or(0);
                match left.cmp(&right) {
                    std::cmp::Ordering::Equal => continue,
                    other => return other,
                }
            }
            std::cmp::Ordering::Equal
        }
        names
            .iter()
            .filter_map(|name| {
                let version = name.strip_prefix("gemini-")?.strip_suffix("-flash-lite")?;
                let parts: Vec<u64> = version
                    .split('.')
                    .map(|part| part.parse().ok())
                    .collect::<Option<_>>()?;
                Some((name.clone(), parts))
            })
            .max_by(|a, b| compare(&a.1, &b.1))
            .map(|(name, _)| name)
    }

    pub async fn fetch(
        client: &Client,
        api_key: &str,
        base_url: &str,
    ) -> Result<Vec<String>, ProviderError> {
        let mut names = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut url = format!("{}/models?pageSize=1000", base_url.trim_end_matches('/'));
            if let Some(token) = token.as_deref().filter(|t| !t.is_empty()) {
                url.push_str("&pageToken=");
                url.push_str(token);
            }
            let response = client
                .get(&url)
                .header("x-goog-api-key", api_key)
                .send()
                .await
                .map_err(|error| ProviderError::Network(error.to_string()))?;
            let status = response.status();
            let data = response
                .bytes()
                .await
                .map_err(|error| ProviderError::Network(error.to_string()))?;
            if !status.is_success() {
                let body = String::from_utf8_lossy(&data);
                return Err(ProviderError::Http {
                    status: status.as_u16(),
                    message: extract_error_message(&body),
                });
            }
            let (page, next) = parse_page(&data)?;
            names.extend(page);
            if next.is_none() {
                break;
            }
            token = next;
        }
        Ok(names)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// The models installed in a local Ollama server.
pub async fn ollama_tags(client: &Client, base_url: &str) -> Result<Vec<String>, ProviderError> {
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let response = client
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| {
            ProviderError::OllamaServer(
                "Ollama isn't running. Open the Ollama app and try again.".into(),
            )
        })?;
    let status = response.status();
    let data: Value = response.json().await.map_err(|error| {
        ProviderError::OllamaServer(format!("Ollama returned an unexpected reply: {error}"))
    })?;
    if !status.is_success() {
        let message = data
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Request failed");
        return Err(ProviderError::OllamaServer(format!(
            "Ollama reported an error: {message}"
        )));
    }
    Ok(data
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    model
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Streams a chat completion from a local Ollama server (NDJSON, not SSE).
pub async fn ollama_chat(
    client: &Client,
    base_url: &str,
    model: &str,
    messages: &[ChatMessage],
    cancel: &CancellationToken,
    mut on_delta: impl FnMut(&str) + Send,
) -> Result<String, ProviderError> {
    let model = model.trim();
    if model.is_empty() {
        return Err(ProviderError::OllamaServer(
            "Choose an Ollama model in Settings.".into(),
        ));
    }
    let url = format!("{}/api/chat", base_url.trim_end_matches('/'));
    let body = json!({ "model": model, "messages": messages, "stream": true });
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
        result = client
            .post(&url)
            .timeout(Duration::from_secs(300))
            .header("Content-Type", "application/json")
            .json(&body)
            .send() => result.map_err(|_| ProviderError::OllamaServer("Ollama isn't running. Open the Ollama app and try again.".into()))?,
    };
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| extract_error_message(&text));
        return Err(ProviderError::OllamaServer(format!(
            "Ollama reported an error: {message}"
        )));
    }

    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    let mut reply = String::new();
    let mut done = false;
    let mut done_reason: Option<String> = None;

    fn handle_line(
        line: &str,
        reply: &mut String,
        done: &mut bool,
        done_reason: &mut Option<String>,
        on_delta: &mut impl FnMut(&str),
    ) -> Result<(), ProviderError> {
        let Ok(object) = serde_json::from_str::<Value>(line) else {
            return Ok(());
        };
        if let Some(error) = object.get("error").and_then(Value::as_str) {
            return Err(ProviderError::OllamaServer(format!(
                "Ollama reported an error: {error}"
            )));
        }
        if let Some(text) = object.pointer("/message/content").and_then(Value::as_str)
            && !text.is_empty()
        {
            reply.push_str(text);
            on_delta(text);
        }
        if object.get("done").and_then(Value::as_bool) == Some(true) {
            *done_reason = object
                .get("done_reason")
                .and_then(Value::as_str)
                .map(str::to_string);
            *done = true;
        }
        Ok(())
    }

    'read: loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            next = stream.next() => next,
        };
        let Some(chunk) = next else { break };
        let bytes = chunk.map_err(|_| {
            ProviderError::OllamaServer(
                "Ollama isn't running. Open the Ollama app and try again.".into(),
            )
        })?;
        for byte in bytes {
            if byte != b'\n' {
                buffer.push(byte);
                continue;
            }
            if buffer.last() == Some(&b'\r') {
                buffer.pop();
            }
            let line = String::from_utf8_lossy(&buffer).into_owned();
            buffer.clear();
            handle_line(
                &line,
                &mut reply,
                &mut done,
                &mut done_reason,
                &mut on_delta,
            )?;
            if done {
                break 'read;
            }
        }
    }
    if !done && !buffer.is_empty() {
        let line = String::from_utf8_lossy(&buffer).into_owned();
        handle_line(
            &line,
            &mut reply,
            &mut done,
            &mut done_reason,
            &mut on_delta,
        )?;
    }
    if reply.is_empty() {
        return Err(ProviderError::EmptyResponse);
    }
    // Ollama reports a length stop when the context window ran out.
    if !done || done_reason.as_deref() == Some("length") {
        return Err(ProviderError::Incomplete);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_gemini_models_page() {
        let data = json!({
            "models": [
                {"name": "models/gemini-2.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-2.5-pro", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-embedding-001", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-2.5-flash-image", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"]},
                {"name": "models/gemini-3.0-flash-lite", "supportedGenerationMethods": ["generateContent"]}
            ],
            "nextPageToken": ""
        });
        let (names, next) = model_catalog::parse_page(data.to_string().as_bytes()).unwrap();
        assert_eq!(
            names,
            vec![
                "gemini-2.5-flash-lite",
                "gemini-2.5-pro",
                "gemini-3.0-flash-lite"
            ]
        );
        assert_eq!(next, None);
    }

    #[test]
    fn picks_highest_flash_lite() {
        let names: Vec<String> = [
            "gemini-2.5-flash-lite",
            "gemini-3.5-flash-lite",
            "gemini-3.5-flash-lite-preview",
            "gemini-3.0-flash-lite",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            model_catalog::pick_lite(&names).as_deref(),
            Some("gemini-3.5-flash-lite")
        );
        assert_eq!(
            model_catalog::pick_lite(&["gemini-2.5-pro".to_string()]),
            None
        );
    }

    #[test]
    fn extracts_gemini_error_message() {
        let body = r#"{"error":{"code":400,"message":"API key not valid"}}"#;
        assert_eq!(extract_error_message(body), "API key not valid");
        assert_eq!(extract_error_message("plain error"), "plain error");
        assert_eq!(extract_error_message("  "), "Request failed");
    }

    #[test]
    fn error_messages_and_settings_flags() {
        let unauthorized = ProviderError::Http {
            status: 401,
            message: "bad".into(),
        };
        assert!(unauthorized.user_message().contains("isn't valid"));
        assert!(unauthorized.needs_settings());
        let rate = ProviderError::Http {
            status: 429,
            message: "slow".into(),
        };
        assert!(rate.user_message().starts_with("Rate limit"));
        assert!(!rate.needs_settings());
        assert!(ProviderError::MissingApiKey.needs_settings());
        assert_eq!(
            ProviderError::Incomplete.user_message(),
            "The reply was cut off before it finished. Try again."
        );
    }

    // MARK: Local HTTP server helpers

    struct Captured {
        head: String,
        body: Value,
    }

    impl Captured {
        fn header(&self, name: &str) -> Option<String> {
            let prefix = format!("{}:", name.to_ascii_lowercase());
            self.head
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with(&prefix))
                .map(|line| line[prefix.len()..].trim().to_string())
        }

        fn path(&self) -> &str {
            self.head
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("")
        }
    }

    async fn read_request(socket: &mut tokio::net::TcpStream) -> Captured {
        use tokio::io::AsyncReadExt;

        let mut data = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let count = socket.read(&mut buffer).await.unwrap();
            if count == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..count]);
            if let Some(position) = data.windows(4).position(|window| window == b"\r\n\r\n") {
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
        let request = String::from_utf8_lossy(&data).into_owned();
        let (head, request_body) = request
            .split_once("\r\n\r\n")
            .map(|(h, b)| (h.to_string(), b.to_string()))
            .unwrap_or((request, String::new()));
        Captured {
            head,
            body: serde_json::from_str(&request_body).unwrap_or(Value::Null),
        }
    }

    async fn write_response(
        socket: &mut tokio::net::TcpStream,
        status: u16,
        content_type: &'static str,
        body: &str,
    ) {
        use tokio::io::AsyncWriteExt;

        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            500 => "Internal Server Error",
            _ => "Error",
        };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        socket.flush().await.unwrap();
    }

    /// Serves one HTTP response and records the request it received.
    async fn serve(
        status: u16,
        content_type: &'static str,
        body: String,
    ) -> (String, tokio::task::JoinHandle<Captured>) {
        let (base, handle) = serve_sequence(vec![(status, content_type, body)]).await;
        let handle = tokio::spawn(async move { handle.await.unwrap().into_iter().next().unwrap() });
        (base, handle)
    }

    /// Serves one HTTP response per connection, in order, recording every request.
    async fn serve_sequence(
        responses: Vec<(u16, &'static str, String)>,
    ) -> (String, tokio::task::JoinHandle<Vec<Captured>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut captured = Vec::new();
            for (status, content_type, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                write_response(&mut socket, status, content_type, &body).await;
                captured.push(request);
            }
            captured
        });
        (format!("http://{address}"), handle)
    }

    fn sse_line(event: Value) -> String {
        format!(
            "event: {}\ndata: {event}\n\n",
            event["event_type"].as_str().unwrap_or("message")
        )
    }

    // MARK: Gemini streaming

    #[tokio::test]
    async fn gemini_stream_sends_request_and_streams_text() {
        let body = [
            sse_line(json!({"event_type": "interaction.created", "interaction": {"id": "int_1"}})),
            sse_line(json!({"event_type": "step.delta", "delta": {"type": "thinking", "text": "ignored"}})),
            sse_line(json!({"event_type": "step.delta", "delta": {"type": "text", "text": "Hello "}})),
            sse_line(json!({"event_type": "step.delta", "delta": {"type": "text", "text": "world"}})),
            sse_line(json!({"event_type": "interaction.completed", "interaction": {"id": "int_1", "status": "completed"}})),
        ]
        .concat();
        let (base, server) = serve(200, "text/event-stream", body).await;
        let cancel = CancellationToken::new();
        let mut deltas: Vec<String> = Vec::new();
        let request = LlmRequest::inline("Be brief.".into(), "Hi".into());
        let completion = gemini_stream(
            &http_client(),
            "test-key",
            "gemini-3.5-flash-lite",
            &base,
            "2026-05-20",
            request,
            &cancel,
            |delta| deltas.push(delta.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(deltas, vec!["Hello ", "world"]);
        assert_eq!(completion.interaction_id.as_deref(), Some("int_1"));

        let captured = server.await.unwrap();
        assert_eq!(
            captured.header("x-goog-api-key").as_deref(),
            Some("test-key")
        );
        assert_eq!(
            captured.header("api-revision").as_deref(),
            Some("2026-05-20")
        );
        assert_eq!(captured.path(), "/interactions?alt=sse");
        assert_eq!(captured.body["model"], "gemini-3.5-flash-lite");
        assert_eq!(captured.body["input"], "Hi");
        assert_eq!(captured.body["system_instruction"], "Be brief.");
        assert_eq!(captured.body["stream"], true);
        assert_eq!(captured.body["store"], false);
        assert!(captured.body.get("previous_interaction_id").is_none());
    }

    #[tokio::test]
    async fn gemini_stream_chains_previous_interaction_and_can_store() {
        let body = [
            sse_line(
                json!({"event_type": "step.delta", "delta": {"type": "text", "text": "Sure"}}),
            ),
            sse_line(json!({"event_type": "interaction.completed"})),
        ]
        .concat();
        let (base, server) = serve(200, "text/event-stream", body).await;
        let request = LlmRequest {
            system_instruction: None,
            input: "And then?".into(),
            previous_interaction_id: Some("int_9".into()),
            store: true,
        };
        let completion = gemini_stream(
            &http_client(),
            "key",
            "gemini-3.5-flash-lite",
            &base,
            "rev",
            request,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(completion.interaction_id, None);
        let captured = server.await.unwrap();
        assert_eq!(captured.body["previous_interaction_id"], "int_9");
        assert_eq!(captured.body["store"], true);
        assert!(captured.body.get("system_instruction").is_none());
    }

    #[tokio::test]
    async fn gemini_stream_reports_empty_incomplete_and_failed_replies() {
        let empty = [sse_line(json!({"event_type": "interaction.completed"}))].concat();
        let (base, server) = serve(200, "text/event-stream", empty).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::EmptyResponse);
        server.await.unwrap();

        let cut_off = [sse_line(
            json!({"event_type": "step.delta", "delta": {"type": "text", "text": "Half"}}),
        )]
        .concat();
        let (base, server) = serve(200, "text/event-stream", cut_off).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::Incomplete);
        server.await.unwrap();

        let failed = [
            sse_line(
                json!({"event_type": "step.delta", "delta": {"type": "text", "text": "Half"}}),
            ),
            sse_line(json!({"event_type": "error", "error": {"message": "Quota exceeded"}})),
        ]
        .concat();
        let (base, server) = serve(200, "text/event-stream", failed).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err(),
            ProviderError::GeminiServer("Quota exceeded".into())
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn gemini_stream_maps_status_errors() {
        let body = json!({"error": {"code": 400, "message": "API key not valid"}}).to_string();
        let (base, server) = serve(400, "application/json", body).await;
        let result = gemini_stream(
            &http_client(),
            "bad",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        let error = result.unwrap_err();
        assert_eq!(
            error,
            ProviderError::Http {
                status: 400,
                message: "API key not valid".into()
            }
        );
        assert!(error.needs_settings());
        server.await.unwrap();

        let (base, _server) = serve(503, "text/plain", "down".into()).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err().user_message(),
            "Gemini is having trouble right now. Try again in a moment."
        );
    }

    #[tokio::test]
    async fn gemini_stream_validates_inputs_and_cancellation() {
        let client = http_client();
        let cancel = CancellationToken::new();
        let missing = gemini_stream(
            &client,
            "  ",
            "model",
            "http://127.0.0.1:9",
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &cancel,
            |_| {},
        )
        .await;
        assert_eq!(missing.unwrap_err(), ProviderError::MissingApiKey);

        let no_model = gemini_stream(
            &client,
            "key",
            " ",
            "http://127.0.0.1:9",
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &cancel,
            |_| {},
        )
        .await;
        assert_eq!(no_model.unwrap_err(), ProviderError::InvalidUrl);

        cancel.cancel();
        let cancelled = gemini_stream(
            &client,
            "key",
            "model",
            "http://127.0.0.1:9",
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &cancel,
            |_| {},
        )
        .await;
        assert_eq!(cancelled.unwrap_err(), ProviderError::Cancelled);
    }

    // MARK: Ollama

    fn chat(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.into(),
            content: content.into(),
        }
    }

    #[tokio::test]
    async fn ollama_chat_streams_ndjson() {
        let body = [
            json!({"message": {"role": "assistant", "content": "Hi "}, "done": false}).to_string(),
            json!({"message": {"role": "assistant", "content": "there"}, "done": false}).to_string(),
            json!({"message": {"role": "assistant", "content": ""}, "done": true, "done_reason": "stop"}).to_string(),
        ]
        .join("\n")
            + "\n";
        let (base, server) = serve(200, "application/x-ndjson", body).await;
        let mut deltas: Vec<String> = Vec::new();
        let messages = [chat("system", "Be brief."), chat("user", "Hello")];
        let reply = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &messages,
            &CancellationToken::new(),
            |delta| deltas.push(delta.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(reply, "Hi there");
        assert_eq!(deltas, vec!["Hi ", "there"]);
        let captured = server.await.unwrap();
        assert_eq!(captured.path(), "/api/chat");
        assert_eq!(captured.body["model"], "llama3.2");
        assert_eq!(captured.body["stream"], true);
        assert_eq!(captured.body["messages"][1]["content"], "Hello");
    }

    #[tokio::test]
    async fn ollama_chat_reports_errors_and_bad_ends() {
        let length = [
            json!({"message": {"content": "Once upon"}, "done": false}).to_string(),
            json!({"message": {"content": ""}, "done": true, "done_reason": "length"}).to_string(),
        ]
        .join("\n");
        let (base, server) = serve(200, "application/x-ndjson", length).await;
        let result = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::Incomplete);
        server.await.unwrap();

        let cut_off = json!({"message": {"content": "Halfway"}, "done": false}).to_string();
        let (base, server) = serve(200, "application/x-ndjson", cut_off).await;
        let result = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::Incomplete);
        server.await.unwrap();

        let (base, server) = serve(
            200,
            "application/x-ndjson",
            json!({"done": true, "done_reason": "stop"}).to_string(),
        )
        .await;
        let result = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::EmptyResponse);
        server.await.unwrap();

        let (base, server) = serve(
            404,
            "application/json",
            json!({"error": "model 'ghost' not found"}).to_string(),
        )
        .await;
        let result = ollama_chat(
            &http_client(),
            &base,
            "ghost",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err(),
            ProviderError::OllamaServer("Ollama reported an error: model 'ghost' not found".into())
        );
        server.await.unwrap();

        let missing_model = ollama_chat(
            &http_client(),
            "http://127.0.0.1:9",
            "  ",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            missing_model.unwrap_err(),
            ProviderError::OllamaServer("Choose an Ollama model in Settings.".into())
        );
    }

    #[tokio::test]
    async fn ollama_tags_lists_installed_models() {
        let body = json!({"models": [{"name": "llama3.2:latest"}, {"name": "qwen2.5:7b"}, {}]})
            .to_string();
        let (base, server) = serve(200, "application/json", body).await;
        let models = ollama_tags(&http_client(), &format!("{base}/"))
            .await
            .unwrap();
        assert_eq!(models, vec!["llama3.2:latest", "qwen2.5:7b"]);
        let captured = server.await.unwrap();
        assert_eq!(captured.path(), "/api/tags");

        let (base, server) = serve(
            500,
            "application/json",
            json!({"error": "boom"}).to_string(),
        )
        .await;
        let error = ollama_tags(&http_client(), &base).await.unwrap_err();
        assert_eq!(
            error,
            ProviderError::OllamaServer("Ollama reported an error: boom".into())
        );
        server.await.unwrap();
    }

    // MARK: Model catalog

    #[test]
    fn catalog_pages_and_versions_handle_edges() {
        let (names, next) =
            model_catalog::parse_page(br#"{"models": [], "nextPageToken": "page-2"}"#).unwrap();
        assert!(names.is_empty());
        assert_eq!(next.as_deref(), Some("page-2"));
        assert!(matches!(
            model_catalog::parse_page(b"not json"),
            Err(ProviderError::Network(_))
        ));

        let names: Vec<String> = [
            "gemini-3.9-flash-lite",
            "gemini-3.10-flash-lite",
            "gemini-3.10-flash-lite-preview",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            model_catalog::pick_lite(&names).as_deref(),
            Some("gemini-3.10-flash-lite")
        );
        assert_eq!(model_catalog::pick_lite(&[]), None);
    }

    #[tokio::test]
    async fn gemini_stream_handles_crlf_noise_and_name_only_events() {
        let body = [
            ": keep alive\r\n\r\n",
            "event: interaction.created\r\ndata: {\"interaction\":{\"id\":\"int_crlf\"}}\r\n\r\n",
            "event: step.delta\r\ndata: not json\r\n\r\n",
            "event: step.delta\r\ndata: {\"delta\":{\"type\":\"text\",\"text\":\"\"}}\r\n\r\n",
            "event: step.delta\r\ndata: {\"delta\":{\"type\":\"image\",\"text\":\"ignored\"}}\r\n\r\n",
            "event: step.delta\r\ndata: {\"delta\":{\"type\":\"text\",\"text\":\"Hi\"}}\r\n\r\n",
            "event: interaction.completed\r\ndata: {}\r\n\r\n",
        ]
        .concat();
        let (base, server) = serve(200, "text/event-stream", body).await;
        let mut deltas: Vec<String> = Vec::new();
        let completion = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |delta| deltas.push(delta.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(deltas, vec!["Hi"]);
        assert_eq!(completion.interaction_id.as_deref(), Some("int_crlf"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn gemini_stream_reports_failed_and_incomplete_interactions() {
        let incomplete = [
            sse_line(json!({"event_type": "step.delta", "delta": {"type": "text", "text": "Half"}})),
            sse_line(json!({"event_type": "interaction.completed", "interaction": {"id": "int_x", "status": "incomplete"}})),
        ]
        .concat();
        let (base, server) = serve(200, "text/event-stream", incomplete).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(result.unwrap_err(), ProviderError::Incomplete);
        server.await.unwrap();

        let failed = "event: interaction.failed\ndata: {\"interaction\":{\"status\":\"failed\",\"error\":{\"message\":\"Model overloaded\"}}}\n\n";
        let (base, server) = serve(200, "text/event-stream", failed.into()).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err(),
            ProviderError::GeminiServer("Model overloaded".into())
        );
        server.await.unwrap();

        let failed = "event: interaction.failed\ndata: {}\n\n";
        let (base, server) = serve(200, "text/event-stream", failed.into()).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err(),
            ProviderError::GeminiServer("Generation failed.".into())
        );
        server.await.unwrap();

        let failed = "event: error\ndata: {\"error\":{\"message\":\"Quota exceeded\"}}\n\n";
        let (base, server) = serve(200, "text/event-stream", failed.into()).await;
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &base,
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result.unwrap_err(),
            ProviderError::GeminiServer("Quota exceeded".into())
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn gemini_stream_reports_unreachable_host() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let result = gemini_stream(
            &http_client(),
            "key",
            "model",
            &format!("http://{address}"),
            "rev",
            LlmRequest::inline("s".into(), "hi".into()),
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        let error = result.unwrap_err();
        assert!(matches!(error, ProviderError::Network(_)), "got {error:?}");
        assert!(error.user_message().starts_with("Couldn't reach Gemini."));
        assert!(!error.needs_settings());
    }

    #[tokio::test]
    async fn model_catalog_fetch_paginates_and_sends_the_key() {
        let first = json!({
            "models": [
                {"name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-3.5-pro", "supportedGenerationMethods": ["generateContent"]},
            ],
            "nextPageToken": "page-2"
        })
        .to_string();
        let second = json!({
            "models": [
                {"name": "models/gemini-3.6-flash-lite", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/gemini-3.6-flash-image", "supportedGenerationMethods": ["generateContent"]},
            ]
        })
        .to_string();
        let (base, server) = serve_sequence(vec![
            (200, "application/json", first),
            (200, "application/json", second),
        ])
        .await;
        let models = model_catalog::fetch(&http_client(), "secret", &format!("{base}/"))
            .await
            .unwrap();
        assert_eq!(
            models,
            vec![
                "gemini-3.5-flash-lite",
                "gemini-3.5-pro",
                "gemini-3.6-flash-lite"
            ]
        );
        assert_eq!(
            model_catalog::pick_lite(&models).as_deref(),
            Some("gemini-3.6-flash-lite")
        );
        let captured = server.await.unwrap();
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].path(), "/models?pageSize=1000");
        assert_eq!(captured[1].path(), "/models?pageSize=1000&pageToken=page-2");
        assert_eq!(
            captured[0].header("x-goog-api-key").as_deref(),
            Some("secret")
        );
        assert_eq!(
            captured[1].header("x-goog-api-key").as_deref(),
            Some("secret")
        );

        let denied = json!({"error": {"message": "API key not valid"}}).to_string();
        let (base, server) = serve(403, "application/json", denied).await;
        let error = model_catalog::fetch(&http_client(), "bad", &base)
            .await
            .unwrap_err();
        assert_eq!(
            error,
            ProviderError::Http {
                status: 403,
                message: "API key not valid".into()
            }
        );
        assert!(error.needs_settings());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn ollama_chat_handles_inline_errors_blank_lines_and_cancel() {
        let error_line = json!({"error": "out of memory"}).to_string();
        let (base, server) = serve(200, "application/x-ndjson", error_line).await;
        let result = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |_| {},
        )
        .await;
        assert_eq!(
            result,
            Err(ProviderError::OllamaServer(
                "Ollama reported an error: out of memory".into()
            ))
        );
        server.await.unwrap();

        let body = [
            String::new(),
            json!({"message": {"content": "A"}, "done": false}).to_string(),
            String::new(),
            "not json".to_string(),
            json!({"message": {"content": "B"}, "done": true, "done_reason": "stop"}).to_string(),
        ]
        .join("\r\n");
        let (base, server) = serve(200, "application/x-ndjson", body).await;
        let mut deltas: Vec<String> = Vec::new();
        let reply = ollama_chat(
            &http_client(),
            &base,
            "llama3.2",
            &[chat("user", "hi")],
            &CancellationToken::new(),
            |delta| deltas.push(delta.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(reply, "AB");
        assert_eq!(deltas, vec!["A", "B"]);
        server.await.unwrap();

        let cancel = CancellationToken::new();
        cancel.cancel();
        let cancelled = ollama_chat(
            &http_client(),
            "http://127.0.0.1:9",
            "llama3.2",
            &[chat("user", "hi")],
            &cancel,
            |_| {},
        )
        .await;
        assert_eq!(cancelled, Err(ProviderError::Cancelled));
    }

    #[tokio::test]
    async fn ollama_tags_reports_unreachable_and_empty_lists() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let error = ollama_tags(&http_client(), &format!("http://{address}"))
            .await
            .unwrap_err();
        assert_eq!(
            error.user_message(),
            "Ollama isn't running. Open the Ollama app and try again."
        );

        let (base, server) = serve(200, "application/json", "{}".into()).await;
        assert!(ollama_tags(&http_client(), &base).await.unwrap().is_empty());
        server.await.unwrap();
    }

    #[test]
    fn error_messages_cover_remaining_statuses() {
        let rejected = ProviderError::Http {
            status: 400,
            message: "bad field".into(),
        };
        assert_eq!(
            rejected.user_message(),
            "Gemini rejected the request: bad field"
        );
        assert!(rejected.needs_settings());
        let forbidden = ProviderError::Http {
            status: 403,
            message: "no".into(),
        };
        assert!(forbidden.user_message().contains("isn't valid"));
        assert!(forbidden.needs_settings());
        let missing = ProviderError::Http {
            status: 404,
            message: "no".into(),
        };
        assert!(missing.user_message().contains("wasn't found"));
        assert!(missing.needs_settings());
        let server = ProviderError::Http {
            status: 500,
            message: "boom".into(),
        };
        assert!(server.user_message().contains("having trouble"));
        assert!(!server.needs_settings());
        let teapot = ProviderError::Http {
            status: 418,
            message: "short and stout".into(),
        };
        assert_eq!(
            teapot.user_message(),
            "Request failed (418): short and stout"
        );
        assert!(!teapot.needs_settings());
        assert_eq!(
            ProviderError::MissingApiKey.user_message(),
            "No Gemini API key yet. Add one in Settings to start writing."
        );
        assert_eq!(
            ProviderError::Network("reset".into()).user_message(),
            "Couldn't reach Gemini. Check your connection. (reset)"
        );
        assert_eq!(ProviderError::Cancelled.user_message(), "Stopped.");
        assert_eq!(
            ProviderError::EmptyResponse.user_message(),
            "The model returned an empty response. Try again."
        );
    }
}
