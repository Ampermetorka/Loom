import XCTest
import LoomCore
@testable import LoomUI

final class KeyframeGeometryMathTests: XCTestCase {
    func testMaskRectsStandardizesAndHandlesMalformedEntries() {
        var k = LoomKeyframes(values: [:], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        k.lists["maskRect"] = [.list([.double(10), .double(20), .double(-5), .double(30)]), .list([.double(1)])]
        let rects = LoomKeyframeGeometryMath.maskRects(k)
        XCTAssertEqual(rects?.count, 2)
        XCTAssertEqual(rects?[0], CGRect(x: 5, y: 20, width: 5, height: 30))
        XCTAssertEqual(rects?[1], .zero)

        k.lists["maskRect"] = [.list([.double(0), .double(0), .double(10), .double(10)])]
        XCTAssertNil(LoomKeyframeGeometryMath.maskRects(k))
    }
}
