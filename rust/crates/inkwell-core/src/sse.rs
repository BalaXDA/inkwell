/// A single Server-Sent Event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Incremental parser for `text/event-stream` responses.
///
/// Feed it one line at a time (without line endings). It returns an event when
/// a blank line terminates the current event block.
#[derive(Default)]
pub struct SseParser {
    event_name: Option<String>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn consume(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.flush();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, raw_value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "event" => self.event_name = Some(raw_value.to_string()),
            "data" => self.data_lines.push(raw_value.to_string()),
            _ => {}
        }
        None
    }

    /// Flushes any pending event at end of stream.
    pub fn finish(&mut self) -> Option<SseEvent> {
        self.flush()
    }

    fn flush(&mut self) -> Option<SseEvent> {
        let event = self.event_name.take();
        let data = std::mem::take(&mut self.data_lines);
        if data.is_empty() {
            return None;
        }
        Some(SseEvent {
            event,
            data: data.join("\n"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_blank_line_delimited_events() {
        let mut parser = SseParser::new();
        assert_eq!(parser.consume("event: step.delta"), None);
        assert_eq!(parser.consume("data: {\"a\":1}"), None);
        assert_eq!(
            parser.consume(""),
            Some(SseEvent {
                event: Some("step.delta".into()),
                data: "{\"a\":1}".into()
            })
        );
        assert_eq!(parser.consume(""), None);
    }

    #[test]
    fn joins_multiple_data_lines_and_ignores_comments() {
        let mut parser = SseParser::new();
        assert_eq!(parser.consume(": keep alive"), None);
        parser.consume("data: one");
        parser.consume("data:two");
        let event = parser.consume("").unwrap();
        assert_eq!(event.event, None);
        assert_eq!(event.data, "one\ntwo");
    }

    #[test]
    fn finish_flushes_last_event() {
        let mut parser = SseParser::new();
        parser.consume("data: tail");
        assert_eq!(parser.finish().unwrap().data, "tail");
        assert_eq!(parser.finish(), None);
    }

    #[test]
    fn ignores_events_without_data_and_resets_names() {
        let mut parser = SseParser::new();
        parser.consume("event: ping");
        assert_eq!(parser.consume(""), None);
        // The event name must not leak into the next event.
        parser.consume("data: value");
        let event = parser.consume("").unwrap();
        assert_eq!(event.event, None);
        assert_eq!(event.data, "value");
        // A field without a colon is kept with an empty value.
        assert_eq!(parser.consume("data"), None);
        assert_eq!(parser.consume("").unwrap().data, "");
        // Unknown fields and ids are ignored.
        assert_eq!(parser.consume("id: 7"), None);
        assert_eq!(parser.consume("retry: 1000"), None);
        assert_eq!(parser.finish(), None);
    }
}
