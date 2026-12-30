#if DEBUG && (os(Linux) || os(Windows))
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomNavigation
import LoomUI
import XCTest

final class RustHostedPhysicsTests: LayerWindowTestCase {
    private var time = 0.0

    private func counts(_ page: String, _ act: @escaping (LoomView) -> Void) throws -> [Int] {
        defer { (window, stage) = (nil, nil) }
        (size, time) = (CGSize(width: 200, height: 80), 0)
        let view = LoomView(document: try LoomCompiler.compile("state n = 0\nstate on = false\non tick(dt) { n += 1 }\n" + page), context: LoomUIContext(theme: .light, localize: { $0 }),
                            frame: CGRect(origin: .zero, size: size), trust: .app)
        try openWindow("Physics", with: view)
        func run(_ frames: Int) {
            for _ in 0..<frames {
                time += 1.0 / 60
                stageFrames(size, step: 1.0 / 60)
            }
        }
        run(6)
        let before = view.runtime.value(of: "n")?.asInt ?? -1
        act(view)
        run(30)
        let middle = view.runtime.value(of: "n")?.asInt ?? -1
        run(30)
        XCTAssertEqual((view.surface as? Screen)?.drawsRustPage, true)
        return [before, middle, view.runtime.value(of: "n")?.asInt ?? -1]
    }

    private func checkTicks(_ page: String, starts: Bool, _ act: @escaping (LoomView) -> Void, line: UInt = #line) throws {
        let ticks = try counts(page, act)
        XCTAssertEqual(ticks[0] == 0, starts, "\(ticks)", line: line)
        XCTAssertEqual(ticks[2] > ticks[1], starts, "\(ticks)", line: line)
    }

    func testTicksStartAndStopWithAChangeFromTheApp() throws {
        let late = "on go(value) { on = value }\nVStack { if on { Physics(gravity: [0, 0]) { Spacer() }.frame(width: 1, height: 1) } Rect().fill(.red).frame(width: 10 + n, height: 20) }"
        try checkTicks(late, starts: true) { _ = $0.handle("go", [.bool(true)]) }
        let paused = "on go(value) { on = value }\nVStack { Physics(gravity: [0, 0], paused: on) { Spacer() }.frame(width: 1, height: 1) Rect().fill(.red).frame(width: 10 + n, height: 20) }"
        try checkTicks(paused, starts: false) { _ = $0.handle("go", [.bool(true)]) }
    }

    func testTicksEndWhenATimerTakesThePhysicsAwayThatTheAppShowed() throws {
        let page = "on go() { on = true; after(0.2) { on = false } }\nVStack { if on { Physics(gravity: [0, 0]) { Spacer() }.frame(width: 1, height: 1) } Rect().fill(.red).frame(width: 10 + n, height: 20) }"
        let ticks = try counts(page) { _ = $0.handle("go", []) }
        XCTAssertEqual(ticks[0], 0)
        XCTAssertGreaterThan(ticks[1], 0)
        XCTAssertEqual(ticks[2], ticks[1])
    }

    func testTicksStartAndStopWithATimer() throws {
        let late = "on go() { after(0.1) { on = true } }\nVStack { if on { Physics(gravity: [0, 0]) { Spacer() }.frame(width: 1, height: 1) } Rect().fill(.red).frame(width: 10 + n, height: 20) }"
        try checkTicks(late, starts: true) { _ = $0.handle("go", []) }
        let paused = "on go() { after(0.1) { on = true } }\nVStack { Physics(gravity: [0, 0], paused: on) { Spacer() }.frame(width: 1, height: 1) Rect().fill(.red).frame(width: 10 + n, height: 20) }"
        try checkTicks(paused, starts: false) { _ = $0.handle("go", []) }
    }
}
#endif
