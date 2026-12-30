@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TableRowMotionTests: XCTestCase {
    private final class Stage: PaintStage {

        init(_ source: String, suppressed: Bool) throws {
            try super.init(source, CGSize(width: 200, height: 200), paper: Ink(1, 1, 1), follows: true)
            session.hostRules.suppressesRowMotion = suppressed
        }

        @discardableResult
        func draw(_ time: Double, _ changes: [String: Value] = [:]) -> Double? { frame(time, changes) }

        func top(_ id: String) throws -> CGFloat {
            try XCTUnwrap(screen.hostedPage?.presentation(id), id).frame.minY
        }
    }

    private let source = """
    meta structuralAnimation = 1
    state items = [1, 2, 3]
    ScrollView { List(spacing: 0) { for item in items key item {
        Rect().frame(height: 20).fillWidth().id("\\(item)")
    } } }.fillWidth().height(80).id("scroll")
    """

    func testSuppressRowMotionHoldsPushedRowsAtTheirNewPlaces() throws {
        let half = LoomCurve(kind: .timing("easeOut"), duration: 1, delay: 0).progress(at: 0.5)
        for suppress in [false, true] {
            let stage = try Stage(source, suppressed: suppress)
            XCTAssertNil(stage.draw(0))
            XCTAssertEqual(stage.draw(1, ["items": .list([.int(9), .int(1), .int(2), .int(3)])]) == nil, suppress)
            XCTAssertEqual(stage.draw(1.5) == nil, suppress)
            let halfway = try stage.top("1")
            if suppress {
                XCTAssertEqual(halfway, 20, accuracy: 1e-6, "\(suppress)")
            } else {
                XCTAssertEqual(halfway, 20 * half, accuracy: 1e-6, "\(suppress)")
                XCTAssertGreaterThan(halfway, 0, "\(suppress)")
                XCTAssertLessThan(halfway, 20, "\(suppress)")
            }
        }
    }
}
