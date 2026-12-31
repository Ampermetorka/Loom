import XCTest
import LoomGeometry
@testable import LoomCompiler
@testable import LoomCore

final class SVGTests: XCTestCase {
    func testCompileForwardsEachLimit() throws {
        let limits = VectorLimits(maxNodes: 12, maxPoints: 64, maxStops: 3, maxDepth: 6, maxGradients: 2,
                                  maxClips: 4, maxDash: 8, maxSourceBytes: 4096, maxUseDepth: 5)
        let square = "<rect width='1' height='1'/>"
        func page(_ body: String) -> String { "<svg viewBox='0 0 9 9'>\(body)</svg>" }
        func gradient(_ i: Int, _ count: Int) -> String {
            let stops = String(repeating: "<stop offset='0'/>", count: count)
            return "<linearGradient id='g\(i)'>\(stops)</linearGradient><rect width='1' height='1' fill='url(#g\(i))'/>"
        }
        func clips(_ count: Int) -> String {
            (0..<count).map { "<clipPath id='c\($0)'>\(square)</clipPath><rect width='1' height='1' clip-path='url(#c\($0))'/>" }.joined()
        }
        func uses(_ count: Int) -> String {
            let groups = (1..<count).map { "<g id='u\($0)'><use href='#u\($0 + 1)'/></g>" }.joined()
            return "<defs>\(groups)<rect id='u\(count)' width='1' height='1'/></defs><use href='#u1'/>"
        }
        func check(_ n: Int, _ message: String, warning: Bool = false, body: (Int) -> String) throws {
            XCTAssertEqual(try LoomSVG.compile(page(body(n)), limits: limits).warnings, [], message)
            let over = page(body(n + 1))
            if warning {
                XCTAssertEqual(try LoomSVG.compile(over, limits: limits).warnings, [message])
            } else {
                XCTAssertThrowsError(try LoomSVG.compile(over, limits: limits)) {
                    XCTAssertEqual(($0 as? SVGError)?.message, message)
                }
            }
        }
        try check(12, "more than 12 drawn elements") { String(repeating: square, count: $0) }
        try check(63, "path data has an error; drawn up to it", warning: true) { "<path d='M0 0\(String(repeating: "l1 1", count: $0))'/>" }
        try check(3, "a gradient has more than 3 stops") { gradient(0, $0) }
        try check(20, "elements nested deeper than 22") { String(repeating: "<g>", count: $0) + String(repeating: "</g>", count: $0) }
        try check(2, "more than 2 gradients") { (0..<$0).map { gradient($0, 2) }.joined() }
        try check(4, "more than 4 clip paths", body: clips)
        try check(8, "stroke-dasharray longer than 8 is cut", warning: true) {
            "<path d='M0 0H9' stroke='red' stroke-dasharray='1 2 3 4 5 6 7 8\($0 == 8 ? "" : " 9 10")'/>"
        }
        try check(4096, "document is larger than 4096 bytes") { String(repeating: " ", count: $0 - page("").utf8.count) }
        try check(5, "<use> nested deeper than 5", body: uses)
    }

    func testVectorFloatArraysPreserveBitPatterns() throws {
        let negativeZero = Float(bitPattern: 0x8000_0000)
        let coordinates: [Float] = [negativeZero, 0.125, -2.75, .leastNonzeroMagnitude]
        for repetitions in [1, 33] {
            var content = VectorContent()
            content.width = 32
            content.height = 32
            content.viewBox = [0, 0, 32, 32]
            for _ in 0..<repetitions { content.points += coordinates }
            content.verbs = [VectorVerb.move.rawValue] + Array(repeating: VectorVerb.line.rawValue, count: content.pointCount - 1)
            content.transforms = [1, negativeZero, 0, 1, -3.25, 0.5]
            content.dashes = [negativeZero, 1.5, 2.25]
            var node = VectorNode()
            node.end = 1
            node.verbCount = Int32(content.verbs.count)
            node.transform = 0
            node.stroke = .current
            node.dashCount = Int32(content.dashes.count)
            content.nodes = [node]

            let source = LoomVector(content)
            let bytes = source.encoded()
            let decoded = try LoomVector.decode(bytes)
            XCTAssertEqual(decoded.content.points.map(\.bitPattern), content.points.map(\.bitPattern))
            XCTAssertEqual(decoded.content.transforms.map(\.bitPattern), content.transforms.map(\.bitPattern))
            XCTAssertEqual(decoded.content.dashes.map(\.bitPattern), content.dashes.map(\.bitPattern))
            XCTAssertEqual(decoded.content.nodes.first?.stroke, .current)
            XCTAssertEqual(decoded.digest, source.digest)
            XCTAssertEqual(decoded.encoded(), bytes)
        }
    }

