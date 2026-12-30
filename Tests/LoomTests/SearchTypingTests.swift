import XCTest
@testable import LoomCore

final class SearchTypingTests: XCTestCase {
    func testGlyphCaretRulesKeepsGlyphsEdgeCases() {
        XCTAssertTrue(LoomGlyphCaretRules.keepsGlyphs(recoloredAt: [3, 6], in: "Station Hall"))
        XCTAssertTrue(LoomGlyphCaretRules.keepsGlyphs(recoloredAt: [], in: "Station Hall"))
        XCTAssertFalse(LoomGlyphCaretRules.keepsGlyphs(recoloredAt: [0], in: "Station Hall"))
        XCTAssertFalse(LoomGlyphCaretRules.keepsGlyphs(recoloredAt: [12], in: "Station Hall"))
        XCTAssertFalse(LoomGlyphCaretRules.keepsGlyphs(recoloredAt: [-1], in: "Station Hall"))
    }

    func testRuntimePaintOnlySpanDirty() throws {
        let spanRT = try loomRuntime("""
        state spans = [["text": "Station Hall"]]
        Text(spans: spans).id("t")
        """, trust: .app)
        _ = spanRT.flush()
        var foundText: Element? = spanRT.root.kind == .text ? spanRT.root : nil
        if foundText == nil { spanRT.root.forEachDescendant { if $0.kind == .text { foundText = $0 } } }
        let textEl = try XCTUnwrap(foundText)
        textEl.setBit(Element.measuredBit, true)
        textEl.dirty = []

        spanRT.set("spans", .list([
            .record(["text": .string("Sta"), "color": .string("accent"), "background": .string("accent@0.15"), "backgroundPadding": .int(0)]),
            .record(["text": .string("tion Hall")]),
        ]))
        _ = spanRT.flush()
        XCTAssertTrue(textEl.dirty.contains(.paint))
        XCTAssertFalse(textEl.dirty.contains(.layout))

        textEl.dirty = []
        spanRT.set("spans", .list([
            .record(["text": .string("Sta"), "color": .string("accent"), "background": .string("accent@0.15"), "backgroundPadding": .int(2)]),
            .record(["text": .string("tion Hall")]),
        ]))
        _ = spanRT.flush()
        XCTAssertTrue(textEl.dirty.contains(.layout))

        textEl.dirty = []
        spanRT.set("spans", .list([.record(["text": .string("عندما نلتقي")])]))
        _ = spanRT.flush()
        textEl.setBit(Element.measuredBit, true)
        textEl.dirty = []
        spanRT.set("spans", .list([
            .record(["text": .string("عندما ")]),
            .record(["text": .string("نلتقي"), "color": .string("accent")]),
        ]))
        _ = spanRT.flush()
        XCTAssertTrue(textEl.dirty.contains(.layout))
    }
}
