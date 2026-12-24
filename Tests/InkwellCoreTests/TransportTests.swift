import Testing
import Foundation
@testable import InkwellCore

private final class StubProtocol: URLProtocol {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}

    override func startLoading() {
        let body = "event: step.delta\r\ndata: {\"event_type\":\"step.delta\",\"delta\":{\"type\":\"text\",\"text\":\"Héllo \"}}\r\n\r\n"
            + "event: step.delta\ndata: {\"event_type\":\"step.delta\",\"delta\":{\"type\":\"text\",\"text\":\"world\"}}\n\n"
            + "event: interaction.completed\ndata: {\"event_type\":\"interaction.completed\",\"interaction\":{\"id\":\"v1\"}}\n\n"
            + "event: done\ndata: [DONE]\n\n"
        let response = HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
}

struct TransportTests {
    @Test func streamsThroughURLSession() async throws {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [StubProtocol.self]
        let provider = GeminiProvider(
            config: GeminiConfig(apiKey: "k", model: "m"),
            transport: URLSessionTransport(session: URLSession(configuration: configuration))
        )
        var events: [LLMEvent] = []
        for try await event in provider.stream(LLMRequest(input: "Hi")) {
            events.append(event)
        }
        #expect(events == [.textDelta("Héllo "), .textDelta("world"), .completed(interactionID: "v1")])
    }
}
