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

    func vector(_ svg: String, limits: VectorLimits = .app) throws -> (VectorContent, [String]) {
        let (v, w) = try LoomSVG.compile(svg, limits: limits)
        return (v.content, w)
    }

    func verbs(_ c: VectorContent, _ n: VectorNode) -> [VectorVerb] {
        c.verbs[Int(n.verbStart)..<Int(n.verbStart + n.verbCount)].map { VectorVerb(rawValue: $0)! }
    }

    func testRootSizeReadsTheStyleAttribute() throws {
        let (icon, _) = try vector("<svg style='width:24px;height:24px' viewBox='0 0 512 512'><path d='M0 0h512v512z'/></svg>")
        XCTAssertEqual([icon.width, icon.height], [24, 24])
        XCTAssertEqual(icon.viewBox, [0, 0, 512, 512])
        let (oneSide, _) = try vector("<svg width='90' height='60' style='height:10px' viewBox='0 0 30 20'><path d='M0 0h9v9z'/></svg>")
        XCTAssertEqual([oneSide.width, oneSide.height], [90, 10])
        let (relative, _) = try vector("<svg width='24' height='12' style='width:100%;height:auto' viewBox='0 0 512 256'><path d='M0 0h9v9z'/></svg>")
        XCTAssertEqual([relative.width, relative.height], [24, 12])
        let skinIcon = try LoomSkinIcons.vector("<svg style='width:24px;height:24px' viewBox='0 0 512 512'><path d='M0 0h512v512z'/></svg>")
        XCTAssertEqual(skinIcon.content.width, 24)
    }

    func testInlineSvgCompilesIntoTheDocument() throws {
        let doc = try LoomCompiler.compile(##"Svg("""<svg viewBox="0 0 24 24"><path d="M2 2h20v20H2z" fill="#f00"/></svg>""").id("icon")"##)
        XCTAssertEqual(doc.vectors.count, 1)
        XCTAssertEqual(doc.nodes[Int(doc.root)].kind, .svg)
        let c = doc.vectors[0].content
        XCTAssertEqual(c.width, 24)
        XCTAssertEqual(c.height, 24)
        XCTAssertEqual(c.nodes.count, 1)
        XCTAssertEqual(verbs(c, c.nodes[0]), [.move, .line, .line, .line, .close])
        XCTAssertEqual(Array(c.points), [2, 2, 22, 2, 22, 22, 2, 22])
        XCTAssertEqual(c.nodes[0].fill, .color(0xff00_00ff))
        let data = doc.encoded()
        XCTAssertEqual(data[4], 5)
        let decoded = try Document(data: data)
        XCTAssertEqual(decoded.vectors, doc.vectors)
        XCTAssertEqual(decoded.vectors[0].digest, doc.vectors[0].digest)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: decoded, trust: .untrusted))
        XCTAssertTrue(runtime.root.style.vector === decoded.vectors[0])
    }

    func testMultipleSVGShapesAndClipPathsKeepIndependentCoordinateRanges() throws {
        let source = #"""
        <svg viewBox="0 0 32 32">
          <defs><clipPath id="crop"><path d="M0 0h8v8z"/><circle cx="6" cy="6" r="2"/></clipPath></defs>
          <g clip-path="url(#crop)">
            <path d="M2 3h4"/>
            <line x1="8" y1="9" x2="10" y2="11"/>
            <polygon points="12,13 14,15 16,17"/>
            <path d="M20 21L22 23X"/>
          </g>
        </svg>
        """#
        let (content, warnings) = try vector(source)
        let shapes = content.nodes.filter { !$0.group }
        XCTAssertEqual(content.clipNodes.count, 2)
        XCTAssertEqual(shapes.map { verbs(content, $0) }, [
            [.move, .line], [.move, .line], [.move, .line, .line, .close], [.move, .line],
        ])
        XCTAssertEqual(Array(content.points.suffix(18)), [2, 3, 6, 3, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20, 21, 22, 23])
        XCTAssertEqual(shapes.map(\.pointStart), [shapes[0].pointStart, shapes[0].pointStart + 4, shapes[0].pointStart + 8, shapes[0].pointStart + 14])
        XCTAssertEqual(warnings, ["path data has an error; drawn up to it"])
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

    func testDocumentsWithoutSvgKeepFormatFour() throws {
        let data = try LoomCompiler.compile("Text(\"a\")").encoded()
        XCTAssertEqual(data[4], 4)
        XCTAssertNoThrow(try Document(data: data))
    }

    func testIdenticalDrawingsAreStoredOnce() throws {
        let svg = ##"<svg viewBox="0 0 2 2"><rect width="2" height="2"/></svg>"##
        let doc = try LoomCompiler.compile("VStack { Svg(\"\(svg)\"); Svg(\"\(svg)\") }".replacingOccurrences(of: "\"<", with: "\"\"\"<").replacingOccurrences(of: ">\"", with: ">\"\"\""))
        XCTAssertEqual(doc.vectors.count, 1)
    }

    func testRawTripleQuotedStrings() throws {
        let doc = try LoomCompiler.compile("Text(\"\"\"\nsay \"hi\" \\(x) \\n\"\"\")")
        guard case let .constant(v)? = doc.nodes[Int(doc.root)].prop(.text) else { return XCTFail() }
        XCTAssertEqual(v.text, "say \"hi\" \\(x) \\n")
    }


    func testStylesGradientsClipsAndUse() throws {
        let (c, w) = try vector("""
        <svg width="200" height="100" viewBox="0 0 100 50" preserveAspectRatio="xMinYMax slice" color="#00ff00">
          <defs>
            <linearGradient id="base" x1="0" x2="1" spreadMethod="reflect"><stop offset="0" stop-color="red"/><stop offset="50%" stop-color="rgb(0, 0, 255)" stop-opacity=".5"/></linearGradient>
            <linearGradient id="derived" href="#base" gradientTransform="rotate(90)"/>
            <radialGradient id="r" gradientUnits="userSpaceOnUse" cx="10" cy="10" r="5" fx="8"><stop stop-color="#fff"/><stop offset="1" stop-color="#000"/></radialGradient>
            <clipPath id="clip" clipPathUnits="objectBoundingBox"><rect width=".5" height="1"/></clipPath>
            <path id="tri" d="M0 0L1 0L0 1z"/>
          </defs>
          <g transform="translate(10 0)" style="fill: url(#derived); stroke: currentColor; stroke-width: 2px">
            <rect width="10" height="10" stroke-dasharray="1 2 3" stroke-linecap="round" stroke-linejoin="bevel"/>
          </g>
          <circle cx="10" cy="10" r="5" fill="url(#r)" clip-path="url(#clip)" opacity=".5"/>
          <use href="#tri" x="5" y="5"/>
          <use xlink:href="#tri" transform="scale(2)"/>
        </svg>
        """)
        XCTAssertEqual(w, [])
        XCTAssertEqual(c.width, 200)
        XCTAssertEqual(c.viewBox, [0, 0, 100, 50])
        XCTAssertEqual(c.align, 7)
        XCTAssertTrue(c.slice)
        XCTAssertEqual(try LoomVector.decode(LoomVector(c).encoded()).content, c)
        XCTAssertEqual(c.gradients.count, 2)
        XCTAssertEqual(c.gradients[0].coords, [0, 0, 1, 0])
        XCTAssertEqual(c.gradients[0].spread, 1)
        XCTAssertEqual(c.gradients[0].offsets, [0, 0.5])
        XCTAssertEqual(c.gradients[0].colors, [0xff00_00ff, 0x0000_ff80])
        XCTAssertGreaterThanOrEqual(c.gradients[0].transform, 0)
        XCTAssertTrue(c.gradients[1].radial)
        XCTAssertTrue(c.gradients[1].userSpace)
        XCTAssertEqual(c.gradients[1].coords, [10, 10, 5, 8, 10, 0])
        XCTAssertEqual(c.nodes.count, 4)
        let rect = c.nodes[0]
        XCTAssertEqual(rect.fill, .gradient(0))
        XCTAssertEqual(rect.stroke, .color(0x00ff_00ff))
        XCTAssertEqual(rect.strokeWidth, 2)
        XCTAssertEqual(rect.cap, 1)
        XCTAssertEqual(rect.join, 2)
        XCTAssertEqual(Array(c.dashes[Int(rect.dashStart)..<Int(rect.dashStart + rect.dashCount)]), [1, 2, 3, 1, 2, 3])
        XCTAssertEqual(c.transform(rect.transform), CGAffineTransform(translationX: 10, y: 0))
        let circle = c.nodes[1]
        XCTAssertEqual(circle.clip, 0)
        XCTAssertEqual(circle.opacity, 0.5)
        XCTAssertFalse(c.clips[0].userSpace)
        XCTAssertEqual(c.clips[0].end - c.clips[0].start, 1)
        XCTAssertEqual(c.transform(c.nodes[2].transform), CGAffineTransform(translationX: 5, y: 5))
        XCTAssertEqual(c.transform(c.nodes[3].transform), CGAffineTransform(scaleX: 2, y: 2))
    }

    func testCompilerReportsWarningsAndResolvesFiles() throws {
        var warnings: [CompileError] = []
        let files = ["icons/check.svg": ##"<svg viewBox="0 0 4 4"><script/><path d="M0 0L4 4" stroke="currentColor"/></svg>"##]
        let doc = try LoomCompiler.compile("Svg(\"icons/check.svg\").color(.accent)", resources: { files[$0] }, warnings: { warnings.append($0) })
        XCTAssertEqual(doc.vectors.count, 1)
        XCTAssertEqual(doc.vectors[0].content.nodes[0].stroke, .current)
        XCTAssertEqual(warnings.count, 1)
        XCTAssertThrowsError(try LoomCompiler.compile("Svg(\"missing.svg\")", resources: { files[$0] }))
        XCTAssertThrowsError(try LoomCompiler.compile("Svg(\"../secret.svg\")", resources: { _ in "<svg/>" }))
        XCTAssertThrowsError(try LoomCompiler.compile("state x = \"a.svg\"\nSvg(x)", resources: { files[$0] }))
        XCTAssertThrowsError(try LoomCompiler.compile(#"Svg("""<svg><rect></svg>""")"#))
        XCTAssertThrowsError(try LoomCompiler.compile(#"Svg("""<html/>""")"#))
    }

    func testWarningIdentifiesTheModuleFile() throws {
        var warnings: [CompileError] = []
        _ = try LoomCompiler.compile("import \"./icons.loom\"\nBadge()", modules: { _, _ in
            LoomModuleSource(id: "/modules/icons.loom", text: #"component Badge() { Svg("""<svg viewBox="0 0 4 4"><text>A</text></svg>""") }"#)
        }, warnings: { warnings.append($0) })
        XCTAssertEqual(warnings.map(\.file), ["/modules/icons.loom"])
        XCTAssertEqual(warnings.map(\.line), [1])
    }

    func testSvgLayoutUsesTheIntrinsicSizeAndAspect() throws {
        let doc = try LoomCompiler.compile(#"""
        VStack(spacing: 0, alignment: .leading) {
            Svg("""<svg width="40" height="20"><rect width="40" height="20"/></svg>""").id("natural")
            Svg("""<svg viewBox="0 0 40 20"><rect width="40" height="20"/></svg>""").frame(width: 100).id("width")
        }
        """#)
        final class Measurer: TextMeasurer {
            func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { .zero }
            func imageSize(_ element: Element) -> CGSize { .zero }
        }
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: Document(data: doc.encoded()), trust: .untrusted))
        let engine = LoomHostLayout(measurer: Measurer())
        engine.placePage(runtime, in: CGSize(width: 300, height: 300))
        XCTAssertEqual(runtime.root.children[0].frame.size, CGSize(width: 40, height: 20))
        XCTAssertEqual(runtime.root.children[1].frame.size, CGSize(width: 100, height: 50))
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