    func testDecoderRejectsInconsistentVectors() throws {
        var c = VectorContent()
        c.viewBox = [0, 0, 1, 1]
        var n = VectorNode()
        n.end = 1
        n.verbCount = 2
        c.verbs = [VectorVerb.move.rawValue, VectorVerb.line.rawValue]
        c.points = [0, 0]
        c.nodes = [n]
        XCTAssertEqual(refusal(c), "vector: path past its points")
        c.points = [0, 0, 1, 1]
        let bytes = LoomVector(c).encoded()
        XCTAssertNoThrow(try LoomVector.decode(bytes))
        XCTAssertThrowsError(try LoomVector.decode(bytes + [0])) {
            XCTAssertEqual(($0 as? DecodeError)?.message, "trailing bytes")
            XCTAssertEqual(($0 as? DecodeError)?.offset, bytes.count)
        }
        c.nodes[0].fill = .gradient(3)
        XCTAssertThrowsError(try LoomVector.decode(LoomVector(c).encoded())) {
            XCTAssertEqual(($0 as? DecodeError)?.message, "vector: bad paint reference")
        }
    }

    func testVectorPartsKeepMatrixOrderAndRejectIncompleteArrays() throws {
        var steps = 7
        let svg = "<svg viewBox='0 0 100 100'><rect width='9' height='9' filter='drop-shadow(1 2)'/></svg>"
        var c = try LoomSVG.compile(svg, limits: .app, steps: &steps).vector.content
        XCTAssertEqual(steps, 48)
        c.transforms = [1, 2, 3, 4, 5, 6]
        XCTAssertEqual(c.transform(0), CGAffineTransform(a: 1, b: 2, c: 3, d: 4, tx: 5, ty: 6))
        XCTAssertEqual(c.transform(-1), .identity)
        XCTAssertEqual(c.transform(1), .identity)
        var g = VectorGradient()
        g.coords = [0, 0, 1, 0]
        g.offsets = [0, 1]
        g.colors = [0, 0xffff_ffff]
        c.gradients = [g]
        XCTAssertNil(refusal(c))
        c.gradients[0].colors.append(0)
        XCTAssertEqual(refusal(c), "vector: bad gradient stops")
        c.gradients = [g]
        c.gradients[0].coords.append(0)
        XCTAssertEqual(refusal(c), "vector: bad gradient")
        c.gradients = [g]
        c.viewBox.append(0)
        XCTAssertEqual(refusal(c), "vector: bad viewBox")
    }

    private func refusal(_ content: VectorContent) -> String? {
        do {
            _ = try LoomVector.decode(LoomVector(content).encoded())
            return nil
        } catch {
            return (error as? DecodeError)?.message
        }
    }

    func testKnownPictureDigestAndByteRangePathParity() throws {
        func fingerprint(_ bytes: [UInt8]) -> UInt64 {
            var hash: UInt64 = 0xcbf2_9ce4_8422_2325
            let end = bytes.count / 8 * 8
            for start in stride(from: 0, to: end, by: 8) {
                var word: UInt64 = 0
                for i in 0..<8 { word |= UInt64(bytes[start + i]) << (8 * i) }
                hash = (hash ^ word) &* 0x9e37_79b9_7f4a_7c15
                hash ^= hash >> 32
            }
            return bytes[end...].reduce(hash) { ($0 ^ UInt64($1)) &* 0x100_0000_01b3 }
        }
        let svg = """
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
          <defs>
            <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stop-color="#ff3366"/>
              <stop offset="100%" stop-color="#2288ee" stop-opacity="0.75"/>
            </linearGradient>
            <clipPath id="c"><rect x="2" y="2" width="60" height="60" rx="8"/></clipPath>
          </defs>
          <g clip-path="url(#c)" transform="translate(1, 2) scale(0.95)">
            <path d="M8 12 L24 12 H36 V28 C40 30 44 38 36 44 S20 50 16 42 Q12 36 18 30 T14 20 A6 4 15 0 1 22 18 Z" fill="url(#g)" stroke="#112233" stroke-width="1.5" stroke-dasharray="4 2" stroke-linecap="round"/>
          </g>
        </svg>
        """
        let (compiled, warnings) = try LoomSVG.compile(svg)
        XCTAssertEqual(warnings, [])
        XCTAssertEqual(compiled.digest, 0x5edc_a7b1_9c29_f197)
        let encoded = compiled.encoded()
        XCTAssertEqual(compiled.digest, fingerprint(encoded))
        let decoded = try LoomVector.decode(encoded)
        XCTAssertEqual(decoded.digest, compiled.digest)
        XCTAssertEqual(decoded.content, compiled.content)

        let pathCases = [
            "M0 0L10 20H30V40Z",
            "m1.5-2.25c1 2 3 4 5 6s2-1 4-2q-1.5.5 2 3t1-1a5 3 30 1 0 4 2z",
            "M.5.25-.5-.75L1e2-2.5e-1Z",
            "M10 10 C20 20 30 10 40 20 M0 0 h5 v-5 z",
        ]
        for pathText in pathCases {
            let plain = try LoomSVG.compile("<svg viewBox='0 0 64 64'><path d='\(pathText)'/></svg>").vector
            let entityEscaped = pathText.replacingOccurrences(of: "M", with: "&#77;").replacingOccurrences(of: "m", with: "&#109;")
            let decodedAttr = try LoomSVG.compile("<svg viewBox='0 0 64 64'><path d='\(entityEscaped)'/></svg>").vector
            XCTAssertEqual(plain.digest, decodedAttr.digest, pathText)
            XCTAssertEqual(plain.content, decodedAttr.content, pathText)
            XCTAssertEqual(plain.digest, fingerprint(plain.encoded()), pathText)
        }
    }
}
