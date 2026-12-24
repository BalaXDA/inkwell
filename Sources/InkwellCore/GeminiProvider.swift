import Foundation

/// Configuration for the Gemini Interactions API.
public struct GeminiConfig: Equatable, Sendable {
    public var apiKey: String
    public var model: String
    public var baseURL: URL
    public var revision: String

    public init(
        apiKey: String,
        model: String,
        baseURL: URL = URL(string: "https://generativelanguage.googleapis.com/v1beta")!,
        revision: String = "2026-05-20"
    ) {
        self.apiKey = apiKey
        self.model = model
        self.baseURL = baseURL
        self.revision = revision
    }
}

/// Streams text from Gemini through the Interactions API
/// (`POST /v1beta/interactions?alt=sse`).
public struct GeminiProvider: LLMProvider {
    public let config: GeminiConfig
    private let transport: StreamingTransport

    public init(config: GeminiConfig, transport: StreamingTransport = URLSessionTransport()) {
        self.config = config
        self.transport = transport
    }

    public func makeRequest(for request: LLMRequest) throws -> URLRequest {
        let apiKey = config.apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !apiKey.isEmpty else { throw ProviderError.missingAPIKey }
        let model = config.model.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !model.isEmpty else { throw ProviderError.invalidURL }

        guard var components = URLComponents(
            url: config.baseURL.appendingPathComponent("interactions"),
            resolvingAgainstBaseURL: false
        ) else {
            throw ProviderError.invalidURL
        }
        components.queryItems = [URLQueryItem(name: "alt", value: "sse")]
        guard let url = components.url else { throw ProviderError.invalidURL }

        var urlRequest = URLRequest(url: url)
        urlRequest.httpMethod = "POST"
        urlRequest.timeoutInterval = 120
        urlRequest.setValue(apiKey, forHTTPHeaderField: "x-goog-api-key")
        urlRequest.setValue("application/json", forHTTPHeaderField: "Content-Type")
        urlRequest.setValue(config.revision, forHTTPHeaderField: "Api-Revision")
        urlRequest.setValue("text/event-stream", forHTTPHeaderField: "Accept")

        var body: [String: Any] = [
            "model": model,
            "input": request.input,
            "stream": true,
            "store": request.store
        ]
        if let system = request.systemInstruction, !system.isEmpty {
            body["system_instruction"] = system
        }
        if let previous = request.previousInteractionID, !previous.isEmpty {
            body["previous_interaction_id"] = previous
        }
        urlRequest.httpBody = try JSONSerialization.data(withJSONObject: body, options: [])
        return urlRequest
    }

    public func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let urlRequest = try makeRequest(for: request)
                    let lines = try await transport.lines(for: urlRequest)
                    var parser = SSEParser()
                    var receivedText = false
                    var completed = false

                    for try await line in lines {
                        try Task.checkCancellation()
                        if let event = parser.consume(line: line) {
                            if try handle(event: event, continuation: continuation, receivedText: &receivedText) {
                                completed = true
                                break
                            }
                        }
                    }
                    if !completed, let event = parser.finish() {
                        if try handle(event: event, continuation: continuation, receivedText: &receivedText) {
                            completed = true
                        }
                    }
                    if !receivedText {
                        throw ProviderError.emptyResponse
                    }
                    if !completed {
                        throw ProviderError.incomplete
                    }
                    continuation.finish()
                } catch is CancellationError {
                    continuation.finish()
                } catch let error as ProviderError {
                    continuation.finish(throwing: error)
                } catch let error as URLError where error.code == .cancelled {
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: ProviderError.network(error.localizedDescription))
                }
            }
            continuation.onTermination = { _ in
                task.cancel()
            }
        }
    }

    /// Handles one SSE event. Returns `true` when the interaction has completed.
    private func handle(
        event: SSEEvent,
        continuation: AsyncThrowingStream<LLMEvent, Error>.Continuation,
        receivedText: inout Bool
    ) throws -> Bool {
        guard let data = event.data.data(using: .utf8),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return false
        }
        let type = (object["event_type"] as? String) ?? event.event ?? ""

        switch type {
        case "interaction.created":
            if let interaction = object["interaction"] as? [String: Any],
               let id = interaction["id"] as? String {
                continuation.yield(.interactionStarted(id: id))
            }
            return false

        case "step.delta":
            if let delta = object["delta"] as? [String: Any],
               (delta["type"] as? String) == "text",
               let text = delta["text"] as? String,
               !text.isEmpty {
                receivedText = true
                continuation.yield(.textDelta(text))
            }
            return false

        case "interaction.completed":
            var id: String?
            if let interaction = object["interaction"] as? [String: Any] {
                id = interaction["id"] as? String
                if let status = interaction["status"] as? String, status != "completed" {
                    throw ProviderError.incomplete
                }
            }
            continuation.yield(.completed(interactionID: id))
            return true

        case "interaction.failed", "error":
            let message = Self.errorMessage(from: object) ?? "Generation failed."
            throw ProviderError.server(message)

        default:
            return false
        }
    }

    private static func errorMessage(from object: [String: Any]) -> String? {
        if let error = object["error"] as? [String: Any], let message = error["message"] as? String {
            return message
        }
        if let interaction = object["interaction"] as? [String: Any] {
            if let error = interaction["error"] as? [String: Any], let message = error["message"] as? String {
                return message
            }
            if let error = interaction["error"] as? String {
                return error
            }
        }
        if let message = object["message"] as? String {
            return message
        }
        return nil
    }
}
