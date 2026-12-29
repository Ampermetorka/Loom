#if os(Linux) || os(Windows)
import LoomCompiler
import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class RustHostedAppMotionTests: XCTestCase {
    private typealias Act = (Screen) -> Void
    private let size = CGSize(width: 240, height: 120)

    private func shown(_ views: String, _ acts: [Act] = []) throws -> (pixels: [UInt8], opacity: Double?) {
        let screen = try Screen(document: LoomCompiler.compile("""
        state on = false
        on turn() { withAnimation(0.4) { on = !on } }
        ZStack(alignment: .topLeading) { \(views) }.fillWidth().fillHeight().background("#ffffff")
        """), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        var time = 1.0
        let picture = try captureData(size, 1, frame: { screen.frame(self.size, scale: $0, time: time) }, step: { at in
            XCTAssertTrue(screen.drawsRustPage)
            guard at < acts.count else { return false }
            time += 0.1
            acts[at](screen)
            return true
        })
        let pixels = try capturedPixels(picture, byteCount: Int(size.width * size.height) * 4) { read in
            _ = try paintedData(CGSize(width: 10, height: 10)) { _ in read() }
        }
        return (pixels, screen.element(withId: "row").map { screen.shownOpacity(of: $0) })
    }

    func testWhatTheAppDoesToAViewReachesTheRustPage() throws {
        let square = ##"Rect().fill("#c02020").frame(width: 40, height: 40)"##, other = "\n" + square + ".pressScale(0.8).offset(y: 60).id(\"other\")"
        let turn: Act = { _ = $0.runtime.handle("turn") }, wait: Act = { _ in }, waits = Array(repeating: wait, count: 8)
        func row(_ act: @escaping (Screen, Element) -> Void) -> Act { { screen in
            screen.wakeForReading()
            screen.element(withId: "row").map { act(screen, $0) }
        } }
        for (views, acts, still) in [
            (".offset(x: on ? 100 : 0).animation(\"linear\", duration: 1)", [turn, wait, row { $0.finishMotion(of: $1) }], ".offset(x: 100)"),
            ("", [row { $0.conceal($1, true) }], ".opacity(0)"),
            ("", [row { $0.conceal($1, true) }, row { $0.conceal($1, false) }], ""),
            (".pressScale(0.8)", [row { $0.press($1, true) }, { screen in screen.element(withId: "other").map { screen.press($0, false) } }] + waits, ".scale(0.8)"),
            (".pressScale(0.8)", [row { $0.press($1, true) }] + waits + [row { $0.press($1, false) }] + waits, ""),
        ] as [(String, [Act], String)] {
            XCTAssertEqual(try shown(square + views + ".id(\"row\")" + other, acts).pixels, try shown(square + still + other).pixels, views)
        }
        let entering = "if on { \(square).transition(\"fade/1/linear\") }", whole = try shown(square).pixels
        XCTAssertNotEqual(try shown(entering, [turn, wait]).pixels, whole)
        XCTAssertEqual(try shown(entering, [{ $0.skipNextAppearances(); turn($0) }, wait]).pixels, whole)
        XCTAssertEqual(try XCTUnwrap(shown(square + ".opacity(0.3).id(\"row\")").opacity), 0.3, accuracy: 0.001)
        XCTAssertNotEqual(try shown(square + ".id(\"row\")", [row { $0.pulse($1, since: LoomHostClock.now) }, wait]).pixels, whole)
    }
}
#endif
