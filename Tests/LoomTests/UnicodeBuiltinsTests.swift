import Foundation
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class UnicodeBuiltinsTests: XCTestCase {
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

    func testGlyphCountTellsWhichEmojiTakeASkinTone() throws {
        #if canImport(AppKit)
        XCTAssertEqual(LoomTextMeasure.glyphCount(""), 0)
        XCTAssertEqual(LoomTextMeasure.glyphCount("👍🏻"), 1)
        XCTAssertEqual(LoomTextMeasure.glyphCount("ab"), 2)
        XCTAssertNil(LoomTextMeasure.glyphCount(String(repeating: "a", count: 5000)))
        #endif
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
