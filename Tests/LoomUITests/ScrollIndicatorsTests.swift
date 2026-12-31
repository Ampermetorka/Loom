import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ScrollIndicatorsTests: VisibleWindowTestCase {
    private func make(_ modifier: String) throws -> LoomView {
        let source = """
        state count = 60
        state shown = true
        ScrollView {
            VStack(spacing: 0) {
                for i in range(count) { Text("Row \\(i)").frame(height: 40).fillWidth() }
            }
        }\(modifier)
        """
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        self.window = window
        let view = try loomView(source, width: 300, height: 400)
        window.contentView = view
        view.updateNow()
        return view
    }

    func testIndicatorsAreOnByDefault() throws {
        let view = try make("")
        let scroll = try XCTUnwrap(view.firstScroll())
        XCTAssertTrue(scroll.style.scrollIndicators)
        let layer = try XCTUnwrap(view.scrollBar(of: scroll))
        XCTAssertTrue(layer.showsIndicator)
        XCTAssertTrue(layer.indicatorScrollable)
        hoverPointer(view, CGPoint(x: 295, y: 50))
        XCTAssertTrue(layer.indicatorExpanded)
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: 295, y: 50)))
        view.mouseDragged(with: event(view, .leftMouseDragged, CGPoint(x: 295, y: 150)))
        view.updateNow()
        XCTAssertGreaterThan(scroll.scrollOffset.y, 0)
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: 295, y: 150)))
    }

    func testAHiddenIndicatorIsNeitherDrawnNorHit() throws {
        let view = try make(".scrollIndicators(false)")
        let scroll = try XCTUnwrap(view.firstScroll())
        XCTAssertFalse(scroll.style.scrollIndicators)
        XCTAssertNil(view.scrollBar(of: scroll))
        hoverPointer(view, CGPoint(x: 295, y: 50))
        XCTAssertNil(view.scrollBar(of: scroll))
        click(view, CGPoint(x: 295, y: 300))
        XCTAssertEqual(scroll.scrollOffset.y, 0)
        view.didAutoscroll(scroll)
        XCTAssertNil(view.scrollBar(of: scroll))
        view.scroll(scroll, toOffset: 200, animated: false)
        XCTAssertNil(view.scrollBar(of: scroll))
    }

    func testDraggingTheThumbReachesTheBottomAfterTheListGrows() throws {
        let view = try make(".anchor(.bottom)")
        let scroll = try XCTUnwrap(view.firstScroll())
        let layer = try XCTUnwrap(view.scrollBar(of: scroll))
        view.scroll(scroll, toOffset: scroll.maxScrollOffset / 2, animated: false)
        let x = view.bounds.maxX - 5
        let start = layer.knobRect(offset: scroll.scrollOffset.y, contentSize: scroll.contentSize)
        view.mouseDown(with: event(view, .leftMouseDown, CGPoint(x: x, y: start.midY)))

        let oldMaximum = scroll.maxScrollOffset
        view.runtime.set("count", .int(120))
        view.updateNow()
        XCTAssertGreaterThan(scroll.maxScrollOffset, oldMaximum)

        let end = layer.knobRect(offset: scroll.maxScrollOffset, contentSize: scroll.contentSize)
        view.mouseDragged(with: event(view, .leftMouseDragged, CGPoint(x: x, y: end.midY)))
        view.updateNow()
        XCTAssertEqual(scroll.scrollOffset.y, scroll.maxScrollOffset, accuracy: 1)
        view.mouseUp(with: event(view, .leftMouseUp, CGPoint(x: x, y: end.midY)))
    }

    func testTheIndicatorFollowsAStateToggle() throws {
        let view = try make(".scrollIndicators(shown)")
        let scroll = try XCTUnwrap(view.firstScroll()), layer = try XCTUnwrap(view.scrollBar(of: scroll))
        XCTAssertTrue(layer.showsIndicator)
        layer.showIndicator()
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        XCTAssertNil(view.scrollBar(of: scroll))
        XCTAssertFalse(layer.showsIndicator)
        XCTAssertFalse(layer.indicatorScrollable)
        layer.flashIndicator()
        layer.showIndicator()
        XCTAssertEqual(layer.indicator.opacity, 0)
        XCTAssertNil(layer.indicator.animation(forKey: "flash"))
        view.runtime.set("shown", .bool(true))
        view.updateNow()
        XCTAssertTrue(try XCTUnwrap(view.scrollBar(of: scroll)).showsIndicator)
    }

    func testHitZoneRespectsScrollerInsetsAndWideSkin() throws {
        let saved = LoomScrollIndicator.style
        defer { LoomScrollIndicator.style = saved }
        LoomScrollIndicator.style = .init(width: 14, radius: 2, inset: 4, day: nil, night: nil, hoverWidth: 16)
        let view = try make("")
        view.scrollerInsets = NSEdgeInsets(top: 40, left: 0, bottom: 50, right: 0)
        view.updateNow()
        let layer = try XCTUnwrap(view.firstScroll().flatMap(view.scrollBar))
        let scroll = try XCTUnwrap(view.firstScroll())
        hoverPointer(view, CGPoint(x: 295, y: 15))
        XCTAssertFalse(layer.indicatorExpanded)
        click(view, CGPoint(x: 295, y: 370))
        XCTAssertEqual(scroll.scrollOffset.y, 0)
        hoverPointer(view, CGPoint(x: 282, y: 100))
        XCTAssertTrue(layer.indicatorExpanded)
        click(view, CGPoint(x: 282, y: 100))
        XCTAssertGreaterThan(scroll.scrollOffset.y, 0)
    }
}
