use pulldown_cmark::{Event, Options, Parser, html};

/// Renders Markdown as sanitized HTML for the chat and result views.
/// Raw HTML from the model is dropped rather than passed through.
pub fn render(text: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(text, options);
    let events: Vec<Event> = parser
        .filter(|event| !matches!(event, Event::Html(_) | Event::InlineHtml(_)))
        .collect();
    let mut output = String::new();
    html::push_html(&mut output, events.into_iter());
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_headings_lists_and_bold() {
        let html = render("# Title\n\n- one\n- **two**\n");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<li>one</li>"));
        assert!(html.contains("<strong>two</strong>"));
    }

    #[test]
    fn renders_tables_and_code() {
        let html = render("| A | B |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```");
        assert!(html.contains("<table>"));
        assert!(html.contains("<td>1</td>"));
        assert!(html.contains("language-rust"));
    }

    #[test]
    fn drops_raw_html() {
        let html = render("Hello <script>alert(1)</script><b>raw</b> **safe**");
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<b>raw</b>"));
        assert!(html.contains("<strong>safe</strong>"));
    }

    #[test]
    fn renders_quotes_strikethrough_and_task_lists() {
        let html = render("> quoted **text**\n\n~~old~~\n\n- [x] done\n- [ ] todo");
        assert!(html.contains("<blockquote>"));
        assert!(html.contains("<del>old</del>"));
        assert!(html.contains("type=\"checkbox\""));
        assert!(html.contains("checked"));
    }

    #[test]
    fn empty_and_plain_text_render_without_panicking() {
        assert_eq!(render(""), "");
        assert_eq!(render("just words"), "<p>just words</p>\n");
        // Inline HTML is dropped while its Markdown neighbors remain.
        let html = render("a <span onclick=\"x\">b</span> *c*");
        assert!(!html.contains("span") && !html.contains("onclick"));
        assert!(html.contains("<em>c</em>"));
    }
}
