import Testing
import Foundation
@testable import InkwellCore

// MARK: - Test doubles

private struct MockTransport: StreamingTransport {
    var lines: [String] = []
    var error: Error?

    func lines(for request: URLRequest) async throws -> AsyncThrowingStream<String, Error> {
        if let error { throw error }
        let content = lines
        return AsyncThrowingStream { continuation in
            Task {
                for line in content {
                    continuation.yield(line)
                }
                continuation.finish()
            }
        }
    }
}

private final class MockLLM: LLMProvider, @unchecked Sendable {
    private let lock = NSLock()
    private var _requests: [LLMRequest] = []
    private let handler: (LLMRequest) -> AsyncThrowingStream<LLMEvent, Error>

    init(_ handler: @escaping (LLMRequest) -> AsyncThrowingStream<LLMEvent, Error>) {
        self.handler = handler
    }

    var requests: [LLMRequest] {
        lock.lock()
        defer { lock.unlock() }
        return _requests
    }

    func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
        lock.lock()
        _requests.append(request)
        lock.unlock()
        return handler(request)
    }
}

private func eventsStream(_ events: [LLMEvent], delayNanoseconds: UInt64 = 0) -> AsyncThrowingStream<LLMEvent, Error> {
    AsyncThrowingStream { continuation in
        Task {
            for event in events {
                if delayNanoseconds > 0 {
                    try? await Task.sleep(nanoseconds: delayNanoseconds)
                }
                continuation.yield(event)
            }
            continuation.finish()
        }
    }
}

private let sampleSSE: [String] = [
    "event: interaction.created",
    "data: {\"interaction\":{\"id\":\"v1_abc\",\"status\":\"in_progress\",\"model\":\"gemini-3.8-flash\"},\"event_type\":\"interaction.created\"}",
    "",
    "event: step.start",
    "data: {\"index\":0,\"step\":{\"type\":\"thought\"},\"event_type\":\"step.start\"}",
    "",
    "event: step.delta",
    "data: {\"index\":0,\"delta\":{\"type\":\"thought_signature\",\"signature\":\"sig\"},\"event_type\":\"step.delta\"}",
    "",
    "event: step.start",
    "data: {\"index\":1,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}",
    "",
    "event: step.delta",
    "data: {\"index\":1,\"delta\":{\"text\":\"Hello \",\"type\":\"text\"},\"event_type\":\"step.delta\"}",
    "",
    "event: step.delta",
    "data: {\"index\":1,\"delta\":{\"text\":\"world!\",\"type\":\"text\"},\"event_type\":\"step.delta\"}",
    "",
    "event: step.stop",
    "data: {\"index\":1,\"event_type\":\"step.stop\"}",
    "",
    "event: interaction.completed",
    "data: {\"interaction\":{\"id\":\"v1_abc\",\"status\":\"completed\"},\"event_type\":\"interaction.completed\"}",
    ""
]

// MARK: - SSE parser

struct SSEParserTests {
    @Test func parsesSingleEvent() {
        var parser = SSEParser()
        #expect(parser.consume(line: "event: step.delta") == nil)
        #expect(parser.consume(line: "data: {\"a\":1}") == nil)
        let event = parser.consume(line: "")
        #expect(event == SSEEvent(event: "step.delta", data: "{\"a\":1}"))
    }

    @Test func joinsMultiLineDataAndIgnoresComments() {
        var parser = SSEParser()
        #expect(parser.consume(line: ": keep-alive") == nil)
        #expect(parser.consume(line: "data: line one") == nil)
        #expect(parser.consume(line: "data: line two") == nil)
        let event = parser.consume(line: "")
        #expect(event == SSEEvent(event: nil, data: "line one\nline two"))
    }

    @Test func ignoresBlocksWithoutData() {
        var parser = SSEParser()
        #expect(parser.consume(line: "event: ping") == nil)
        #expect(parser.consume(line: "") == nil)
        #expect(parser.finish() == nil)
    }

    @Test func flushesPendingEventAtEnd() {
        var parser = SSEParser()
        #expect(parser.consume(line: "data: trailing") == nil)
        #expect(parser.finish() == SSEEvent(event: nil, data: "trailing"))
    }
}

// MARK: - Gemini provider

struct GeminiProviderTests {
    private func makeProvider(transport: StreamingTransport) -> GeminiProvider {
        GeminiProvider(
            config: GeminiConfig(apiKey: "test-key", model: "gemini-3.8-flash"),
            transport: transport
        )
    }

