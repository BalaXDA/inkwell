use serde::Serialize;
use similar::{ChangeTag, TextDiff};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffKind {
    Same,
    Removed,
    Added,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiffSegment {
    pub kind: DiffKind,
    pub text: String,
}

/// Splits into words, whitespace runs and single punctuation marks.
pub fn tokens(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut current_class = 0u8; // 1 word, 2 whitespace, 0 punctuation
    for character in text.chars() {
        let is_word = character.is_alphanumeric() || character == '\'' || character == '’';
        let kind = if is_word {
            1
        } else if character.is_whitespace() {
            2
        } else {
            0
        };
        if (kind != current_class || kind == 0) && !current.is_empty() {
            result.push(std::mem::take(&mut current));
        }
        current.push(character);
        current_class = kind;
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

/// Word-level differences between two texts.
pub fn segments(original: &str, edited: &str) -> Vec<DiffSegment> {
    let old = tokens(original);
    let new = tokens(edited);
    let old_refs: Vec<&str> = old.iter().map(String::as_str).collect();
    let new_refs: Vec<&str> = new.iter().map(String::as_str).collect();
    let diff = TextDiff::from_slices(&old_refs, &new_refs);
    let mut result: Vec<DiffSegment> = Vec::new();
    let mut append = |kind: DiffKind, text: &str| {
        if text.is_empty() {
            return;
        }
        if let Some(last) = result.last_mut()
            && last.kind == kind
        {
            last.text.push_str(text);
            return;
        }
        result.push(DiffSegment {
            kind,
            text: text.to_string(),
        });
    };
    for change in diff.iter_all_changes() {
        let kind = match change.tag() {
            ChangeTag::Equal => DiffKind::Same,
            ChangeTag::Delete => DiffKind::Removed,
            ChangeTag::Insert => DiffKind::Added,
        };
        append(kind, change.value());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(segments: &[DiffSegment]) -> Vec<(DiffKind, &str)> {
        segments.iter().map(|s| (s.kind, s.text.as_str())).collect()
    }

    #[test]
    fn tokenizes_words_whitespace_and_punctuation() {
        assert_eq!(
            tokens("I have two cats."),
            vec!["I", " ", "have", " ", "two", " ", "cats", "."]
        );
        assert_eq!(tokens("don't"), vec!["don't"]);
        assert_eq!(tokens("a—b"), vec!["a", "—", "b"]);
    }

    #[test]
    fn marks_changed_words() {
        let result = segments("See teh docs now", "See the docs now");
        let flat_result = flat(&result);
        assert!(
            flat_result
                .iter()
                .any(|(kind, text)| *kind == DiffKind::Same && text.starts_with("See"))
        );
        assert!(flat_result.contains(&(DiffKind::Removed, "teh")));
        assert!(flat_result.contains(&(DiffKind::Added, "the")));
        assert!(
            flat_result
                .iter()
                .any(|(kind, text)| *kind == DiffKind::Same && text.ends_with("docs now"))
        );
    }

    #[test]
    fn identical_text_is_one_same_segment() {
        assert_eq!(
            flat(&segments("same text", "same text")),
            vec![(DiffKind::Same, "same text")]
        );
    }

    #[test]
    fn handles_empty_and_fully_rewritten_text() {
        let rewritten = segments("a b", "x y");
        // Non-added segments rebuild the original, non-removed the edit,
        // even when only the words (and the shared space) survive.
        let original: String = rewritten
            .iter()
            .filter(|s| s.kind != DiffKind::Added)
            .map(|s| s.text.as_str())
            .collect();
        let edited: String = rewritten
            .iter()
            .filter(|s| s.kind != DiffKind::Removed)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(original, "a b");
        assert_eq!(edited, "x y");
        assert!(
            !rewritten
                .iter()
                .any(|s| s.kind == DiffKind::Same && s.text.chars().any(char::is_alphanumeric))
        );
        assert_eq!(flat(&segments("", "new")), vec![(DiffKind::Added, "new")]);
        assert_eq!(flat(&segments("old", "")), vec![(DiffKind::Removed, "old")]);
        assert!(segments("", "").is_empty());
        assert_eq!(tokens(""), Vec::<String>::new());
    }

    #[test]
    fn inserted_words_sit_between_unchanged_ones() {
        let result = segments("I have cats", "I have two cats");
        assert!(
            result
                .iter()
                .any(|s| s.kind == DiffKind::Added && s.text.trim() == "two")
        );
        assert!(
            result
                .iter()
                .any(|s| s.kind == DiffKind::Same && s.text.contains("have"))
        );
        assert!(
            result
                .iter()
                .any(|s| s.kind == DiffKind::Same && s.text.contains("cats"))
        );
        // Joining the same and added segments rebuilds the edited text.
        let rebuilt: String = result
            .iter()
            .filter(|s| s.kind != DiffKind::Removed)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(rebuilt, "I have two cats");
    }
}
