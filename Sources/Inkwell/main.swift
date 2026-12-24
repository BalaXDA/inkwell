import AppKit

MainActor.assumeIsolated {
    let application = NSApplication.shared
    #if DEBUG
    if let index = CommandLine.arguments.firstIndex(of: "--screenshots"), CommandLine.arguments.count > index + 1 {
        application.setActivationPolicy(.accessory)
        Screenshots.run(folder: CommandLine.arguments[index + 1])
        return
    }
    #endif
    let appDelegate = AppDelegate()
    application.delegate = appDelegate
    application.setActivationPolicy(.accessory)
    application.run()
}
