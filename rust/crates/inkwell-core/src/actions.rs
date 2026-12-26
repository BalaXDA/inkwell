use serde::{Deserialize, Serialize};

/// How an action's result is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    /// The result replaces the selected text.
    Inline,
    /// The result opens in a window with follow-up chat.
    Summary,
}

/// A writing action: either built-in or a user-defined custom command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingAction {
    pub id: String,
    pub name: String,
    pub instruction: String,
    pub kind: ActionKind,
    #[serde(default)]
    pub is_built_in: bool,
}

impl WritingAction {
    pub fn custom(
        name: impl Into<String>,
        instruction: impl Into<String>,
        kind: ActionKind,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            instruction: instruction.into(),
            kind,
            is_built_in: false,
        }
    }
}

pub const OPTIONS_ACTION_ID: &str = "builtin.options";
pub const TRANSLATE_ACTION_ID: &str = "builtin.translate";

fn builtin(id: &str, name: &str, instruction: &str, kind: ActionKind) -> WritingAction {
    WritingAction {
        id: id.to_string(),
        name: name.to_string(),
        instruction: instruction.to_string(),
        kind,
        is_built_in: true,
    }
}

/// The actions that ship with Inkwell.
pub fn built_in_inline() -> Vec<WritingAction> {
    vec![
        builtin(
            "builtin.proofread",
            "Proofread",
            "Proofread the text: fix spelling, grammar, punctuation, and capitalization errors. Keep the author's meaning, tone, and style intact and make no unnecessary changes.",
            ActionKind::Inline,
        ),
        builtin(
            "builtin.rewrite",
            "Rewrite",
            "Rewrite the text to improve clarity, flow, and word choice while preserving its meaning, tone, and level of detail.",
            ActionKind::Inline,
        ),
        builtin(
            "builtin.concise",
            "Concise",
            "Make the text more concise: remove filler and redundancy, tighten the phrasing, and keep every important point and the original tone.",
            ActionKind::Inline,
        ),
        builtin(
            "builtin.friendly",
            "Friendly",
            "Rewrite the text in a warm, friendly, and approachable tone while keeping its meaning.",
            ActionKind::Inline,
        ),
        builtin(
            "builtin.professional",
            "Professional",
            "Rewrite the text in a clear, polished, and professional tone while keeping its meaning. Remove slang and casual phrasing.",
            ActionKind::Inline,
        ),
        builtin(
            OPTIONS_ACTION_ID,
            "3 Options",
            "Write three different improved versions of the text, keeping its meaning. Separate the versions with a line containing only ---. Do not number or label them.",
            ActionKind::Inline,
        ),
    ]
}

pub fn built_in_summary() -> Vec<WritingAction> {
    vec![
        builtin(
            "builtin.summarize",
            "Summarize",
            "Summarize the content clearly and concisely, capturing the main ideas and the most important supporting details.",
            ActionKind::Summary,
        ),
        builtin(
            "builtin.keypoints",
            "Key Points",
            "Extract the key points from the content as a concise Markdown bulleted list. Each bullet should be a short, self-contained takeaway.",
            ActionKind::Summary,
        ),
        builtin(
            "builtin.table",
            "Table",
            "Convert the content into a clear, well-structured Markdown table with a header row and concise cells. Choose columns that best organize the information.",
            ActionKind::Summary,
        ),
        builtin(
            "builtin.reply",
            "Draft Reply",
            "The content is a message the user received. Draft a reply to it in the same language and a matching tone. Output only the reply. Do not invent facts, dates or commitments; use a [placeholder] where the user must decide.",
            ActionKind::Summary,
        ),
    ]
}

pub fn built_in_actions() -> Vec<WritingAction> {
    let mut all = built_in_inline();
    all.extend(built_in_summary());
    all
}

pub const TRANSLATION_LANGUAGES: [&str; 16] = [
    "English",
    "Hindi",
    "Spanish",
    "French",
    "German",
    "Portuguese",
    "Italian",
    "Japanese",
    "Korean",
    "Chinese (Simplified)",
    "Arabic",
    "Russian",
    "Bengali",
    "Tamil",
    "Telugu",
    "Marathi",
];

pub fn translation_languages() -> Vec<String> {
    TRANSLATION_LANGUAGES
        .iter()
        .map(|s| s.to_string())
        .collect()
}

pub fn translate_action(language: &str) -> WritingAction {
    builtin(
        TRANSLATE_ACTION_ID,
        &format!("Translate to {language}"),
        &format!(
            "Translate the text into {language}. This changes the language; keep the meaning, tone and line breaks."
        ),
        ActionKind::Inline,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_ins_have_stable_order_kinds_and_unique_ids() {
        let inline = built_in_inline();
        let ids: Vec<&str> = inline.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "builtin.proofread",
                "builtin.rewrite",
                "builtin.concise",
                "builtin.friendly",
                "builtin.professional",
                OPTIONS_ACTION_ID,
            ]
        );
        assert!(
            inline
                .iter()
                .all(|action| action.kind == ActionKind::Inline && action.is_built_in)
        );
        let summary = built_in_summary();
        let ids: Vec<&str> = summary.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "builtin.summarize",
                "builtin.keypoints",
                "builtin.table",
                "builtin.reply"
            ]
        );
        assert!(
            summary
                .iter()
                .all(|action| action.kind == ActionKind::Summary && action.is_built_in)
        );
        let all = built_in_actions();
        assert_eq!(all.len(), 10);
        let mut unique: Vec<&str> = all.iter().map(|action| action.id.as_str()).collect();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 10);
        assert!(
            all.iter()
                .all(|action| !action.name.trim().is_empty()
                    && !action.instruction.trim().is_empty())
        );
    }

    #[test]
    fn translation_lists_sixteen_languages_and_builds_action() {
        let languages = translation_languages();
        assert_eq!(languages.len(), 16);
        assert_eq!(TRANSLATION_LANGUAGES[0], "English");
        let action = translate_action("French");
        assert_eq!(action.id, TRANSLATE_ACTION_ID);
        assert_eq!(action.name, "Translate to French");
        assert!(action.instruction.contains("into French"));
        assert_eq!(action.kind, ActionKind::Inline);
        assert!(action.is_built_in);
    }

    #[test]
    fn custom_action_serializes_with_frontend_keys_and_is_not_built_in() {
        let action = WritingAction::custom("Shorten", "Shorten the text.", ActionKind::Summary);
        assert!(!action.is_built_in);
        assert_eq!(action.id.len(), 36);
        assert_ne!(action.id, OPTIONS_ACTION_ID);
        let json = serde_json::to_value(&action).unwrap();
        assert_eq!(json["isBuiltIn"], false);
        assert_eq!(json["kind"], "summary");
        let parsed: WritingAction = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed, action);
        assert!(!json.to_string().contains("is_built_in"));
    }
}
