import Foundation

/// A parsed block-level Markdown element.
public struct MarkdownBlock: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case heading(level: Int, text: String)
        case paragraph(String)
        case bullet([String])
        case numbered([String])
        case code(language: String, code: String)
        case quote(String)
        case table(header: [String], rows: [[String]])
        case divider
    }

    public var kind: Kind

    public init(kind: Kind) {
        self.kind = kind
    }
}

/// A small block-level Markdown parser covering what LLM answers typically use:
/// headings, paragraphs, bullet/numbered lists, fenced code, quotes, tables and
/// horizontal rules. Inline styling is left to `AttributedString(markdown:)`.
public enum MarkdownParser {
    public static func parse(_ text: String) -> [MarkdownBlock] {
        let normalized = text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        let lines = normalized.components(separatedBy: "\n")
        var blocks: [MarkdownBlock] = []
        var i = 0

        while i < lines.count {
            let line = lines[i]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                i += 1
                continue
            }

            // Fenced code block
            if trimmed.hasPrefix("```") {
                let language = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                var codeLines: [String] = []
                i += 1
                while i < lines.count {
                    let candidate = lines[i].trimmingCharacters(in: .whitespaces)
                    if candidate.hasPrefix("```") {
                        i += 1
                        break
                    }
                    codeLines.append(lines[i])
                    i += 1
                }
                blocks.append(MarkdownBlock(kind: .code(language: language, code: codeLines.joined(separator: "\n"))))
                continue
            }

            // Heading
            if let heading = parseHeading(trimmed) {
                blocks.append(MarkdownBlock(kind: .heading(level: heading.level, text: heading.text)))
                i += 1
                continue
            }

            // Horizontal rule
            if isDivider(trimmed) {
                blocks.append(MarkdownBlock(kind: .divider))
                i += 1
                continue
            }

            // Table: header row followed by delimiter row
            if isTableStart(lines, at: i) {
                let header = splitRow(trimmed)
                var rows: [[String]] = []
                i += 2
                while i < lines.count {
                    let rowLine = lines[i].trimmingCharacters(in: .whitespaces)
                    if rowLine.isEmpty || !rowLine.contains("|") { break }
                    rows.append(splitRow(rowLine))
                    i += 1
                }
                blocks.append(MarkdownBlock(kind: .table(header: header, rows: rows)))
                continue
            }

            // Bullet list
            if bulletContent(line) != nil {
                var items: [String] = []
                while i < lines.count, let content = bulletContent(lines[i]) {
                    items.append(content)
                    i += 1
                }
                blocks.append(MarkdownBlock(kind: .bullet(items)))
                continue
            }

            // Numbered list
            if numberedContent(line) != nil {
                var items: [String] = []
                while i < lines.count, let content = numberedContent(lines[i]) {
                    items.append(content)
                    i += 1
                }
                blocks.append(MarkdownBlock(kind: .numbered(items)))
                continue
            }

            // Block quote
            if trimmed.hasPrefix(">") {
                var quoteLines: [String] = []
                while i < lines.count {
                    let quoteLine = lines[i].trimmingCharacters(in: .whitespaces)
                    guard quoteLine.hasPrefix(">") else { break }
                    var content = String(quoteLine.dropFirst())
                    if content.hasPrefix(" ") { content.removeFirst() }
                    quoteLines.append(content)
                    i += 1
                }
                blocks.append(MarkdownBlock(kind: .quote(quoteLines.joined(separator: "\n"))))
                continue
            }

            // Paragraph: gather until a blank line or the start of another block
            var paragraphLines: [String] = []
            while i < lines.count {
                let current = lines[i]
                let currentTrimmed = current.trimmingCharacters(in: .whitespaces)
                if currentTrimmed.isEmpty { break }
                if !paragraphLines.isEmpty {
                    let startsOtherBlock =
                        currentTrimmed.hasPrefix("```") ||
                        parseHeading(currentTrimmed) != nil ||
                        isDivider(currentTrimmed) ||
                        bulletContent(current) != nil ||
                        numberedContent(current) != nil ||
                        currentTrimmed.hasPrefix(">") ||
                        isTableStart(lines, at: i)
                    if startsOtherBlock { break }
                }
                paragraphLines.append(currentTrimmed)
                i += 1
            }
            if !paragraphLines.isEmpty {
                blocks.append(MarkdownBlock(kind: .paragraph(paragraphLines.joined(separator: " "))))
            } else {
                i += 1 // safety against a stalled loop
            }
        }
        return blocks
    }

    // MARK: - Helpers

    private static func parseHeading(_ trimmed: String) -> (level: Int, text: String)? {
        var level = 0
        var rest = trimmed[...]
        while rest.first == "#" && level < 7 {
            level += 1
            rest = rest.dropFirst()
        }
        guard level >= 1, level <= 6 else { return nil }
        guard let space = rest.first, space == " " || space == "\t" else { return nil }
        let text = rest.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return nil }
        return (level, text)
    }

    private static func isDivider(_ trimmed: String) -> Bool {
        let compact = trimmed.filter { $0 != " " && $0 != "\t" }
        guard compact.count >= 3, let first = compact.first, first == "-" || first == "*" || first == "_" else {
            return false
        }
        return compact.allSatisfy { $0 == first }
    }

    private static func bulletContent(_ line: String) -> String? {
        let stripped = line.drop(while: { $0 == " " || $0 == "\t" })
        guard let first = stripped.first, first == "-" || first == "*" || first == "+" else { return nil }
        let afterMarker = stripped.dropFirst()
        guard let space = afterMarker.first, space == " " || space == "\t" else { return nil }
        let content = afterMarker.drop(while: { $0 == " " || $0 == "\t" })
        guard !content.isEmpty else { return nil }
        return String(content)
    }

    private static func numberedContent(_ line: String) -> String? {
        let stripped = line.drop(while: { $0 == " " || $0 == "\t" })
        var digits = ""
        var rest = stripped[...]
        while let ch = rest.first, ch.isNumber {
            digits.append(ch)
            rest = rest.dropFirst()
        }
        guard !digits.isEmpty, Int(digits) != nil else { return nil }
        guard let separator = rest.first, separator == "." || separator == ")" else { return nil }
        rest = rest.dropFirst()
        guard let space = rest.first, space == " " || space == "\t" else { return nil }
        let content = rest.drop(while: { $0 == " " || $0 == "\t" })
        guard !content.isEmpty else { return nil }
        return String(content)
    }

    private static func isTableStart(_ lines: [String], at index: Int) -> Bool {
        guard lines[index].contains("|"), index + 1 < lines.count else { return false }
        return isTableDelimiter(lines[index + 1])
    }

    private static func isTableDelimiter(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard trimmed.contains("|"), trimmed.contains("-") else { return false }
        let cells = splitRow(trimmed)
        guard !cells.isEmpty else { return false }
        return cells.allSatisfy { cell in
            var c = cell.trimmingCharacters(in: .whitespaces)
            if c.hasPrefix(":") { c.removeFirst() }
            if c.hasSuffix(":") { c.removeLast() }
            return !c.isEmpty && c.allSatisfy { $0 == "-" }
        }
    }

    private static func splitRow(_ line: String) -> [String] {
        let sentinel = "\u{0001}"
        var trimmed = line.trimmingCharacters(in: .whitespaces)
        if trimmed.hasPrefix("|") { trimmed.removeFirst() }
        if trimmed.hasSuffix("|") { trimmed.removeLast() }
        let protected = trimmed.replacingOccurrences(of: "\\|", with: sentinel)
        return protected.components(separatedBy: "|").map {
            $0.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: sentinel, with: "|")
        }
    }
}
