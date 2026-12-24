import Combine
import SwiftUI

/// First-run guide: permission, model access, then the shortcut.
struct WelcomeView: View {
    let accessibility: AccessibilityService
    let shortcut: String
    let openSettings: () -> Void

    @LocalState private var trusted = false
    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            step(trusted ? "checkmark.circle.fill" : "1.circle", "Allow Accessibility",
                 "Lets Inkwell read and replace the text you select.")
            if !trusted {
                Button("Grant Access…") {
                    _ = accessibility.isTrusted(prompt: true)
                    accessibility.openAccessibilitySettings()
                }
            }
            step("2.circle", "Choose a model",
                 "Paste a free Gemini API key, or pick Ollama to stay on this Mac.")
            Button("Open Settings…", action: openSettings)
            step("3.circle", "Select text and press \(shortcut)",
                 "With nothing selected, the same shortcut opens a chat.")
        }
        .padding(24)
        .frame(width: 420, alignment: .leading)
        .onAppear { trusted = accessibility.isTrusted(prompt: false) }
        .onReceive(timer) { _ in trusted = accessibility.isTrusted(prompt: false) }
    }

    private func step(_ symbol: String, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: symbol).font(.title2).foregroundStyle(Color.accentColor)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(detail).foregroundStyle(.secondary)
            }
        }
    }
}
