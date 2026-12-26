use std::sync::LazyLock;

use regex::Regex;

use crate::diff::{DiffKind, segments};

static PARTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->|<[^>]*>|[^<]+").unwrap());
static FORMATTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(b|strong|i|em|u|s|a|code|mark|sub|sup|h[1-6]|ul|ol)[\s>]|font-weight:\s*(bold|[6-9]00)|font-style:\s*italic").unwrap()
});
static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^</?(p|div|li|ul|ol|br|h[1-6]|tr|table|blockquote)[\s/>]").unwrap()
});
static HIDDEN_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^<(style|script)\b").unwrap());
static HIDDEN_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^</(style|script)\b").unwrap());
static TARGET_NEWLINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*").unwrap());

fn words(text: &str) -> Vec<String> {
    text.replace('\u{a0}', " ")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn encode(text: &str) -> String {
    html_escape::encode_text(text).into_owned()
}

/// Returns `fragment` with `edited` as its text, or None when there is no
/// formatting to keep or the HTML doesn't match the selected text.
pub fn apply(fragment: &str, selected: &str, edited: &str) -> Option<String> {
    if !FORMATTING.is_match(fragment) {
        return None;
    }
    let parts: Vec<&str> = PARTS.find_iter(fragment).map(|m| m.as_str()).collect();

    // Visible text and which part each character came from (-1 for a line break).
    let mut text: Vec<char> = Vec::new();
    let mut owner: Vec<i32> = Vec::new();
    let break_line = |text: &mut Vec<char>, owner: &mut Vec<i32>| {
        while text.last() == Some(&' ') {
            text.pop();
            owner.pop();
        }
        if !text.is_empty() && text.last() != Some(&'\n') {
            text.push('\n');
            owner.push(-1);
        }
    };

    let mut hidden = false;
    let mut preserved: Vec<bool> = vec![false; parts.len()];
    for (index, part) in parts.iter().enumerate() {
        if part.starts_with('<') {
            if HIDDEN_OPEN.is_match(part) {
                hidden = true;
            }
            if HIDDEN_CLOSE.is_match(part) {
                hidden = false;
            }
            if BLOCK.is_match(part) {
                break_line(&mut text, &mut owner);
            }
            continue;
        }
        if hidden {
            preserved[index] = true;
            continue;
        }
        for raw in html_escape::decode_html_entities(part).chars() {
            let character = if matches!(raw, ' ' | '\t' | '\r' | '\n') {
                ' '
            } else {
                raw
            };
            if character == ' '
                && (text.is_empty() || matches!(text.last(), Some(' ') | Some('\n')))
            {
                continue;
            }
            text.push(character);
            owner.push(index as i32);
        }
    }
    while matches!(text.last(), Some(' ') | Some('\n')) {
        text.pop();
        owner.pop();
    }

    let visible: String = text.iter().collect::<String>().replace('\u{a0}', " ");
    if words(&visible) != words(selected) {
        return None;
    }

    let normalized_edited = edited.replace("\r\n", "\n");
    let target = TARGET_NEWLINES
        .replace(normalized_edited.trim(), "\n")
        .into_owned();

    let mut output: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            if preserved[index] {
                part.to_string()
            } else {
                String::new()
            }
        })
        .collect();
    let mut position = 0usize;
    let mut replacing: i32 = -1;
    let mut dropped_break = false;
    let nearest = |position: usize, owner: &[i32]| -> i32 {
        if position > 0 {
            owner[..position]
                .iter()
                .rev()
                .copied()
                .find(|&o| o >= 0)
                .unwrap_or(-1)
        } else {
            owner.iter().copied().find(|&o| o >= 0).unwrap_or(-1)
        }
    };

    for segment in segments(&visible, &target) {
        if segment.kind == DiffKind::Added {
            let mut added = segment.text.clone();
            if dropped_break && let Some(index) = added.find('\n') {
                added.remove(index);
            }
            let into = if replacing >= 0 {
                replacing
            } else {
                nearest(position, &owner)
            };
            if into < 0 {
                return None;
            }
            let encoded = encode(&added).replace('\n', "<br>");
            output[into as usize].push_str(&encoded);
            continue;
        }
        replacing = -1;
        dropped_break = false;
        for character in segment.text.chars() {
            let from = owner[position];
            if segment.kind == DiffKind::Same && from >= 0 {
                output[from as usize].push_str(&encode(&character.to_string()));
            } else if segment.kind == DiffKind::Removed {
                if from < 0 {
                    dropped_break = true;
                } else if replacing < 0 {
                    replacing = from;
                }
            }
            position += 1;
        }
    }

    let mut result = String::new();
    for (index, part) in parts.iter().enumerate() {
        if part.starts_with('<') || preserved[index] {
            result.push_str(part);
        } else {
            result.push_str(&output[index]);
        }
    }
    Some(result)
}

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

