import Foundation

/// How an action's result is used.
public enum ActionKind: String, Codable, Sendable, CaseIterable {
    /// The result replaces the selected text.
    case inline
    /// The result opens in a window with follow-up chat.
    case summary
}

/// A writing action: either a built-in or a user-defined custom command.
public struct WritingAction: Identifiable, Codable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var symbol: String
    public var instruction: String
    public var kind: ActionKind
    public var isBuiltIn: Bool

    public init(
        id: String = UUID().uuidString,
        name: String,
        symbol: String = "wand.and.stars",
        instruction: String,
        kind: ActionKind,
        isBuiltIn: Bool = false
    ) {
        self.id = id
        self.name = name
        self.symbol = symbol
        self.instruction = instruction
        self.kind = kind
        self.isBuiltIn = isBuiltIn
    }
}

/// The actions that ship with Inkwell.
public enum BuiltInActions {
    public static let inline: [WritingAction] = [
        WritingAction(
            id: "builtin.proofread",
            name: "Proofread",
            symbol: "checkmark.seal",
            instruction: "Proofread the text: fix spelling, grammar, punctuation, and capitalization errors. Keep the author's meaning, tone, and style intact and make no unnecessary changes.",
            kind: .inline,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.rewrite",
            name: "Rewrite",
            symbol: "arrow.triangle.2.circlepath",
            instruction: "Rewrite the text to improve clarity, flow, and word choice while preserving its meaning, tone, and level of detail.",
            kind: .inline,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.concise",
            name: "Concise",
            symbol: "text.alignleft",
            instruction: "Make the text more concise: remove filler and redundancy, tighten the phrasing, and keep every important point and the original tone.",
            kind: .inline,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.friendly",
            name: "Friendly",
            symbol: "face.smiling",
            instruction: "Rewrite the text in a warm, friendly, and approachable tone while keeping its meaning.",
            kind: .inline,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.professional",
            name: "Professional",
            symbol: "briefcase",
            instruction: "Rewrite the text in a clear, polished, and professional tone while keeping its meaning. Remove slang and casual phrasing.",
            kind: .inline,
            isBuiltIn: true
        ),
        WritingAction(
            id: RewriteOptions.actionID,
            name: "3 Options",
            symbol: "square.stack",
            instruction: "Write three different improved versions of the text, keeping its meaning. Separate the versions with a line containing only ---. Do not number or label them.",
            kind: .inline,
            isBuiltIn: true
        )
    ]

    public static let summary: [WritingAction] = [
        WritingAction(
            id: "builtin.summarize",
            name: "Summarize",
            symbol: "text.justify",
            instruction: "Summarize the content clearly and concisely, capturing the main ideas and the most important supporting details.",
            kind: .summary,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.keypoints",
            name: "Key Points",
            symbol: "list.bullet",
            instruction: "Extract the key points from the content as a concise Markdown bulleted list. Each bullet should be a short, self-contained takeaway.",
            kind: .summary,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.table",
            name: "Table",
            symbol: "tablecells",
            instruction: "Convert the content into a clear, well-structured Markdown table with a header row and concise cells. Choose columns that best organize the information.",
            kind: .summary,
            isBuiltIn: true
        ),
        WritingAction(
            id: "builtin.reply",
            name: "Draft Reply",
            symbol: "arrowshape.turn.up.left",
            instruction: "The content is a message the user received. Draft a reply to it in the same language and a matching tone. Output only the reply. Do not invent facts, dates or commitments; use a [placeholder] where the user must decide.",
            kind: .summary,
            isBuiltIn: true
        )
    ]

    public static let all: [WritingAction] = inline + summary
}
