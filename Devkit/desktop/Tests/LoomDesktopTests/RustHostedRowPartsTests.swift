#if os(Linux) || os(Windows)
import LoomCompiler
import LoomCore
@testable import LoomDesktop
import LoomNavigation
@testable import LoomRenderer
@testable import LoomUI
import XCTest

final class RustHostedRowPartsTests: DesktopStageTestCase {
    override func setUp() {
        super.setUp()
        hold(Desktop.drawsFrames, true) { Desktop.drawsFrames = $0 }
        hold(LoomStandardLibrary.reduceMotionOverride, false) { LoomStandardLibrary.reduceMotionOverride = $0 }
    }

    private func resize(duration: Double, endDuringMotion: Bool = false, pending: [Bool], shifts: [CGFloat], moving: [Bool]) throws {
        let size = CGSize(width: 120, height: 100), window = LoomViewWindow(size: size)
        defer { withExtendedLifetime(window) {} }
        let view = LoomView(document: try LoomCompiler.compile("""
        meta structuralAnimation = \(duration)
        state expanded = false
        ZStack(alignment: .topLeading) {
            HStack(alignment: .top, spacing: 0) {
                for i in [7, 42] key i {
                    VStack(spacing: 0) {
                        VStack(spacing: 0) {
                            Rect().fill("#222222").frame(width: 40, height: 10).opacity(expanded ? 0.5 : 1).animation(0.4).id("fade" + str(i))
                            if expanded && i == 42 { Rect().fill("#444444").frame(width: 40, height: 20) }
                            Rect().fill("#00aa00").frame(width: 40, height: 10).id("time" + str(i))
                        }.background("#eeeeee")
                        Rect().fill("#0000aa").frame(width: 40, height: 10).id("mark" + str(i))
                    }.id("row" + str(i))
                }
            }
        }.fillWidth().fillHeight()
        """), frame: window.root.bounds, trust: .app)
        window.root.addSubview(view)
        let screen = try XCTUnwrap(view.surface as? Screen)
        screen.clock.uptime = { 0 }
        func draw(_ time: Double) {
            screen.frame(size, scale: 1, time: time)
            XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
        }
        view.updateNow()
        draw(1)
        let motion = LoomRowMotion(policy: LoomRowMotionPolicy(document: try LoomCompiler.compile("""
        meta duration = 0.4
        meta curve = "linear"
        state entryDirectives = map(range(128), n => floor(n / 4) % 2 == 1 ? 1 : 0)
        Spacer()
        """)))
        let row = try XCTUnwrap(view.element(id: "row42"))
        func rows() -> [AnyHashable: Element] { [42: row] }
        // The time is inside the bubble. The mark is a drawn part of the layerless row.
        let parts = try ["time42", "mark42", "time7", "fade42"].map { try XCTUnwrap(view.element(id: $0)) }
        XCTAssertFalse(row.needsLayer)
        XCTAssertEqual(parts[0].layoutParent?.needsLayer, true)
        XCTAssertTrue(parts[1].layoutParent === row)
        func answers() -> [Bool] {
            let moving = view.surface.movingParts(parts)
            let answers = parts.map(view.surface.movesItself)
            XCTAssertEqual(answers, parts.map { moving.contains(ObjectIdentifier($0)) })
            return answers
        }
        func tops() -> [CGFloat] { parts.map { view.rect(of: $0).minY } }
        let old = tops()
        motion.begin(view: view, reshaping: [42], rows: rows)
        view.runtime.set("expanded", .bool(true))
        view.updateNow()
        XCTAssertEqual(tops(), [old[0] + 20, old[1] + 20, old[2], old[3]])
        XCTAssertEqual(parts.prefix(2).map(view.surface.movesItself), pending)
        func end() -> [CGFloat] {
            motion.end(LoomRowMotionPlan(slides: true, resizes: true), view: view, rows: rows)
            return parts.map { view.surface.rowShift(of: $0).y }
        }
        if !endDuringMotion { XCTAssertEqual(end(), shifts) }
        draw(1.01)
        draw(1.2)
        XCTAssertEqual(answers(), moving)
        if endDuringMotion { XCTAssertEqual(end(), shifts) }
        draw(1.6)
        XCTAssertEqual(answers(), [false, false, false, false])
    }

    func testTheRowSlidesItsPartsOnlyWhenThePageHasNoMovePending() throws {
        try resize(duration: 0.4, pending: [true, true], shifts: [0, 0, 0, 0], moving: [true, true, false, false])
        try resize(duration: 0, pending: [false, false], shifts: [-20, -20, 0, 0], moving: [false, false, false, false])
    }

    func testAResizingRowSkipsRunningMovesButAFadeDoesNotCountAsMovement() throws {
        try resize(duration: 0.4, endDuringMotion: true, pending: [true, true], shifts: [0, 0, 0, 0], moving: [true, true, false, false])
    }
}
#endif
