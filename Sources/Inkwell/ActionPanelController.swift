import AppKit
import InkwellCore
import SwiftUI

/// Owns the floating action panel: streaming, replacing and keyboard handling.
@MainActor
final class ActionPanelController {
    private let accessibility: AccessibilityService
    private let makeProvider: () throws -> LLMProvider
    private let onSummary: (WritingAction, String) -> Void
    private let onOpenSettings: () -> Void
    private let onExplain: (_ original: String, _ result: String) -> Void

    private let preferences: Preferences
    private let history: HistoryStore
    private var lastRequest: (instruction: String, input: String)?
    private let onReplaced: (pid_t) -> Void
    private var panel: FloatingPanel?
    private var state: ActionPanelState?
    private var context: SelectionContext?
    private var task: Task<Void, Never>?
    private var keyMonitor: Any?

    init(
        accessibility: AccessibilityService,
        preferences: Preferences,
        history: HistoryStore,
        makeProvider: @escaping () throws -> LLMProvider,
        onSummary: @escaping (WritingAction, String) -> Void,
        onOpenSettings: @escaping () -> Void,
        onExplain: @escaping (String, String) -> Void,
        onReplaced: @escaping (pid_t) -> Void
    ) {
        self.accessibility = accessibility
        self.preferences = preferences
        self.history = history
        self.makeProvider = makeProvider
        self.onSummary = onSummary
        self.onOpenSettings = onOpenSettings
        self.onExplain = onExplain
        self.onReplaced = onReplaced
    }

    /// Shows the panel; `immediately` runs that action without waiting for a click.
    func show(context: SelectionContext, actions: [WritingAction], immediately: WritingAction? = nil) {
        close()
        let state = ActionPanelState(selection: context.originalText, actions: actions)
        self.state = state
        self.context = context

        let callbacks = ActionPanelCallbacks(
            onAction: { [weak self] in self?.run($0) },
            onCustomInstruction: { [weak self] instruction in
                self?.run(WritingAction(name: "Custom", symbol: "sparkles", instruction: instruction, kind: .inline))
            },
            onReplace: { [weak self] in self?.replace() },
            onCopy: { [weak self] in self?.copyResult() },
            onRetry: { [weak self] in
                if let request = self?.lastRequest {
                    self?.generate(instruction: request.instruction, input: request.input)
                }
            },
            onStop: { [weak self] in self?.stop() },
            onRefine: { [weak self] in self?.refine() },
            onExplain: { [weak self] in self?.explain() },
            onClose: { [weak self] in self?.close() },
            onOpenSettings: { [weak self] in
                self?.close()
                self?.onOpenSettings()
            }
        )

        let panel = FloatingPanel(contentRect: NSRect(x: 0, y: 0, width: 480, height: 200))
        let hosting = NSHostingController(rootView: ActionPanelView(state: state, callbacks: callbacks))
        hosting.sizingOptions = [.preferredContentSize]
        panel.contentViewController = hosting
        panel.setContentSize(hosting.view.fittingSize)
        position(panel)
        panel.makeKeyAndOrderFront(nil)
        self.panel = panel
        installKeyMonitor()
        if let immediately { run(immediately) }
    }

    func close() {
        task?.cancel()
        task = nil
        if let keyMonitor { NSEvent.removeMonitor(keyMonitor) }
        keyMonitor = nil
        panel?.orderOut(nil)
        panel = nil
        state = nil
        context = nil
    }

    // MARK: - Actions

    private func run(_ action: WritingAction) {
        guard let state else { return }
        if action.kind == .summary {
            let selection = state.selection
            close()
            onSummary(action, selection)
            return
        }

        if action.id.hasPrefix(Translation.actionID) {
            preferences.translationLanguage = String(action.name.dropFirst("Translate to ".count))
        }
        state.activeAction = action
        let tone = context.flatMap { context in
            preferences.appTones.first { $0.bundleID == context.bundleID }?.tone
        }
        generate(
            instruction: PromptBuilder.inlineSystem(dictionary: preferences.dictionary, tone: tone, action: action),
            input: PromptBuilder.prompt(for: action, selectedText: state.selection)
        )
    }

