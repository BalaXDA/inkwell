import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import InkwellCore

/// The app and text element that had a selection when the shortcut was pressed.
struct SelectionContext {
    let pid: pid_t
    let bundleID: String
    let element: AXUIElement?
    let originalText: String
}

struct ReplaceFailure {
    let message: String
}

/// Reads and replaces selected text in other apps through the Accessibility API,
/// falling back to clipboard + ⌘V when an app does not allow AX writes.
@MainActor
final class AccessibilityService {
    func isTrusted(prompt: Bool) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
    }

    func openAccessibilitySettings() {
        guard let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") else {
            return
        }
        NSWorkspace.shared.open(url)
    }

    /// Reads the current selection in the frontmost app, if there is one.
    func captureSelection() async -> SelectionContext? {
        guard let front = NSWorkspace.shared.frontmostApplication else { return nil }
        let pid = front.processIdentifier
        let bundleID = front.bundleIdentifier ?? ""
        guard pid != ProcessInfo.processInfo.processIdentifier else { return nil }

        if let (element, text) = focusedSelection() {
            return SelectionContext(pid: pid, bundleID: bundleID, element: element, originalText: text)
        }

        // Chromium/Electron apps expose their accessibility tree lazily.
        let appElement = AXUIElementCreateApplication(pid)
        if AXUIElementSetAttributeValue(appElement, "AXManualAccessibility" as CFString, kCFBooleanTrue) == .success {
            if let (element, text) = focusedSelection() {
                return SelectionContext(pid: pid, bundleID: bundleID, element: element, originalText: text)
            }
        }

        if let text = await copySelection() {
            return SelectionContext(pid: pid, bundleID: bundleID, element: nil, originalText: text)
        }
        return nil
    }

    private func copySelection() async -> String? {
        await copySelection { $0.string(forType: .string) }
            .flatMap { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : $0 }
    }

    /// Presses ⌘C, reads the pasteboard with `read`, then restores it.
    private func copySelection<T>(_ read: (NSPasteboard) -> T?) async -> T? {
        let pasteboard = NSPasteboard.general
        let snapshot = snapshotPasteboard(pasteboard)
        let changeCount = pasteboard.changeCount
        postCommandKey(8) // C
        for _ in 0..<15 {
            try? await Task.sleep(nanoseconds: 20_000_000)
            if pasteboard.changeCount != changeCount { break }
        }
        guard pasteboard.changeCount != changeCount else { return nil }
        let value = read(pasteboard)
        restorePasteboard(pasteboard, snapshot: snapshot)
        return value
    }

    /// Sends ⌘Z to the app, undoing the replacement unless more was typed since.
    func undo(in pid: pid_t) async {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return }
        app.activate()
        try? await Task.sleep(nanoseconds: 200_000_000)
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return }
        postCommandKey(6) // Z
    }

    // MARK: - Rich text

    /// Pastes `text` with the selection's formatting. Returns false when the
    /// selection has no mixed formatting or can't be matched, so the caller
    /// can replace it as plain text.
    private func pasteFormatted(_ text: String, over context: SelectionContext) async -> Bool {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == context.pid,
              let rich = await copySelection(Self.readRichText),
              Self.words(rich.string) == Self.words(context.originalText),
              Self.hasMixedFormatting(rich) else {
            return false
        }
        let result = TextDiff.applying(text, to: rich)
        let range = NSRange(location: 0, length: result.length)
        let item = NSPasteboardItem()
        item.setString(result.string, forType: .string)
        if let rtf = result.rtf(from: range, documentAttributes: [:]) {
            item.setData(rtf, forType: .rtf)
        }
        if let html = try? result.data(from: range, documentAttributes: [.documentType: NSAttributedString.DocumentType.html]) {
            item.setData(html, forType: .html)
        }

        let pasteboard = NSPasteboard.general
        let snapshot = snapshotPasteboard(pasteboard)
        pasteboard.clearContents()
        pasteboard.writeObjects([item])
        postCommandKey(9) // V
        try? await Task.sleep(nanoseconds: 350_000_000)
        restorePasteboard(pasteboard, snapshot: snapshot)
        return true
    }

    private static func readRichText(_ pasteboard: NSPasteboard) -> NSAttributedString? {
        if let data = pasteboard.data(forType: .rtf),
           let text = NSAttributedString(rtf: data, documentAttributes: nil) {
            return text
        }
        if let data = pasteboard.data(forType: .html) {
            return try? NSAttributedString(
                data: data,
                options: [.documentType: NSAttributedString.DocumentType.html,
                          .characterEncoding: String.Encoding.utf8.rawValue],
                documentAttributes: nil
            )
        }
        return nil
    }

    private static func words(_ text: String) -> [Substring] {
        text.split(whereSeparator: \.isWhitespace)
    }

    private static func hasMixedFormatting(_ text: NSAttributedString) -> Bool {
        var runs = 0
        var hasLink = false
        text.enumerateAttributes(in: NSRange(location: 0, length: text.length)) { attributes, _, _ in
            runs += 1
            if attributes[.link] != nil { hasLink = true }
        }
        return runs > 1 || hasLink
    }

    /// Replaces the captured selection with `text`. Returns failure details when
    /// nothing could be replaced (the result is then copied to the clipboard).
    func replaceSelection(
        in context: SelectionContext, with text: String, keepFormatting: Bool
    ) async -> ReplaceFailure? {
        guard let app = NSRunningApplication(processIdentifier: context.pid) else {
            copyToClipboard(text)
            return ReplaceFailure(
                message: "The app you were writing in has closed. The result was copied to your clipboard."
            )
        }

        app.activate()
        try? await Task.sleep(nanoseconds: 110_000_000)

        // Formatted text has to be pasted; plain text goes through Accessibility.
        if keepFormatting, await pasteFormatted(text, over: context) {
            return nil
        }

        // 1. Accessibility on the freshly focused selection, if it still matches.
        if let (element, current) = focusedSelection(), current == context.originalText {
            if await setSelectedText(on: element, to: text) {
                return nil
            }
        }

        // 2. Accessibility on the element captured when the shortcut was pressed.
        if let element = context.element, await setSelectedText(on: element, to: text) {
            return nil
        }

        // 3. Fallback: paste the result over the selection through the clipboard.
        if await pasteOverSelection(text, targetPID: context.pid) {
            return nil
        }

        copyToClipboard(text)
        return ReplaceFailure(
            message: "Inkwell couldn't write into that app. The result was copied to your clipboard, so you can paste it manually."
        )
    }

    // MARK: - Accessibility helpers

    private func focusedSelection() -> (AXUIElement, String)? {
        let systemWide = AXUIElementCreateSystemWide()
        guard let focusedValue = copyAttribute(systemWide, kAXFocusedUIElementAttribute as CFString) else {
            return nil
        }
        let element = focusedValue as! AXUIElement
        guard let selectedValue = copyAttribute(element, kAXSelectedTextAttribute as CFString),
              let text = selectedValue as? String else {
            return nil
        }
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return (element, text)
    }

    private func copyAttribute(_ element: AXUIElement, _ attribute: CFString) -> CFTypeRef? {
        var value: CFTypeRef?
        let status = AXUIElementCopyAttributeValue(element, attribute, &value)
        guard status == .success else { return nil }
        return value
    }

    private func setSelectedText(on element: AXUIElement, to text: String) async -> Bool {
        var settable = DarwinBoolean(false)
        let check = AXUIElementIsAttributeSettable(element, kAXSelectedTextAttribute as CFString, &settable)
        guard check == .success, settable.boolValue else { return false }
        let before = stringValue(element, kAXValueAttribute)
        let selected = stringValue(element, kAXSelectedTextAttribute)
        let status = AXUIElementSetAttributeValue(element, kAXSelectedTextAttribute as CFString, text as CFTypeRef)
        guard status == .success else { return false }
        if text == selected { return true }

        // Some apps report success without changing anything.
        try? await Task.sleep(nanoseconds: 150_000_000)
        if let before, let after = stringValue(element, kAXValueAttribute) {
            return after != before
        }
        return stringValue(element, kAXSelectedTextAttribute) != selected
    }

    private func stringValue(_ element: AXUIElement, _ attribute: String) -> String? {
        copyAttribute(element, attribute as CFString) as? String
    }

    // MARK: - Clipboard fallback

    private struct PasteboardSnapshot {
        var items: [[NSPasteboard.PasteboardType: Data]]
    }

    private func snapshotPasteboard(_ pasteboard: NSPasteboard) -> PasteboardSnapshot {
        var items: [[NSPasteboard.PasteboardType: Data]] = []
        for item in pasteboard.pasteboardItems ?? [] {
            var entry: [NSPasteboard.PasteboardType: Data] = [:]
            for type in item.types {
                if let data = item.data(forType: type) {
                    entry[type] = data
                }
            }
            if !entry.isEmpty { items.append(entry) }
        }
        return PasteboardSnapshot(items: items)
    }

    private func restorePasteboard(_ pasteboard: NSPasteboard, snapshot: PasteboardSnapshot) {
        pasteboard.clearContents()
        let items: [NSPasteboardItem] = snapshot.items.map { entry in
            let item = NSPasteboardItem()
            for (type, data) in entry {
                item.setData(data, forType: type)
            }
            return item
        }
        if !items.isEmpty {
            pasteboard.writeObjects(items)
        }
    }

    private func copyToClipboard(_ text: String) {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(text, forType: .string)
    }

    private func pasteOverSelection(_ text: String, targetPID: pid_t) async -> Bool {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == targetPID else {
            return false
        }
        let pasteboard = NSPasteboard.general
        let snapshot = snapshotPasteboard(pasteboard)
        pasteboard.clearContents()
        pasteboard.setString(text, forType: .string)
        postCommandKey(9) // V
        // Give the target app time to read the pasteboard before restoring it.
        try? await Task.sleep(nanoseconds: 350_000_000)
        restorePasteboard(pasteboard, snapshot: snapshot)
        return true
    }

    private func postCommandKey(_ keyCode: CGKeyCode) {
        let source = CGEventSource(stateID: .hidSystemState)
        guard let down = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: true),
              let up = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: false) else {
            return
        }
        down.flags = .maskCommand
        up.flags = .maskCommand
        down.post(tap: .cghidEventTap)
        up.post(tap: .cghidEventTap)
    }
}
