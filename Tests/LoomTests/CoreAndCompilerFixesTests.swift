import Foundation
import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class CoreAndCompilerFixesTests: XCTestCase {
    func testGlyphCaretRules() {
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x41))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x20))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x410))
        XCTAssertTrue(LoomGlyphCaretRules.isPlain(0x2014))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0x0A))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0xAD))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0x0627))
        XCTAssertFalse(LoomGlyphCaretRules.isPlain(0xD83D))

        let emoji = "a😀" as NSString
        XCTAssertTrue(LoomGlyphCaretRules.startsVisibleCharacter(in: emoji, at: 1))
        XCTAssertFalse(LoomGlyphCaretRules.startsVisibleCharacter(in: emoji, at: 2))
        XCTAssertTrue(LoomGlyphCaretRules.isPlainEdge(in: emoji, at: 0, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: emoji, from: 1, to: 3, startsRun: true))

        let control = "a\nb" as NSString
        XCTAssertFalse(LoomGlyphCaretRules.startsVisibleCharacter(in: control, at: 1))
        XCTAssertFalse(LoomGlyphCaretRules.isPlainEdge(in: control, at: 0, start: 0, end: 3))

        let combining = "e\u{0301}b" as NSString
        XCTAssertFalse(LoomGlyphCaretRules.isPlainEdge(in: combining, at: 0, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: combining, from: 0, to: 2, startsRun: true))
        XCTAssertFalse(LoomGlyphCaretRules.isCharacter(in: combining, from: 1, to: 2, startsRun: true))
        XCTAssertTrue(LoomGlyphCaretRules.isCharacter(in: combining, from: 1, to: 2, startsRun: false))

        XCTAssertTrue(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi " as NSString, start: 0, end: 3))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi  " as NSString, start: 0, end: 4))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: " " as NSString, start: 0, end: 1))
        XCTAssertFalse(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi \n" as NSString, start: 0, end: 3))
        XCTAssertTrue(LoomGlyphCaretRules.endsWithSpaceAfterWord(in: "hi 😀" as NSString, start: 0, end: 3))

        XCTAssertEqual(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 8, beforeAdvance: 8, beforeKern: 0,
                glyphPen: 8, glyphAdvance: 8, afterAdvance: nil, afterKern: nil, centersInKerning: false
            ),
            8
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 9, beforeAdvance: 8, beforeKern: 0,
                glyphPen: 9, glyphAdvance: 8, afterAdvance: nil, afterKern: nil, centersInKerning: true
            )
        )
        XCTAssertEqual(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 8, afterAdvance: 8, afterKern: 0, centersInKerning: true
            ),
            10
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 8, afterAdvance: 8, afterKern: 0, centersInKerning: false
            )
        )
        XCTAssertNil(
            LoomGlyphCaretRules.kernedCaretOffset(
                previousPen: 0, previousAdvance: 12, beforeAdvance: 8, beforeKern: 4,
                glyphPen: 12, glyphAdvance: 0, afterAdvance: 0, afterKern: 0, centersInKerning: true
            )
        )
    }
}
