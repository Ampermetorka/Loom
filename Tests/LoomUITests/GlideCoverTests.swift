import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class GlideCoverTests: XCTestCase {
    func testAHostedDrawingIsVisibleAheadOfAGlideAndGoesBackWhenItEnds() throws {
        hold(LoomView.framesIgnoreOcclusion, true) { LoomView.framesIgnoreOcclusion = $0 }
        let hosted = LoomView(document: Document(nodes: [Node(kind: .spacer)]), trust: .app, usesContextInk: true)
        let view = LoomView(document: try LoomCompiler.compile("""
        ScrollView { Media("tall").fillWidth().frame(height: 3000) }.fillWidth().fillHeight().id("scroll")
        """), frame: NSRect(x: 0, y: 0, width: 200, height: 300), media: { _, _ in LoomHostedControl(hosted) })
        let window = makeWindow(view, deferred: true)
        defer { window.close() }
        view.updateNow()
        window.displayIfNeeded()
        var reported: [CGRect] = []
        hosted.onVisibleRectChange = { reported.append($0) }
        XCTAssertEqual(reported, [CGRect(x: 0, y: 0, width: 200, height: 300)])

        let scroll = try XCTUnwrap(view.scrollElement(id: "scroll")), motion = view.layerScrollMotion
        var clock = CACurrentMediaTime()
        motion.now = { clock }
        XCTAssertTrue(try startGlide(view, scroll, velocity: 6000))
        XCTAssertGreaterThan(hosted.visibleRect.maxY, 400)
        var glided = 0
        while (motion.gliding != nil), glided < 2000 {
            XCTAssertLessThanOrEqual(hosted.visibleRect.minY, max(0, scroll.scrollOffset.y))
            XCTAssertGreaterThanOrEqual(hosted.visibleRect.maxY, min(3000, scroll.scrollOffset.y + 300))
            clock += 1.0 / 120
            motion.tick(1.0 / 120)
            glided += 1
        }
        XCTAssertGreaterThan(scroll.scrollOffset.y, 500)
        XCTAssertEqual(hosted.visibleRect, CGRect(x: 0, y: scroll.scrollOffset.y, width: 200, height: 300))
        XCTAssertEqual(reported.last, hosted.visibleRect)
        XCTAssertLessThan(reported.count, glided / 4)
    }
}
