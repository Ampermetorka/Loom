import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ScrollIndicatorsTests: VisibleWindowTestCase {
    private func make(_ modifier: String) throws -> (LoomView, NSWindow) {
        let source = """
        state count = 60
        ScrollView {
            VStack(spacing: 0) {
                for i in range(count) { Text("Row \\(i)").frame(height: 40).fillWidth() }
            }
        }\(modifier)
        """
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        let view = try loomView(source, width: 300, height: 400)
        window.contentView = view
        view.updateNow()
        return (view, window)
    }

    func testIndicatorsAreOnByDefault() throws {
        let (view, window) = try make("")
        defer { window.close() }
        let scroll = try XCTUnwrap(view.firstScroll())
        XCTAssertTrue(scroll.style.scrollIndicators)
        let layer = try XCTUnwrap(scroll.renderObject as? ScrollLayer)
        XCTAssertTrue(layer.showsIndicator)
        XCTAssertTrue(layer.indicatorScrollable)
        view.layerScrollMotion.hover(at: CGPoint(x: 295, y: 50))
        XCTAssertTrue(layer.indicatorExpanded)
        XCTAssertTrue(view.layerScrollMotion.scrollerMouseDown(at: CGPoint(x: 295, y: 50)))
    }

    func testAHiddenIndicatorIsNeitherDrawnNorHit() throws {
        let (view, window) = try make(".scrollIndicators(false)")
        defer { window.close() }
        let scroll = try XCTUnwrap(view.firstScroll())
        XCTAssertFalse(scroll.style.scrollIndicators)
        let layer = try XCTUnwrap(scroll.renderObject as? ScrollLayer)
        XCTAssertFalse(layer.showsIndicator)
        XCTAssertFalse(layer.indicatorScrollable)
        view.layerScrollMotion.hover(at: CGPoint(x: 295, y: 50))
        XCTAssertFalse(layer.indicatorExpanded)
        XCTAssertFalse(view.layerScrollMotion.scrollerMouseDown(at: CGPoint(x: 295, y: 50)))
        layer.flashIndicator()
        layer.showIndicator()
        XCTAssertEqual(layer.indicator.opacity, 0)
        XCTAssertNil(layer.indicator.animation(forKey: "flash"))
        view.scroll(scroll, toOffset: 200, animated: false)
        XCTAssertEqual(layer.indicator.opacity, 0)
    }

    func testDraggingTheThumbReachesTheBottomAfterTheListGrows() throws {
        let (view, window) = try make(".anchor(.bottom)")
        defer { window.close() }
        let scroll = try XCTUnwrap(view.firstScroll())
        let layer = try XCTUnwrap(scroll.renderObject as? ScrollLayer)
        view.scroll(scroll, toOffset: scroll.maxScrollOffset / 2, animated: false)
        let x = view.bounds.maxX - 5
        let start = layer.knobRect(offset: scroll.scrollOffset.y, contentSize: scroll.contentSize)
        XCTAssertTrue(view.layerScrollMotion.scrollerMouseDown(at: CGPoint(x: x, y: start.midY)))

        let oldMaximum = scroll.maxScrollOffset
        view.runtime.set("count", .int(120))
        view.updateNow()
        XCTAssertGreaterThan(scroll.maxScrollOffset, oldMaximum)

        let end = layer.knobRect(offset: scroll.maxScrollOffset, contentSize: scroll.contentSize)
        XCTAssertTrue(view.layerScrollMotion.scrollerMouseDragged(at: CGPoint(x: x, y: end.midY)))
        XCTAssertEqual(scroll.scrollOffset.y, scroll.maxScrollOffset, accuracy: 1)
        XCTAssertTrue(view.layerScrollMotion.scrollerMouseUp(at: CGPoint(x: x, y: end.midY)))
    }

    func testTheIndicatorFollowsAStateToggle() throws {
        let source = """
        state shown = true
        ScrollView {
            VStack(spacing: 0) {
                for i in range(60) { Text("Row \\(i)").frame(height: 40).fillWidth() }
            }
        }.scrollIndicators(shown)
        """
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        defer { window.close() }
        let view = try loomView(source, width: 300, height: 400)
        window.contentView = view
        view.updateNow()
        let scroll = try XCTUnwrap(view.firstScroll())
        let layer = try XCTUnwrap(scroll.renderObject as? ScrollLayer)
        XCTAssertTrue(layer.showsIndicator)
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        XCTAssertFalse(layer.showsIndicator)
        view.runtime.set("shown", .bool(true))
        view.updateNow()
        XCTAssertTrue(layer.showsIndicator)
    }

    func testHitZoneRespectsScrollerInsetsAndWideSkin() throws {
        let saved = LoomScrollIndicator.style
        defer { LoomScrollIndicator.style = saved }
        LoomScrollIndicator.style = .init(width: 14, radius: 2, inset: 4, day: nil, night: nil, hoverWidth: 16)
        let (view, window) = try make("")
        defer { window.close() }
        view.scrollerInsets = NSEdgeInsets(top: 40, left: 0, bottom: 50, right: 0)
        view.updateNow()
        let layer = try XCTUnwrap(view.firstScroll().flatMap(view.scrollBar))
        view.layerScrollMotion.hover(at: CGPoint(x: 295, y: 15))
        XCTAssertTrue(!layer.indicatorExpanded && !view.layerScrollMotion.scrollerMouseDown(at: CGPoint(x: 295, y: 370)))
        view.layerScrollMotion.hover(at: CGPoint(x: 282, y: 100))
        XCTAssertTrue(layer.indicatorExpanded && view.layerScrollMotion.scrollerMouseDown(at: CGPoint(x: 282, y: 100)))
    }
}
