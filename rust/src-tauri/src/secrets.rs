//! Gemini API key storage, backed by `inkwell-platform`.
//!
//! macOS uses Keychain and Windows uses Credential Manager, with the same
//! names as Inkwell 1.6 so a key saved by the previous app is picked up after
//! upgrading.

use inkwell_platform::secrets::{self, Credential};

fn gemini() -> Credential {
    Credential::gemini()
}

pub fn read_key() -> Result<Option<String>, String> {
    secrets::read(&gemini())
}

/// Saves a non-empty, already trimmed key.
pub fn save_key(key: &str) -> Result<(), String> {
    secrets::save(&gemini(), key)
}

pub fn delete_key() -> Result<(), String> {
    secrets::delete(&gemini())
}
