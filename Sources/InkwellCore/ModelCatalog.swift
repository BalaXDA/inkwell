import Foundation

/// Lists the models available to an API key and picks a Flash-Lite one.
/// Google's list does not say which models are free, so the choice is by name.
public enum ModelCatalog {
    public static let fallback = "gemini-3.5-flash-lite"

    private struct Page: Decodable {
        struct Model: Decodable {
            var name: String
            var supportedGenerationMethods: [String]?
        }
        var models: [Model]?
        var nextPageToken: String?
    }

    /// Reads one page of `GET /v1beta/models`.
    public static func parsePage(_ data: Data) throws -> (models: [String], nextPageToken: String?) {
        let page = try JSONDecoder().decode(Page.self, from: data)
        let excluded = ["image", "tts", "live", "audio", "embedding", "transcribe", "robotics", "omni", "computer"]
        let names = (page.models ?? []).compactMap { model -> String? in
            guard model.supportedGenerationMethods?.contains("generateContent") ?? false else { return nil }
            let name = model.name.replacingOccurrences(of: "models/", with: "")
            guard name.hasPrefix("gemini-"), !excluded.contains(where: name.contains) else { return nil }
            return name
        }
        return (names, page.nextPageToken)
    }

    /// The highest-versioned stable `gemini-X.Y-flash-lite`.
    public static func pickLite(from names: [String]) -> String? {
        names.compactMap { name -> (String, Double)? in
            guard name.hasPrefix("gemini-"), name.hasSuffix("-flash-lite") else { return nil }
            let version = name.dropFirst("gemini-".count).dropLast("-flash-lite".count)
            guard let number = Double(version) else { return nil }
            return (name, number)
        }
        .max { $0.1 < $1.1 }?.0
    }

    public static func fetch(apiKey: String, session: URLSession = .shared) async throws -> [String] {
        var names: [String] = []
        var token: String?
        repeat {
            var components = URLComponents(string: "https://generativelanguage.googleapis.com/v1beta/models")!
            components.queryItems = [URLQueryItem(name: "pageSize", value: "1000")]
            if let token { components.queryItems?.append(URLQueryItem(name: "pageToken", value: token)) }
            var request = URLRequest(url: components.url!)
            request.setValue(apiKey, forHTTPHeaderField: "x-goog-api-key")
            let (data, response) = try await session.data(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard (200..<300).contains(status) else {
                let body = String(decoding: data, as: UTF8.self)
                throw ProviderError.http(status: status, message: URLSessionTransport.extractErrorMessage(body))
            }
            let page = try parsePage(data)
            names += page.models
            token = page.nextPageToken
        } while token?.isEmpty == false
        return names
    }
}