/// The copied part of a Windows "HTML Format" clipboard value.
pub fn fragment(clipboard: &str) -> Option<&str> {
    let from = clipboard.find(START)?;
    let to = clipboard.find(END)?;
    if to > from {
        Some(&clipboard[from + START.len()..to])
    } else {
        None
    }
}

/// Wraps a fragment in the Windows "HTML Format" header, whose offsets are in UTF-8 bytes.
pub fn clipboard_value(fragment: &str) -> String {
    let prefix = format!("<html><body>{START}");
    let suffix = format!("{END}</body></html>");
    let zero_header = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    );
    let start_html = zero_header.len();
    let start_fragment = start_html + prefix.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + suffix.len();
    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    );
    format!("{header}{prefix}{fragment}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_bold_and_links() {
        assert_eq!(
            apply(
                r#"<p>See <b>teh</b> <a href="https://x.y">docs</a> now</p>"#,
                "See teh docs now",
                "See the docs now"
            )
            .unwrap(),
            r#"<p>See <b>the</b> <a href="https://x.y">docs</a> now</p>"#
        );
    }

    #[test]
    fn keeps_paragraphs() {
        assert_eq!(
            apply(
                "<p><i>I has</i> a cat.</p><p>It is &lt;big&gt;.</p>",
                "I has a cat.\r\n\r\nIt is <big>.",
                "I have a cat.\n\nIt is <big>."
            )
            .unwrap(),
            "<p><i>I have</i> a cat.</p><p>It is &lt;big&gt;.</p>"
        );
    }

    #[test]
    fn gives_up_when_plain_or_different() {
        assert!(apply("<p>plain</p>", "plain", "Plain").is_none());
        assert!(apply("<b>other</b>", "plain", "Plain").is_none());
    }

    #[test]
    fn clipboard_offsets_point_at_the_fragment() {
        let value = clipboard_value("<b>Héllo</b>");
        let bytes = value.as_bytes();
        let offset = |name: &str| -> usize {
            let marker = format!("{name}:");
            let start = value.find(&marker).unwrap() + marker.len();
            value[start..start + 10].parse().unwrap()
        };
        assert_eq!(
            &bytes[offset("StartFragment")..offset("EndFragment")],
            b"<b>H\xc3\xa9llo</b>"
        );
        assert_eq!(bytes.len(), offset("EndHTML"));
        assert_eq!(fragment(&value), Some("<b>Héllo</b>"));
    }

    #[test]
    fn keeps_bold_through_styles_and_hidden_blocks() {
        let html =
            "<style>p{color:red}</style><p><span style=\"font-weight: bold\">helo</span> world</p>";
        assert_eq!(
            apply(html, "helo world", "hello world").unwrap(),
            "<style>p{color:red}</style><p><span style=\"font-weight: bold\">hello</span> world</p>"
        );
    }

    #[test]
    fn encoded_entities_round_trip_without_double_escaping() {
        // `R&D <3` shows up as `R&amp;D &lt;3`; the original entities stay
        // intact and the new `>` is escaped once.
        let html = "<p><b>R&amp;D &lt;3</b> &amp; more</p>";
        assert_eq!(
            apply(html, "R&D <3 & more", "R&D >3 & more").unwrap(),
            "<p><b>R&amp;D &gt;3</b> &amp; more</p>"
        );
    }

    #[test]
    fn trimmed_or_reflowed_selections_still_match() {
        let html = "<p><b>one</b>   two</p>";
        assert_eq!(
            apply(html, "one\ntwo", "one\nthree").unwrap(),
            "<p><b>one</b><br>three</p>"
        );
        assert!(apply(html, "different words", "anything").is_none());
        assert!(apply("<p>no formatting</p>", "no formatting", "changed").is_none());
    }

    #[test]
    fn fragment_requires_markers_in_order() {
        assert_eq!(
            fragment("before<!--StartFragment-->x<!--EndFragment-->after"),
            Some("x")
        );
        assert_eq!(fragment("<!--EndFragment-->x<!--StartFragment-->"), None);
        assert_eq!(fragment("no markers"), None);
    }
}
