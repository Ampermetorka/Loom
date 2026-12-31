import LoomCore
import XCTest

final class WordsWithoutSpacesTests: XCTestCase {
    private static let sentences: [[String]] = [
        ["我们", "周末", "去", "公园", "散步"],
        ["我們", "週末", "去", "公園", "散步"],
        ["漢字", "を", "読む"],
        ["พรุ่ง", "นี้", "เรา", "ไป", "ทะเล"],
        ["ថ្ងៃនេះ", "អាកាសធាតុ", "ល្អ"],
        ["ມື້ນີ້", "ອາກາດ", "ດີ"],
        ["ဒီ", "နေ့"],
        ["iPhone", "手机", "壳"],
        ["iPhone", "ケース"],
        ["今天", "_", "明天"],
        ["第", "3", "章"],
        ["don't", "今天"],
        ["𠮷", "野家"],
        ["ｶﾀｶﾅ", "で", "書く"],
        ["これ", "は", "すし"],
        ["㐂", "㐅"],
        ["𠀋", "𠮷"],
        ["\u{F900}", "\u{F901}"],
    ]

    private func forward(_ text: String, on system: LoomSystem = .linux) -> [String] {
        let edit = LoomTextEdit(text, multiline: true)
        var at = 0, steps: [String] = []
        while at < edit.length {
            let next = edit.dictionaryWord(from: at, forward: true, on: system)
            guard next > at else { return steps + ["stuck"] }
            steps.append(edit[at..<next])
            at = next
        }
        return steps
    }

    private func backward(_ text: String) -> [String] {
        let edit = LoomTextEdit(text, multiline: true)
        var at = edit.length, steps: [String] = []
        while at > 0 {
            let next = edit.dictionaryWord(from: at, forward: false)
            guard next < at else { return ["stuck"] + steps }
            steps.insert(edit[next..<at], at: 0)
            at = next
        }
        return steps
    }

    private func clicked(_ text: String) -> [String] {
        let edit = LoomTextEdit(text, multiline: true)
        var at = 0, words: [String] = []
        while at < edit.length {
            let word = edit.dictionaryWord(at: at)
            words.append(edit[word])
            at = max(at + 1, word.upperBound)
        }
        return words
    }

    func testEachWordIsAStepAndAClick() {
        for words in Self.sentences {
            let text = words.joined()
            for system in [LoomSystem.mac, .linux, .windows] { XCTAssertEqual(forward(text, on: system), words) }
            XCTAssertEqual(backward(text), words)
            XCTAssertEqual(clicked(text), words)
        }
    }
}
