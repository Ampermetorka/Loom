import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SVGMaskTests: XCTestCase {
    private func compile(_ body: String, warnings expected: [String] = []) throws -> VectorContent {
        let (vector, warnings) = try LoomSVG.compile("<svg viewBox='0 0 100 100'>\(body)</svg>")
        XCTAssertEqual(warnings, expected, body)
        XCTAssertEqual(try LoomVector.decode(vector.encoded()), vector)
        XCTAssertNil(vector.content.validate(.app))
        return vector.content
    }

    private let shape = "<rect width='40' height='40' fill='red' mask='url(#m)'/>"

    func testDarkShapesCutHoles() throws {
        let white = "<rect width='90' height='90' fill='white'/>"
        for hole in ["<rect x='10' y='10' width='20' height='20'/>", "<g transform='translate(10 10) scale(2)'><path d='M0 0h10v10h-10z' fill='#000'/></g>", "<path fill-rule='evenodd' d='M10 10h20v20h-20z'/>"] {
            let c = try compile("<mask id='m'>\(white)\(hole)<rect width='90' height='90' opacity='0'/></mask>\(shape)")
            XCTAssertEqual(c.nodes.count, 3, hole)
            let node = try XCTUnwrap(c.clipNodes.last), t = c.transform(node.transform)
            XCTAssertTrue(node.evenOdd, hole)
            let corners = stride(from: Int(node.pointStart), to: c.points.count, by: 2).map { CGPoint(x: CGFloat(c.points[$0]), y: CGFloat(c.points[$0 + 1])).applying(t) }
            XCTAssertEqual(corners.prefix(4).map(\.x), [-52, 92, 92, -52], hole)
            XCTAssertEqual(corners.dropFirst(4).prefix(4).map(\.y), [10, 10, 30, 30], hole)
        }
        XCTAssertEqual(try compile("<mask id='m'>\(white)<circle cx='9' cy='9' r='5'/><circle cx='30' cy='9' r='5'/></mask>\(shape)").clips.count, 3)
    }

    func testAnOutlineIsOnlyReadUpToItsLimit() throws {
        let c = try compile("<path d='\(String(repeating: "M0 0", count: 1_000))'/><path d='M0 0h1v1zM2 2Q3 3 4 2'/>")
        XCTAssertNil(c.polygons(c.nodes[0], limit: 999))
        XCTAssertEqual(c.polygons(c.nodes[0], limit: 1_000)?.count, 1_000)
        XCTAssertEqual(c.polygons(c.nodes[1], limit: 256)?.map(\.count), [3, 9])
        XCTAssertFalse(c.isSimple(c.nodes[0]))
        XCTAssertTrue(c.isSimple(c.nodes[1]))
    }
}
