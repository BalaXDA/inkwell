use crate::actions::{ActionKind, OPTIONS_ACTION_ID, TRANSLATE_ACTION_ID, WritingAction};

/// Builds the instructions and inputs sent to the model.
pub const INLINE_SYSTEM_INSTRUCTION: &str = "You are Inkwell, an expert editor built into the user's apps. You receive an instruction and a passage of text. Apply the instruction to the passage and reply with only the resulting text.

Rules:
- Output only the final text. No preamble, explanations, notes, markdown code fences, or surrounding quotation marks.
- Preserve the passage's language, line breaks, and paragraph breaks unless the instruction says otherwise.
- Keep the result usable as plain text.";

pub const SUMMARY_SYSTEM_INSTRUCTION: &str = "You are Inkwell, a thoughtful assistant that distills content. Follow the user's formatting instructions exactly. When the user asks follow-up questions, answer them directly and concisely, using the original content for context and understanding. Use Markdown for structure when it helps readability.";

pub const CHAT_SYSTEM_INSTRUCTION: &str = "You are Inkwell, a concise and helpful writing assistant. Answer clearly and directly. Use Markdown for structure when it helps readability.";

/// User input for an inline edit: the instruction followed by the passage.
pub fn inline_input(instruction: &str, text: &str) -> String {
    let clean = instruction.trim();
    format!("Instruction: {clean}\n\nText:\n\"\"\"\n{text}\n\"\"\"")
}

/// User input for a summary request: the instruction followed by the content.
pub fn summary_input(instruction: &str, text: &str) -> String {
    let clean = instruction.trim();
    format!("{clean}\n\nContent:\n\"\"\"\n{text}\n\"\"\"")
}

pub fn prompt_for(action: &WritingAction, selected_text: &str) -> String {
    match action.kind {
        ActionKind::Inline => inline_input(&action.instruction, selected_text),
        ActionKind::Summary => summary_input(&action.instruction, selected_text),
    }
}

/// A short label for a summary request in the chat transcript, so the source
/// text is not shown as a chat bubble.
pub fn summary_display_text(action: &WritingAction, selected_text: &str) -> String {
    match action.id.as_str() {
        "builtin.summarize" => "Summarize the selected text".to_string(),
        "builtin.keypoints" => "Extract key points from the selected text".to_string(),
        "builtin.reply" => "Draft a reply to the selected message".to_string(),
        "builtin.table" => "Turn the selected text into a table".to_string(),
        _ => format!("{} — {}", action.name, snippet(selected_text, 70)),
    }
}

/// Collapses whitespace and truncates for display.
pub fn snippet(text: &str, limit: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = collapsed.chars().count();
    if count <= limit {
        return collapsed;
    }
    let prefix: String = collapsed.chars().take(limit).collect();
    format!("{}…", prefix.trim_end())
}

/// Splits the dictionary into words; accepts commas and newlines.
pub fn dictionary_words(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(|word| word.trim().to_string())
        .filter(|word| !word.is_empty())
        .collect()
}

/// The inline system instruction plus the user's dictionary and app tone.
pub fn inline_system(dictionary: &[String], tone: Option<&str>, action: &WritingAction) -> String {
    let mut result = INLINE_SYSTEM_INSTRUCTION.to_string();
    let words: Vec<&str> = dictionary
        .iter()
        .map(|word| word.trim())
        .filter(|word| !word.is_empty())
        .collect();
    if !words.is_empty() {
        result.push_str(&format!(
            "\n\nKeep these names and terms spelled exactly as written: {}.",
            words.join(", ")
        ));
    }
    // Proofreading and translating must not change the author's tone.
    let keeps_tone = action.id == "builtin.proofread" || action.id == TRANSLATE_ACTION_ID;
    if let Some(tone) = tone.map(str::trim).filter(|tone| !tone.is_empty())
        && !keeps_tone
    {
        result.push_str(&format!(
            "\n\nUnless the instruction asks for a different tone, write in this tone: {tone}"
        ));
    }
    result
}

pub fn explain_input(original: &str, result: &str) -> String {
    format!(
        "Explain briefly, as a Markdown bulleted list, what changed between the original and the revised text and why.\n\nOriginal:\n\"\"\"\n{original}\n\"\"\"\n\nRevised:\n\"\"\"\n{result}\n\"\"\""
    )
}

