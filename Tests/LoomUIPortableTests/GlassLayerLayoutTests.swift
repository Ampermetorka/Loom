import XCTest
@testable import LoomUI

final class GlassLayerLayoutTests: XCTestCase {
    func testClampedRadiusAndSizeDetermineWhetherLayoutChanges() throws {
        var layout = LoomGlassLayerLayout()
        let size = CGSize(width: 80, height: 40)
        let first = try XCTUnwrap(layout.update(size: size, radius: 25, includesBackdrop: false))
        XCTAssertEqual(first.frame, CGRect(x: 0, y: 0, width: 80, height: 40))
        XCTAssertEqual(first.radius, 20)
        XCTAssertTrue(first.backdrop.isEmpty)
        XCTAssertNil(layout.update(size: size, radius: 100, includesBackdrop: false))

        let changed = try XCTUnwrap(layout.update(size: size, radius: -4, includesBackdrop: false))
        XCTAssertEqual(changed.radius, 0)
        XCTAssertNil(layout.update(size: size, radius: 0, includesBackdrop: false))
        let resized = try XCTUnwrap(layout.update(size: CGSize(width: 90, height: 40), radius: 0, includesBackdrop: false))
        XCTAssertEqual(resized.frame, CGRect(x: 0, y: 0, width: 90, height: 40))
        XCTAssertEqual(resized.radius, 0)
    }

    func testZeroSizeIsLaidOutOnce() throws {
        var layout = LoomGlassLayerLayout()
        let zero = try XCTUnwrap(layout.update(size: .zero, radius: 8, includesBackdrop: false))
        XCTAssertEqual(zero.frame, .zero)
        XCTAssertEqual(zero.radius, 0)
        XCTAssertNil(layout.update(size: .zero, radius: 8, includesBackdrop: false))
        XCTAssertEqual(try XCTUnwrap(layout.update(size: CGSize(width: 80, height: 40), radius: 8, includesBackdrop: false)).radius, 8)
        XCTAssertEqual(try XCTUnwrap(layout.update(size: .zero, radius: 8, includesBackdrop: false)).frame, .zero)
    }

    func testBackdropParametersFollowTheSizeInOrder() throws {
        var layout = LoomGlassLayerLayout()
        for (size, values) in [(CGSize(width: 100, height: 40), [14, 14, -20, 10]), (CGSize(width: 100, height: 80), [28, 28, -40, 20]),
                               (CGSize(width: 100, height: 20), [7, 7, -10, 5]), (CGSize(width: 220, height: 140), [49, 49, -60, 20])] as [(CGSize, [CGFloat])] {
            let backdrop = try XCTUnwrap(layout.update(size: size, radius: 8, includesBackdrop: true)).backdrop
            XCTAssertEqual(backdrop.map(\.name), ["inputBleedAmount", "inputBleedHeight", "inputInnerRefractionAmount", "inputInnerRefractionHeight"])
            XCTAssertEqual(backdrop.map(\.value), values)
        }
    }
}
