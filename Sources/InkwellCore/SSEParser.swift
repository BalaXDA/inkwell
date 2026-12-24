import Foundation

/// A single Server-Sent Event.
public struct SSEEvent: Equatable, Sendable {
    public var event: String?
    public var data: String

    public init(event: String? = nil, data: String) {
        self.event = event
        self.data = data
    }
}

/// Incremental parser for `text/event-stream` responses.
///
/// Feed it one line at a time (without line endings). It returns an event when a
/// blank line terminates the current event block.
public struct SSEParser: Sendable {
    private var eventName: String?
    private var dataLines: [String] = []

    public init() {}

    public mutating func consume(line: String) -> SSEEvent? {
        if line.isEmpty {
            return flush()
        }
        if line.hasPrefix(":") {
            return nil // comment / keep-alive
        }

        let field: String
        let rawValue: String
        if let colon = line.firstIndex(of: ":") {
            field = String(line[..<colon])
            var value = String(line[line.index(after: colon)...])
            if value.hasPrefix(" ") { value.removeFirst() }
            rawValue = value
        } else {
            field = line
            rawValue = ""
        }

        switch field {
        case "event":
            eventName = rawValue
        case "data":
            dataLines.append(rawValue)
        default:
            break
        }
        return nil
    }

    /// Flushes any pending event at end of stream.
    public mutating func finish() -> SSEEvent? {
        flush()
    }

    private mutating func flush() -> SSEEvent? {
        defer {
            eventName = nil
            dataLines = []
        }
        guard !dataLines.isEmpty else { return nil }
        return SSEEvent(event: eventName, data: dataLines.joined(separator: "\n"))
    }
}
