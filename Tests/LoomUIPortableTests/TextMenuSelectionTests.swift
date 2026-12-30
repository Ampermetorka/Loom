import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class TextMenuSelectionTests: XCTestCase {
    func testTextMenuKindAndViewSwipeRules() throws {
        let doc = try LoomCompiler.compile("""
            state hit = 0
            VStack {
                Text("plain").id("plain")
                Text("sel").selectable().id("sel")
                VStack { Text("linked").selectable().id("linked") }.onLink { hit = 1 }
                Text("hidden").selectable().hidden().id("hidden")
                Spacer().onSwipe { hit = 1 }.disabled(true).id("disabled")
                Spacer().onSwipe { hit = 1 }.id("swipe")
            }
            """)
        let session = LoomLayoutSession(document: doc, measurer: FixedTextMeasurer(text: CGSize(width: 40, height: 12)))
        let root = session.layout(in: CGSize(width: 200, height: 200))
        func element(_ id: String) throws -> Element { try XCTUnwrap(LoomInputLookup.element(id: id, in: root)) }
        XCTAssertNil(LoomTextMenuKind.of(try element("plain")) { false })
        XCTAssertEqual(LoomTextMenuKind.of(try element("sel")) { false }, .linksOrSelection)
        XCTAssertEqual(LoomTextMenuKind.of(try element("linked")) { false }, .linksOrSelection)
        XCTAssertEqual(LoomTextMenuKind.of(try element("linked")) { true }, .anywhere)
        XCTAssertNil(LoomTextMenuKind.of(try element("hidden")) { true })

        let target = try element("swipe")
        XCTAssertFalse(LoomViewSwipe.takes(try element("disabled")))
        XCTAssertTrue(LoomViewSwipe.takes(target))
        var swipe = LoomViewSwipe()
        XCTAssertTrue(swipe.wheel(phase: .began, dx: 0, dy: 0, hit: { target }).consumed)
        XCTAssertTrue(swipe.wheel(phase: .changed, dx: -60, dy: 0, hit: { nil }).consumed)
        let ended = swipe.wheel(phase: .ended, dx: 0, dy: 0, hit: { nil })
        XCTAssertTrue(ended.consumed)
        XCTAssertEqual(ended.fired?.1, target.style.onSwipe)
        XCTAssertEqual(ended.fired?.2, 1)
        target.storedDirection = Element.directionRTL
        XCTAssertEqual(LoomViewSwipe.triggered(target, dx: -60)?.direction, -1)
    }
}
