import Foundation

public enum RewriteOptions {
    public static let actionID = "builtin.options"

    /// Splits a reply on lines containing only `---`.
    public static func parse(_ text: String) -> [String] {
        text.components(separatedBy: "\n")
            .split { $0.trimmingCharacters(in: .whitespaces) == "---" }
            .map { $0.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }
}

extension PromptBuilder {
    public static func explainInput(original: String, result: String) -> String {
        """
        Explain briefly, as a Markdown bulleted list, what changed between the original and the revised text and why.

        Original:
        \"\"\"
        \(original)
        \"\"\"

        Revised:
        \"\"\"
        \(result)
        \"\"\"
        """
    }
}

/// Retries once with another provider when the model is not found, provided
/// nothing has been received yet.
public struct FallbackProvider: LLMProvider {
    private let primary: LLMProvider
    private let recover: @Sendable () async throws -> LLMProvider

    public init(primary: LLMProvider, recover: @escaping @Sendable () async throws -> LLMProvider) {
        self.primary = primary
        self.recover = recover
    }

    public func stream(_ request: LLMRequest) -> AsyncThrowingStream<LLMEvent, Error> {
        AsyncThrowingStream { continuation in
            let task = Task {
                var received = false
                do {
                    do {
                        for try await event in primary.stream(request) {
                            received = true
                            continuation.yield(event)
                        }
                    } catch ProviderError.http(status: 404, message: _) where !received {
                        for try await event in try await recover().stream(request) {
                            continuation.yield(event)
                        }
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}

public enum UpdateCheck {
    /// Compares dotted version numbers, ignoring a leading "v".
    public static func isNewer(_ candidate: String, than current: String) -> Bool {
        func parts(_ version: String) -> [Int] {
            version.trimmingCharacters(in: CharacterSet(charactersIn: "vV "))
                .split(separator: ".").map { Int($0) ?? 0 }
        }
        var new = parts(candidate)
        var old = parts(current)
        let count = max(new.count, old.count)
        new += Array(repeating: 0, count: count - new.count)
        old += Array(repeating: 0, count: count - old.count)
        return old.lexicographicallyPrecedes(new)
    }

    /// The latest release tag of a GitHub repository given as "owner/name".
    public static func latestRelease(repository: String) async throws -> (version: String, page: URL) {
        struct Release: Decodable {
            var tag_name: String
            var html_url: URL
        }
        guard let url = URL(string: "https://api.github.com/repos/\(repository)/releases/latest") else {
            throw ProviderError.invalidURL
        }
        let (data, response) = try await URLSession.shared.data(from: url)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200 else { throw ProviderError.http(status: status, message: "No release found.") }
        let release = try JSONDecoder().decode(Release.self, from: data)
        return (release.tag_name, release.html_url)
    }
}