    @Test func buildsStreamingRequest() throws {
        let provider = makeProvider(transport: MockTransport())
        let request = try provider.makeRequest(
            for: LLMRequest(
                systemInstruction: "Be brief.",
                input: "Hello",
                previousInteractionID: "v1_prev",
                store: false
            )
        )
        #expect(request.httpMethod == "POST")
        #expect(request.url?.absoluteString == "https://generativelanguage.googleapis.com/v1beta/interactions?alt=sse")
        #expect(request.value(forHTTPHeaderField: "x-goog-api-key") == "test-key")
        #expect(request.value(forHTTPHeaderField: "Api-Revision") == "2026-05-20")
        #expect(request.value(forHTTPHeaderField: "Content-Type") == "application/json")

        let bodyData = try #require(request.httpBody)
        let body = try #require(JSONSerialization.jsonObject(with: bodyData) as? [String: Any])
        #expect(body["model"] as? String == "gemini-3.8-flash")
        #expect(body["input"] as? String == "Hello")
        #expect(body["stream"] as? Bool == true)
        #expect(body["store"] as? Bool == false)
        #expect(body["system_instruction"] as? String == "Be brief.")
        #expect(body["previous_interaction_id"] as? String == "v1_prev")
    }

    @Test func omitsOptionalFieldsWhenNil() throws {
        let provider = makeProvider(transport: MockTransport())
        let request = try provider.makeRequest(for: LLMRequest(input: "Hi"))
        let bodyData = try #require(request.httpBody)
        let body = try #require(JSONSerialization.jsonObject(with: bodyData) as? [String: Any])
        #expect(body["system_instruction"] == nil)
        #expect(body["previous_interaction_id"] == nil)
        #expect(body["store"] as? Bool == true)
    }

    @Test func emptyKeyThrowsMissingAPIKey() {
        let provider = GeminiProvider(config: GeminiConfig(apiKey: "  ", model: "gemini-3.8-flash"), transport: MockTransport())
        do {
            _ = try provider.makeRequest(for: LLMRequest(input: "Hi"))
            Issue.record("Expected missingAPIKey")
        } catch {
            #expect(error as? ProviderError == .missingAPIKey)
        }
    }

    @Test func streamsDeltasAndIgnoresNonTextSteps() async throws {
        let provider = makeProvider(transport: MockTransport(lines: sampleSSE))
        var events: [LLMEvent] = []
        for try await event in provider.stream(LLMRequest(input: "Hi", store: false)) {
            events.append(event)
        }
        #expect(events == [
            .interactionStarted(id: "v1_abc"),
            .textDelta("Hello "),
            .textDelta("world!"),
            .completed(interactionID: "v1_abc")
        ])
    }

    @Test func emptyStreamThrowsEmptyResponse() async {
        let provider = makeProvider(transport: MockTransport(lines: [
            "event: interaction.created",
            "data: {\"interaction\":{\"id\":\"v1_abc\"},\"event_type\":\"interaction.created\"}",
            "",
            "event: interaction.completed",
            "data: {\"interaction\":{\"id\":\"v1_abc\",\"status\":\"completed\"},\"event_type\":\"interaction.completed\"}",
            ""
        ]))
        do {
            for try await _ in provider.stream(LLMRequest(input: "Hi")) {}
            Issue.record("Expected emptyResponse")
        } catch {
            #expect(error as? ProviderError == .emptyResponse)
        }
    }

    @Test func failedInteractionThrowsServerError() async {
        let provider = makeProvider(transport: MockTransport(lines: [
            "event: interaction.failed",
            "data: {\"interaction\":{\"id\":\"v1_abc\",\"status\":\"failed\",\"error\":{\"message\":\"Blocked by safety\"}},\"event_type\":\"interaction.failed\"}",
            ""
        ]))
        do {
            for try await _ in provider.stream(LLMRequest(input: "Hi")) {}
            Issue.record("Expected server error")
        } catch {
            #expect(error as? ProviderError == .server("Blocked by safety"))
        }
    }

    @Test func transportErrorPropagates() async {
        let provider = makeProvider(transport: MockTransport(error: ProviderError.http(status: 401, message: "bad key")))
        do {
            for try await _ in provider.stream(LLMRequest(input: "Hi")) {}
            Issue.record("Expected http error")
        } catch {
            #expect(error as? ProviderError == .http(status: 401, message: "bad key"))
        }
    }

    @Test func errorMessages() {
        #expect(ProviderError.http(status: 401, message: "x").userMessage.contains("isn't valid"))
        #expect(ProviderError.http(status: 429, message: "x").userMessage.contains("Rate limit"))
        #expect(ProviderError.http(status: 404, message: "x").userMessage.contains("model"))
        #expect(ProviderError.http(status: 503, message: "x").userMessage.contains("trouble"))
    }

    @Test func extractErrorMessage() {
        let body = "{\"error\":{\"code\":400,\"message\":\"API key not valid.\",\"status\":\"INVALID_ARGUMENT\"}}"
        #expect(URLSessionTransport.extractErrorMessage(body) == "API key not valid.")
        #expect(URLSessionTransport.extractErrorMessage("plain failure") == "plain failure")
    }
}

