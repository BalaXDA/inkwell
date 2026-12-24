import Foundation

/// Word-level differences between two texts, and a way to carry rich-text
/// attributes from the original over to the edited text.
public enum TextDiff {
    public struct Segment: Equatable, Sendable {
        public enum Kind: Equatable, Sendable { case same, removed, added }
        public var kind: Kind
        public var text: String

        public init(_ kind: Kind, _ text: String) {
            self.kind = kind
            self.text = text
        }
    }

    /// Splits into words, whitespace runs and single punctuation marks.
    static func tokens(_ text: String) -> [String] {
        var result: [String] = []
        var current = ""
        var currentClass = 0 // 1 word, 2 whitespace
        for character in text {
            let isWord = character.isLetter || character.isNumber || character == "'" || character == "’"
            let kind = isWord ? 1 : (character.isWhitespace ? 2 : 0)
            if kind != currentClass || kind == 0 {
                if !current.isEmpty { result.append(current) }
                current = ""
            }
            current.append(character)
            currentClass = kind
        }
        if !current.isEmpty { result.append(current) }
        return result
    }

    public static func segments(from original: String, to edited: String) -> [Segment] {
        let old = tokens(original)
        let new = tokens(edited)
        var removed = Set<Int>()
        var added = Set<Int>()
        for change in new.difference(from: old) {
            switch change {
            case .remove(let offset, _, _): removed.insert(offset)
            case .insert(let offset, _, _): added.insert(offset)
            }
        }

        var result: [Segment] = []
        func append(_ kind: Segment.Kind, _ text: String) {
            if result.last?.kind == kind {
                result[result.count - 1].text += text
            } else {
                result.append(Segment(kind, text))
            }
        }
        var i = 0
        var j = 0
        while i < old.count || j < new.count {
            if i < old.count, removed.contains(i) {
                append(.removed, old[i])
                i += 1
            } else if j < new.count, added.contains(j) {
                append(.added, new[j])
                j += 1
            } else {
                append(.same, old[i])
                i += 1
                j += 1
            }
        }
        return result
    }

    /// Applies the edits to `original`, keeping formatting on unchanged words.
    /// Replaced words take the formatting of the words they replace.
    public static func applying(_ edited: String, to original: NSAttributedString) -> NSAttributedString {
        let output = NSMutableAttributedString()
        var location = 0
        var replaced: [NSAttributedString.Key: Any]?

        for segment in segments(from: original.string, to: edited) {
            let length = segment.text.utf16.count
            switch segment.kind {
            case .same:
                output.append(original.attributedSubstring(from: NSRange(location: location, length: length)))
                location += length
                replaced = nil
            case .removed:
                replaced = original.attributes(at: location, effectiveRange: nil)
                location += length
            case .added:
                var attributes = replaced ?? [:]
                if replaced == nil, original.length > 0 {
                    attributes = original.attributes(at: max(location - 1, 0), effectiveRange: nil)
                    attributes[.link] = nil
                }
                output.append(NSAttributedString(string: segment.text, attributes: attributes))
            }
        }
        return output
    }
}
