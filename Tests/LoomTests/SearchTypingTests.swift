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
}