// MARK: - Prompts

struct PromptBuilderTests {
    @Test func inlineInputIncludesInstructionAndText() {
        let input = PromptBuilder.inlineInput(instruction: "Fix grammar", text: "Helo wrld")
        #expect(input.contains("Instruction: Fix grammar"))
        #expect(input.contains("Helo wrld"))
    }

    @Test func summaryDisplayTextForBuiltIns() {
        let summarize = BuiltInActions.summary[0]
        #expect(PromptBuilder.summaryDisplayText(for: summarize, selectedText: "long text") == "Summarize the selected text")
        let table = BuiltInActions.summary[2]
        #expect(PromptBuilder.summaryDisplayText(for: table, selectedText: "long text") == "Turn the selected text into a table")
        let custom = WritingAction(name: "Bullets", instruction: "Make bullets", kind: .summary)
        #expect(PromptBuilder.summaryDisplayText(for: custom, selectedText: "long text").hasPrefix("Bullets — long text"))
    }

    @Test func snippetCollapsesWhitespaceAndTruncates() {
        #expect(PromptBuilder.snippet(of: "  hello\n\n  world  ") == "hello world")
        let long = String(repeating: "a", count: 200)
        let snippet = PromptBuilder.snippet(of: long, limit: 20)
        #expect(snippet.count == 21)
        #expect(snippet.hasSuffix("…"))
    }
}

// MARK: - Chat session

@MainActor
struct ChatSessionTests {
    private func waitUntilIdle(_ session: ChatSession) async {
        for _ in 0..<400 {
            if !session.isGenerating { return }
            try? await Task.sleep(nanoseconds: 2_000_000)
        }
        Issue.record("Session never became idle")
    }

    @Test func streamsAssistantReplyAndChainsInteractions() async {
        let mock = MockLLM { request in
            if request.previousInteractionID == nil {
                return eventsStream([
                    .interactionStarted(id: "v1_first"),
                    .textDelta("Hi "),
                    .textDelta("there"),
                    .completed(interactionID: "v1_first")
                ])
            }
            return eventsStream([
                .interactionStarted(id: "v1_second"),
                .textDelta("Follow-up"),
                .completed(interactionID: "v1_second")
            ])
        }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Hello")
        await waitUntilIdle(session)

        #expect(session.messages.count == 2)
        #expect(session.messages[0].role == .user)
        #expect(session.messages[1].text == "Hi there")
        #expect(session.messages[1].isStreaming == false)
        #expect(session.interactionID == "v1_first")

        session.send("And then?")
        await waitUntilIdle(session)

        #expect(session.messages.count == 4)
        #expect(session.messages[3].text == "Follow-up")
        #expect(session.interactionID == "v1_second")

        let requests = mock.requests
        #expect(requests.count == 2)
        #expect(requests[0].systemInstruction == "Sys")
        #expect(requests[0].previousInteractionID == nil)
        #expect(requests[1].previousInteractionID == "v1_first")
        #expect(requests[1].systemInstruction == "Sys")
        #expect(requests[1].input == "And then?")
    }

    @Test func displayTextReplacesShownUserMessage() async {
        let mock = MockLLM { _ in
            eventsStream([.textDelta("Summary"), .completed(interactionID: "v1_x")])
        }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Summarize this:\n\"\"\"secret source\"\"\"", displayText: "Summarize the selected text")
        await waitUntilIdle(session)

        #expect(session.messages[0].text == "Summarize the selected text")
        #expect(mock.requests[0].input == "Summarize this:\n\"\"\"secret source\"\"\"")
        #expect(session.messages[1].text == "Summary")
    }

    @Test func failureSetsErrorMessage() async {
        let mock = MockLLM { _ in
            AsyncThrowingStream { continuation in
                continuation.finish(throwing: ProviderError.http(status: 429, message: "quota"))
            }
        }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Hello")
        await waitUntilIdle(session)

        #expect(session.messages[1].errorMessage != nil)
        #expect(session.messages[1].errorMessage?.contains("Rate limit") == true)
        #expect(session.interactionID == nil)
        #expect(session.isGenerating == false)
    }

    @Test func retryResendsLastInputAfterFailure() async {
        final class Counter: @unchecked Sendable {
            var value = 0
        }
        let counter = Counter()
        let mock = MockLLM { _ in
            counter.value += 1
            if counter.value == 1 {
                return AsyncThrowingStream { continuation in
                    continuation.finish(throwing: ProviderError.network("offline"))
                }
            }
            return eventsStream([.textDelta("Recovered"), .completed(interactionID: "v1_ok")])
        }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Hello")
        await waitUntilIdle(session)
        #expect(session.messages[1].errorMessage != nil)

        session.retryLast()
        await waitUntilIdle(session)

        #expect(session.messages.count == 2)
        #expect(session.messages[1].text == "Recovered")
        #expect(session.messages[1].errorMessage == nil)
        #expect(mock.requests.count == 2)
        #expect(mock.requests[1].input == "Hello")
    }

    @Test func cancelMarksStreamingMessageStopped() async {
        let mock = MockLLM { _ in
            eventsStream([.textDelta("Partial"), .textDelta(" never arrives")], delayNanoseconds: 50_000_000)
        }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Hello")
        try? await Task.sleep(nanoseconds: 20_000_000)
        session.cancel()

        #expect(session.isGenerating == false)
        #expect(session.messages[1].isStreaming == false)
        let textAtCancel = session.messages[1].text
        try? await Task.sleep(nanoseconds: 120_000_000)
        #expect(session.messages[1].text == textAtCancel)
    }

    @Test func emptyReplyBecomesError() async {
        let mock = MockLLM { _ in eventsStream([.interactionStarted(id: "v1_x"), .completed(interactionID: "v1_x")]) }
        let session = ChatSession(provider: mock, systemInstruction: "Sys")
        session.send("Hello")
        await waitUntilIdle(session)
        #expect(session.interactionID == nil)
        #expect(session.messages[1].errorMessage != nil)
    }
}

