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

    private func assertMarkerPoints(_ c: VectorContent, _ expected: [CGFloat], file: StaticString = #filePath, line: UInt = #line) throws {
        var actual: [CGFloat] = []
        for (i, node) in c.nodes.enumerated() where !node.group && !node.fill.isNone {
            var transform = c.transform(node.transform)
            for group in c.nodes[..<i].reversed() where group.group && Int(group.end) > i {
                transform = transform.concatenating(c.transform(group.transform))
            }
            let verbs = c.verbs[Int(node.verbStart)..<Int(node.verbStart + node.verbCount)]
            let count = try verbs.reduce(0) { try $0 + XCTUnwrap(VectorVerb(rawValue: $1)).pointCount }
            let offset = Int(node.pointStart)
            for i in stride(from: offset, to: offset + 2 * count, by: 2) {
                let point = CGPoint(x: CGFloat(c.points[i]), y: CGFloat(c.points[i + 1])).applying(transform)
                actual += [point.x, point.y]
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
        try assertMarkerPoints(c, [30, 35, 42, 59, 26, 77])
    }
}
