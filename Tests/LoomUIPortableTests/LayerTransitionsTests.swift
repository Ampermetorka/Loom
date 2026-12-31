import Foundation
import LoomCore
import LoomGeometry
import XCTest
@testable import LoomUI

final class LayerTransitionsTests: XCTestCase {
    func testRippleGeometryRadiusAndWaveFrame() {
        let bounds = LoomRect(x: 0, y: 0, width: 200, height: 40)
        XCTAssertEqual(LoomRippleGeometry.radius(from: LoomPoint(x: 30, y: 10), in: bounds), hypot(170, 30), accuracy: 1e-4)
        XCTAssertEqual(LoomRippleGeometry.radius(from: LoomPoint(x: 100, y: 20), in: bounds), hypot(100, 20), accuracy: 1e-4)
        XCTAssertNil(LoomRippleGeometry.waveFrame(from: .zero, in: LoomRect(x: 0, y: 0, width: 0, height: 40)))

        let wave = LoomRippleGeometry.waveFrame(from: LoomPoint(x: 100, y: 20), in: bounds)
        let expectedRadius = hypot(100.0, 20.0)
        XCTAssertEqual(wave?.width ?? 0, expectedRadius * 2, accuracy: 1e-4)
        XCTAssertEqual(wave?.height ?? 0, expectedRadius * 2, accuracy: 1e-4)
        XCTAssertEqual(wave?.origin.x ?? 0, 100 - expectedRadius, accuracy: 1e-4)
        XCTAssertEqual(wave?.origin.y ?? 0, 20 - expectedRadius, accuracy: 1e-4)
    }
}
