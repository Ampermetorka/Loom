@testable import LoomDesktop
@_spi(LoomDesktop) @testable import LoomRenderer
import LoomCompiler
@testable import LoomUI
import XCTest

class FieldClickStageTestCase: WindowStageTestCase {
    override var size: CGSize { CGSize(width: 200, height: 160) }

    func write(_ text: String, in page: Screen, at point: CGPoint? = nil, host: TestRenderWindow? = nil, frames: Int = 1) throws {
        if let point { stage.screen.click(point) }
        stageFrames(size, 2, step: 0.5)
        if point != nil || host != nil { XCTAssertNil(page.painter.field) }
        typeText(0, session: try XCTUnwrap(host == nil ? page.editorSession : host?.field?.session), text: text)
        stageFrames(size, frames, step: frames == 1 ? 0.1 : 0.5)
    }

    func showFields(_ source: String, focus: String? = nil, draw: Bool = true) throws -> (LoomView, Screen) {
        hold(Screen.isWindowActive, { true }) { Screen.isWindowActive = $0 }
        let view = LoomView(document: try LoomCompiler.compile(source), frame: window.root.bounds, trust: .app)
        window.root.addSubview(view)
        view.updateNow()
        if draw { stageFrames(size, 2, step: 0.5) }
        if let focus { XCTAssertTrue(view.focusField(id: focus)) }
        return (view, try XCTUnwrap(view.surface as? Screen))
    }
}

final class SearchClickStageTests: FieldClickStageTestCase {
    func testAClickedSearchHasOneOwnerAndTakesLetters() throws {
        let (view, page) = try showFields(#"""
        state query = ""
        state log = ""
        VStack(spacing: 0) {
            SearchField("Search", text: $query).frame(width: 200, height: 40).id("search").onFocus { log = "\(log)\(focused) \(responder), " }
            Spacer()
        }
        """#)
        for (text, query) in [("cat", "cat"), ("s", "cats")] {
            try write(text, in: page, at: CGPoint(x: 150, y: 20))
            XCTAssertEqual(view.runtime.value(of: "query"), .string(query))
        }
        XCTAssertEqual(view.runtime.value(of: "log"), .string("true true, "))
        for (query, log) in [("", "true true, "), ("", "true true, false false, ")] {
            stage.screen.click(CGPoint(x: 183, y: 20))
            stageFrames(size, 2, step: 0.5)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(query))
            XCTAssertEqual(view.runtime.value(of: "log"), .string(log))
        }
    }

    func testTheClearButtonOfASearchInsideAHeaderEmptiesIt() throws {
        let (view, page) = try showFields(#"""
        state query = ""
        state searching = false
        component Header() {
            ZStack(alignment: .topLeading) {
                Text("Settings").margin(leading: 60, top: 10)
                HStack(spacing: 0) {
                    Rect().frame(width: 20, height: 20).margin(leading: 10)
                    ZStack { ZStack { content }.frame(height: 30).fillWidth() }.frame(height: 30).fillWidth().margin(h: 10)
                }.frame(height: 50).fillWidth().margin(top: 40)
            }.frame(height: 90).fillWidth()
        }
        VStack(spacing: 0) {
            Header() { SearchField("Search", text: $query).frame(height: 30).fillWidth().id("search").onFocus { searching = focused } }
            Spacer()
        }
        """#)
        for text in ["cat", "dog"] {
            try write(text, in: page, at: CGPoint(x: 100, y: 65), frames: 2)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(text))
            stage.screen.click(CGPoint(x: 176, y: 65))
            stageFrames(size, 2, step: 0.5)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(""))
            XCTAssertEqual(view.runtime.value(of: "searching"), .bool(true))
        }
    }
}
