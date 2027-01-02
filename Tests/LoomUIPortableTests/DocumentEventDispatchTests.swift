import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class DocumentEventDispatchTests: XCTestCase {
    private final class Host: DocumentEventHost {
        let runtime: LoomRustSession
        weak var documentLiveScroll: Element?
        var updates = 0

        init(_ source: String) throws {
            runtime = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile(source), trust: .app))
        }

        func updateNow() { updates += 1 }

        var events: [Value] { runtime.value(of: "events")?.asList ?? [] }
    }

    @MainActor func testTheWheelOfTheWindowIsMirroredInARightToLeftDocument() async throws {
        let host = try Host("state events = []\non windowInput(kind, dx, dy) { events = events + [dx, dy] }\nRect()")
        let engine = LoomHostLayout(measurer: ZeroTextMeasurer())
        for (rightToLeft, dx) in [(true, -7.0), (false, 7)] {
            engine.rightToLeft = rightToLeft
            engine.placePage(host.runtime, in: CGSize(width: 20, height: 20))
            host.reportWindowInput(.scroll(dx: 7, dy: 3, phase: .changed, precise: true, momentum: false), over: true)
            XCTAssertEqual(host.events.suffix(2), [.double(dx), .double(3)])
        }
    }

    @MainActor func testWindowInputReportsAllSevenDocumentArguments() async throws {
        let host = try Host("""
        state events = []
        on windowInput(kind, dx, dy, phase, precise, over, momentum) {
            events = events + [[kind, dx, dy, phase, precise, over, momentum]]
        }
        Text("row")
        """)
        host.reportWindowInput(.primary(control: false), over: true)
        XCTAssertEqual(host.updates, 1)
        host.reportWindowInput(.primary(control: true), over: false)
        host.reportWindowInput(.context, over: true)
        XCTAssertEqual(host.events, [
            .list([.string("press"), .double(0), .double(0), .string(""), .bool(false), .bool(true), .bool(false)]),
            .list([.string("menu"), .double(0), .double(0), .string(""), .bool(false), .bool(false), .bool(false)]),
            .list([.string("menu"), .double(0), .double(0), .string(""), .bool(false), .bool(true), .bool(false)])
        ])
        for (phase, expected) in [(DocumentWindowInput.Phase.none, ""), (.began, "began"), (.changed, "changed"), (.ended, "ended"), (.cancelled, "cancelled")] {
            host.reportWindowInput(.scroll(dx: -1.5, dy: 2, phase: phase, precise: true, momentum: false), over: true)
            XCTAssertEqual(host.events.last, .list([.string("scroll"), .double(-1.5), .double(2), .string(expected), .bool(true), .bool(true), .bool(false)]))
        }
        host.reportWindowInput(.scroll(dx: 0, dy: -3, phase: .none, precise: false, momentum: true), over: false)
        XCTAssertEqual(host.events.last, .list([.string("scroll"), .double(0), .double(-3), .string(""), .bool(false), .bool(false), .bool(true)]))
    }
}