// MARK: - Command store

struct CommandStoreTests {
    private func tempURL() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("inkwell-tests-\(UUID().uuidString)", isDirectory: true)
            .appendingPathComponent("commands.json")
    }

    @Test func addReloadUpdateRemove() throws {
        let url = tempURL()
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }

        let store = CommandStore(fileURL: url)
        #expect(store.commands.isEmpty)

        let added = try #require(store.add(name: "  Shorter ", instruction: " Make it shorter ", kind: .inline))
        #expect(added.name == "Shorter")
        #expect(added.instruction == "Make it shorter")
        #expect(added.isBuiltIn == false)

        let reloaded = CommandStore(fileURL: url)
        #expect(reloaded.commands.count == 1)
        #expect(reloaded.commands[0].name == "Shorter")

        var edited = reloaded.commands[0]
        edited.name = "Much shorter"
        edited.kind = .summary
        reloaded.update(edited)

        let again = CommandStore(fileURL: url)
        #expect(again.commands[0].name == "Much shorter")
        #expect(again.commands[0].kind == .summary)

        again.remove(id: edited.id)
        #expect(CommandStore(fileURL: url).commands.isEmpty)
    }

    @Test func rejectsBlankCommands() {
        let url = tempURL()
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = CommandStore(fileURL: url)
        #expect(store.add(name: " ", instruction: "Do something", kind: .inline) == nil)
        #expect(store.add(name: "Name", instruction: "  ", kind: .inline) == nil)
        #expect(store.commands.isEmpty)
    }
}

// MARK: - Markdown parser

struct MarkdownParserTests {
    @Test func headingsParagraphsAndRules() {
        let blocks = MarkdownParser.parse("""
        # Title

        Some **bold** text
        that wraps.

        ---

        ### Small heading
        """)
        #expect(blocks.map(\.kind) == [
            .heading(level: 1, text: "Title"),
            .paragraph("Some **bold** text that wraps."),
            .divider,
            .heading(level: 3, text: "Small heading")
        ])
    }

    @Test func lists() {
        let blocks = MarkdownParser.parse("""
        - one
        * two
        + three

        1. first
        2) second
        """)
        #expect(blocks.map(\.kind) == [
            .bullet(["one", "two", "three"]),
            .numbered(["first", "second"])
        ])
    }

    @Test func codeBlocksAndQuotes() {
        let blocks = MarkdownParser.parse("""
        ```swift
        let x = 1
        print(x)
        ```

        > quoted line
        > second line
        """)
        #expect(blocks.map(\.kind) == [
            .code(language: "swift", code: "let x = 1\nprint(x)"),
            .quote("quoted line\nsecond line")
        ])
    }

    @Test func table() {
        let blocks = MarkdownParser.parse("""
        Here is a table:

        | Name | Score |
        | --- | :---: |
        | Ada | 10 |
        | Grace | 9 |

        Done.
        """)
        #expect(blocks.map(\.kind) == [
            .paragraph("Here is a table:"),
            .table(header: ["Name", "Score"], rows: [["Ada", "10"], ["Grace", "9"]]),
            .paragraph("Done.")
        ])
    }

    @Test func unclosedCodeFenceDoesNotLoop() {
        let blocks = MarkdownParser.parse("```\nlet x = 1")
        #expect(blocks.map(\.kind) == [.code(language: "", code: "let x = 1")])
    }

    @Test func emptyInput() {
        #expect(MarkdownParser.parse("").isEmpty)
        #expect(MarkdownParser.parse("   \n\n ").isEmpty)
    }
}
