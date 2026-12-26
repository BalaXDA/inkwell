//! Pure Inkwell logic: actions, prompts, providers, diffs, HTML merge,
//! Markdown, settings and history. No GUI or OS calls live here.

pub mod actions;
pub mod diff;
pub mod extras;
pub mod html_merge;
pub mod markdown;
pub mod prompts;
#[cfg(feature = "network")]
pub mod providers;
pub mod settings;
pub mod sse;

/// The Flash-Lite model used when Auto has not found a newer one yet.
/// Kept outside the `network` feature so settings can resolve a model offline.
pub fn providers_fallback_model() -> String {
    "gemini-3.5-flash-lite".to_string()
}
