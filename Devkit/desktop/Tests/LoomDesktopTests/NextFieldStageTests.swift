@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class NextFieldStageTests: WindowStageTestCase {
    override var size: CGSize { CGSize(width: 200, height: 120) }
    private var view: LoomView!
    private var page: Screen { view.surface as! Screen }

    override func setUpWithError() throws {
        prepareDesktopText()
        Screen.isWindowActive = { true }
        try super.setUpWithError()
        view = LoomView(document: try LoomCompiler.compile(#"""
        state first = ""
        state last = ""
        state log = ""
        VStack(spacing: 0) {
            TextField("First", text: $first).frame(width: 200, height: 40).id("first").onFocus { log = "\(log)first \(focused), " }
            TextField("Last", text: $last).frame(width: 200, height: 40).id("last").onFocus { log = "\(log)last \(focused), " }
            Spacer()
        }
        """#), frame: CGRect(origin: .zero, size: size), trust: .app)
        window.root.addSubview(view)
        view.updateNow()
    }

    override func tearDown() {
        window.makeFirstResponder(nil)
        view.removeFromSuperview()
        view = nil
        super.tearDown()
        Screen.isWindowActive = loom_host_active
    }

    private func value(_ name: String) -> String? { view.runtime.value(of: name)?.asString }

    private func write(_ text: String) throws {
        stageFrames(size, 2, step: 0.5)
        typeText(0, session: try XCTUnwrap(page.editorSession), text: text)
        stageFrames(size, 1, step: 0.1)
    }

    private func openFirst() throws {
        XCTAssertTrue(view.focusField(id: "first"))
        try write("a")
    }

    func testAClickLeavesOneOwnerAndPlacesTheCaret() throws {
        try openFirst()
        for (y, text, values) in [(60, "b", ["a", "b"]), (60, "c", ["a", "bc"]), (20, "d", ["ad", "bc"])] as [(CGFloat, String, [String])] {
            stage.screen.click(CGPoint(x: 150, y: y))
            try write(text)
            XCTAssertNil(page.painter.field)
            XCTAssertEqual([value("first"), value("last")], values)
        }
        XCTAssertEqual(value("log"), "first true, first false, last true, last false, first true, ")
    }
}
