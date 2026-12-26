use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::actions::WritingAction;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTone {
    /// Bundle id on macOS, process name on Windows.
    pub app_id: String,
    pub app_name: String,
    pub tone: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[serde(default)]
    pub id: String,
    /// Unix milliseconds.
    #[serde(default)]
    pub date: u64,
    pub action: String,
    pub original: String,
    pub result: String,
}

impl HistoryEntry {
    pub fn new(action: &str, original: &str, result: &str) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            date: now_millis(),
            action: action.to_string(),
            original: original.to_string(),
            result: result.to_string(),
        }
    }
}

pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "gemini" or "ollama".
    pub provider: String,
    /// Empty means Auto (pick a Flash-Lite model).
    pub model_choice: String,
    /// The newest Flash-Lite model seen by Auto.
    pub auto_model: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub keep_formatting: bool,
    pub history_enabled: bool,
    pub auto_update_check: bool,
    /// Unix milliseconds of the last automatic check.
    pub last_update_check: Option<u64>,
    pub notified_version: String,
    /// Accelerator strings keyed by "main" or an action id.
    pub hotkeys: BTreeMap<String, String>,
    pub app_tones: Vec<AppTone>,
    /// Names and terms separated by commas or newlines.
    pub dictionary_text: String,
    pub translation_language: String,
    pub custom_commands: Vec<WritingAction>,
    /// "system", "dark" or "light".
    pub appearance: String,
    pub welcome_dismissed: bool,
    pub launch_at_login: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut hotkeys = BTreeMap::new();
        hotkeys.insert("main".to_string(), "Control+Alt+Space".to_string());
        Self {
            provider: "gemini".to_string(),
            model_choice: String::new(),
            auto_model: String::new(),
            ollama_url: "http://localhost:11434".to_string(),
            ollama_model: String::new(),
            keep_formatting: true,
            history_enabled: false,
            auto_update_check: true,
            last_update_check: None,
            notified_version: String::new(),
            hotkeys,
            app_tones: Vec::new(),
            dictionary_text: String::new(),
            translation_language: "English".to_string(),
            custom_commands: Vec::new(),
            appearance: "system".to_string(),
            welcome_dismissed: false,
            launch_at_login: false,
        }
    }
}

impl Settings {
    pub fn use_ollama(&self) -> bool {
        self.provider == "ollama"
    }

    /// All actions in the order shown in the panel: inline built-ins, the
    /// translate action for the chosen language, summary built-ins, then custom
    /// commands.
    pub fn actions(&self) -> Vec<WritingAction> {
        let mut all = crate::actions::built_in_inline();
        all.push(crate::actions::translate_action(&self.translation_language));
        all.extend(crate::actions::built_in_summary());
        all.extend(self.custom_commands.iter().cloned().map(|mut command| {
            command.is_built_in = false;
            command
        }));
        all
    }

    /// The Gemini model used for requests: the chosen model, or the
    /// remembered Flash-Lite model when Auto is selected.
    pub fn gemini_model(&self) -> String {
        if !self.model_choice.trim().is_empty() {
            self.model_choice.trim().to_string()
        } else if !self.auto_model.trim().is_empty() {
            self.auto_model.trim().to_string()
        } else {
            crate::providers_fallback_model()
        }
    }

    pub fn tone_for(&self, app_id: &str) -> Option<&str> {
        self.app_tones
            .iter()
            .find(|tone| tone.app_id.eq_ignore_ascii_case(app_id))
            .map(|tone| tone.tone.as_str())
    }
}

pub fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let data = fs::read(path).ok()?;
    serde_json::from_slice(&data).ok()
}

/// Writes JSON atomically (temp file + rename), owner-only on Unix.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let data = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, data).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&temp, path).map_err(|error| error.to_string())?;
    Ok(())
}

pub fn load_settings(path: &Path) -> Settings {
    load_json(path).unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    save_json(path, settings)
}

