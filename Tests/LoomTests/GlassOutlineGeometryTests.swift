import Foundation
import LoomCore
import XCTest

final class GlassOutlineGeometryTests: XCTestCase {
    func testCoverageRejectsInvalidDimensions() {
        let invalidDims = [(0, 4), (4, 0), (-1, 4), (4097, 4), (4, 4097)]
        let square: [[(x: Double, y: Double)]] = [[(1, 1), (3, 1), (3, 3), (1, 3)]]
        let baseRect = CGRect(x: 0, y: 0, width: 4, height: 4)
        for (w, h) in invalidDims {
            XCTAssertNil(GlassOutlineGeometry.coverage(square, rect: baseRect, scale: 1, width: w, height: h))
        }
    }

    func testEveryVerbCrossesTheBridge() throws {
        var content = VectorContent()
        content.verbs = [VectorVerb.move, .line, .quad, .cubic, .close].map(\.rawValue)
        content.points = [0, 0, 8, 0, 8, 4, 8, 8, 4, 8, 2, 8, 0, 8]
        var node = VectorNode()
        node.verbCount = 5
        XCTAssertEqual(GlassOutlineGeometry.bounds(content, node), CGRect(x: 0, y: 0, width: 8, height: 8))
        let box = CGRect(x: 1, y: 1, width: 2, height: 2), rect = CGRect(x: 0, y: 0, width: 4, height: 4)
        let fitted = try XCTUnwrap(GlassOutlineGeometry.fit(content, node, into: box))
        XCTAssertEqual(fitted.steps, [.move([1, 1]), .line([3, 1]), .quad([3, 2], [3, 3]), .cubic([2, 3], [1.5, 3], [1, 3]), .close])
        XCTAssertEqual(fitted.box, box)
        let outline = GlassOutlineGeometry.outline(steps: fitted.steps, box: box, rect: rect, origin: .zero, scale: 1)
        XCTAssertEqual(outline.steps, fitted.steps)
        let square: [UInt8] = [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0]
        XCTAssertEqual(outline.coverage?(4, 4), square)
        XCTAssertEqual(GlassOutlineGeometry.coverage([[(1, 1), (3, 1), (3, 3), (1, 3)]], rect: rect, scale: 1, width: 4, height: 4), square)
    }
}
