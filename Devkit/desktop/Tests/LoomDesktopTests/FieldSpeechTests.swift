@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
import LoomCore

final class FieldSpeechTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 300, height: 300) }

    private func node(_ screen: Screen, _ label: String = "Note") throws -> Access.Node { try LoomDesktopTests.node(screen, label) }

    private func speech(_ screen: Screen, _ label: String = "Note") throws -> FieldSpeech { try XCTUnwrap(node(screen, label).text) }

    private func select(_ screen: Screen, _ choice: String, in label: String = "Note") throws {
        screen.perform(try node(screen, label), .select, value: .nan, text: choice)
        screen.frame(size, scale: 1, time: 0)
    }

    private func note(_ text: String, _ options: String = "", width: Int = 200) throws -> Screen {
        try open("state note = \"\(text)\"\nVStack { TextField(\"Note\", text: $note)\(options).frame(width: \(width)) }")
    }

    private func texts(_ speech: FieldSpeech, _ text: String) -> [String] {
        let bytes = Array(text.utf8)
        return speech.runs.runs.map { String(decoding: bytes[$0.bytes], as: UTF8.self) }
    }

    func testMixedDirectionsAreSeparateRunsOfOneLine() throws {
        let screen = try note("ab שלום 12")
        XCTAssertEqual(texts(try speech(screen), "ab שלום 12"), ["ab שלום 12"])
        try select(screen, "0 0 0 0")
        let speech = try speech(screen), runs = speech.runs.runs
        let hebrew = try XCTUnwrap(runs.first { $0.isBackwards })
        XCTAssertEqual(texts(speech, "ab שלום 12").first { $0.contains("ש") }?.trimmingCharacters(in: .whitespaces), "שלום")
        XCTAssertEqual(runs.map(\.joinsPrevious), [false] + Array(repeating: true, count: runs.count - 1))
        let box = try XCTUnwrap(speech.boxes[runs.firstIndex(of: hebrew)!])
        let field = try XCTUnwrap(screen.painter.field)
        for (at, character) in box.characters.enumerated() where at < 4 {
            let own = try XCTUnwrap(screen.caret(field.session, 3 + at..<4 + at))
            let right = Double(box.frame.maxX) - character.x
            XCTAssertEqual(right - character.width, Double(own.minX), accuracy: 0.6, "\(at)")
            XCTAssertEqual(right, Double(own.maxX), accuracy: 0.6, "\(at)")
        }
    }

    func testNothingIsDescribedWithoutAScreenReader() throws {
        let screen = try note("one two")
        try select(screen, "0 0 0 0")
        XCTAssertFalse(loom_access_active())
        XCTAssertTrue(screen.described.isEmpty)
    }

    func testTheSelectionActionHasTheNumberOfTheHost() { XCTAssertEqual(Access.Action.select.rawValue, 8) }
}