/// Recent inline and summary results, stored only on this computer.
pub struct HistoryStore {
    path: std::path::PathBuf,
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub const LIMIT: usize = 50;

    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        let path = path.into();
        let entries = load_json::<Vec<HistoryEntry>>(&path).unwrap_or_default();
        Self { path, entries }
    }

    pub fn add(&mut self, entry: HistoryEntry) {
        self.entries.insert(0, entry);
        self.entries.truncate(Self::LIMIT);
        if let Err(error) = save_json(&self.path, &self.entries) {
            eprintln!("Inkwell: failed to save history: {error}");
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_keep_current_behavior() {
        let settings = Settings::default();
        assert_eq!(settings.provider, "gemini");
        assert_eq!(settings.hotkeys.get("main").unwrap(), "Control+Alt+Space");
        assert!(settings.keep_formatting);
        assert!(settings.auto_update_check);
        assert!(!settings.history_enabled);
        let actions = settings.actions();
        assert_eq!(actions.len(), 11);
        assert_eq!(actions[6].id, crate::actions::TRANSLATE_ACTION_ID);
        assert_eq!(actions[6].name, "Translate to English");
        assert!(actions[7].is_built_in);
        assert_eq!(actions[10].id, "builtin.reply");
    }

    #[test]
    fn settings_roundtrip_ignores_unknown_fields() {
        let dir = std::env::temp_dir().join(format!("inkwell-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        let mut settings = Settings {
            provider: "ollama".into(),
            ollama_model: "llama3.2".into(),
            dictionary_text: "Inkwell, BalaXDA".into(),
            ..Settings::default()
        };
        settings.custom_commands.push(WritingAction::custom(
            "Shorten",
            "Shorten it",
            crate::actions::ActionKind::Inline,
        ));
        save_settings(&path, &settings).unwrap();
        let loaded = load_settings(&path);
        assert_eq!(loaded, settings);
        assert_eq!(loaded.actions().last().unwrap().name, "Shorten");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn history_is_capped_and_cleared() {
        let dir = std::env::temp_dir().join(format!("inkwell-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("history.json");
        let mut store = HistoryStore::new(&path);
        for i in 0..60 {
            store.add(HistoryEntry::new("Proofread", "a", &i.to_string()));
        }
        assert_eq!(store.entries.len(), HistoryStore::LIMIT);
        let reloaded = HistoryStore::new(&path);
        assert_eq!(reloaded.entries.len(), HistoryStore::LIMIT);
        assert_eq!(reloaded.entries.first().unwrap().result, "59");
        assert_eq!(reloaded.entries.last().unwrap().result, "10");
        assert!(!reloaded.entries.first().unwrap().id.is_empty());
        assert!(reloaded.entries.first().unwrap().date > 0);
        store.clear();
        assert!(store.entries.is_empty());
        assert!(!path.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn gemini_model_prefers_choice_then_auto_then_fallback() {
        let mut settings = Settings::default();
        assert_eq!(settings.gemini_model(), crate::providers_fallback_model());
        settings.auto_model = " gemini-3.5-flash-lite ".into();
        assert_eq!(settings.gemini_model(), "gemini-3.5-flash-lite");
        settings.model_choice = " gemini-4.0-pro ".into();
        assert_eq!(settings.gemini_model(), "gemini-4.0-pro");
        settings.model_choice = "   ".into();
        assert_eq!(settings.gemini_model(), "gemini-3.5-flash-lite");
    }

    #[test]
    fn tone_lookup_ignores_case_and_provider_flag() {
        let mut settings = Settings::default();
        assert!(!settings.use_ollama());
        settings.provider = "ollama".into();
        assert!(settings.use_ollama());
        settings.app_tones.push(AppTone {
            app_id: "com.Apple.Mail".into(),
            app_name: "Mail".into(),
            tone: "friendly".into(),
        });
        assert_eq!(settings.tone_for("com.apple.mail"), Some("friendly"));
        assert_eq!(settings.tone_for("COM.APPLE.MAIL"), Some("friendly"));
        assert_eq!(settings.tone_for("com.other.app"), None);
    }

    #[test]
    fn corrupt_or_missing_settings_fall_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("inkwell-test-{}", uuid::Uuid::new_v4()));
        let nested = dir.join("a").join("b").join("settings.json");
        assert_eq!(load_settings(&nested), Settings::default());
        fs::create_dir_all(nested.parent().unwrap()).unwrap();
        fs::write(nested.with_file_name("broken.json"), b"{ not json").unwrap();
        assert_eq!(
            load_settings(&nested.with_file_name("broken.json")),
            Settings::default()
        );
        fs::write(nested.with_file_name("array.json"), b"[]").unwrap();
        assert_eq!(
            load_settings(&nested.with_file_name("array.json")),
            Settings::default()
        );
        save_settings(&nested, &Settings::default()).unwrap();
        assert!(nested.exists());
        assert!(!nested.with_extension("json.tmp").exists());
        // Unknown fields from newer builds don't break loading.
        let data = fs::read_to_string(&nested).unwrap();
        let patched = data.replacen("{", "{\n  \"futureField\": true,", 1);
        fs::write(&nested, patched).unwrap();
        assert_eq!(load_settings(&nested), Settings::default());
        // Saving creates missing parent folders.
        let fresh = dir.join("new").join("folder").join("settings.json");
        save_settings(&fresh, &Settings::default()).unwrap();
        assert_eq!(load_settings(&fresh), Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn custom_commands_are_always_treated_as_custom_in_action_list() {
        let mut command =
            WritingAction::custom("Shorten", "Shorten it", crate::actions::ActionKind::Inline);
        command.is_built_in = true;
        let mut settings = Settings::default();
        settings.custom_commands.push(command);
        let actions = settings.actions();
        assert_eq!(actions.len(), 12);
        let last = actions.last().unwrap();
        assert_eq!(last.name, "Shorten");
        assert!(!last.is_built_in);
    }
}
