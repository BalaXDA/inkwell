import Foundation
import Security

// MARK: - Keychain

public enum KeychainError: LocalizedError, Equatable {
    case unexpectedStatus(OSStatus)
    case dataConversion

    public var errorDescription: String? {
        switch self {
        case .unexpectedStatus(let status):
            let detail = SecCopyErrorMessageString(status, nil) as String? ?? "error \(status)"
            return "Keychain error: \(detail)"
        case .dataConversion:
            return "Couldn't read the saved key from Keychain."
        }
    }
}

/// Stores the Gemini API key in the user's login Keychain.
public struct KeychainStore: Sendable {
    public let service: String
    public let account: String

    public init(service: String = "com.inkwell.app", account: String = "gemini-api-key") {
        self.service = service
        self.account = account
    }

    public func readAPIKey() throws -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess else { throw KeychainError.unexpectedStatus(status) }
        guard let data = item as? Data, let key = String(data: data, encoding: .utf8) else {
            throw KeychainError.dataConversion
        }
        return key
    }

    public func saveAPIKey(_ key: String) throws {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        let data = Data(trimmed.utf8)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
        let attributes: [String: Any] = [kSecValueData as String: data]
        let updateStatus = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if updateStatus == errSecItemNotFound {
            var addQuery = query
            addQuery[kSecValueData as String] = data
            let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
            guard addStatus == errSecSuccess else { throw KeychainError.unexpectedStatus(addStatus) }
        } else if updateStatus != errSecSuccess {
            throw KeychainError.unexpectedStatus(updateStatus)
        }
    }

    public func deleteAPIKey() throws {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw KeychainError.unexpectedStatus(status)
        }
    }
}

// MARK: - Preferences

/// Small persisted preferences (model name and shortcut) in UserDefaults.
public final class Preferences {
    let defaults: UserDefaults
    private enum Key {
        static let modelChoice = "modelChoice"
        static let autoModel = "autoModel"
        static let shortcut = "shortcut"
    }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    /// The model the user picked; empty means Auto.
    public var modelChoice: String {
        get { defaults.string(forKey: Key.modelChoice) ?? "" }
        set { defaults.set(newValue, forKey: Key.modelChoice) }
    }

    /// The last Flash-Lite model found in Google's list.
    public var autoModel: String {
        get { defaults.string(forKey: Key.autoModel) ?? ModelCatalog.fallback }
        set { defaults.set(newValue, forKey: Key.autoModel) }
    }

    /// The model used for requests.
    public var model: String {
        modelChoice.isEmpty ? autoModel : modelChoice
    }

    public var shortcut: Shortcut {
        get {
            guard let data = defaults.data(forKey: Key.shortcut),
                  let shortcut = try? JSONDecoder().decode(Shortcut.self, from: data),
                  shortcut.isUsable else {
                return .default
            }
            return shortcut
        }
        set {
            if let data = try? JSONEncoder().encode(newValue) {
                defaults.set(data, forKey: Key.shortcut)
            }
        }
    }
}

// MARK: - Custom commands

/// Persists user-defined commands as JSON in Application Support.
public final class CommandStore {
    public private(set) var commands: [WritingAction] = []
    public let fileURL: URL

    public init(fileURL: URL = CommandStore.defaultFileURL()) {
        self.fileURL = fileURL
        load()
    }

    public static func defaultFileURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        return base.appendingPathComponent("Inkwell", isDirectory: true).appendingPathComponent("commands.json")
    }

    @discardableResult
    public func add(name: String, instruction: String, kind: ActionKind) -> WritingAction? {
        let cleanName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanInstruction = instruction.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty, !cleanInstruction.isEmpty else { return nil }
        let action = WritingAction(
            name: cleanName,
            symbol: kind == .inline ? "wand.and.stars" : "text.badge.star",
            instruction: cleanInstruction,
            kind: kind,
            isBuiltIn: false
        )
        commands.append(action)
        save()
        return action
    }

    public func update(_ action: WritingAction) {
        guard let index = commands.firstIndex(where: { $0.id == action.id }) else { return }
        commands[index] = action
        save()
    }

    public func remove(id: String) {
        commands.removeAll(where: { $0.id == id })
        save()
    }

    public func replaceAll(_ newCommands: [WritingAction]) {
        commands = newCommands
        save()
    }

    private func load() {
        guard let data = try? Data(contentsOf: fileURL) else { return }
        if let decoded = try? JSONDecoder().decode([WritingAction].self, from: data) {
            commands = decoded.map { action in
                var copy = action
                copy.isBuiltIn = false
                if copy.symbol.isEmpty { copy.symbol = "wand.and.stars" }
                return copy
            }
        }
    }

    private func save() {
        do {
            let directory = fileURL.deletingLastPathComponent()
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            let data = try encoder.encode(commands)
            try data.write(to: fileURL, options: .atomic)
        } catch {
            NSLog("Inkwell: failed to save commands: \(error.localizedDescription)")
        }
    }
}