/// Splits a 3 Options reply on lines containing only `---`.
pub fn parse_options(text: &str) -> Vec<String> {
    let mut options: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let flush = |current: &mut Vec<&str>, options: &mut Vec<String>| {
        let joined = current.join("\n");
        let trimmed = joined.trim();
        if !trimmed.is_empty() {
            options.push(trimmed.to_string());
        }
        current.clear();
    };
    for line in text.split('\n') {
        if line.trim() == "---" {
            flush(&mut current, &mut options);
        } else {
            current.push(line);
        }
    }
    flush(&mut current, &mut options);
    if options.is_empty() && !text.trim().is_empty() {
        return vec![text.trim().to_string()];
    }
    let _ = OPTIONS_ACTION_ID;
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{built_in_actions, translate_action};

    #[test]
    fn inline_input_wraps_text() {
        assert_eq!(
            inline_input(" Fix grammar ", "hello"),
            "Instruction: Fix grammar\n\nText:\n\"\"\"\nhello\n\"\"\""
        );
    }

    #[test]
    fn options_split_on_separator_lines() {
        let parsed = parse_options("One\nline\n---\nTwo\n --- \nThree\n");
        assert_eq!(parsed, vec!["One\nline", "Two", "Three"]);
    }

    #[test]
    fn options_without_separator_is_one_option() {
        assert_eq!(parse_options("Only one"), vec!["Only one"]);
        assert!(parse_options("  ").is_empty());
    }

    #[test]
    fn dictionary_keeps_terms_and_tone_rules() {
        let words = dictionary_words("Inkwell, BalaXDA\n  Rust ,, ");
        assert_eq!(words, vec!["Inkwell", "BalaXDA", "Rust"]);
        let proofread = built_in_actions()
            .into_iter()
            .find(|a| a.id == "builtin.proofread")
            .unwrap();
        assert!(!inline_system(&words, Some("casual"), &proofread).contains("write in this tone"));
        let rewrite = built_in_actions()
            .into_iter()
            .find(|a| a.id == "builtin.rewrite")
            .unwrap();
        let system = inline_system(&words, Some("casual"), &rewrite);
        assert!(system.contains("Inkwell, BalaXDA, Rust"));
        assert!(system.contains("write in this tone: casual"));
        let translate = translate_action("French");
        assert!(!inline_system(&words, Some("casual"), &translate).contains("write in this tone"));
    }

    #[test]
    fn snippets_collapse_and_truncate() {
        assert_eq!(snippet(" hello   world\n", 20), "hello world");
        assert_eq!(snippet("abcdefghij", 5), "abcde…");
        // Trims trailing whitespace before the ellipsis and counts characters
        // rather than bytes.
        assert_eq!(snippet("ab   cd", 3), "ab…");
        assert_eq!(snippet("café au lait", 5), "café…");
        assert_eq!(snippet("short", 99), "short");
    }

    #[test]
    fn summary_input_and_prompt_for_pick_the_right_format() {
        assert_eq!(
            summary_input("  Summarize this. ", "abc"),
            "Summarize this.\n\nContent:\n\"\"\"\nabc\n\"\"\""
        );
        let inline = built_in_actions()
            .into_iter()
            .find(|a| a.id == "builtin.rewrite")
            .unwrap();
        assert!(prompt_for(&inline, "body").starts_with("Instruction: "));
        let summary = built_in_actions()
            .into_iter()
            .find(|a| a.id == "builtin.summarize")
            .unwrap();
        assert!(prompt_for(&summary, "body").starts_with("Summarize the content"));
    }

    #[test]
    fn summary_display_text_uses_labels_for_built_ins_and_snippets_custom() {
        for (id, label) in [
            ("builtin.summarize", "Summarize the selected text"),
            (
                "builtin.keypoints",
                "Extract key points from the selected text",
            ),
            ("builtin.reply", "Draft a reply to the selected message"),
            ("builtin.table", "Turn the selected text into a table"),
        ] {
            let action = built_in_actions().into_iter().find(|a| a.id == id).unwrap();
            assert_eq!(summary_display_text(&action, "ignored source"), label);
        }
        let custom =
            WritingAction::custom("Minutes", "Write meeting minutes.", ActionKind::Summary);
        assert_eq!(
            summary_display_text(&custom, "one   two\nthree"),
            "Minutes — one two three"
        );
        let long = "word ".repeat(30);
        let shown = summary_display_text(&custom, &long);
        assert!(shown.starts_with("Minutes — "));
        assert!(shown.ends_with('…'));
        assert!(shown.chars().count() <= "Minutes — ".chars().count() + 70);
    }

    #[test]
    fn explain_input_contains_original_and_revised() {
        let input = explain_input("before", "after");
        assert!(input.starts_with("Explain briefly"));
        assert!(input.contains("Original:\n\"\"\"\nbefore\n\"\"\""));
        assert!(input.contains("Revised:\n\"\"\"\nafter\n\"\"\""));
    }

    #[test]
    fn inline_system_skips_empty_dictionary_and_tone() {
        let rewrite = built_in_actions()
            .into_iter()
            .find(|a| a.id == "builtin.rewrite")
            .unwrap();
        let system = inline_system(&[" ".into(), String::new()], Some("   "), &rewrite);
        assert_eq!(system, INLINE_SYSTEM_INSTRUCTION);
        let with_terms = inline_system(&[" Inkwell ".into(), "Rust".into()], None, &rewrite);
        assert!(
            with_terms
                .contains("Keep these names and terms spelled exactly as written: Inkwell, Rust.")
        );
        assert!(!with_terms.contains("write in this tone"));
    }
}
