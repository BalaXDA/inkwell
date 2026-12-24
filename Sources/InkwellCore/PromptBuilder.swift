import Foundation

/// Builds the instructions and inputs sent to the model.
public enum PromptBuilder {
    public static let inlineSystemInstruction = """
    You are Inkwell, an expert editor built into the user's apps. You receive an instruction and a passage of text. Apply the instruction to the passage and reply with only the resulting text.

    Rules:
    - Output only the final text. No preamble, explanations, notes, markdown code fences, or surrounding quotation marks.
    - Preserve the passage's language, line breaks, and paragraph breaks unless the instruction says otherwise.
    - Keep the result usable as plain text.
    """

    public static let summarySystemInstruction = """
    You are Inkwell, a thoughtful assistant that distills content. Follow the user's formatting instructions exactly. When the user asks follow-up questions, answer them directly and concisely, using the original content for context and understanding. Use Markdown for structure when it helps readability.
    """

    public static let chatSystemInstruction = """
    You are Inkwell, a concise and helpful writing assistant. Answer clearly and directly. Use Markdown for structure when it helps readability.
    """

    /// User input for an inline edit: the instruction followed by the passage.
    public static func inlineInput(instruction: String, text: String) -> String {
        let cleanInstruction = instruction.trimmingCharacters(in: .whitespacesAndNewlines)
        return """
        Instruction: \(cleanInstruction)

        Text:
        \"\"\"
        \(text)
        \"\"\"
        """
    }

    /// User input for a summary request: the instruction followed by the content.
    public static func summaryInput(instruction: String, text: String) -> String {
        let cleanInstruction = instruction.trimmingCharacters(in: .whitespacesAndNewlines)
        return """
        \(cleanInstruction)

        Content:
        \"\"\"
        \(text)
        \"\"\"
        """
    }

    /// The first-turn input for any action applied to a selection.
    public static func prompt(for action: WritingAction, selectedText: String) -> String {
        switch action.kind {
        case .inline:
            return inlineInput(instruction: action.instruction, text: selectedText)
        case .summary:
            return summaryInput(instruction: action.instruction, text: selectedText)
        }
    }

    /// A short label describing a summary request in the chat transcript,
    /// so the full source text is not shown as a chat bubble.
    public static func summaryDisplayText(for action: WritingAction, selectedText: String) -> String {
        switch action.id {
        case "builtin.summarize":
            return "Summarize the selected text"
        case "builtin.keypoints":
            return "Extract key points from the selected text"
        case "builtin.reply":
            return "Draft a reply to the selected message"
        case "builtin.table":
            return "Turn the selected text into a table"
        default:
            return "\(action.name) — \(snippet(of: selectedText, limit: 70))"
        }
    }

    /// Collapses whitespace and truncates for display.
    public static func snippet(of text: String, limit: Int = 120) -> String {
        let collapsed = text
            .split(whereSeparator: { $0.isWhitespace })
            .joined(separator: " ")
        if collapsed.count <= limit { return collapsed }
        return String(collapsed.prefix(limit)).trimmingCharacters(in: .whitespaces) + "…"
    }
}
