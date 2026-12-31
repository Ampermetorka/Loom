@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class GlideTests: ScreenTestCase {
    private let point = CGPoint(x: 100, y: 50)
    private var now = 0.0

    private func open(_ source: String) throws -> Screen {
        let screen = try make(source)
        now = 0
        screen.clock.uptime = { [unowned self] in self.now }
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    private func flick(_ screen: Screen, dx: Double = 0, dy: Double = 0) -> Bool {
        for _ in 0..<4 {
            now += 0.01
            _ = screen.scroll(point, dx: dx / 4, dy: dy / 4, precise: true)
        }
        return screen.lift()
    }

    private func glide(_ screen: Screen, dx: Double = 0, dy: Double = 0, steps: Int = 60) -> Int {
        for step in 1...steps {
            now += 1.0 / 60
            guard screen.glide(point, dx: dx, dy: dy) else { return step }
        }
        return steps
    }

    private func offset(_ screen: Screen, _ id: String) -> CGFloat { find(screen, id).map { screen.shownOffset(of: $0).y } ?? -1 }

    func testAGlideEndsWhenItsEmbeddedScreenIsGone() throws {
        let window = try open("Media(\"screen:child\").frame(width: 200, height: 200)")
        let child = try open("ScrollView { Rect().frame(width: 200, height: 900) }.id(\"inner\")")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        XCTAssertFalse(flick(window, dy: -40))
        XCTAssertEqual(glide(window, dy: -10, steps: 2), 2)
        window.embedded = { _ in nil }
        window.frame(size, scale: 1, time: now)
        XCTAssertFalse(window.glide(point, dx: 0, dy: -10))
        XCTAssertEqual(offset(child, "inner"), 60)
    }

    func testTouchKeepsItsPageWithoutProbingAgainUntilTheNextGesture() throws {
        let root = try open(#"Media("screen:child").frame(width: 200, height: 200)"#)
        let child = try open(long)
        root.embedded = { $0 == "screen:child" ? child : nil }
        root.frame(size, scale: 1, time: 0)
        var probes = 0
        child.isReached = { _ in probes += 1; return true }
        root.scrollingByTouch = true
        XCTAssertTrue(root.scroll(point, dx: 0, dy: -10, precise: true))
        XCTAssertGreaterThan(probes, 0)
        probes = 0
        now += 1
        for _ in 0..<4 { XCTAssertTrue(root.scroll(point, dx: 0, dy: -10, precise: true)) }
        _ = root.lift()
        XCTAssertEqual(glide(root, dy: -10, steps: 4), 4)
        XCTAssertEqual(offset(child, "list"), 90)
        XCTAssertEqual(probes, 0)
        root.cancelScroll()
        _ = root.scroll(point, dx: 0, dy: -10, precise: true)
        XCTAssertGreaterThan(probes, 0)
    }

    func testAnEmbeddedScreenKeepsItsGlide() throws {
        let window = try open("ScrollView { VStack(spacing: 0) { Media(\"screen:child\").frame(width: 200, height: 100)\nRect().frame(width: 200, height: 600) } }.id(\"outer\")")
        let child = try open("ScrollView { Rect().frame(width: 200, height: 250) }.id(\"inner\")")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        window.scroll(point, dx: 0, dy: -50, precise: true)
        window.scroll(CGPoint(x: 100, y: 102), dx: 0, dy: -50, precise: true)
        XCTAssertEqual(offset(child, "inner"), 100)
        XCTAssertFalse(window.lift())
        XCTAssertEqual(glide(window, dy: -20), 3)
        XCTAssertEqual(offset(child, "inner"), 150)
        XCTAssertEqual(offset(window, "outer"), 0)
    }

    private let long = "ScrollView { Rect().frame(width: 200, height: 9000) }.id(\"list\")"

    func testAFlickWithReducedMotionStops() throws {
        hold(LoomStandardLibrary.reduceMotionOverride, true) { LoomStandardLibrary.reduceMotionOverride = $0 }
        let screen = try open(long)
        XCTAssertTrue(flick(screen, dy: -32 * 12))
        XCTAssertEqual(offset(screen, "list"), 12 * 32)
    }
    private func drag(_ screen: Screen, dx: Double, dy: Double, steps: Int, size: CGSize, scale: CGFloat) {
        for _ in 0..<steps {
            now += 0.016
            screen.scroll(point, dx: dx, dy: dy, precise: true)
            screen.frame(size, scale: scale, time: now)
        }
    }

    func testAStretchedShortListKeepsItsGestureFromThePages() throws {
        let screen = try open("""
        Pager {
            ScrollView { Rect().frame(width: 200, height: 100) }.elastic("both").frame(width: 200, height: 200)
            Rect()
        }.id("pages").frame(width: 200, height: 200)
        """)
        for (dx, dy) in [(0, 30), (0, 30), (-2, -20), (-3, -20), (-3, -20), (-3, -2), (-4, -1), (-6, -1), (-20, -1), (-20, 0)] as [(Double, Double)] {
            drag(screen, dx: dx, dy: dy, steps: 1, size: size, scale: 1)
        }
        XCTAssertEqual(find(screen, "pages").map { screen.shownOffset(of: $0).x }, 0)
    }

    func testAPagerSettlesWhenTheFingersLift() throws {
        let source = """
        state page = 0
        Pager(selection: $page) { Rect()\nRect()\nRect() }.frame(width: 200, height: 200).onChange { emit("page", newValue) }
        """
        for (dx, page) in [(-30.0, ["page 1"]), (-3, []), (30, [])] {
            let screen = try open(source)
            XCTAssertFalse(screen.scrolls(at: point))
            XCTAssertEqual(flick(screen, dx: dx), dx < 0)
            XCTAssertEqual(events, page)
            XCTAssertFalse(screen.glide(point, dx: dx, dy: 0))
            now += 1
            screen.frame(size, scale: 1, time: now)
            XCTAssertEqual(events, page)
        }
    }
}
