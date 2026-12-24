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
        onOpenSettings: { [unowned self] in showSettings() }
    )

    private var settingsWindow: NSWindow?
    private var chatWindows: [NSWindow: ChatSession] = [:]
    private var isCapturing = false

    func start() {
        installMainMenu()
        hotkey.onPressed = { [unowned self] id in handleHotkey(actionID: hotkeyActions[id]) }
        let registered = !registerShortcuts().contains(SettingsModel.mainShortcutID)
        let hasKey = (try? keychain.readAPIKey())?.isEmpty == false
        if !registered || !hasKey || !accessibility.isTrusted(prompt: false) {
            showSettings()
        }
        Task { _ = try? await refreshModels() }
    }

    func openQuickChat() {
        openChat(title: "Inkwell Chat", systemInstruction: PromptBuilder.chatSystemInstruction)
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
        guard let key = try keychain.readAPIKey(), !key.isEmpty else { throw ProviderError.missingAPIKey }
        return GeminiProvider(config: GeminiConfig(apiKey: key, model: preferences.model))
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
