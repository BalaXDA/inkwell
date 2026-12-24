import Testing
import Foundation
@testable import InkwellCore

private struct Lines: StreamingTransport {
    var lines: [String]
    func lines(for request: URLRequest) async throws -> AsyncThrowingStream<String, Error> {
        AsyncThrowingStream { continuation in
            lines.forEach { continuation.yield($0) }
            continuation.finish()
        }
    }
}

private struct Failing: LLMProvider {
    func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
        AsyncThrowingStream { $0.finish(throwing: ProviderError.http(status: 404, message: "gone")) }
    }
}

private func collect(_ provider: LLMProvider, _ request: LLMRequest = LLMRequest(input: "Hi")) async throws -> [LLMEvent] {
    var events: [LLMEvent] = []
    for try await event in provider.stream(request) { events.append(event) }
    return events
}

struct ExtrasTests {
    private let delta = "data: {\"event_type\":\"step.delta\",\"delta\":{\"type\":\"text\",\"text\":\"Half\"}}"

    @Test func cutOffReplyIsAnError() async {
        for ending in [[], ["data: {\"event_type\":\"interaction.completed\",\"interaction\":{\"status\":\"incomplete\"}}", ""]] {
            let provider = GeminiProvider(config: GeminiConfig(apiKey: "k", model: "m"),
                                          transport: Lines(lines: [delta, ""] + ending))
            await #expect(throws: ProviderError.incomplete) { try await collect(provider) }
        }
    }

    @Test func retriesWhenModelIsMissing() async throws {
        let good = OllamaProvider(model: "m", transport: Lines(lines: ["{\"message\":{\"content\":\"ok\"},\"done\":true}"]))
        let provider = FallbackProvider(primary: Failing()) { good }
        let events = try await collect(provider, LLMRequest(input: "Hi", store: false))
        #expect(events == [.textDelta("ok"), .completed(interactionID: nil)])
    }

    @Test func ollamaCutOffIsAnError() async {
        let provider = OllamaProvider(model: "m", transport: Lines(lines: ["{\"message\":{\"content\":\"a\"},\"done\":false}"]))
        await #expect(throws: ProviderError.incomplete) { try await collect(provider) }
    }

    @Test func splitsOptions() {
        #expect(RewriteOptions.parse("One\n---\nTwo\nlines\n --- \nThree\n") == ["One", "Two\nlines", "Three"])
    }

    @Test func comparesVersions() {
        #expect(UpdateCheck.isNewer("v1.10", than: "1.9.3"))
        #expect(!UpdateCheck.isNewer("1.1.0", than: "1.1"))
    }
}
