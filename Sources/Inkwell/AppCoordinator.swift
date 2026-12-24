import AppKit
import InkwellCore
import SwiftUI

/// Routes the shortcut to the right flow and owns the app's windows.
@MainActor
final class AppCoordinator: NSObject, NSWindowDelegate {
    private let preferences = Preferences()
    private let keychain = KeychainStore()
    private let commandStore = CommandStore()
    private let accessibility = AccessibilityService()
    private let hotkey = HotkeyManager()

    private let history = HistoryStore()
    /// Hotkey id → action id. Id 1 is the main shortcut.
    private var hotkeyActions: [UInt32: String] = [:]

    private lazy var actionPanel = ActionPanelController(
        accessibility: accessibility,
        preferences: preferences,
        history: history,
        makeProvider: { [unowned self] in try makeProvider() },
        onSummary: { [unowned self] action, text in openSummary(action, text: text) },
        onOpenSettings: { [unowned self] in showSettings() },
        onExplain: { [unowned self] original, result in explain(original: original, result: result) },
        onReplaced: { [unowned self] pid in lastReplacedPID = pid }
    )

    private var settingsWindow: NSWindow?
    private var welcomeWindow: NSWindow?
    private weak var settingsModel: SettingsModel?
    private var lastReplacedPID: pid_t?
    var canUndo: Bool { lastReplacedPID != nil }
    private var chatWindows: [NSWindow: ChatSession] = [:]
    private var isCapturing = false

    func start() {
        installMainMenu()
        hotkey.onPressed = { [unowned self] id in handleHotkey(actionID: hotkeyActions[id]) }
        let registered = !registerShortcuts().contains(SettingsModel.mainShortcutID)
        let hasKey = (try? keychain.readAPIKey())?.isEmpty == false
        let needsKey = !preferences.useOllama && !hasKey
        if needsKey || !accessibility.isTrusted(prompt: false) {
            showWelcome()
        } else if !registered {
            showSettings()
        }
        Task { _ = try? await refreshModels() }
        Task {
            while true {
                await checkForUpdatesIfDue()
                try? await Task.sleep(for: .seconds(3600))
            }
        }
    }

    func undoLastReplacement() {
        guard let pid = lastReplacedPID else { return }
        lastReplacedPID = nil
        Task { await accessibility.undo(in: pid) }
    }

    func openQuickChat() {
        openChat(title: "Inkwell Chat", systemInstruction: PromptBuilder.chatSystemInstruction)
    }

    func showWelcome() {
        if welcomeWindow == nil {
            let view = WelcomeView(
                accessibility: accessibility,
                shortcut: preferences.shortcut.displayString,
                openSettings: { [unowned self] in showSettings() }
            )
            let window = NSWindow(contentViewController: NSHostingController(rootView: view))
            window.title = "Welcome to Inkwell"
            window.styleMask = [.titled, .closable]
            window.isReleasedWhenClosed = false
            window.center()
            welcomeWindow = window
        }
        NSApp.activate(ignoringOtherApps: true)
        welcomeWindow?.makeKeyAndOrderFront(nil)
    }

    func checkForUpdates() {
        let info = Bundle.main.infoDictionary
        let repository = info?["InkwellUpdateRepo"] as? String ?? ""
        let current = info?["CFBundleShortVersionString"] as? String ?? "0"
        Task {
            let alert = NSAlert()
            var page: URL?
            do {
                let release = try await UpdateCheck.latestRelease(repository: repository)
                if UpdateCheck.isNewer(release.version, than: current) {
                    alert.messageText = "Inkwell \(release.version) is available"
                    alert.addButton(withTitle: "Download")
                    alert.addButton(withTitle: "Later")
                    page = release.page
                } else {
                    alert.messageText = "Inkwell is up to date"
                }
            } catch {
                alert.messageText = "Couldn't check for updates"
                alert.informativeText = error.localizedDescription
            }
            NSApp.activate(ignoringOtherApps: true)
            if alert.runModal() == .alertFirstButtonReturn, let page {
                NSWorkspace.shared.open(page)
            }
        }
    }

    /// Once a day, tells the user about a new version, once per version.
    private func checkForUpdatesIfDue() async {
        let repository = Bundle.main.object(forInfoDictionaryKey: "InkwellUpdateRepo") as? String ?? ""
        guard preferences.autoUpdateCheck, !repository.isEmpty,
              Date().timeIntervalSince(preferences.lastUpdateCheck ?? .distantPast) > 86_400,
              let release = try? await UpdateCheck.latestRelease(repository: repository) else { return }
        preferences.lastUpdateCheck = Date()
        let current = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        guard UpdateCheck.isNewer(release.version, than: current), release.version != preferences.notifiedVersion else { return }
        preferences.notifiedVersion = release.version
        let alert = NSAlert()
        alert.messageText = "Inkwell \(release.version) is available"
        alert.addButton(withTitle: "Download")
        alert.addButton(withTitle: "Later")
        NSApp.activate(ignoringOtherApps: true)
        if alert.runModal() == .alertFirstButtonReturn {
            NSWorkspace.shared.open(release.page)
        }
    }

    func showAbout() {
        showSettings()
        settingsModel?.tab = .about
    }

