import Foundation
import Observation

/// One message in a conversation.
public struct ChatMessage: Identifiable, Equatable, Sendable {
    public enum Role: String, Sendable {
        case user
        case assistant
    }

    public let id: UUID
    public var role: Role
    public var text: String
    public var isStreaming: Bool
    public var errorMessage: String?

    public init(
        id: UUID = UUID(),
        role: Role,
        text: String,
        isStreaming: Bool = false,
        errorMessage: String? = nil
    ) {
        self.id = id
        self.role = role
        self.text = text
        self.isStreaming = isStreaming
        self.errorMessage = errorMessage
    }
}

/// A conversation that streams answers from a provider, keeping conversation
/// state on the server through `previous_interaction_id`.
@MainActor
@Observable
public final class ChatSession {
    public private(set) var messages: [ChatMessage] = []
    public private(set) var isGenerating = false
    public private(set) var interactionID: String?

    public let systemInstruction: String
    private let provider: LLMProvider
    private let store: Bool
    private var activeTask: Task<Void, Never>?
    private var activeAssistantID: UUID?
    private var lastRequestInput: String?

    public init(provider: LLMProvider, systemInstruction: String, store: Bool = true) {
        self.provider = provider
        self.systemInstruction = systemInstruction
        self.store = store
    }

    /// Sends a message. `displayText` is shown in the transcript instead of the
    /// raw input (used for summaries so the source text is not shown as a bubble).
    public func send(_ text: String, displayText: String? = nil) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !isGenerating else { return }
        let shown: String
        if let displayText, !displayText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            shown = displayText
        } else {
            shown = trimmed
        }

        lastRequestInput = trimmed
        messages.append(ChatMessage(role: .user, text: shown))
        let assistantID = UUID()
        messages.append(ChatMessage(id: assistantID, role: .assistant, text: "", isStreaming: true))
        isGenerating = true
        activeAssistantID = assistantID

        let request = LLMRequest(
            systemInstruction: systemInstruction,
            input: trimmed,
            previousInteractionID: interactionID,
            store: store
        )

        activeTask = Task { [weak self] in
            guard let self else { return }
            var received = false
            var pendingID: String?
            do {
                for try await event in self.provider.stream(request) {
                    if Task.isCancelled { break }
                    switch event {
                    case .interactionStarted(let id):
                        pendingID = id
                    case .textDelta(let text):
                        received = true
                        self.appendDelta(text, to: assistantID)
                    case .completed(let id):
                        if let id { pendingID = id }
                    }
                }
                guard self.activeAssistantID == assistantID else { return }
                if Task.isCancelled {
                    self.finishCancelled(assistantID: assistantID)
                } else if received {
                    if let pendingID { self.interactionID = pendingID }
                    self.finishSuccess(assistantID: assistantID)
                } else {
                    self.finishFailure(assistantID: assistantID, message: ProviderError.emptyResponse.userMessage)
                }
            } catch {
                guard self.activeAssistantID == assistantID else { return }
                let message = (error as? ProviderError)?.userMessage ?? error.localizedDescription
                self.finishFailure(assistantID: assistantID, message: message)
            }
        }
    }

    /// Stops the current generation, keeping any text received so far.
    public func cancel() {
        guard isGenerating else { return }
        activeTask?.cancel()
        activeTask = nil
        if let id = activeAssistantID, let index = index(of: id) {
            messages[index].isStreaming = false
            if messages[index].text.isEmpty {
                messages[index].errorMessage = "Stopped."
            }
        }
        activeAssistantID = nil
        isGenerating = false
    }

    /// Removes the last failed exchange and sends it again.
    public func retryLast() {
        guard !isGenerating, let input = lastRequestInput else { return }
        var display: String?
        if let last = messages.last, last.role == .assistant {
            messages.removeLast()
        }
        if let last = messages.last, last.role == .user {
            display = last.text
            messages.removeLast()
        }
        send(input, displayText: display)
    }

    /// Clears the conversation state.
    public func reset() {
        cancel()
        messages.removeAll()
        interactionID = nil
        lastRequestInput = nil
    }

    // MARK: - Private

    private func index(of id: UUID) -> Int? {
        messages.firstIndex(where: { $0.id == id })
    }

    private func appendDelta(_ text: String, to id: UUID) {
        guard activeAssistantID == id, let index = index(of: id) else { return }
        messages[index].text += text
    }

    private func finishSuccess(assistantID: UUID) {
        if let index = index(of: assistantID) {
            messages[index].isStreaming = false
        }
        activeAssistantID = nil
        activeTask = nil
        isGenerating = false
    }

    private func finishFailure(assistantID: UUID, message: String) {
        if let index = index(of: assistantID) {
            messages[index].isStreaming = false
            messages[index].errorMessage = message
        }
        activeAssistantID = nil
        activeTask = nil
        isGenerating = false
    }

    private func finishCancelled(assistantID: UUID) {
        if let index = index(of: assistantID) {
            messages[index].isStreaming = false
            if messages[index].text.isEmpty {
                messages[index].errorMessage = "Stopped."
            }
        }
        activeAssistantID = nil
        activeTask = nil
        isGenerating = false
    }
}
