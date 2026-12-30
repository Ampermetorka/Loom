@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class StopMotionTests: XCTestCase {
    private var view: LoomView!
    private var screen: Screen!

    private func load(_ views: String) throws {
        let previous = (LoomStandardLibrary.reduceMotionOverride, LoomView.makeSurface)
        addTeardownBlock { (LoomStandardLibrary.reduceMotionOverride, LoomView.makeSurface) = previous }
        LoomStandardLibrary.reduceMotionOverride = false
        DesktopStage.install()
        let source = "state on = false\nZStack(alignment: .topLeading) { \(views) }.fillWidth().fillHeight()"
        view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 300, height: 300))
        screen = try XCTUnwrap(view.surface as? Screen)
        screen.clock.uptime = { 1 }
        draw(0)
    }

    private func draw(_ time: Double) { screen.frame(view.frame.size, scale: 1, time: time) }

    private func set(_ on: Bool, at time: Double) {
        view.runtime.set("on", .bool(on))
        draw(time)
    }

    private func element(_ id: String) throws -> Element { try XCTUnwrap(view.element(id: id)) }

    func testAnEnteringElementIsShownWhole() throws {
        try load(##"if on { Rect().fill("#ff0000").frame(width: 40, height: 40).transition("fade/1/linear|fade/1/linear").id("glass") }"##)
        set(true, at: 1)
        draw(1.5)
        let page = try XCTUnwrap(screen.hostedPage), entering = try element("glass")
        let handle = try XCTUnwrap(page.handles([entering]).first?.id)
        let query: [Value] = [.string("transitionState"), .int(handle), .double(0)]
        var before = page.observe(query)
        XCTAssertEqual(try XCTUnwrap(before?.double()), 0.5, accuracy: 0.01)
        view.removeLayerAnimations(id: "glass")
        draw(1.6)
        XCTAssertNil(page.observe(query))
    }
}
