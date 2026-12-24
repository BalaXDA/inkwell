import Foundation
import InkwellCore
import Observation

/// Observable state driving the floating action panel.
@MainActor
@Observable
final class ActionPanelState {
    enum Phase: Equatable {
        case choosing
        case streaming
        case done
        case failed(message: String, needsSettings: Bool)
    }

    let selection: String
    let actions: [WritingAction]
    var activeAction: WritingAction?
    var resultText: String = ""
    var phase: Phase = .choosing
    var showChanges = true
    var refineText = ""

    var selectionSnippet: String {
        PromptBuilder.snippet(of: selection, limit: 160)
    }

    var inlineActions: [WritingAction] {
        actions.filter { $0.kind == .inline }
    }

    var summaryActions: [WritingAction] {
        actions.filter { $0.kind == .summary }
    }

    init(selection: String, actions: [WritingAction]) {
        self.selection = selection
        self.actions = actions
    }
}
