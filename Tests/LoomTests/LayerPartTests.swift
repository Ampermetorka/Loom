import Foundation
import LoomCore
import LoomCoreAnimation
import XCTest

final class LayerPartTests: XCTestCase {
    private let whole = CGRect(x: 0, y: 0, width: 100, height: 60)
    private let anchors = [CGPoint.zero, CGPoint(x: 0.5, y: 0.5), CGPoint(x: 1, y: 0.25)]

    private func equal(_ a: CGRect, _ b: CGRect, line: UInt = #line) {
        for (got, wanted) in [(a.minX, b.minX), (a.minY, b.minY), (a.width, b.width), (a.height, b.height)] { XCTAssertEqual(got, wanted, accuracy: 1e-9, line: line) }
    }

    private func shown(_ parts: [LoomLayerPart], in frame: CGRect, anchor: CGPoint) -> (frame: CGRect, content: CGPoint) {
        var bounds = whole, position = CGPoint(x: frame.minX + anchor.x * frame.width, y: frame.minY + anchor.y * frame.height)
        for part in parts {
            bounds = CGRect(x: bounds.origin.x + part.bounds.origin.x, y: bounds.origin.y + part.bounds.origin.y, width: bounds.width + part.bounds.size.width, height: bounds.height + part.bounds.size.height)
            position = CGPoint(x: position.x + part.position.x, y: position.y + part.position.y)
        }
        let shown = CGRect(x: position.x - anchor.x * bounds.width, y: position.y - anchor.y * bounds.height, width: bounds.width, height: bounds.height)
        return (shown, CGPoint(x: shown.minX - bounds.minX, y: shown.minY - bounds.minY))
    }

    func testAPartIsShownWhereItLiesInTheWhole() {
        let frame = CGRect(x: 20, y: 30, width: 100, height: 60)
        for part in [CGRect(x: 50, y: 42, width: 50, height: 18), CGRect(x: -40, y: 70, width: 30, height: 10), whole, .zero] {
            for anchor in anchors {
                let rule = LoomLayerPart(showing: part, of: whole, anchor: anchor), both = shown([rule], in: frame, anchor: anchor), apart = shown([rule.across, rule.down], in: frame, anchor: anchor)
                equal(both.frame, part.offsetBy(dx: 20, dy: 30))
                equal(apart.frame, both.frame)
                XCTAssertEqual(both.content.x, 20, accuracy: 1e-9)
                XCTAssertEqual(both.content.y, 30, accuracy: 1e-9)
            }
        }
    }

    func testAScaledLayerIsCentredOnAPoint() {
        let frame = CGRect(x: 20, y: 30, width: 100, height: 60), point = CGPoint(x: 5, y: 200)
        for anchor in anchors {
            for scale in [CGFloat(0.1), 1] {
                let offset = LoomLayerPart.offset(centering: frame, on: point, scale: scale, anchor: anchor)
                let pivot = CGPoint(x: frame.minX + anchor.x * frame.width + offset.x, y: frame.minY + anchor.y * frame.height + offset.y)
                XCTAssertEqual(pivot.x + (0.5 - anchor.x) * frame.width * scale, point.x, accuracy: 1e-9)
                XCTAssertEqual(pivot.y + (0.5 - anchor.y) * frame.height * scale, point.y, accuracy: 1e-9)
            }
        }
    }
}
