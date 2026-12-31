import CLoomBridge
import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class EditorWordsWithoutSpacesTests: XCTestCase {
    #if LOOM_PORTABLE
    private func word(_ text: String, _ index: Int) -> String { (text as NSString).substring(with: LoomCoreTextBackend.wordRange(text, at: index)) }

    func testADoubleClickOnATextTakesOneWord() {
        XCTAssertEqual(word("one\n我们周末去", 7), "周末")
        XCTAssertEqual(word("พรุ่งนี้เรา", 6), "นี้")
        XCTAssertEqual(word("don't今天 ok", 3), "don't")
        XCTAssertEqual(word("don't今天 ok", 6), "今天")
        XCTAssertEqual(word("𠮷野家", 1), "𠮷")
        XCTAssertEqual(word("今天，。明天", 2), "，")
        XCTAssertEqual(word("今天  明天", 3), "  ")
        XCTAssertEqual(word("今天\n明天", 2), "\n")
        XCTAssertEqual(word("今天.明天", 2), ".")
        XCTAssertEqual(word("한국어를 배워요", 2), "한국어를")
        XCTAssertEqual(word("می\u{200c}خواهم", 1), "می\u{200c}خواهم")
        XCTAssertEqual(word("ok👍今天", 3), "👍")
        XCTAssertEqual(LoomCoreTextBackend.wordRange("a\t\u{301}b", at: 1), ("a\t\u{301}b" as NSString).rangeOfComposedCharacterSequence(at: 1))
    }

    func testADoubleClickInsideALetterTakesItsWholeWord() {
        XCTAssertEqual([0, 1, 2].map { word("น้ำ", $0) }, ["น้ำ", "น้ำ", "น้ำ"])
        XCTAssertEqual(word("ok น้ำ", 5), "น้ำ")
        XCTAssertEqual([0, 1, 2, 3, 4].map { word("ทำน้ำ", $0) }, ["ทำ", "ทำ", "น้ำ", "น้ำ", "น้ำ"])
        XCTAssertEqual([0, 1].map { word("ນຳ", $0) }, ["ນຳ", "ນຳ"])
    }
    #endif
}
