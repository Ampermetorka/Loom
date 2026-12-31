@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomGeometry
import XCTest

final class Rotation3DTests: ScreenTestCase {
    func testALineOfTextStaysInTheMiddleOfATurnedView() {
        func line(_ t: Affine) -> [Double] {
            let p = t.line(20, 30, width: 60, rise: 4)
            return [p.x, p.y, p.scale]
        }
        XCTAssertEqual(line(Affine(tx: 5, ty: 7)), [25, 37, 1])
        XCTAssertEqual(line(Affine(a: 2, d: 2, tx: 5, ty: 7)), [45, 67, 2])
        XCTAssertEqual(line(Affine(a: 0, b: 1, c: -1, d: 0)), [-30, 20, 1])
        XCTAssertEqual(line(Affine(a: 0.5, tx: 25)), [35, 28, 0.5])
        XCTAssertEqual(line(Affine(a: -1, tx: 100)), [20, 30, 1])
        XCTAssertEqual(line(Affine(a: -0.5, tx: 100)), [60, 28, 0.5])
        XCTAssertEqual(line(Affine(d: 0.5, ty: 10)), [35, 25, 0.5])
        XCTAssertEqual(line(Affine(a: 0, tx: 50))[2], 0)
    }
}