    private func refine() {
        guard let state, state.phase == .done, let last = lastRequest else { return }
        let change = state.refineText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !change.isEmpty else { return }
        state.refineText = ""
        let current = state.finalText
        state.activeAction = WritingAction(name: "Refined", symbol: "sparkles", instruction: change, kind: .inline)
        generate(
            instruction: last.instruction,
            input: PromptBuilder.inlineInput(instruction: change, text: current)
        )
    }

    private func generate(instruction: String, input: String) {
        guard let state else { return }
        task?.cancel()
        lastRequest = (instruction, input)
        state.resultText = ""
        state.selectedOption = 0
        state.phase = .streaming

        let request = LLMRequest(systemInstruction: instruction, input: input, store: false)
        task = Task { [weak self] in
            guard let self else { return }
            do {
                let provider = try self.makeProvider()
                for try await event in provider.stream(request) {
                    if Task.isCancelled { return }
                    if case .textDelta(let delta) = event {
                        state.resultText += delta
                    }
                }
                if Task.isCancelled { return }
                state.phase = .done
                if self.preferences.historyEnabled {
                    self.history.add(HistoryEntry(
                        action: state.activeAction?.name ?? "Custom",
                        original: state.selection,
                        result: state.resultText
                    ))
                }
            } catch {
                if Task.isCancelled { return }
                state.phase = .failed(
                    message: (error as? ProviderError)?.userMessage ?? error.localizedDescription,
                    needsSettings: Self.needsSettings(error)
                )
            }
        }
    }

    private static func needsSettings(_ error: Error) -> Bool {
        switch error as? ProviderError {
        case .missingAPIKey, .invalidURL:
            return true
        case .http(let status, _):
            return [400, 401, 403, 404].contains(status)
        default:
            return false
        }
    }

    private func stop() {
        task?.cancel()
        task = nil
        state?.phase = .choosing
    }

    private func explain() {
        guard let state, state.phase == .done else { return }
        let original = state.selection
        let result = state.finalText
        close()
        onExplain(original, result)
    }

    private func copyResult() {
        guard let text = state?.finalText, !text.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    private func replace() {
        guard let state, state.phase == .done, !state.resultText.isEmpty, let context else { return }
        let text = state.finalText
        let keepFormatting = preferences.keepFormatting
        close()
        Task {
            if let failure = await accessibility.replaceSelection(
                in: context, with: text, keepFormatting: keepFormatting) {
                let alert = NSAlert()
                alert.messageText = "Couldn't replace the text"
                alert.informativeText = failure.message
                NSApp.activate(ignoringOtherApps: true)
                alert.runModal()
            } else {
                onReplaced(context.pid)
            }
        }
    }

    // MARK: - Window

    private func position(_ panel: NSPanel) {
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(mouse) } ?? NSScreen.main
        guard let visible = screen?.visibleFrame else { return }
        // Leave room for the taller result view, since the panel grows downward.
        let x = min(max(mouse.x - 240, visible.minX + 8), visible.maxX - 488)
        let top = min(max(mouse.y - 12, visible.minY + 340), visible.maxY - 8)
        panel.setFrameTopLeftPoint(NSPoint(x: x, y: top))
    }

    private func installKeyMonitor() {
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, event.window === self.panel else { return event }
            if event.keyCode == 53 { // Esc
                self.close()
                return nil
            }
            // With text in the refine field, ↩ submits it instead of replacing.
            if event.keyCode == 36 || event.keyCode == 76, self.state?.phase == .done,
               self.state?.refineText.isEmpty == true {
                self.replace()
                return nil
            }
            return event
        }
    }
}
