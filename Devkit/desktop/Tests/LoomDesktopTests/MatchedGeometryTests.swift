@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class MatchedGeometryTests: XCTestCase {
    private func stage(_ body: String) throws -> PaintStage {
        try PaintStage("state on = false\non turn() { withAnimation(1) { on = !on } }\nZStack(alignment: .topLeading) { \(body) }.fillWidth().fillHeight()")
    }

    private func screen(_ stage: PaintStage) throws -> Screen {
        try XCTUnwrap(stage.session.runtime.delegate as? Screen)
    }

    private func change(_ stage: PaintStage, _ on: Bool = true, at time: Double) -> Double? {
        stage.frame(time, ["on": .bool(on)])
    }

    private static let swap = """
    if on { ZStack(alignment: .topLeading) { Rect().fill("#0000ff").frame(width: 80, height: 60).cornerRadius(20).matchedGeometry("m").animation("linear", duration: 1).id("new") }.margin(leading: 100, top: 40) }
    else { Rect().fill("#0000ff").frame(width: 40, height: 20).cornerRadius(4).margin(leading: 10, top: 20).matchedGeometry("m").animation("linear", duration: 1).id("old") }
    """

    func testAFlightAndAMoveOfTheSameViewEndTogether() throws {
        let size = CGSize(width: 200, height: 160)
        let screen = try Screen(document: LoomCompiler.compile("""
        state on = false
        ZStack(alignment: .topLeading) {
            if on { Rect().fill("#0000ff").frame(width: 80, height: 60).margin(leading: 100, top: 40).matchedGeometry("m").flightTarget("m", hold: 0.3).animation("linear", duration: 0.5).id("new") }
            else { Rect().fill("#0000ff").frame(width: 40, height: 20).matchedGeometry("m").flightSource("m") }
        }.fillWidth().fillHeight()
        """), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        Desktop.screen = screen
        defer { Desktop.screen = nil }
        screen.frame(size, scale: 1, time: 0)
        XCTAssertTrue(screen.launchFlight("m"))
        screen.runtime.set("on", .bool(true))
        for time in stride(from: 1, through: 3, by: 0.1) { screen.frame(size, scale: 1, time: time) }
        XCTAssertNil(screen.painter.wake)
        XCTAssertNil(try XCTUnwrap(screen.hostedPage).nextWake)
        XCTAssertEqual(screen.elementFrame("new"), CGRect(x: 100, y: 40, width: 80, height: 60))
    }

    func testADocumentCanCloseInTheMiddleOfAMove() throws {
        weak var gone: Painter?
        weak var page: RustHostedPage?
        try { () throws -> Void in
            let stage = try stage(Self.swap)
            _ = stage.frame(0)
            _ = change(stage, at: 1)
            _ = stage.frame(1.3)
            gone = stage.painter
            page = try XCTUnwrap(screen(stage).hostedPage)
        }()
        XCTAssertNil(gone)
        XCTAssertNil(page)
    }
}
