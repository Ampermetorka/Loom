@testable import LoomRenderer
import XCTest

final class BlendTests: XCTestCase {
    func testFadeCapturesTheBodyOnce() throws {
        let size = CGSize(width: 40, height: 40)
        _ = try paintedData(size) { _ in
            var fadeCalls = 0
            let canvas = Canvas(alpha: 0.5)
            XCTAssertTrue(canvas.faded { inner in
                fadeCalls += 1
                XCTAssertEqual(inner.alpha, 1)
                XCTAssertEqual(inner.fade, 0.5)
                inner.fill(CGRect(x: 8, y: 8, width: 20, height: 20), Ink(rgb: 0xff0000))
                inner.fill(CGRect(x: 12, y: 12, width: 20, height: 20), Ink(rgb: 0x00ff00))
                return true
            })
            XCTAssertEqual(fadeCalls, 1)
        }
    }
}
