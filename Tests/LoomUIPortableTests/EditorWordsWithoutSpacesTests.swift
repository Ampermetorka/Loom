import CLoomBridge
import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class EditorWordsWithoutSpacesTests: XCTestCase {
    private func layout(_ text: String) -> TextEditorLines { TextEditorLines(TextEditorSample.plain(text), width: 200) }

    private func nextWord(_ laid: TextEditorLines, from index: Int, forward: Bool) -> Int {
        let pose = LoomEditorPose(anchor: index, head: index, isUpstream: false, hasGoal: false, x: 0, y: 0)
        return laid.target(forward ? "moveWordForward:" : "moveWordBackward:", from: pose, height: 0)?.head ?? index
    }

    func testWordsInSeveralParagraphs() {
        let laid = layout("我们周末去\n\nพรุ่งนี้เรา\nok 公园散步。")
        XCTAssertEqual([0, 3, 4].map(laid.word(at:)), [NSRange(location: 0, length: 2), NSRange(location: 2, length: 2), NSRange(location: 4, length: 1)])
        XCTAssertEqual([9, 12, 16].map(laid.word(at:)), [NSRange(location: 7, length: 5), NSRange(location: 12, length: 3), NSRange(location: 15, length: 3)])
        XCTAssertEqual(laid.word(at: 24), NSRange(location: 24, length: 2))

        var forward = [0], backward = [27]
        laid.system = .linux
        while let last = forward.last, last < 27, forward.count < 30 { forward.append(nextWord(laid, from: last, forward: true)) }
        while let last = backward.last, last > 0, backward.count < 30 { backward.append(nextWord(laid, from: last, forward: false)) }
        XCTAssertEqual(forward, [0, 2, 4, 5, 12, 15, 18, 21, 24, 26, 27])
        XCTAssertEqual(backward, [27, 24, 22, 19, 15, 12, 7, 4, 2, 0])
    }

    func testWordsOfTextsWithoutSpacesEqualTheMac() {
        for (text, ahead, behind, inside) in Self.recorded {
            let laid = layout(text)
            laid.system = .mac
            var walked = [0], back = [laid.text.length]
            for _ in ahead { walked.append(nextWord(laid, from: walked[walked.count - 1], forward: true)) }
            for _ in behind { back.append(nextWord(laid, from: back[back.count - 1], forward: false)) }
            XCTAssertEqual(Array(walked.dropFirst()), ahead, text)
            XCTAssertEqual(Array(back.dropFirst()), behind, text)
            for word in inside { XCTAssertEqual(laid.word(at: word[0]), NSRange(word[1]..<word[2]), "\(text) \(word[0])") }
        }
    }

    func testWordKeysCrossEmptyParagraphs() {
        let laid = layout("我们公园\n\n \n。\n散步公园")
        laid.system = .linux
        XCTAssertEqual(nextWord(laid, from: 10, forward: false), 2)
        XCTAssertEqual(nextWord(laid, from: 4, forward: true), 12)
        let end = LoomEditorPose(anchor: 14, head: 14, isUpstream: false, hasGoal: false, x: 0, y: 0)
        XCTAssertEqual(laid.target("deleteWordBackward:", from: end).map { $0.anchor..<$0.head }, 12..<14)
        XCTAssertEqual(laid.target("deleteWordForward:", from: .init()).map { $0.anchor..<$0.head }, 0..<2)
    }

    private static let recorded: [(String, [Int], [Int], [[Int]])] = [
        ("𠮷野家", [2, 4], [2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4]]),
        ("我们周末去公园散步", [2, 4, 5, 7, 9], [7, 5, 4, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4], [4, 4, 5], [5, 5, 7], [6, 5, 7], [7, 7, 9], [8, 7, 9]]),
        ("我們週末去公園散步", [2, 4, 5, 7, 9], [7, 5, 4, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4], [4, 4, 5], [5, 5, 7], [6, 5, 7], [7, 7, 9], [8, 7, 9]]),
        ("她说「明天见」，然后走了。", [1, 2, 5, 6, 10, 12, 13], [10, 8, 5, 3, 1, 0], [[0, 0, 1], [1, 1, 2], [3, 3, 5], [4, 3, 5], [5, 5, 6], [8, 8, 10], [9, 8, 10], [10, 10, 12], [11, 10, 12], [12, 12, 13]]),
        ("漢字を読む", [2, 3, 5], [3, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 3], [3, 3, 5], [4, 3, 5]]),
        ("漢字를 읽다", [2, 3, 6], [4, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 3], [4, 4, 6], [5, 4, 6]]),
        ("พรุ่งนี้เราไปทะเล", [5, 8, 11, 13, 17], [13, 11, 8, 5, 0], [[0, 0, 5], [4, 0, 5], [5, 5, 8], [7, 5, 8], [8, 8, 11], [10, 8, 11], [11, 11, 13], [12, 11, 13], [13, 13, 17], [16, 13, 17]]),
        ("ถ้า iPhone手机壳", [3, 10, 12, 13], [12, 10, 4, 0], [[0, 0, 3], [2, 0, 3], [4, 4, 10], [9, 4, 10], [10, 10, 12], [11, 10, 12], [12, 12, 13]]),
        ("שלום 你好 עולם", [4, 7, 12], [8, 5, 0], [[0, 0, 4], [3, 0, 4], [5, 5, 7], [6, 5, 7], [8, 8, 12], [11, 8, 12]]),
        ("第3章\n今天.明天\n\ndon't今天", [1, 2, 3, 6, 9, 16, 18], [16, 11, 7, 4, 2, 1, 0], [[0, 0, 1], [1, 1, 2], [2, 2, 3], [4, 4, 6], [5, 4, 6], [7, 7, 9], [8, 7, 9], [11, 11, 16], [15, 11, 16], [16, 16, 18], [17, 16, 18]]),
        ("ｶﾀｶﾅで書く", [4, 5, 7], [5, 4, 0], [[0, 0, 4], [3, 0, 4], [4, 4, 5], [5, 5, 7], [6, 5, 7]]),
        ("ថ្ងៃនេះអាកាសធាតុល្អ", [7, 16, 19], [16, 7, 0], [[0, 0, 7], [6, 0, 7], [7, 7, 16], [15, 7, 16], [16, 16, 19], [18, 16, 19]]),
        ("ມື້ນີ້ອາກາດດີ", [6, 11, 13], [11, 6, 0], [[0, 0, 6], [5, 0, 6], [6, 6, 11], [10, 6, 11], [11, 11, 13], [12, 11, 13]]),
        ("𠮷野家\n我们周末去公园散步\n我們週末去公園散步\n她说「明天见」，然后走了。\n漢字を読む\n漢字를 읽다\nพรุ่งนี้เราไปทะเล\nถ้า iPhone手机壳\nשלום 你好 עולם\n第3章\n今天.明天\n\ndon't今天\nｶﾀｶﾅで書く\nថ្ងៃនេះអាកាសធាតុល្អ\nມື້ນີ້ອາກາດດີ", [2, 4, 7, 9, 10, 12, 14, 17, 19, 20, 22, 24, 26, 27, 30, 31, 35, 37, 41, 42, 44, 47, 48, 51, 57, 60, 63, 65, 69, 73, 80, 82, 83, 88, 91, 96, 98, 99, 100, 103, 106, 113, 115, 120, 121, 123, 131, 140, 143, 150, 155, 157], [155, 150, 144, 140, 131, 124, 121, 120, 116, 113, 108, 104, 101, 99, 98, 97, 92, 89, 84, 82, 80, 74, 70, 65, 63, 60, 57, 52, 49, 47, 45, 42, 41, 39, 35, 33, 30, 28, 26, 25, 22, 20, 19, 17, 15, 12, 10, 9, 7, 5, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4], [5, 5, 7], [6, 5, 7], [7, 7, 9], [8, 7, 9], [9, 9, 10], [10, 10, 12], [11, 10, 12], [12, 12, 14], [13, 12, 14], [15, 15, 17], [16, 15, 17], [17, 17, 19], [18, 17, 19], [19, 19, 20], [20, 20, 22], [21, 20, 22], [22, 22, 24], [23, 22, 24], [25, 25, 26], [26, 26, 27], [28, 28, 30], [29, 28, 30], [30, 30, 31], [33, 33, 35], [34, 33, 35], [35, 35, 37], [36, 35, 37], [39, 39, 41], [40, 39, 41], [41, 41, 42], [42, 42, 44], [43, 42, 44], [45, 45, 47], [46, 45, 47], [47, 47, 48], [49, 49, 51], [50, 49, 51], [52, 52, 57], [56, 52, 57], [57, 57, 60], [59, 57, 60], [60, 60, 63], [62, 60, 63], [63, 63, 65], [64, 63, 65], [65, 65, 69], [68, 65, 69], [70, 70, 73], [72, 70, 73], [74, 74, 80], [79, 74, 80], [80, 80, 82], [81, 80, 82], [82, 82, 83], [84, 84, 88], [87, 84, 88], [89, 89, 91], [90, 89, 91], [92, 92, 96], [95, 92, 96], [97, 97, 98], [98, 98, 99], [99, 99, 100], [101, 101, 103], [102, 101, 103], [104, 104, 106], [105, 104, 106], [108, 108, 113], [112, 108, 113], [113, 113, 115], [114, 113, 115], [116, 116, 120], [119, 116, 120], [120, 120, 121], [121, 121, 123], [122, 121, 123], [124, 124, 131], [130, 124, 131], [131, 131, 140], [139, 131, 140], [140, 140, 143], [142, 140, 143], [144, 144, 150], [149, 144, 150], [150, 150, 155], [154, 150, 155], [155, 155, 157], [156, 155, 157]]),
        ("我们周末去", [2, 4, 5], [4, 2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4], [4, 4, 5]]),
        ("พรุ่งนี้เรา", [5, 8, 11], [8, 5, 0], [[0, 0, 5], [4, 0, 5], [5, 5, 8], [7, 5, 8], [8, 8, 11], [10, 8, 11]]),
        ("公园散步", [2, 4], [2, 0], [[0, 0, 2], [1, 0, 2], [2, 2, 4], [3, 2, 4]])
    ]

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
