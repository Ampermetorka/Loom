import Foundation
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class GradientStopTests: XCTestCase {
    private func shot(source: String, scale: Int) throws -> Data {
        return try pictureData(source, CGSize(width: 100, height: 100), ["--scale", String(scale)])
    }

    #if !os(Android)
    func testLargeStartAngleKeepsItsDirection() {
        let angle = 1e18
        let plan = LoomGradientPlan(["type": .string("conic"), "startAngle": .double(angle)], colorCount: 2)
        XCTAssertEqual(plan.kind, .conic)
        XCTAssertEqual(cos(plan.conicAngle), cos(angle), accuracy: 1e-12)
        XCTAssertEqual(sin(plan.conicAngle), sin(angle), accuracy: 1e-12)
    }

    func testARadialGradientStaysInsideTheCornersOfItsView() throws {
        func radial(_ color: String, _ look: String) throws -> Data {
            try shot(source: ##"ZStack { Rect().frame(width: 80, height: 60).gradient(type: "radial", colors: ["\##(color)", "\##(color)"], start: [0.1, 0.1], end: [1, 1])\##(look) }.fillWidth().fillHeight()"##, scale: 2)
        }
        func plain(_ look: String) throws -> Data {
            try shot(source: ##"ZStack { Rect().frame(width: 80, height: 60).gradient(type: "conic", colors: ["#ff0000", "#ff0000"])\##(look) }.fillWidth().fillHeight()"##, scale: 2)
        }
        for look in [".cornerRadius(22)", ".cornerRadius(topLeading: 22, bottomTrailing: 8)", ".cornerRadius(22).rotation(30)"] {
            XCTAssertEqual(try radial("#ff0000", look), try plain(look), look)
        }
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
            XCTAssertEqual(LoomGradientPlan.orderedStops(stops: plan.locations, colors: colors).colors.first?.packed, 0xff000000)
        }
    }
    #endif
}