    func showSettings() {
        if settingsWindow == nil {
            let model = SettingsModel(
                preferences: preferences,
                keychain: keychain,
                commandStore: commandStore,
                historyStore: history,
                accessibility: accessibility,
                applyShortcuts: { [unowned self] in registerShortcuts() },
                refreshModels: { [unowned self] in try await refreshModels() }
            )
            let window = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(model: model)))
            window.title = "Inkwell Settings"
            window.styleMask = [.titled, .closable, .miniaturizable]
            window.isReleasedWhenClosed = false
            window.delegate = self
            window.center()
            settingsWindow = window
            settingsModel = model
        }
        NSApp.activate(ignoringOtherApps: true)
        settingsWindow?.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        guard let window = notification.object as? NSWindow else { return }
        if window === settingsWindow {
            settingsWindow = nil
        } else if let session = chatWindows.removeValue(forKey: window) {
            session.cancel()
            window.contentViewController = nil
        }
    }

    // MARK: - Private

    private var actions: [WritingAction] {
        BuiltInActions.inline
            + [Translation.action(to: preferences.translationLanguage)]
            + BuiltInActions.summary
            + commandStore.commands
    }

    private func registerShortcuts() -> Set<String> {
        hotkey.unregisterAll()
        hotkeyActions = [:]
        var refused: Set<String> = []
        if !hotkey.register(preferences.shortcut, id: 1) {
            refused.insert(SettingsModel.mainShortcutID)
        }
        let sorted = preferences.actionShortcuts.sorted { $0.key < $1.key }
        for (offset, entry) in sorted.enumerated() {
            let id = UInt32(offset + 2)
            if hotkey.register(entry.value, id: id) {
                hotkeyActions[id] = entry.key
            } else {
                refused.insert(entry.key)
            }
        }
        return refused
    }

    /// Fetches the model list and remembers the newest Flash-Lite for Auto.
    private func refreshModels() async throws -> [String] {
        guard let key = try keychain.readAPIKey(), !key.isEmpty else { throw ProviderError.missingAPIKey }
        let models = try await ModelCatalog.fetch(apiKey: key)
        if let lite = ModelCatalog.pickLite(from: models) {
            preferences.autoModel = lite
        }
        return models
    }

    private func handleHotkey(actionID: String?) {
        guard accessibility.isTrusted(prompt: false) else {
            showSettings()
            return
        }
        guard !isCapturing else { return }
        isCapturing = true
        actionPanel.close()
        Task {
            defer { isCapturing = false }
            if let context = await accessibility.captureSelection() {
                let actions = actions
                actionPanel.show(
                    context: context,
                    actions: actions,
                    immediately: actions.first { $0.id == actionID }
                )
            } else if actionID == nil {
                openQuickChat()
            } else {
                NSSound.beep()
            }
        }
    }

    private func makeProvider() throws -> LLMProvider {
        if preferences.useOllama {
            return OllamaProvider(model: preferences.ollamaModel)
        }
        guard let key = try keychain.readAPIKey(), !key.isEmpty else { throw ProviderError.missingAPIKey }
        let primary = GeminiProvider(config: GeminiConfig(apiKey: key, model: preferences.model))
        guard preferences.modelChoice.isEmpty else { return primary }
        return FallbackProvider(primary: primary) { [weak self] in
            _ = try await self?.refreshModels()
            let model = await self?.preferences.model ?? ModelCatalog.fallback
            return GeminiProvider(config: GeminiConfig(apiKey: key, model: model))
        }
    }

    private func explain(original: String, result: String) {
        openChat(title: "Explain Changes", systemInstruction: PromptBuilder.summarySystemInstruction)?.send(
            PromptBuilder.explainInput(original: original, result: result),
            displayText: "Explain the changes"
        )
    }

    private func openSummary(_ action: WritingAction, text: String) {
        guard let session = openChat(title: action.name, systemInstruction: PromptBuilder.summarySystemInstruction) else {
            return
        }
        session.send(
            PromptBuilder.prompt(for: action, selectedText: text),
            displayText: PromptBuilder.summaryDisplayText(for: action, selectedText: text)
        )
    }

    @discardableResult
    private func openChat(title: String, systemInstruction: String) -> ChatSession? {
        let provider: LLMProvider
        do {
            provider = try makeProvider()
        } catch {
            showSettings()
            return nil
        }
        // store: true lets follow-ups use previous_interaction_id.
        let session = ChatSession(provider: provider, systemInstruction: systemInstruction)
        let window = NSWindow(contentViewController: NSHostingController(rootView: ChatView(session: session)))
        window.title = title
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        window.setContentSize(NSSize(width: 520, height: 520))
        window.level = .floating
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.center()
        chatWindows[window] = session
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        return session
    }

    /// Menu-bar apps have no visible menu, but text fields still need these
    /// items for ⌘X/⌘C/⌘V/⌘A/⌘W to work.
    private func installMainMenu() {
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        edit.addItem(withTitle: "Close Window", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")

        let main = NSMenu()
        let item = NSMenuItem()
        item.submenu = edit
        main.addItem(item)
        NSApp.mainMenu = main
    }
}
