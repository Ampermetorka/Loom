@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class SearchClickStageTests: WindowStageTestCase {
    override var size: CGSize { CGSize(width: 200, height: 120) }
    override var title: String { "Search" }

    override func setUpWithError() throws {
        prepareDesktopText()
        Screen.isWindowActive = { true }
        try super.setUpWithError()
    }

    override func tearDown() {
        super.tearDown()
        Screen.isWindowActive = loom_host_active
    }

    func testAClickedSearchHasOneOwnerAndTakesLetters() throws {
        let source = #"""
        state query = ""
        state log = ""
        VStack(spacing: 0) {
            SearchField("Search", text: $query).frame(width: 200, height: 40).id("search").onFocus { log = "\(log)\(focused) \(responder), " }
            Spacer()
        }
        """#
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(origin: .zero, size: size), trust: .app)
        window.root.addSubview(view)
        view.updateNow()
        stageFrames(size, 2, step: 0.5)
        let page = try XCTUnwrap(view.surface as? Screen)
        for (text, query) in [("cat", "cat"), ("s", "cats")] {
            stage.screen.click(CGPoint(x: 150, y: 20))
            stageFrames(size, 2, step: 0.5)
            XCTAssertNil(page.painter.field)
            let session = try XCTUnwrap(page.editorSession)
            typeText(0, session: session, text: text)
            stageFrames(size, 1, step: 0.1)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(query))
        }
        XCTAssertEqual(view.runtime.value(of: "log"), .string("true true, "))
        for (query, log) in [("", "true true, "), ("", "true true, false false, ")] {
            stage.screen.click(CGPoint(x: 183, y: 20))
            stageFrames(size, 2, step: 0.5)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(query))
            XCTAssertEqual(view.runtime.value(of: "log"), .string(log))
        }
        window.makeFirstResponder(nil)
        view.removeFromSuperview()
    }

    func testTheClearButtonOfASearchInsideAHeaderEmptiesIt() throws {
        let source = #"""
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
        """#
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(origin: .zero, size: size), trust: .app)
        window.root.addSubview(view)
        view.updateNow()
        stageFrames(size, 2, step: 0.5)
        let page = try XCTUnwrap(view.surface as? Screen)
        for text in ["cat", "dog"] {
            stage.screen.click(CGPoint(x: 100, y: 65))
            stageFrames(size, 2, step: 0.5)
            typeText(0, session: try XCTUnwrap(page.editorSession), text: text)
            stageFrames(size, 2, step: 0.5)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(text))
            stage.screen.click(CGPoint(x: 176, y: 65))
            stageFrames(size, 2, step: 0.5)
            XCTAssertEqual(view.runtime.value(of: "query"), .string(""))
            XCTAssertEqual(view.runtime.value(of: "searching"), .bool(true))
        }
        window.makeFirstResponder(nil)
        view.removeFromSuperview()
    }
}
