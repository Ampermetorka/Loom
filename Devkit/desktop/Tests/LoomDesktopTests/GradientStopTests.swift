import Foundation
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class GradientStopTests: XCTestCase {
    #if !os(Android)
    func testLargeStartAngleKeepsItsDirection() {
        let angle = 1e18
        let plan = LoomGradientPlan(["type": .string("conic"), "startAngle": .double(angle)], colorCount: 2)
        XCTAssertEqual(plan.kind, .conic)
        XCTAssertEqual(cos(plan.conicAngle), cos(angle), accuracy: 1e-12)
        XCTAssertEqual(sin(plan.conicAngle), sin(angle), accuracy: 1e-12)
    }

    func testConicRejectsNonFiniteCoordinatesAndPreservesTransparentStops() throws {
        let palette = try Palette(file: nil, name: "Day")
        let colors = ["#ff000000", "#0000ff"].map { palette.ink(ColorRef(.string($0)), "clear") }
        for invalid in [Double.nan, .infinity, .greatestFiniteMagnitude] {
            let plan = LoomGradientPlan(["type": .string("conic"), "center": .list([.double(invalid), .int(0)]),
                                         "startAngle": .double(invalid)], colorCount: colors.count)
            XCTAssertEqual(plan.kind, .conic)
            XCTAssertEqual(plan.startPoint, CGPoint(x: 0.5, y: 0.5))
            XCTAssertTrue(plan.conicAngle.isFinite)
            XCTAssertEqual(colors.first?.packed, 0xff000000)
        }
    }
    #endif
}
