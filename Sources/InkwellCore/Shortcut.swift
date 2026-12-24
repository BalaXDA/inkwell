import AppKit
import Carbon.HIToolbox

/// A global keyboard shortcut: key code plus modifier flags.
public struct Shortcut: Codable, Equatable, Sendable {
    public var keyCode: UInt32
    public var modifiersRaw: UInt
    public var keyLabel: String

    public init(keyCode: UInt32, modifiers: NSEvent.ModifierFlags, keyLabel: String) {
        self.keyCode = keyCode
        self.modifiersRaw = modifiers.intersection(Self.relevantModifiers).rawValue
        self.keyLabel = keyLabel
    }

    public static let relevantModifiers: NSEvent.ModifierFlags = [.command, .option, .control, .shift]

    /// ⌃⌥Space
    public static let `default` = Shortcut(keyCode: 49, modifiers: [.control, .option], keyLabel: "Space")

    public var modifiers: NSEvent.ModifierFlags {
        NSEvent.ModifierFlags(rawValue: modifiersRaw).intersection(Self.relevantModifiers)
    }

    /// True when the shortcut includes at least one of ⌘, ⌥ or ⌃.
    public var isUsable: Bool {
        !modifiers.intersection([.command, .option, .control]).isEmpty
    }

    /// Modifier mask suitable for Carbon's `RegisterEventHotKey`.
    public var carbonModifiers: UInt32 {
        var mask: UInt32 = 0
        if modifiers.contains(.command) { mask |= UInt32(cmdKey) }
        if modifiers.contains(.option) { mask |= UInt32(optionKey) }
        if modifiers.contains(.control) { mask |= UInt32(controlKey) }
        if modifiers.contains(.shift) { mask |= UInt32(shiftKey) }
        return mask
    }

    /// Human-readable form, e.g. "⌃⌥Space".
    public var displayString: String {
        var result = ""
        if modifiers.contains(.control) { result += "⌃" }
        if modifiers.contains(.option) { result += "⌥" }
        if modifiers.contains(.shift) { result += "⇧" }
        if modifiers.contains(.command) { result += "⌘" }
        return result + keyLabel
    }

    /// Builds a key label from a captured key event.
    public static func keyLabel(forKeyCode keyCode: UInt16, characters: String?) -> String {
        switch Int(keyCode) {
        case 36, 76: return "↩"
        case 48: return "⇥"
        case 49: return "Space"
        case 51: return "⌫"
        case 53: return "⎋"
        case 115: return "↖"
        case 116: return "⇞"
        case 117: return "⌦"
        case 119: return "↘"
        case 121: return "⇟"
        case 123: return "←"
        case 124: return "→"
        case 125: return "↓"
        case 126: return "↑"
        case 122: return "F1"
        case 120: return "F2"
        case 99: return "F3"
        case 118: return "F4"
        case 96: return "F5"
        case 97: return "F6"
        case 98: return "F7"
        case 100: return "F8"
        case 101: return "F9"
        case 109: return "F10"
        case 103: return "F11"
        case 111: return "F12"
        case 105: return "F13"
        case 107: return "F14"
        case 113: return "F15"
        case 106: return "F16"
        case 64: return "F17"
        case 79: return "F18"
        case 80: return "F19"
        case 90: return "F20"
        default:
            let chars = (characters ?? "").uppercased()
            return chars.isEmpty ? "Key \(keyCode)" : String(chars.prefix(2))
        }
    }
}
