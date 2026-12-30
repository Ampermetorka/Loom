import XCTest
import AppKit
@testable import Loom2D
import LoomCompiler
import LoomCore
import LoomUI

final class BoundedPhysicsTests: Loom2DTestCase {
    func bounded(_ source: String, size: CGSize = CGSize(width: 400, height: 600)) throws -> (LoomView, LoomPhysicsPlugin) {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: .user, rendersInitially: false)
        addTeardownBlock { _ = v }
        v.effectBudget = .plugin
        v.updateNow()
        return (v, try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self)))
    }

    let falling = """
    import p2d
    state shown = true
    on go() { }
    if shown {
        Physics(gravity: [0, 300], hz: 240, substeps: 8, maxBodies: 4000) {
            Rect().frame(width: 20, height: 20).offset(x: 100, y: 0).body(.dynamic).id("a")
        }.frame(width: 400, height: 6000).id("rain")
    }
    """

    func testHidingTheSurfaceStopsTheClock() throws {
        let (v, p) = try bounded(falling)
        let previous = LoomView.framesIgnoreOcclusion
        LoomView.framesIgnoreOcclusion = true
        defer { LoomView.framesIgnoreOcclusion = previous }
        let window = NSWindow(contentRect: v.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = v
        defer { window.close() }
        XCTAssertTrue(try p.solver().running)
        XCTAssertTrue(v.frameClockRunning)
        v.isHidden = true
        XCTAssertFalse(v.frameClockRunning)
        let steps = try p.solver().steps
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
        XCTAssertEqual(try p.solver().steps, steps, "a hidden surface doesn't step")
        v.isHidden = false
        XCTAssertTrue(v.frameClockRunning)
    }
}
