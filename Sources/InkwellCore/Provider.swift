import Foundation

/// A single request to an LLM provider.
public struct LLMRequest: Equatable, Sendable {
    public var systemInstruction: String?
    public var input: String
    public var previousInteractionID: String?
    /// Whether the provider may store the interaction for server-side follow-ups.
    public var store: Bool

    public init(
        systemInstruction: String? = nil,
        input: String,
        previousInteractionID: String? = nil,
        store: Bool = true
    ) {
        self.systemInstruction = systemInstruction
        self.input = input
        self.previousInteractionID = previousInteractionID
        self.store = store
    }
}

/// Events emitted while streaming a generation.
public enum LLMEvent: Equatable, Sendable {
    case interactionStarted(id: String)
    case textDelta(String)
    case completed(interactionID: String?)
}

/// Anything that can stream a text generation.
public protocol LLMProvider: Sendable {
    func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error>
}

/// Abstraction over the network so providers can be tested without a server.
public protocol StreamingTransport: Sendable {
    /// Performs the request and returns the response body as a stream of lines.
    /// Implementations throw `ProviderError.http` for non-2xx responses.
    func lines(for request: URLRequest) async throws -> AsyncThrowingStream<String, Error>
}

/// Errors surfaced to the user, already phrased for display.
public enum ProviderError: LocalizedError, Equatable, Sendable {
    case missingAPIKey
    case invalidURL
    case http(status: Int, message: String)
    case network(String)
    case server(String)
    case emptyResponse
    case incomplete

    public var errorDescription: String? { userMessage }

    public var userMessage: String {
        switch self {
        case .missingAPIKey:
            return "No Gemini API key yet. Add one in Settings to start writing."
        case .invalidURL:
            return "Couldn't build the request. Check the model name in Settings."
        case .http(let status, let message):
            switch status {
            case 400:
                return "Gemini rejected the request: \(message)"
            case 401, 403:
                return "That API key isn't valid. Check it in Settings."
            case 404:
                return "That model wasn't found. Check the model name in Settings."
            case 429:
                return "Rate limit reached. Wait a moment and try again."
            case 500...599:
                return "Gemini is having trouble right now. Try again in a moment."
            default:
                return "Request failed (\(status)): \(message)"
            }
        case .network(let message):
            return "Couldn't reach Gemini. Check your connection. (\(message))"
        case .server(let message):
            return "Gemini reported an error: \(message)"
        case .emptyResponse:
            return "The model returned an empty response. Try again."
        case .incomplete:
            return "The reply was cut off before it finished. Try again."
        }
    }
}

/// Default transport backed by `URLSession`.
public struct URLSessionTransport: StreamingTransport {
    private let session: URLSession

    public init(session: URLSession = .shared) {
        self.session = session
    }

    public func lines(for request: URLRequest) async throws -> AsyncThrowingStream<String, Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    let (bytes, response) = try await session.bytes(for: request)
                    guard let http = response as? HTTPURLResponse else {
                        throw ProviderError.network("Unexpected response from the server.")
                    }
                    guard (200..<300).contains(http.statusCode) else {
                        var body = ""
                        for try await line in bytes.lines {
                            body += line + "\n"
                        }
                        throw ProviderError.http(status: http.statusCode, message: Self.extractErrorMessage(body))
                    }
                    // Not `bytes.lines`: it drops the blank lines that separate SSE events.
                    var line: [UInt8] = []
                    for try await byte in bytes {
                        guard byte == UInt8(ascii: "\n") else {
                            line.append(byte)
                            continue
                        }
                        if line.last == UInt8(ascii: "\r") { line.removeLast() }
                        continuation.yield(String(decoding: line, as: UTF8.self))
                        line.removeAll(keepingCapacity: true)
                    }
                    if !line.isEmpty {
                        continuation.yield(String(decoding: line, as: UTF8.self))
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

    /// Pulls a readable message out of a Gemini error body.
    public static func extractErrorMessage(_ body: String) -> String {
        if let data = body.data(using: .utf8),
           let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let error = object["error"] as? [String: Any],
           let message = error["message"] as? String {
            return message
        }
        let trimmed = body.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? "Request failed" : String(trimmed.prefix(300))
    }
}
