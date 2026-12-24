import Foundation

/// Runs models on this Mac through a local Ollama server. Ollama keeps no
/// conversation state, so this keeps it in memory for follow-ups.
public final class OllamaProvider: LLMProvider, @unchecked Sendable {
    public static let baseURL = URL(string: "http://localhost:11434/api")!
    private let model: String
    private let transport: StreamingTransport
    private let lock = NSLock()
    private var conversations: [String: [[String: String]]] = [:]

    public init(model: String, transport: StreamingTransport = URLSessionTransport()) {
        self.model = model
        self.transport = transport
    }

    public static func installedModels() async throws -> [String] {
        struct Tags: Decodable {
            struct Model: Decodable { var name: String }
            var models: [Model]
        }
        let (data, _) = try await URLSession.shared.data(from: baseURL.appendingPathComponent("tags"))
        return try JSONDecoder().decode(Tags.self, from: data).models.map(\.name)
    }

    public func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
        var messages = lock.withLock { request.previousInteractionID.flatMap { conversations[$0] } } ?? []
        if messages.isEmpty, let system = request.systemInstruction {
            messages.append(["role": "system", "content": system])
        }
        messages.append(["role": "user", "content": request.input])
        let history = messages

        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    guard !model.isEmpty else {
                        throw ProviderError.server("Choose an Ollama model in Settings.")
                    }
                    var urlRequest = URLRequest(url: Self.baseURL.appendingPathComponent("chat"))
                    urlRequest.httpMethod = "POST"
                    urlRequest.timeoutInterval = 300
                    urlRequest.setValue("application/json", forHTTPHeaderField: "Content-Type")
                    urlRequest.httpBody = try JSONSerialization.data(withJSONObject: [
                        "model": model, "messages": history, "stream": true
                    ])

                    var reply = ""
                    var done = false
                    for try await line in try await transport.lines(for: urlRequest) {
                        guard let object = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any] else {
                            continue
                        }
                        if let error = object["error"] as? String { throw ProviderError.server(error) }
                        if let text = (object["message"] as? [String: Any])?["content"] as? String, !text.isEmpty {
                            reply += text
                            continuation.yield(.textDelta(text))
                        }
                        if object["done"] as? Bool == true {
                            done = object["done_reason"] as? String != "length"
                            break
                        }
                    }
                    if Task.isCancelled { return continuation.finish() }
                    guard !reply.isEmpty else { throw ProviderError.emptyResponse }
                    guard done else { throw ProviderError.incomplete }

                    var id: String?
                    if request.store {
                        let newID = UUID().uuidString
                        lock.withLock { conversations[newID] = history + [["role": "assistant", "content": reply]] }
                        id = newID
                    }
                    continuation.yield(.completed(interactionID: id))
                    continuation.finish()
                } catch ProviderError.network {
                    continuation.finish(throwing: ProviderError.server("Ollama isn't running. Open the Ollama app and try again."))
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
