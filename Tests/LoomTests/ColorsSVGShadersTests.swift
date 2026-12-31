import Foundation
@testable import LoomCompiler
@testable import LoomCore
import XCTest

final class ColorsSVGShadersTests: XCTestCase {
    private final class Sink: LoomPathSink {
        var verbs: [String] = []
        var last = CGPoint.zero
        func pathMove(_ point: CGPoint) { verbs.append("M"); last = point }
        func pathLine(_ point: CGPoint) { verbs.append("L"); last = point }
        func pathCurve(_ point: CGPoint, control1: CGPoint, control2: CGPoint) { verbs.append("C"); last = point }
        func pathQuad(_ point: CGPoint, control: CGPoint) { verbs.append("Q"); last = point }
        func pathClose() { verbs.append("Z") }
    }

    func testAnArcWithARadiusTooSmallToSquareIsALine() {
        for radii in ["1e-154 1e-154", "1e-200 1e-200", "1e-200 5", "5 1e-200"] {
            let sink = Sink()
            XCTAssertTrue(LoomPathData.parse("M0 0 A\(radii) 0 0 1 10 10", into: sink), radii)
            XCTAssertEqual(sink.verbs, ["M", "L"], radii)
            XCTAssertEqual(sink.last, CGPoint(x: 10, y: 10), radii)
        }
        let round = Sink()
        XCTAssertTrue(LoomPathData.parse("M0 0 A10 10 0 0 1 10 10", into: round))
        XCTAssertEqual(round.verbs, ["M", "C"])
    }
}
