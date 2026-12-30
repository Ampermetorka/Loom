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
    func testLargeStartAngleKeepsItsDirection() throws {
        let palette = try Palette(file: nil, name: "Day")
        let angle = 1e18
        let value = Value.record(["type": .string("conic"), "startAngle": .double(angle),
                                  "colors": .list([.string("#ff0000"), .string("#0000ff")])])
        let gradient = try XCTUnwrap(Painter.gradient(value, .zero, palette))
        XCTAssertEqual(cos(gradient.angle), cos(angle), accuracy: 1e-12)
        XCTAssertEqual(sin(gradient.angle), sin(angle), accuracy: 1e-12)
    }

    func testARadialGradientStaysInsideTheCornersOfItsView() throws {
        func corners(_ size: CGSize, radius: Double, center: CGPoint, _ reach: CGSize, turned: Bool = false) -> Bool {
            Canvas.leaves(CGRect(origin: .zero, size: size), Radii(radius), (center, reach), turned: turned)
        }
        let box = CGSize(width: 120, height: 50)
        XCTAssertTrue(corners(box, radius: 22, center: .zero, box))
        XCTAssertTrue(corners(box, radius: 22, center: CGPoint(x: 2, y: 2), CGSize(width: 1, height: 1)))
        XCTAssertFalse(corners(box, radius: 0, center: .zero, box))
        XCTAssertTrue(corners(box, radius: 0, center: .zero, box, turned: true))
        XCTAssertFalse(corners(box, radius: 0, center: CGPoint(x: 60, y: 25), CGSize(width: 60, height: 25), turned: true))
        XCTAssertFalse(corners(box, radius: 25, center: CGPoint(x: 60, y: 25), CGSize(width: 60, height: 25)))
        XCTAssertFalse(corners(CGSize(width: 60, height: 60), radius: 30, center: CGPoint(x: 30, y: 30), CGSize(width: 30, height: 30)))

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
        for invalid in [Double.nan, .infinity, .greatestFiniteMagnitude] {
            let value = Value.record(["type": .string("conic"), "center": .list([.double(invalid), .int(0)]),
                                      "startAngle": .double(invalid), "colors": .list([.string("#ff000000"), .string("#0000ff")])])
            let gradient = try XCTUnwrap(Painter.gradient(value, .zero, palette))
            XCTAssertEqual(gradient.conic, CGPoint(x: 0.5, y: 0.5))
            XCTAssertTrue(gradient.angle.isFinite)
            XCTAssertEqual(gradient.stops.first?.ink.packed, 0xff000000)
        }
    }
    #endif
}
