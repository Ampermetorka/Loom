import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
@_spi(LoomDesktop) import LoomUI
import XCTest

final class ElementTextureTests: XCTestCase {
    private static let shaders = """
    shader paint \"\"\"
    LOOM_FILL(paint) { return half4(inputs.sample0(position / u.size)); }
    \"\"\"

    """
    private static let halves = "HStack(spacing: 0) { Rect().fill(\"#FF0000\").frame(width: 10, height: 20) Rect().fill(\"#0000FF\").frame(width: 10, height: 20) }.frame(width: 20, height: 20).id(\"art\")"

    private func pixels(_ reader: String, of source: String) throws -> [[UInt8]] {
        let page = "HStack(spacing: 0) { ZStack { \(source) }.frame(width: 20, height: 20).opacity(0) \(reader) }.frame(width: 40, height: 20).background(\"#000000\")"
        let screen = try Screen(document: LoomCompiler.compile(Self.shaders + page, trust: .app), title: "", size: CGSize(width: 40, height: 20), state: [:])
        let bytes = try XCTUnwrap(TestPNG.decode(pictureData(screen, ["--scale", "1"]))).rgba
        return [5, 15].map { x in Array(bytes[(10 * 40 + 20 + x) * 4..<(10 * 40 + 21 + x) * 4]) }
    }

    private let fill = "MetalView(\"paint\", textures: [[\"element\": \"art\"]]).frame(width: 20, height: 20)"

    func testAProtectedViewStaysClear() throws {
        XCTAssertEqual(try pixels(fill, of: Self.halves + ".preventsCapture()"), [[0, 0, 0, 255], [0, 0, 0, 255]])
    }

    func testAViewIsGivenOnlyToAReaderOutsideIt() throws {
        let made = try PaintStage(Self.shaders + """
        ZStack {
            ZStack { Rect().frame(width: 5, height: 5).id("plain") }.id("around")
            ZStack { Rect().frame(width: 5, height: 5).id("inHidden") }.id("hidden").hidden(true)
            ZStack { Rect().frame(width: 5, height: 5).id("inGuarded") }.id("guarded").preventsCapture()
            ZStack { ZStack { Rect().frame(width: 5, height: 5) }.preventsCapture() }.id("holdsGuarded")
            ZStack { \(fill).id("reader") }.id("holdsReader")
        }.id("page")
        """, CGSize(width: 40, height: 40), paper: .clear, trust: .app)
        made.draw()
        let root = try XCTUnwrap(made.session.runtime.root), reader = try XCTUnwrap(LoomElementTexture.source("reader", for: nil, in: root))
        func given(_ id: String) -> Bool { LoomElementTexture.source(id, for: reader, in: root) != nil }
        XCTAssertEqual(["plain", "around"].map(given), [true, true])
        XCTAssertEqual(["hidden", "inHidden"].map(given), [false, false])
        XCTAssertEqual(["guarded", "inGuarded", "holdsGuarded"].map(given), [false, false, false])
        XCTAssertEqual(["reader", "holdsReader", "page", "nobody"].map(given), [false, false, false, false])
        XCTAssertNotNil(LoomElementTexture.source("holdsReader", for: nil, in: root))
        let sizes = [CGSize(width: 10.2, height: 5), CGSize(width: 1024, height: 256), CGSize(width: 1025, height: 1), CGSize(width: 1024, height: 256.5), .zero]
        XCTAssertEqual(sizes.map { LoomElementTexture.pixels($0, scale: 2)?.width }, [21, 2048, nil, nil, nil])
    }
}
