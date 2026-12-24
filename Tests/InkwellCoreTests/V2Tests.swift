import Testing
import Foundation
@testable import InkwellCore

struct ModelCatalogTests {
    @Test func picksNewestStableFlashLite() {
        let names = ["gemini-3.1-flash-lite", "gemini-3.5-flash-lite", "gemini-3.8-flash",
                     "gemini-3.9-flash-lite-preview", "gemini-2.5-flash-lite"]
        #expect(ModelCatalog.pickLite(from: names) == "gemini-3.5-flash-lite")
        #expect(ModelCatalog.pickLite(from: ["gemini-3.8-flash"]) == nil)
    }

    @Test func parsesPageAndSkipsNonTextModels() throws {
        let json = """
        {"models":[
          {"name":"models/gemini-3.5-flash-lite","supportedGenerationMethods":["generateContent"]},
          {"name":"models/gemini-3.8-flash-lite-tts","supportedGenerationMethods":["generateContent"]},
          {"name":"models/gemini-embedding-2","supportedGenerationMethods":["embedContent"]}
        ],"nextPageToken":"abc"}
        """
        let page = try ModelCatalog.parsePage(Data(json.utf8))
        #expect(page.models == ["gemini-3.5-flash-lite"])
        #expect(page.nextPageToken == "abc")
    }
}

struct TextDiffTests {
    @Test func findsChangedWords() {
        #expect(TextDiff.segments(from: "I has a cat.", to: "I have a cat.") == [
            .init(.same, "I "), .init(.removed, "has"), .init(.added, "have"), .init(.same, " a cat.")
        ])
        #expect(TextDiff.segments(from: "", to: "") == [])
    }

    @Test func keepsFormattingAndLinks() {
        let bold = NSAttributedString.Key("bold")
        let original = NSMutableAttributedString(string: "See teh docs now 🙂")
        original.addAttribute(bold, value: true, range: NSRange(location: 4, length: 3))
        original.addAttribute(.link, value: "https://example.com", range: NSRange(location: 8, length: 4))
        let result = TextDiff.applying("See the docs now 🙂", to: original)
        #expect(result.string == "See the docs now 🙂")
        #expect(result.attribute(bold, at: 4, effectiveRange: nil) as? Bool == true)
        #expect(result.attribute(.link, at: 8, effectiveRange: nil) as? String == "https://example.com")
        #expect(result.attribute(bold, at: 0, effectiveRange: nil) == nil)
    }
}

struct PersonalizationTests {
    @Test func addsDictionaryAndToneExceptForProofread() {
        let rewrite = BuiltInActions.inline[1]
        let text = PromptBuilder.inlineSystem(dictionary: ["Santosh", " "], tone: "casual", action: rewrite)
        #expect(text.contains("Santosh"))
        #expect(text.contains("casual"))
        let proofread = PromptBuilder.inlineSystem(dictionary: [], tone: "casual", action: BuiltInActions.inline[0])
        #expect(!proofread.contains("casual"))
    }

    @Test func historyIsCappedAndCleared() {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("inkwell-\(UUID()).json")
        let store = HistoryStore(fileURL: url)
        for index in 0..<(HistoryStore.limit + 3) {
            store.add(HistoryEntry(action: "A", original: "o", result: "\(index)"))
        }
        #expect(HistoryStore(fileURL: url).entries.count == HistoryStore.limit)
        #expect(store.entries.first?.result == "\(HistoryStore.limit + 2)")
        store.clear()
        #expect(HistoryStore(fileURL: url).entries.isEmpty)
    }
}
