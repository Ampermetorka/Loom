import AppKit
@testable import LoomCompiler
import LoomCore
import LoomTools
@testable import LoomUI
import XCTest

final class ValueChangeLoomTestTests: XCTestCase {
    func testOnChangeOfRestartsATimerAndRunsUnderAdvance() throws {
        let folder = try temporaryFolder()
        try #"""
state weak = false
state battery = false
state statusTick = 0
state job = nil
state created = 0
func statusFlagsKey(w, b) = (w ? "w" : "") + (b ? "b" : "")
func shownKind(w, b, t) = w && b ? (t % 2 == 0 ? "weak" : "battery") : (w ? "weak" : (b ? "battery" : ""))
VStack {
    if shownKind(weak, battery, statusTick) != "" {
        Text(shownKind(weak, battery, statusTick)).onAppear { created += 1 }.id("tip")
    }
}.onChange(of: statusFlagsKey(weak, battery)) {
    statusTick = 0
    job.cancel()
    job = every(4) { statusTick += 1 }
}
"""#.write(to: folder.appendingPathComponent("tip.loom"), atomically: true, encoding: .utf8)
        try #"""
test "restarts the alternation when the set changes" {
    set(weak: true)
    expect(element("tip").text == "weak")
    set(battery: true)
    expect(statusTick == 0)
    advance(4000)
    expect(element("tip").text == "battery")
    advance(4000)
    expect(element("tip").text == "weak")
    advance(4000)
    expect(statusTick == 3)
    set(weak: false)
    expect(statusTick == 0)
    expect(element("tip").text == "battery")
    advance(4000)
    expect(statusTick == 1)
}
"""#.write(to: folder.appendingPathComponent("tip.test.loom"), atomically: true, encoding: .utf8)
        let result = try LoomDeveloperTools().test(folder.appendingPathComponent("tip.test.loom"))
        XCTAssertEqual(result.passed, 1, result.summary)
    }

    func testTheWatchingViewDoesNotTakeClicks() throws {
        let view = try loomView("""
        state a = 0
        state taps = 0
        ZStack {
            Rect().frame(width: 100, height: 100).onTap { taps += 1 }
            Text("over").frame(width: 100, height: 100).onChange(of: a) { a = 0 }
        }
        """, width: 100, height: 100)
        let window = makeWindow(view)
        view.updateNow()
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(CGPoint(x: 50, y: 50), to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
        }
        XCTAssertEqual(view.runtime.value(of: "taps"), .int(1))
    }
}
