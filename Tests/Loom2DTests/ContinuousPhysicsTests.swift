import CLoomBridge
import XCTest
import AppKit
@_spi(Benchmark) @testable import Loom2D
import LoomCompiler
import LoomCore
import LoomUI

final class ContinuousPhysicsTests: Loom2DTestCase {
    func game(_ source: String, budget: LoomEffectBudget = .pluginGame, focused: Bool = true,
              size: CGSize = CGSize(width: 400, height: 400)) throws -> (LoomView, LoomPhysicsPlugin) {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: .user, rendersInitially: false)
        addTeardownBlock { _ = v }
        v.effectBudget = budget
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        p.isFocused = { _ in focused }
        v.updateNow()
        return (v, p)
    }

    func run(_ p: LoomPhysicsPlugin, seconds: Double, fps: Double = 30) {
        for _ in 0..<Int((seconds * fps).rounded()) { p.tick(1 / fps) }
    }

    let walker = """
    import p2d
    state arrived = ""
    on go() { }
    on arrive(id) { arrived = id }
    Physics(continuous: true, gravity: [0, 0], bounds: true) {
        Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.dynamic, fixedRotation: true).id("cow")
    }.frame(width: 400, height: 400)
    """

    func testContinuousPausesWithoutFocusAndResumesWhenFocusReturns() throws {
        let (_, p) = try game(walker)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        run(p, seconds: 0.5)
        var focused = false
        p.isFocused = { _ in focused }
        let x = try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble)
        p.tick(1 / 30)
        XCTAssertFalse(p.usage.running, "another app or window in front stops the clock")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsFocus)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x, "nothing steps while the page isn't focused")
        p.tick(1 / 30)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x)
        focused = true
        NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        XCTAssertTrue(p.usage.running, "focus coming back resumes the game without a click")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsLive)
    }

    func testAPageWithoutAWindowYetSubscribesButNeverStepsUnfocused() throws {
        let (_, p) = try game(walker, focused: false)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        XCTAssertTrue(p.usage.running, "a page that isn't in a window yet waits for the frame clock, which runs only on screen")
        let x = try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble)
        p.tick(1 / 30)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x, "a frame without focus doesn't step")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsFocus)
    }

    func testAHiddenContinuousViewRunsNoFrames() throws {
        let (v, p) = try game(walker)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        XCTAssertTrue(p.usage.running)
        XCTAssertFalse(v.frameClockRunning, "a view in no window, or a hidden or occluded one, gets no frames")
    }
}
