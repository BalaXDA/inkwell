import AppKit
import InkwellCore
import Observation
import ServiceManagement

enum SettingsTab: Hashable {
    case general, actions, writing, history, about
}

/// Settings state; every change is persisted immediately.
@MainActor
@Observable
final class SettingsModel {
    /// Id used for the shortcut that opens the action panel.
    static let mainShortcutID = "main"

    private let preferences: Preferences
    private let keychain: KeychainStore
    private let commandStore: CommandStore
    private let historyStore: HistoryStore
    private let accessibility: AccessibilityService
    /// Re-registers all shortcuts; returns the ids macOS refused.
    private let applyShortcuts: () -> Set<String>
    private let refreshModels: () async throws -> [String]

    var tab = SettingsTab.general
    var appVersion = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "dev"
    var updateStatus = ""
    private(set) var updatePage: URL?
    var autoUpdateCheck: Bool {
        didSet { preferences.autoUpdateCheck = autoUpdateCheck }
    }
    var apiKey: String
    var keyStatus = ""
    var modelChoice: String {
        didSet { preferences.modelChoice = modelChoice }
    }
    private(set) var autoModel: String
    private(set) var models: [String] = []
    var modelStatus = ""
    private(set) var shortcut: Shortcut
    private(set) var actionShortcuts: [String: Shortcut]
    var shortcutError = ""
    private(set) var commands: [WritingAction]
    var language: String {
        didSet { preferences.translationLanguage = language }
    }
    var dictionaryText: String {
        didSet { preferences.dictionaryText = dictionaryText }
    }
    var appTones: [AppTone] {
        didSet { preferences.appTones = appTones }
    }
    var useOllama: Bool {
        didSet {
            preferences.useOllama = useOllama
            if useOllama { Task { await loadOllamaModels() } }
        }
    }
    var ollamaModel: String {
        didSet { preferences.ollamaModel = ollamaModel }
    }
    private(set) var ollamaModels: [String] = []
    var ollamaStatus = ""
    var keepFormatting: Bool {
        didSet { preferences.keepFormatting = keepFormatting }
    }
    var historyEnabled: Bool {
        didSet { preferences.historyEnabled = historyEnabled }
    }
    private(set) var history: [HistoryEntry]
    var launchAtLogin: Bool
    var trusted = false

    var shortcutActions: [WritingAction] {
        BuiltInActions.inline + [Translation.action(to: language)] + BuiltInActions.summary + commands
    }

    init(
        preferences: Preferences,
        keychain: KeychainStore,
        commandStore: CommandStore,
        historyStore: HistoryStore,
        accessibility: AccessibilityService,
        applyShortcuts: @escaping () -> Set<String>,
        refreshModels: @escaping () async throws -> [String]
    ) {
        self.preferences = preferences
        self.keychain = keychain
        self.commandStore = commandStore
        self.historyStore = historyStore
        self.accessibility = accessibility
        self.applyShortcuts = applyShortcuts
        self.refreshModels = refreshModels
        autoUpdateCheck = preferences.autoUpdateCheck
        apiKey = (try? keychain.readAPIKey()) ?? ""
        modelChoice = preferences.modelChoice
        autoModel = preferences.autoModel
        shortcut = preferences.shortcut
        actionShortcuts = preferences.actionShortcuts
        commands = commandStore.commands
        language = preferences.translationLanguage
        dictionaryText = preferences.dictionaryText
        appTones = preferences.appTones
        keepFormatting = preferences.keepFormatting
        useOllama = preferences.useOllama
        ollamaModel = preferences.ollamaModel
        historyEnabled = preferences.historyEnabled
        history = historyStore.entries
        launchAtLogin = SMAppService.mainApp.status == .enabled
        refreshPermission()
    }

    var repository: String {
        Bundle.main.object(forInfoDictionaryKey: "InkwellUpdateRepo") as? String ?? "BalaXDA/inkwell"
    }

