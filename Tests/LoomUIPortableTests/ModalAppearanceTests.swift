import LoomCore
@testable import LoomUI
import XCTest

final class ModalAppearanceTests: XCTestCase {
    private let frame = CGRect(x: 10, y: 20, width: 300, height: 180)
    private let source = CGRect(x: 4, y: 6, width: 60, height: 90)

    func testDocumentModalsEnterTheSameWay() throws {
        let slowFade = [0.25, 0.1, 1]
        let entrances: [(LoomModalAppear, [[Double]])] = [
            (.bottomToCenter, [slowFade, [0.2, 10, 120, 10, 20]]),
            (.scaleCenter, [slowFade]),
            (.scaleFrom(source), [[0.15, 0.1, 1], [0.3, 4, 6, 10, 20], [0.3, 0.2, 1], [0.3, 0.5, 1]]),
            (.alpha, []),
            (.none, [slowFade]),
            (.animateBackground, [])
        ]
        for (appear, entrance) in entrances {
            for fullScreen in [false, true] {
                let plan = LoomDocumentModal.styled("enterSheet", [.string(appear.planKind), .bool(fullScreen), .bool(true), .bool(true),
                                                                  appear.planSource, LoomDocumentModal.rectValue(frame)])
                let expected = fullScreen && !entrance.isEmpty ? [slowFade] : entrance
                var steps = try XCTUnwrap(plan["body"]?.asList)
                if appear == .scaleCenter, !fullScreen, case let .record(spring)? = steps.popLast() {
                    XCTAssertEqual(spring["property"], .string("spring"))
                }
                XCTAssertEqual(steps.count, expected.count, appear.planKind)
                XCTAssertEqual(plan["backdrop"]?.asList?.count, appear == .animateBackground ? 1 : 0)
                for (step, animation) in zip(steps, expected) {
                    guard case let .record(step) = step else { return XCTFail(appear.planKind) }
                    let ends = animation.count == 5
                        ? ["source", "target"].map { step.frame($0).origin }.flatMap { [Double($0.x), Double($0.y)] }
                        : try ["from", "to"].map { try XCTUnwrap(step[$0]?.asDouble) }
                    for (value, known) in zip([step["duration"]?.asDouble ?? 0] + ends, animation) { XCTAssertEqual(value, known, accuracy: 1e-12) }
                }
            }
        }
    }
}
