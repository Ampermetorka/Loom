import Foundation
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class UnicodeBuiltinsTests: XCTestCase {
    private func run(_ expression: String, _ inputs: [String]) throws -> [Value] {
        let runtime = try testPage("state inputs = []\nstate out = []\non run { out = map(inputs, v => \(expression)) }\nText(\"\")", state: ["inputs": .list(inputs.map(Value.string))])
        _ = runtime.handle("run")
        return runtime.value(of: "out")?.asList ?? []
    }

    func testSplitWhitespaceMatchesCharacterIsWhitespace() throws {
        let inputs = [
            "  Hello\tWorld ", "a\r\nb", "x\u{85}y", "a\u{a0}b", "a\u{2028}b", "a\u{3000}b", "a\u{200b}b", "a\u{feff}b",
            "İstanbul", "ПРИВЕТ  мир", "", "   ", "a\u{180e}b",
            "a\u{1680}b\u{202f}c\u{205f}d\u{2000}e\u{200a}f\u{2029}g\u{0b}h\u{0c}i", "e\u{301} \u{301}x",
        ]
        let out = try run("lower(join(splitWhitespace(v), \" \"))", inputs)
        let expected = inputs.map { $0.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ").lowercased() }
        XCTAssertEqual(out, expected.map(Value.string))
        XCTAssertEqual(out[0], .string("hello world"))
        XCTAssertEqual(out[6], .string("a\u{200b}b"))
        XCTAssertEqual(out[14], .string("e\u{301} x"))
        XCTAssertEqual(try run("splitWhitespace(v)", [" a  b "]), [.list([.string("a"), .string("b")])])
    }

    func testPreviewPrefixDropsLooseMarksInAnyText() {
        XCTAssertEqual(Array("\n\u{300}\u{200D}a".previewPrefix(lines: 1).utf16), [0x0A, 0x200D, 0x61])
        XCTAssertEqual(Array("\u{300}\u{94D}\u{200D}🏽".previewPrefix(lines: 1).utf16), [0x200D, 0xD83C, 0xDFFD])
        let pieces = ["\n", "\u{1}", " ", "a", "\u{300}", "\u{33D}", "\u{200D}", "👍", "🏽", "\u{FE0F}", "\u{20E3}", "क", "\u{94D}", "\r\n", "🇫"]
        for _ in 0 ..< 3_000 {
            let text = (0 ..< 8).map { _ in pieces.randomElement() ?? "" }.joined(), (end, removals) = text.previewBounds(visibleCharacters: 400, markBudget: 400)
            XCTAssertTrue(zip(removals, removals.dropFirst()).allSatisfy { NSMaxRange($0) <= $1.location }, "\(removals)")
            let removed = IndexSet(removals.flatMap { $0.location ..< NSMaxRange($0) }), units = Array(text.utf16)
            XCTAssertEqual(Array(text.previewPrefix(lines: 1).utf16), (0 ..< end).filter { !removed.contains($0) }.map { units[$0] }, "\(units)")
        }
    }

    func testStringLiteralsKeepCombiningScalarsAfterTheOpeningQuote() throws {
        let runtime = try testPage("state tones = [\"🏻\", \"🏽🏿\", \"\u{301}x\", \"\u{FE0F}\"]\nstate word = \"caf\u{65}\u{301}\"\nText(\"\u{FE0F}\" + \"🏽\")")
        XCTAssertEqual(runtime.value(of: "tones"), .list([.string("🏻"), .string("🏽🏿"), .string("\u{301}x"), .string("\u{FE0F}")]))
        XCTAssertEqual(runtime.value(of: "word"), .string("caf\u{65}\u{301}"))
        XCTAssertEqual(runtime.root.style.text, "\u{FE0F}🏽")
        let long = String(repeating: "x", count: 600)
        let compact = try LoomCompiler.compile("state tone = \"🏽\"\nstate pad = \"\(long)\"\nText(tone)")
        XCTAssertEqual(LoomTestPage(document: compact).value(of: "tone"), .string("🏽"))
    }

    func testGlyphCountTellsWhichEmojiTakeASkinTone() throws {
        XCTAssertEqual(LoomTextMeasure.glyphCount(""), 0)
        XCTAssertEqual(LoomTextMeasure.glyphCount("👍🏻"), 1)
        XCTAssertEqual(LoomTextMeasure.glyphCount("ab"), 2)
        XCTAssertNil(LoomTextMeasure.glyphCount(String(repeating: "a", count: 5000)))
        XCTAssertEqual(LoomLibraries.standard.callPure("text.glyphCount", [.string("👨‍👩‍👧")]), .int(1))
        let runtime = try testPage("import text\nstate inputs = []\nstate out = []\non run { out = map(inputs, v => text.glyphCount(emojiWithSkinTone(v, fromCodepoints([127995]))) == 1) }\nText(\"\")", state: ["inputs": .list(["👍", "✌", "❤", "🧑‍🤝‍🧑", "a"].map(Value.string))], libraries: LoomLibraries.standard)
        _ = runtime.handle("run")
        XCTAssertEqual(runtime.value(of: "out"), .list([.bool(true), .bool(true), .bool(false), .bool(false), .bool(false)]))
    }

    #if canImport(AppKit)
    func testRightToLeftReadsTheFirstGlyphRunsDirection() throws {
        XCTAssertTrue(LoomTextMeasure.rightToLeft("عرض المزيد"))
        XCTAssertTrue(LoomTextMeasure.rightToLeft("שלום עולם"))
        XCTAssertFalse(LoomTextMeasure.rightToLeft("Show more"))
        XCTAssertFalse(LoomTextMeasure.rightToLeft("Ещё"))
        XCTAssertFalse(LoomTextMeasure.rightToLeft(""))
        XCTAssertFalse(LoomTextMeasure.rightToLeft(String(repeating: "ש", count: 5000)))
        XCTAssertEqual(LoomLibraries.standard.callPure("text.rightToLeft", [.string("عرض المزيد")]), .bool(true))
        let runtime = try testPage("import text\nstate inputs = []\nstate out = []\non run { out = map(inputs, v => text.rightToLeft(v) ? 0 : 10) }\nText(\"\")", state: ["inputs": .list(["Show more", "عرض المزيد"].map(Value.string))], libraries: LoomLibraries.standard)
        _ = runtime.handle("run")
        XCTAssertEqual(runtime.value(of: "out"), .list([.int(10), .int(0)]))
    }
    #endif
}