    func checkForUpdates() async {
        updateStatus = "Checking…"
        updatePage = nil
        do {
            let release = try await UpdateCheck.latestRelease(repository: repository)
            if UpdateCheck.isNewer(release.version, than: appVersion) {
                updateStatus = "Version \(release.version) is available."
                updatePage = release.page
            } else {
                updateStatus = "You're up to date."
            }
        } catch {
            updateStatus = "Couldn't check: \(error.localizedDescription)"
        }
    }

    func saveKey() {
        do {
            if apiKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                try keychain.deleteAPIKey()
                keyStatus = "Key removed."
            } else {
                try keychain.saveAPIKey(apiKey)
                keyStatus = "Saved to Keychain."
                Task { await loadModels() }
            }
        } catch {
            keyStatus = error.localizedDescription
        }
    }

    func loadModels() async {
        modelStatus = "Fetching models…"
        do {
            models = try await refreshModels()
            autoModel = preferences.autoModel
            modelStatus = ""
        } catch {
            modelStatus = (error as? ProviderError)?.userMessage ?? error.localizedDescription
        }
    }

    func loadOllamaModels() async {
        do {
            ollamaModels = try await OllamaProvider.installedModels()
            if !ollamaModels.contains(ollamaModel) { ollamaModel = ollamaModels.first ?? "" }
            ollamaStatus = ollamaModels.isEmpty ? "No models yet. Run: ollama pull llama3.2" : ""
        } catch {
            ollamaStatus = "Ollama isn't running."
        }
    }

    /// Sets or (with nil) clears a shortcut.
    func setShortcut(_ new: Shortcut?, for id: String) {
        let used = actionShortcuts.merging([Self.mainShortcutID: shortcut]) { $1 }
        if let new, used.contains(where: { $0.key != id && $0.value.keyCode == new.keyCode && $0.value.modifiers == new.modifiers }) {
            shortcutError = "\(new.displayString) is already used in Inkwell."
            return
        }
        let previous = (shortcut, actionShortcuts)
        if id == Self.mainShortcutID {
            guard let new else { return }
            shortcut = new
        } else {
            actionShortcuts[id] = new
        }
        preferences.shortcut = shortcut
        preferences.actionShortcuts = actionShortcuts

        if applyShortcuts().contains(id) {
            (shortcut, actionShortcuts) = previous
            preferences.shortcut = shortcut
            preferences.actionShortcuts = actionShortcuts
            _ = applyShortcuts()
            shortcutError = "\(new?.displayString ?? "That shortcut") is already taken. Try another."
        } else {
            shortcutError = ""
        }
    }

    func addCommand(name: String, instruction: String, kind: ActionKind) {
        commandStore.add(name: name, instruction: instruction, kind: kind)
        commands = commandStore.commands
    }

    func update(_ command: WritingAction) {
        commandStore.update(command)
        commands = commandStore.commands
    }

    func remove(_ command: WritingAction) {
        commandStore.remove(id: command.id)
        commands = commandStore.commands
        if actionShortcuts[command.id] != nil { setShortcut(nil, for: command.id) }
    }

    func addTone(for app: NSRunningApplication) {
        guard let id = app.bundleIdentifier, !appTones.contains(where: { $0.bundleID == id }) else { return }
        appTones.append(AppTone(bundleID: id, appName: app.localizedName ?? id, tone: ""))
    }

    func clearHistory() {
        historyStore.clear()
        history = []
    }

    func setLaunchAtLogin(_ enabled: Bool) {
        do {
            if enabled {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
        } catch {
            NSLog("Inkwell: launch at login failed: \(error.localizedDescription)")
        }
        launchAtLogin = SMAppService.mainApp.status == .enabled
    }

    func refreshPermission() {
        trusted = accessibility.isTrusted(prompt: false)
        if history != historyStore.entries { history = historyStore.entries }
    }

    func requestPermission() {
        _ = accessibility.isTrusted(prompt: true)
        accessibility.openAccessibilitySettings()
    }
}
