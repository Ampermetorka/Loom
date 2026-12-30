import LoomGeometry
@testable import LoomNavigation
import XCTest

final class ModalMorphFramesTests: XCTestCase {
    func testDisplayedBoundsFollowACentredScaleOnly() {
        let bounds = CGRect(x: 0, y: 0, width: 80, height: 40)
        func displayed(_ transform: CGAffineTransform, anchor: CGPoint = CGPoint(x: 0.5, y: 0.5)) -> CGRect {
            ModalMorphFrame.displayedBounds(bounds, layerSize: bounds.size, anchor: anchor, transform: transform)
        }
        XCTAssertEqual(displayed(CGAffineTransform(scaleX: 0.5, y: 0.75)), CGRect(x: 20, y: 5, width: 40, height: 30))
        XCTAssertEqual(displayed(CGAffineTransform(scaleX: 1.5, y: 1)), CGRect(x: -20, y: 0, width: 120, height: 40))
        XCTAssertEqual(displayed(CGAffineTransform(scaleX: 0.5, y: 0.5), anchor: .zero), bounds)
        XCTAssertEqual(displayed(CGAffineTransform(a: 0.5, b: 0, c: 0, d: 0.5, tx: 20, ty: 10), anchor: .zero), CGRect(x: 20, y: 10, width: 40, height: 20))
        XCTAssertEqual(displayed(CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: 0, ty: 0)), bounds)
        XCTAssertEqual(displayed(CGAffineTransform(a: 0.9, b: 0.2, c: -0.2, d: 0.9, tx: 0, ty: 0)), bounds)
        XCTAssertEqual(displayed(CGAffineTransform(translationX: 5, y: 0)), bounds)
    }
}
