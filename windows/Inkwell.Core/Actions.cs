namespace Inkwell.Core;

public enum ActionKind { Inline, Summary }

public record WritingAction(string Id, string Name, string Instruction, ActionKind Kind, bool BuiltIn = false);

public static class Actions
{
    public const string Proofread = "builtin.proofread";
    public const string Options = "builtin.options";
    public const string TranslateId = "builtin.translate";

    public static readonly string[] Languages =
    [
        "English", "Hindi", "Spanish", "French", "German", "Portuguese", "Italian", "Japanese",
        "Korean", "Chinese (Simplified)", "Arabic", "Russian", "Bengali", "Tamil", "Telugu", "Marathi"
    ];

    private static WritingAction Inline(string id, string name, string instruction) =>
        new("builtin." + id, name, instruction, ActionKind.Inline, true);

    private static WritingAction Summary(string id, string name, string instruction) =>
        new("builtin." + id, name, instruction, ActionKind.Summary, true);

    public static WritingAction Translate(string language) => Inline("translate", $"Translate to {language}",
        $"Translate the text into {language}. This changes the language; keep the meaning, tone and line breaks.");

    public static List<WritingAction> All(string language, IEnumerable<WritingAction> custom) =>
    [
        Inline("proofread", "Proofread", "Proofread the text: fix spelling, grammar, punctuation, and capitalization errors. Keep the author's meaning, tone, and style intact and make no unnecessary changes."),
        Inline("rewrite", "Rewrite", "Rewrite the text to improve clarity, flow, and word choice while preserving its meaning, tone, and level of detail."),
        Inline("concise", "Concise", "Make the text more concise: remove filler and redundancy, tighten the phrasing, and keep every important point and the original tone."),
        Inline("friendly", "Friendly", "Rewrite the text in a warm, friendly, and approachable tone while keeping its meaning."),
        Inline("professional", "Professional", "Rewrite the text in a clear, polished, and professional tone while keeping its meaning. Remove slang and casual phrasing."),
        Inline("options", "3 Options", "Write three different improved versions of the text, keeping its meaning. Separate the versions with a line containing only ---. Do not number or label them."),
        Translate(language),
        Summary("summarize", "Summarize", "Summarize the content clearly and concisely, capturing the main ideas and the most important supporting details."),
        Summary("keypoints", "Key Points", "Extract the key points from the content as a concise Markdown bulleted list."),
        Summary("table", "Table", "Convert the content into a clear Markdown table with a header row and concise cells."),
        Summary("reply", "Draft Reply", "The content is a message the user received. Draft a reply to it in the same language and a matching tone. Output only the reply. Do not invent facts, dates or commitments; use a [placeholder] where the user must decide."),
        .. custom
    ];
}

public static class Prompts
{
    public const string InlineSystem = """
        You are Inkwell, an expert editor built into the user's apps. You receive an instruction and a passage of text. Apply the instruction to the passage and reply with only the resulting text.

        Rules:
        - Output only the final text. No preamble, explanations, notes, markdown code fences, or surrounding quotation marks.
        - Preserve the passage's language, line breaks, and paragraph breaks unless the instruction says otherwise.
        - Keep the result usable as plain text.
        """;

    public const string SummarySystem = "You are Inkwell, a thoughtful assistant that distills content. Follow the user's formatting instructions exactly. Answer follow-up questions directly and concisely, using the original content as context.";
    public const string ChatSystem = "You are Inkwell, a concise and helpful writing assistant. Answer clearly and directly.";

    private static string Quote(string text) => "\"\"\"\n" + text + "\n\"\"\"";

    public static string InlineInput(string instruction, string text) =>
        $"Instruction: {instruction.Trim()}\n\nText:\n{Quote(text)}";

    public static string SummaryInput(string instruction, string text) =>
        $"{instruction.Trim()}\n\nContent:\n{Quote(text)}";

    public static string ExplainInput(string original, string result) =>
        $"Explain briefly, as a bulleted list, what changed between the original and the revised text and why.\n\nOriginal:\n{Quote(original)}\n\nRevised:\n{Quote(result)}";

    public static string System(IReadOnlyCollection<string> dictionary, string? tone, WritingAction action)
    {
        var result = InlineSystem;
        if (dictionary.Count > 0)
            result += $"\n\nKeep these names and terms spelled exactly as written: {string.Join(", ", dictionary)}.";
        // Proofreading and translating must not change the author's tone.
        if (!string.IsNullOrWhiteSpace(tone) && action.Id is not (Actions.Proofread or Actions.TranslateId))
            result += $"\n\nUnless the instruction asks for a different tone, write in this tone: {tone.Trim()}";
        return result;
    }

    public static List<string> ParseOptions(string text) =>
        System_Split(text).Where(part => part.Length > 0).ToList();

    private static IEnumerable<string> System_Split(string text)
    {
        var current = new List<string>();
        foreach (var line in text.Split('\n'))
        {
            if (line.Trim() == "---")
            {
                yield return string.Join('\n', current).Trim();
                current.Clear();
            }
            else current.Add(line);
        }
        yield return string.Join('\n', current).Trim();
    }
}
