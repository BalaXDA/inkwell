#if DEBUG
import AppKit
import InkwellCore
import SwiftUI

/// Draws the app's screens with sample text into PNG files for the README.
/// Uses throwaway stores, so none of the user's data appears.
/// Run: swift run Inkwell --screenshots docs/images
@MainActor
enum Screenshots {
    private struct Sample: LLMProvider {
        func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
            AsyncThrowingStream { continuation in
                continuation.yield(.textDelta("""
                **The launch moved to Friday** so the team can finish testing.

                - Design is approved
                - Two bugs are still open
                - Priya will send the release notes on Thursday
                """))
                continuation.yield(.completed(interactionID: "sample"))
                continuation.finish()
            }
        }
    }

    static func run(folder: String) {
        let out = URL(fileURLWithPath: folder)
        let original = "Hi team, i has finished the report and will sends it tomorow morning."
        let actions = BuiltInActions.inline + [Translation.action(to: "Spanish")] + BuiltInActions.summary
        let callbacks = ActionPanelCallbacks(
            onAction: { _ in }, onCustomInstruction: { _ in }, onReplace: {}, onCopy: {}, onRetry: {},
            onStop: {}, onRefine: {}, onExplain: {}, onClose: {}, onOpenSettings: {})

        let choosing = ActionPanelState(selection: original, actions: actions)
        save(ActionPanelView(state: choosing, callbacks: callbacks), to: out, "action-bar")

        let done = ActionPanelState(selection: original, actions: actions)
        done.activeAction = BuiltInActions.inline[0]
        done.resultText = "Hi team, I have finished the report and will send it tomorrow morning."
        done.phase = .done
        save(ActionPanelView(state: done, callbacks: callbacks), to: out, "show-changes")

        let options = ActionPanelState(selection: original, actions: actions)
        options.activeAction = BuiltInActions.inline.first { $0.id == RewriteOptions.actionID }
        options.resultText = """
        Hi team, I've finished the report and will send it tomorrow morning.
        ---
        Hello all, the report is complete. You'll have it first thing tomorrow.
        ---
        Team, the report is done and coming your way tomorrow morning.
        """
        options.phase = .done
        save(ActionPanelView(state: options, callbacks: callbacks), to: out, "options")

        let session = ChatSession(provider: Sample(), systemInstruction: "")
        session.send("Summarize", displayText: "Summarize the selected text")
        RunLoop.main.run(until: Date().addingTimeInterval(0.5))
        save(ChatView(session: session).frame(width: 520, height: 320), to: out, "summary", title: "Summarize")

        let name = "inkwell-screenshots"
        let defaults = UserDefaults(suiteName: name)!
        defaults.removePersistentDomain(forName: name)
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        let model = SettingsModel(
            preferences: Preferences(defaults: defaults),
            keychain: KeychainStore(service: name),
            commandStore: CommandStore(fileURL: temp.appendingPathComponent("commands.json")),
            historyStore: HistoryStore(fileURL: temp.appendingPathComponent("history.json")),
            accessibility: AccessibilityService(),
            applyShortcuts: { [] },
            refreshModels: { ["gemini-3.5-flash-lite"] })
        model.trusted = true
        save(SettingsView(model: model), to: out, "settings", title: "Inkwell Settings")
        model.tab = .about
        model.appVersion = "1.6.0"
        NSApp.applicationIconImage = NSImage(contentsOfFile: "docs/images/logo.png")
        save(SettingsView(model: model), to: out, "about", title: "Inkwell Settings")
        defaults.removePersistentDomain(forName: name)
    }

    private static func save<Content: View>(_ view: Content, to folder: URL, _ name: String, title: String? = nil) {
        let hosting = NSHostingView(rootView: view.background(Color(nsColor: .windowBackgroundColor)))
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: hosting.fittingSize),
            styleMask: title == nil ? [.borderless] : [.titled, .closable],
            backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: .aqua)
        window.title = title ?? ""
        window.contentView = hosting
        window.setFrameOrigin(NSPoint(x: -3000, y: -3000))
        window.makeKeyAndOrderFront(nil)
        RunLoop.main.run(until: Date().addingTimeInterval(0.8))
        let target = title == nil ? hosting : hosting.superview ?? hosting
        guard let rep = target.bitmapImageRepForCachingDisplay(in: target.bounds) else { return }
        target.cacheDisplay(in: target.bounds, to: rep)
        try? rep.representation(using: .png, properties: [:])?
            .write(to: folder.appendingPathComponent("\(name).png"))
        window.orderOut(nil)
    }
}
#endif
