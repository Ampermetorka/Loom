@testable import LoomDesktop
@testable import LoomRenderer
@testable import LoomUI
import LoomCompiler
@testable import LoomCore
import LoomNavigation
import XCTest

final class PhysicsTests: SteppedScreenTestCase {
    override var size: CGSize { CGSize(width: 320, height: 480) }
    override var holdsClock: Bool { true }

    override func setUp() { super.setUp(); prepareDesktopText() }

    private func stats(_ screen: Screen) throws -> (worlds: Int, bodies: Int, steps: Int, updates: Int, held: Bool, running: Bool) {
        var r = try XCTUnwrap(screen.hostedPage?.observe([.string("physicsStats")]))
        return try (XCTUnwrap(r.count()), XCTUnwrap(r.count()), Int(XCTUnwrap(r.integer(8))), Int(XCTUnwrap(r.integer(8))), XCTUnwrap(r.byte()) == 1, XCTUnwrap(r.byte()) == 1)
    }

    private func center(_ screen: Screen, _ id: String) throws -> CGPoint {
        let e = try element(screen, id)
        return screen.window(e).apply(CGPoint(x: e.frame.width / 2, y: e.frame.height / 2))
    }

    func testAPressGoesToASceneOrToAPhysicsContainerNeverToBoth() throws {
        let screen = try open("""
        import p2d
        on tap3d(id, x, y, z) { emit("tap3d") }
        ZStack(align: .topLeading) {
            Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) { Mesh(.box) }.frame(width: 320, height: 480)
            Physics(gravity: [0, 0]) {
                Circle().frame(width: 80, height: 80).offset(x: 20, y: 20).body(.dynamic, drag: true).id("a")
            }.frame(width: 320, height: 150)
        }.frame(width: 320, height: 480)
        """)
        var events: [String] = []
        screen.hear { name, _ in events.append(name) }
        let start = try center(screen, "a")
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: start.x + 120, y: start.y), held: true)
        run(screen, 0.5)
        screen.up(CGPoint(x: start.x + 120, y: start.y), button: 0, clicks: 1, modifiers: 0)
        XCTAssertGreaterThan(try center(screen, "a").x, start.x + 60)
        XCTAssertEqual(events, [])
        let dropped = try center(screen, "a")
        screen.click(CGPoint(x: 160, y: 240))
        XCTAssertEqual(events, ["tap3d"])
        XCTAssertEqual(try center(screen, "a").x, dropped.x, accuracy: 40)
    }

    private func shot(_ source: String, _ prepare: (Screen) -> Void = { _ in }) throws -> Data {
        let screen = try open(source)
        prepare(screen)
        return try paintedData(size) { scale in screen.frame(self.size, scale: scale, time: self.time) }
    }

    func testACancelledPressRunsNoTapAndNoDrop() throws {
        let screen = try open("""
        state taps = 0
        state drops = 0
        on drop(id, x, y, vx, vy) { drops += 1 }
        Physics(gravity: [0, 0]) {
            Rect().frame(width: 80, height: 40).onTap { taps += 1 }.offset(x: 20, y: 20).body(.dynamic, drag: true).id("card")
        }.frame(width: 320, height: 480)
        """)
        let start = try center(screen, "card")
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try stats(screen).held, true)
        screen.settlePress()
        XCTAssertEqual(try stats(screen).held, false)
        screen.up(start, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(screen.runtime.value(of: "taps"), .int(0))
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: start.x + 60, y: start.y), held: true)
        run(screen, 0.1)
        screen.settlePress()
        XCTAssertEqual(screen.runtime.value(of: "drops"), .int(0))
        XCTAssertEqual(try stats(screen).held, false)
    }

    func testFieldsAndPressHandlersWorkOnADraggableBody() throws {
        let screen = try open("""
        state query = ""
        state presses = []
        Physics(gravity: [0, 0]) {
            VStack(spacing: 0) {
                SearchField("Search", text: $query).frame(width: 160, height: 30).id("search")
                Rect().frame(width: 160, height: 40).onPress { presses = presses + [pressed] }.id("handle")
            }.offset(x: 20, y: 20).body(.dynamic, drag: true).id("card")
        }.frame(width: 320, height: 480)
        """)
        let search = try center(screen, "search")
        screen.down(search, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try stats(screen).held, false)
        screen.up(search, button: 0, clicks: 1, modifiers: 0)
        XCTAssertTrue(try element(screen, "search") === screen.typing?.element)
        let handle = try center(screen, "handle")
        screen.down(handle, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try stats(screen).held, true)
        XCTAssertEqual(screen.runtime.value(of: "presses"), .list([.bool(true)]))
        screen.up(handle, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(screen.runtime.value(of: "presses"), .list([.bool(true), .bool(false)]))
    }

    func testABodyUnderAnotherViewDoesNotTakeThePress() throws {
        let screen = try open("""
        state taps = 0
        state background = 0
        on tap(x, y) { background += 1 }
        ZStack(align: .topLeading) {
            Rect().fill("#222222").frame(width: 320, height: 480)
            Physics(gravity: [0, 0]) {
                Rect().frame(width: 120, height: 60).offset(x: 20, y: 20).body(.dynamic, drag: true).id("card")
            }.frame(width: 320, height: 480)
            Button("Go") { taps += 1 }.frame(width: 60, height: 30).offset(x: 30, y: 30).id("go")
        }.frame(width: 320, height: 480)
        """)
        let go = try center(screen, "go")
        screen.down(go, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try stats(screen).held, false)
        screen.up(go, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(screen.runtime.value(of: "taps"), .int(1))
        screen.down(CGPoint(x: 120, y: 60), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try stats(screen).held, true)
        screen.up(CGPoint(x: 120, y: 60), button: 0, clicks: 1, modifiers: 0)
        screen.click(CGPoint(x: 250, y: 300))
        XCTAssertEqual(screen.runtime.value(of: "background"), .int(1))
    }

    private let fragile = "Rect().fill(\"#ff0000\").frame(width: 32, height: 32).offset(x: 40, y: 20).body(.breakable, breakImpulse: 0.005)"

    private func shattered(_ children: String, _ style: String) throws -> Data {
        try shot("Physics(gravity: [0, 1000]) { \(children) }.frame(width: 320, height: 480)\(style)") { screen in
            screen.painter.keyWindow = { true }
            run(screen, 2)
        }
    }

    func testABrokenBodyCutsNoHoleInDust() throws {
        let post = "Rect().frame(width: 20, height: 20).offset(x: 200, y: 200)"
        let dust = ".particles(style: \"spoiler\", revealed: false)"
        XCTAssertEqual(try shattered("\(fragile)\n\(post)", dust), try shattered(post, dust))
    }

    func testAGameGoesOnWhenItsWindowComesBack() throws {
        DesktopStage.install()
        defer {
            LoomView.makeSurface = nil
            LoomHostMotion.onNeedsFrame = nil
        }
        let view = LoomView(document: try LoomCompiler.compile("""
        Physics(continuous: true, gravity: [0, 0], bounds: true) {
            Circle().frame(width: 20, height: 20).offset(x: 40, y: 40).body(.dynamic, velocity: [60, 0]).id("ball")
        }.frame(width: 320, height: 480)
        """), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(origin: .zero, size: size), trust: .user, rendersInitially: false)
        view.effectBudget = .pluginGame
        let screen = try XCTUnwrap(view.surface as? Screen)
        let window = TestRenderWindow()
        window.screen = screen
        hold(RenderWindows.all, [window]) { RenderWindows.all = $0 }
        var isKey = false
        screen.painter.isActive = { true }
        screen.painter.keyWindow = { isKey }
        screen.clock.uptime = { 0 }
        view.updateNow()
        run(screen, 0.1)
        for shown in [false, true, false, true] {
            isKey = shown
            run(screen, 0.2)
            XCTAssertEqual(try stats(screen).running, shown)
        }
        screen.painter.isActive = { false }
        run(screen, 0.2)
        XCTAssertFalse(try stats(screen).running)
        screen.painter.isActive = { true }
        window.screen = nil
        run(screen, 0.2)
        XCTAssertFalse(try stats(screen).running)
        window.screen = screen
        run(screen, 0.2)
        XCTAssertTrue(try stats(screen).running)
    }
}
