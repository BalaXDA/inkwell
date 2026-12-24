import AppKit

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var coordinator: AppCoordinator?
    private var statusItem: NSStatusItem?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let coordinator = AppCoordinator()
        self.coordinator = coordinator
        setUpStatusItem()
        coordinator.start()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    // MARK: - Status bar

    private func setUpStatusItem() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        if let button = item.button {
            let image = NSImage(systemSymbolName: "pencil.and.outline", accessibilityDescription: "Inkwell")
            image?.isTemplate = true
            button.image = image
            button.toolTip = "Inkwell"
        }

        let menu = NSMenu()
        let chatItem = NSMenuItem(title: "Open Chat", action: #selector(openChat), keyEquivalent: "")
        let settingsItem = NSMenuItem(title: "Settings…", action: #selector(openSettings), keyEquivalent: ",")
        let quitItem = NSMenuItem(title: "Quit Inkwell", action: #selector(quit), keyEquivalent: "q")
        menu.addItem(chatItem)
        menu.addItem(settingsItem)
        menu.addItem(.separator())
        menu.addItem(quitItem)
        for menuItem in menu.items where menuItem.action != nil {
            menuItem.target = self
        }
        item.menu = menu
        statusItem = item
    }

    @objc private func openChat() {
        coordinator?.openQuickChat()
    }

    @objc private func openSettings() {
        coordinator?.showSettings()
    }

    @objc private func quit() {
        NSApp.terminate(nil)
    }
}
