import LoomCompiler
import LoomCore
import LoomGeometry
import XCTest

final class SVGMarkerTests: XCTestCase {
    private func compile(_ body: String, file: StaticString = #filePath, line: UInt = #line) throws -> VectorContent {
        let (vector, warnings) = try LoomSVG.compile("<svg viewBox='0 0 100 100'>\(body)</svg>")
        XCTAssertEqual(warnings, [], file: file, line: line)
        let decoded = try LoomVector.decode(vector.encoded())
        XCTAssertEqual(decoded, vector, file: file, line: line)
        return decoded.content
    }

    private func assertMarkerPoints(_ c: VectorContent, _ expected: [CGFloat], file: StaticString = #filePath, line: UInt = #line) {
        var actual: [CGFloat] = []
        for (i, node) in c.nodes.enumerated() where !node.group && !node.fill.isNone {
            var transform = c.transform(node.transform)
            for group in c.nodes[..<i].reversed() where group.group && Int(group.end) > i {
                transform = transform.concatenating(c.transform(group.transform))
            }
            c.steps(node) { _, points in
                for p in points {
                    let point = CGPoint(x: p.x, y: p.y).applying(transform)
                    actual += [point.x, point.y]
                }
            }
        }
        XCTAssertEqual(actual.count, expected.count, file: file, line: line)
        for (a, b) in zip(actual, expected) {
            XCTAssertEqual(a, b, accuracy: 0.0001, file: file, line: line)
        }
    }

    func testAutoUsesTheLineDirectionAndStrokeWidthBeforeTransforming() throws {
        let c = try compile("""
        <defs><marker id="m" refX="2" refY="3" orient="auto" overflow="visible">
          <path transform="translate(2 3)" d="M0 0h5v5z"/>
        </marker></defs>
        <g transform="translate(10 5)" opacity=".5">
          <line x1="7" y1="6" x2="10" y2="10" transform="scale(2 3)"
                fill="none" stroke="black" stroke-width="2" marker-end="url(#m)"/>
        </g>
        """)
        assertMarkerPoints(c, [30, 35, 42, 59, 26, 77])
    }
}
