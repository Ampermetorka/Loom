@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class DoubleClickTests: XCTestCase {
    private let unspaced = [["我们", "明天", "去", "北京", "大学", "图书", "馆", "看书"], ["新しい", "写真", "を", "送", "って", "くだ", "さい"], ["ฉัน", "ชอบ", "อ่าน", "หนังสือ"], ["ကျွန်တော်", "စာအုပ်", "ဖတ်", "တယ်"], ["អាន", "សៀវភៅ"]]

    private func words(of note: String, _ options: String = "", keys: [String] = [], at points: @escaping ((Range<Int>) throws -> CGRect, CGRect) throws -> [CGPoint]) throws -> [String] {
        let document = try LoomCompiler.compile("""
        state note = "\(note)"
        VStack { TextField("Note", text: $note)\(options).id("note") }
        """)
        let size = CGSize(width: 300, height: 100), screen = try Screen(document: document, title: "", size: size, state: [:])
        var copied: [String] = []
        hold(Screen.copy, { copied.append($0); return true }) { Screen.copy = $0 }
        _ = try captureData(size, frame: { screen.frame(size, scale: $0, time: 0) }, step: { step in
            guard step > 0, let field = find(screen, "note") else {
                screen.click(CGPoint(x: 1, y: 1))
                return step == 0
            }
            #if os(Linux) || os(Windows)
            XCTAssertEqual(screen.drawsRustPage, RustHostedPage.isOn)
            #endif
            XCTAssertTrue(screen.focus(on: "note"))
            let area = screen.window(field).bounds(CGRect(origin: .zero, size: field.frame.size))
            guard let found = try? points({ try XCTUnwrap(screen.typing).caret($0) }, area) else { return false }
            for point in found {
                screen.click(point, clicks: 2)
                screen.key("c", modifiers: 16)
            }
            for key in keys {
                screen.key(key, modifiers: ["home", "end"].contains(key) ? 0 : 5)
                screen.key("c", modifiers: 16)
            }
            return false
        })
        return copied
    }

    func testAnyPartOfALetterSelectsItsWordInBothDirections() throws {
        for words in [["one", " ", "two", ",", " ", "three"], ["שלום", " ", "עולם"], ["שלום", " ", "abc", " ", "עולם"], ["one", " ", "שלום", " ", "two"]] + unspaced {
            let text = words.joined(), letters = words.flatMap { word in word.map { _ in word } }
            let places = text.indices.map { NSRange($0...$0, in: text) }
            let copied = try self.words(of: text, ".fillWidth()") { rect, area in
                try places.flatMap { place -> [CGPoint] in
                    let rect = try rect(place.lowerBound..<place.upperBound)
                    return [0.1, 0.4, 0.6, 0.9].flatMap { part in [area.minY + 3, rect.midY, area.maxY - 3].map { CGPoint(x: rect.minX + rect.width * part, y: $0) } }
                }
            }
            XCTAssertEqual(copied, letters.flatMap { Array(repeating: $0, count: 12) })
        }
    }

    func testTheWordKeysStopAtTheSameWords() throws {
        for words in unspaced + [["ខ្ញុំ", "ចូលចិត្ត", "អាន", "សៀវភៅ"]] {
            let steps = Array(repeating: "right", count: words.count), back = Array(repeating: "left", count: words.count)
            let copied = try self.words(of: words.joined(), ".fillWidth()", keys: ["home"] + steps + ["end"] + back) { rect, _ in [try rect(0..<1)].map { CGPoint(x: $0.midX, y: $0.midY) } }
            XCTAssertEqual(copied, [words[0]] + words.indices.map { words[...$0].joined() } + words.indices.reversed().map { words[$0...].joined() })
        }
    }

    func testTheRoomAfterAWrappedLineSelectsItsLastSpace() throws {
        let copied = try words(of: "hello wonderful world of things", ".lineLimit(4).frame(width: 170)") { rect, area in try [0..<1, 30..<31].map { CGPoint(x: area.maxX - 11, y: try rect($0).midY) } }
        XCTAssertEqual(copied, [" ", "things"])
    }
}
