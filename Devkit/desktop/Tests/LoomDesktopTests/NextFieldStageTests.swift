@testable import LoomDesktop
@_spi(LoomDesktop) @testable import LoomRenderer
@testable import LoomUI
import XCTest

final class NextFieldStageTests: FieldClickStageTestCase {
    private func fields(_ id: String, query: String = "", people: String = "[]") throws -> (LoomView, Screen) {
        try showFields(#"""
        state first = ""
        state last = ""
        state log = ""
        state people = \#(people)
        state query = "\#(query)"
        VStack(spacing: 0) {
            TextField("First", text: $first).frame(width: 200, height: 40).id("first").onFocus { log = "\(log)first \(focused), " }
            TextField("Last", text: $last).frame(width: 200, height: 40).id("last").onFocus { log = "\(log)last \(focused), " }
            TokenField("Find", text: $query, tokens: people, chrome: false).id("find").frame(height: 40)
                .onRemove { people = [] }.onChange { log = newValue }
            Button("Add Ada") { people = ["Ada"] }.frame(width: 200, height: 40)
        }
        """#, focus: id, draw: id == "find")
    }

    func testAClickLeavesOneOwnerAndPlacesTheCaret() throws {
        let (view, page) = try fields("first")
        try write("a", in: page)
        for (y, text, values) in [(60, "b", ["a", "b"]), (60, "c", ["a", "bc"]), (20, "d", ["ad", "bc"])] as [(CGFloat, String, [String])] {
            try write(text, in: page, at: CGPoint(x: 150, y: y))
            XCTAssertEqual(["first", "last"].map { view.runtime.value(of: $0)?.asString }, values)
        }
        XCTAssertEqual(view.runtime.value(of: "log"), .string("first true, first false, last true, last false, first true, "))
    }

    func testClickingAnEmptyQuery() throws { try check("", at: 0, expected: "b") }
    func testClickingAfterPeople() throws { try check("", at: 0, expected: "b", people: #"["Ada"]"#) }
    func testReturningFromAda() throws { try check("al", at: 1, expected: "abl", after: .returnToText) }
    func testTypingAfterSelectingAda() throws { try check("", at: 0, expected: "b", after: .select) }
    func testTypingAfterRemovingAda() throws { try check("", at: 0, expected: "b", after: .remove) }
    func testClickingBetweenLetters() throws { try check("al", at: 1, expected: "abl") }
    func testListThenAda() throws { try check("", at: 0, expected: "b", after: .select, fromList: true) }
    func testListThenAdaThenBackspace() throws { try check("", at: 0, expected: "b", after: .remove, fromList: true) }
    func testListThenAdaThenText() throws { try check("", at: 0, expected: "b", after: .returnToText, fromList: true) }

    private enum Chip { case select, remove, returnToText }

    private func check(_ query: String, at index: Int, expected: String, people: String = "[]", after: Chip? = nil, fromList: Bool = false) throws {
        let host = TestRenderWindow()
        (host.screen, host.stage) = (stage.screen, stage)
        hold(RenderWindows.current, host) { RenderWindows.current = $0 }
        let (view, page) = try fields("find", query: query, people: after == nil || fromList ? people : #"["Ada"]"#)
        if after == .returnToText && !fromList { try press("home", 1) }
        stageFrames(size, 2, step: 0.5)
        if after == .returnToText && !fromList { XCTAssertEqual([host.field?.anchor, host.field?.caret], [2, 0]) }
        let caret = try XCTUnwrap(stage.screen.caret(XCTUnwrap(host.field).session, index..<index))
        if fromList {
            for kind: UInt32 in 1...2 { mouse(kind, 100, 140, 0, 1, 0) }
            stageFrames(size, 2, step: 0.1)
            XCTAssertNil(page.editorSession)
        }
        host.field = nil
        if let after {
            let chip = try node(page, "Ada").frame
            for kind: UInt32 in 1...2 { mouse(kind, Float(chip.minX + 4), Float(chip.midY), 0, 1, 0) }
            stageFrames(size, 2, step: 0.1)
            XCTAssertEqual(try node(page, "Ada").selected, true)
            XCTAssertEqual([host.field?.anchor, host.field?.caret], [0, 0])
            if after == .remove { try press("backspace") }
        }
        if after == nil || after == .returnToText {
            host.field = nil
            for kind: UInt32 in 1...2 { mouse(kind, fromList ? 150 : Float(caret.midX), Float(caret.midY), 0, 1, 0) }
        }
        try write("b", in: page, host: host)
        if let after { XCTAssertEqual(view.runtime.value(of: "people"), .list(after == .remove ? [] : [.string("Ada")])) }
        if after == .select { XCTAssertEqual(try node(page, "Ada").selected, false) }
        XCTAssertEqual(host.field?.text, expected)
        XCTAssertEqual(view.runtime.value(of: "log"), .string(expected))
    }
}
