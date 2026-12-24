import Foundation

/// A writing tone applied to edits made in one app.
public struct AppTone: Codable, Equatable, Identifiable, Sendable {
    public var bundleID: String
    public var appName: String
    public var tone: String
    public var id: String { bundleID }

    public init(bundleID: String, appName: String, tone: String) {
        self.bundleID = bundleID
        self.appName = appName
        self.tone = tone
    }
}

public enum Translation {
    public static let actionID = "builtin.translate"
    public static let languages = [
        "English", "Hindi", "Spanish", "French", "German", "Portuguese", "Italian", "Japanese",
        "Korean", "Chinese (Simplified)", "Arabic", "Russian", "Bengali", "Tamil", "Telugu", "Marathi"
    ]

    public static func action(to language: String) -> WritingAction {
        WritingAction(
            id: actionID,
            name: "Translate to \(language)",
            symbol: "globe",
            instruction: "Translate the text into \(language). This changes the language; keep the meaning, tone and line breaks.",
            kind: .inline,
            isBuiltIn: true
        )
    }
}

extension PromptBuilder {
    /// The inline system instruction plus the user's dictionary and app tone.
    public static func inlineSystem(dictionary: [String], tone: String?, action: WritingAction) -> String {
        var result = inlineSystemInstruction
        let words = dictionary.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if !words.isEmpty {
            result += "\n\nKeep these names and terms spelled exactly as written: \(words.joined(separator: ", "))."
        }
        // Proofreading and translating must not change the author's tone.
        let keepsTone = action.id == "builtin.proofread" || action.id == Translation.actionID
        if let tone = tone?.trimmingCharacters(in: .whitespacesAndNewlines), !tone.isEmpty, !keepsTone {
            result += "\n\nUnless the instruction asks for a different tone, write in this tone: \(tone)"
        }
        return result
    }
}

extension Preferences {
    /// Keyed by action id.
    public var actionShortcuts: [String: Shortcut] {
        get { decode("actionShortcuts") ?? [:] }
        set { encode(newValue, "actionShortcuts") }
    }

    public var appTones: [AppTone] {
        get { decode("appTones") ?? [] }
        set { encode(newValue, "appTones") }
    }

    public var dictionaryText: String {
        get { defaults.string(forKey: "dictionary") ?? "" }
        set { defaults.set(newValue, forKey: "dictionary") }
    }

    public var dictionary: [String] {
        dictionaryText.components(separatedBy: CharacterSet(charactersIn: ",\n"))
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
    }

    public var translationLanguage: String {
        get { defaults.string(forKey: "language") ?? "English" }
        set { defaults.set(newValue, forKey: "language") }
    }

    public var historyEnabled: Bool {
        get { defaults.bool(forKey: "historyEnabled") }
        set { defaults.set(newValue, forKey: "historyEnabled") }
    }

    public var keepFormatting: Bool {
        get { defaults.object(forKey: "keepFormatting") as? Bool ?? true }
        set { defaults.set(newValue, forKey: "keepFormatting") }
    }

    public var useOllama: Bool {
        get { defaults.bool(forKey: "useOllama") }
        set { defaults.set(newValue, forKey: "useOllama") }
    }

    public var ollamaModel: String {
        get { defaults.string(forKey: "ollamaModel") ?? "" }
        set { defaults.set(newValue, forKey: "ollamaModel") }
    }

    public var autoUpdateCheck: Bool {
        get { defaults.object(forKey: "autoUpdateCheck") as? Bool ?? true }
        set { defaults.set(newValue, forKey: "autoUpdateCheck") }
    }

    public var lastUpdateCheck: Date? {
        get { defaults.object(forKey: "lastUpdateCheck") as? Date }
        set { defaults.set(newValue, forKey: "lastUpdateCheck") }
    }

    /// The newest version the user was already told about.
    public var notifiedVersion: String {
        get { defaults.string(forKey: "notifiedVersion") ?? "" }
        set { defaults.set(newValue, forKey: "notifiedVersion") }
    }

    private func decode<T: Decodable>(_ key: String) -> T? {
        defaults.data(forKey: key).flatMap { try? JSONDecoder().decode(T.self, from: $0) }
    }

    private func encode<T: Encodable>(_ value: T, _ key: String) {
        defaults.set(try? JSONEncoder().encode(value), forKey: key)
    }
}

public struct HistoryEntry: Codable, Equatable, Identifiable, Sendable {
    public var id = UUID()
    public var date = Date()
    public var action: String
    public var original: String
    public var result: String

    public init(action: String, original: String, result: String) {
        self.action = action
        self.original = original
        self.result = result
    }
}

/// Recent inline results, stored only on this Mac.
public final class HistoryStore {
    public static let limit = 50
    public private(set) var entries: [HistoryEntry] = []
    private let fileURL: URL

    public init(fileURL: URL = CommandStore.defaultFileURL()
        .deletingLastPathComponent().appendingPathComponent("history.json")) {
        self.fileURL = fileURL
        if let data = try? Data(contentsOf: fileURL) {
            entries = (try? JSONDecoder().decode([HistoryEntry].self, from: data)) ?? []
        }
    }

    public func add(_ entry: HistoryEntry) {
        entries.insert(entry, at: 0)
        entries = Array(entries.prefix(Self.limit))
        do {
            try FileManager.default.createDirectory(
                at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(entries).write(to: fileURL, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: fileURL.path)
        } catch {
            NSLog("Inkwell: failed to save history: \(error.localizedDescription)")
        }
    }

    public func clear() {
        entries = []
        try? FileManager.default.removeItem(at: fileURL)
    }
}
