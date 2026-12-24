import AppKit

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuItemValidation {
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
        menu.addItem(NSMenuItem(title: "About Inkwell", action: #selector(openAbout), keyEquivalent: ""))
        let chatItem = NSMenuItem(title: "Open Chat", action: #selector(openChat), keyEquivalent: "")
        let settingsItem = NSMenuItem(title: "Settings…", action: #selector(openSettings), keyEquivalent: ",")
        let quitItem = NSMenuItem(title: "Quit Inkwell", action: #selector(quit), keyEquivalent: "q")
        menu.addItem(chatItem)
        menu.addItem(NSMenuItem(title: "Undo Last Replacement", action: #selector(undoReplacement), keyEquivalent: ""))
        menu.addItem(settingsItem)
        let repository = Bundle.main.object(forInfoDictionaryKey: "InkwellUpdateRepo") as? String ?? ""
        if !repository.isEmpty {
            menu.addItem(NSMenuItem(title: "Check for Updates…", action: #selector(checkForUpdates), keyEquivalent: ""))
        }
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

    @objc private func checkForUpdates() {
        coordinator?.checkForUpdates()
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        item.action != #selector(undoReplacement) || coordinator?.canUndo == true
    }

    @objc private func undoReplacement() {
        coordinator?.undoLastReplacement()
    }

    @objc private func openAbout() {
        coordinator?.showAbout()
    }

    @objc private func quit() {
        NSApp.terminate(nil)
    }
}
