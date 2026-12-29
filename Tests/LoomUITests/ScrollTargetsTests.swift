import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ScrollTargetsTests: LoomUITestCase {
    static let behaviour = [
        "scrollerInsets(top:bottom:) shortens the knob track of that ScrollView only",
        "a held scroll position is kept per ScrollView: rows merged above one list keep its anchor while the other list keeps its own, and the legacy single hold still anchors the first ScrollView",
        "a user or programmatic scroll releases only the hold of the ScrollView it moved",
    ]

    private func makeView(_ source: String, width: CGFloat = 200, height: CGFloat = 300) throws -> LoomView {
        let view = try loomView(source, width: width, height: height)
        view.structuralAnimation = 0
        keepWindow(view, frame: NSRect(x: 0, y: 0, width: width, height: height))
        view.updateNow()
        return view
    }

    private func rows(_ range: ClosedRange<Int>) -> Value { .list(range.map { .int($0) }) }

    private func twoScrollView() throws -> LoomView {
        let view = try makeView(Self.fixture("held-two-scrolls"))
        view.runtime.set("rowsA", rows(1...30))
        view.runtime.set("rowsB", rows(101...130))
        view.updateNow()
        return view
    }

    func testScrollerInsetsShortenOnlyTheirKnobTrack() throws {
        let view = try twoScrollView()
        let a = try XCTUnwrap(view.scrollElement(id: "a").flatMap(view.scrollBar))
        let b = try XCTUnwrap(view.scrollElement(id: "b").flatMap(view.scrollBar))
        XCTAssertEqual(a.scrollerInsets.top, 50)
        a.showIndicator(); b.showIndicator()
        XCTAssertEqual(a.scrollerInsets.bottom, 10)
        XCTAssertEqual(b.scrollerInsets.top, 0)
        view.scrollerInsets = NSEdgeInsets(top: 7, left: 0, bottom: 3, right: 0)
        XCTAssertEqual(a.scrollerInsets.top, 50)
        XCTAssertEqual(b.scrollerInsets.top, 7)
        view.runtime.set("inset", .int(80))
        view.updateNow()
        XCTAssertEqual(a.scrollerInsets.top, 80)
    }

    func testAJumpRemainsCenteredWhenEarlierRowsAreMeasured() throws {
        let view = try makeView(Self.fixture("held-overestimated"), height: 500)
        let scroll = try XCTUnwrap(view.firstScroll()), landed = expectation(description: "landing")
        view.scroll(scroll, toOffset: 0, position: .init(key: .int(20), offset: 110), animated: true, duration: 0.25) { completed in
            XCTAssertTrue(completed)
            landed.fulfill()
        }
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
        view.forceUpdate()
        wait(for: [landed], timeout: 1)
        XCTAssertEqual(try XCTUnwrap(view.renderedRows().first { $0.key == .int(20) }).rect.minY, 110, accuracy: 0.5)
    }

    func testAProgrammaticScrollReleasesOnlyTheHoldOfItsScrollView() throws {
        let view = try twoScrollView()
        let a = try XCTUnwrap(view.scrollElement(id: "a"))
        let b = try XCTUnwrap(view.scrollElement(id: "b"))
        view.setScrollPosition(try XCTUnwrap(view.scrollPosition(of: a)), in: a, updateImmediately: false)
        view.setScrollPosition(try XCTUnwrap(view.scrollPosition(of: b)), in: b, updateImmediately: false)
        view.scroll(a, toOffset: 0, animated: false)
        view.runtime.set("rowsA", rows(-9...30))
        view.runtime.set("rowsB", rows(91...130))
        view.updateNow()
        XCTAssertEqual(a.scrollOffset.y, 0, accuracy: 0.5)
        XCTAssertEqual(b.scrollOffset.y, 10 * 40, accuracy: 0.5)
    }

    func testAUserScrollReleasesOnlyTheHoldOfItsScrollView() throws {
        let view = try twoScrollView()
        let a = try XCTUnwrap(view.scrollElement(id: "a"))
        let b = try XCTUnwrap(view.scrollElement(id: "b"))
        view.setScrollPosition(try XCTUnwrap(view.scrollPosition(of: a)), in: a, updateImmediately: false)
        view.setScrollPosition(try XCTUnwrap(view.scrollPosition(of: b)), in: b, updateImmediately: false)
        view.scrollByUser(a, by: 0)
        view.scrollByUser(a, by: 5)
        view.scrollByUser(a, by: -5)
        view.runtime.set("rowsA", rows(-9...30))
        view.runtime.set("rowsB", rows(91...130))
        view.updateNow()
        XCTAssertEqual(a.scrollOffset.y, 0, accuracy: 0.5)
        XCTAssertEqual(b.scrollOffset.y, 10 * 40, accuracy: 0.5)
        view.setScrollPosition(nil, in: b)
        view.scroll(b, toOffset: 0, animated: false)
        view.runtime.set("rowsB", rows(81...130))
        view.updateNow()
        XCTAssertEqual(b.scrollOffset.y, 0, accuracy: 0.5)
    }

    func testScrollingAnotherScrollViewKeepsTheLegacyHold() throws {
        let view = try twoScrollView()
        let a = try XCTUnwrap(view.scrollElement(id: "a"))
        let b = try XCTUnwrap(view.scrollElement(id: "b"))
        view.setScrollPosition(try XCTUnwrap(view.scrollPosition()), updateImmediately: false)
        view.scrollByUser(b, by: 5)
        view.runtime.set("rowsA", rows(-9...30))
        view.updateNow()
        XCTAssertEqual(a.scrollOffset.y, 10 * 40, accuracy: 0.5)
    }

    func testAFocusedButtonIsRevealedBetweenTheContentInsets() throws {
        let view = try makeView("""
        ScrollView {
            VStack(spacing: 0) { for r in range(20) key r { Button("Row \\(r)") {}.frame(height: 40).fillWidth().id("b\\(r)") } }
        }.fillWidth().fillHeight().contentInsets(top: 60, bottom: 50).id("s")
        """)
        let scroll = try XCTUnwrap(view.scrollElement(id: "s"))
        view.focus(try XCTUnwrap(view.element(id: "b5")))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "b5"))).maxY, 300 - 50 - 8)
        view.scroll(scroll, toOffset: 300, animated: false)
        view.focus(try XCTUnwrap(view.element(id: "b6")))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "b6"))).minY, 60 + 8)
        view.scroll(scroll, toOffset: 0, animated: false)
        view.reveal(try XCTUnwrap(view.element(id: "b5")))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "b5"))).maxY, 300 - 50)
        view.scroll(scroll, toOffset: 300, animated: false)
        view.reveal(try XCTUnwrap(view.element(id: "b6")))
        XCTAssertEqual(view.rect(of: try XCTUnwrap(view.element(id: "b6"))).minY, 60)
    }
}
