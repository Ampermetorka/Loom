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
    shader wide \"\"\"
    LOOM_FILL(wide) { return half4(inputs.sample0(position / u.size * float2(2.0, 1.0))); }
    \"\"\"
    shader green \"\"\"
    LOOM_FILL(green) { return half4(0, 1, 0, 1); }
    \"\"\"
    shader reduced \"\"\"
    LOOM_FILL(reduced) { return half4(inputs.sample0(position / u.size, 10.0)); }
    \"\"\"
    shader tint \"\"\"
    LOOM_COLOR_EFFECT(tint) { return half4(inputs.sample0(position / u.size)) * color.a; }
    \"\"\"
    shader over \"\"\"
    LOOM_LAYER_EFFECT(over) { return half4(inputs.sample0(position / u.size)) * layer.sample(position).a; }
    \"\"\"
    shader glaze \"\"\"
    LOOM_MATERIAL(glaze) { return half4(inputs.sample0(float2(0.75, 0.5)).rgb, 1); }
    \"\"\"
    shader stamp \"\"\"
    LOOM_INSTANCE(stamp) { return half4(inputs.sample0(instance.uv)); }
    \"\"\"

    """
    private static let halves = "HStack(spacing: 0) { Rect().fill(\"#FF0000\").frame(width: 10, height: 20) Rect().fill(\"#0000FF\").frame(width: 10, height: 20) }.frame(width: 20, height: 20).id(\"art\")"
    private static let red: [UInt8] = [255, 0, 0, 255], blue: [UInt8] = [0, 0, 255, 255], black: [UInt8] = [0, 0, 0, 255], green: [UInt8] = [0, 255, 0, 255]

    private func pixels(_ reader: String, of source: String = halves, trust: LoomTrust = .app, at places: [Int] = [5, 15]) throws -> [[UInt8]] {
        let page = "HStack(spacing: 0) { ZStack { \(source) }.frame(width: 20, height: 20).opacity(0) \(reader) }.frame(width: 40, height: 20).background(\"#000000\")"
        let screen = try Screen(document: LoomCompiler.compile(Self.shaders + page, trust: .app), title: "", size: CGSize(width: 40, height: 20), state: [:], trust: trust)
        let bytes = try DocumentShaderTests.unpacked(pictureData(screen, ["--scale", "1"]), 40, 20)
        return places.map { x in Array(bytes[(10 * 40 + 20 + x) * 4..<(10 * 40 + 21 + x) * 4]) }
    }

    private func fill(_ name: String = "paint", _ input: String = "[\"element\": \"art\"]") -> String {
        "MetalView(\"\(name)\", textures: [\(input)]).frame(width: 20, height: 20)"
    }

    func testAFillReadsAViewThatIsNotShown() throws {
        XCTAssertEqual(try pixels(fill()), [Self.red, Self.blue])
        XCTAssertEqual(try pixels(fill(), of: Self.halves + ".opacity(0.2).offset(x: 7).rotation(90)"), [Self.red, Self.blue])
        XCTAssertEqual(try pixels(fill("wide", "[\"element\": \"art\", \"wrap\": \"zero\", \"filter\": \"trilinear\"]"), at: [2, 7, 12]), [Self.red, Self.blue, Self.black])
        XCTAssertEqual(try pixels(fill("wide"), at: [2, 7, 12]), [Self.red, Self.blue, Self.blue])
    }

    func testEffectsPassesAndRecordsReadAView() throws {
        let plate = "Rect().fill(\"#FFFFFF\").frame(width: 20, height: 20)", input = "textures: [[\"element\": \"art\"]]"
        XCTAssertEqual(try pixels(plate + ".colorEffect(\"tint\", \(input))"), [Self.red, Self.blue])
        XCTAssertEqual(try pixels(plate + ".layerEffect(\"over\", \(input))"), [Self.red, Self.blue])
        XCTAssertEqual(try pixels("MetalView(\"green\", passes: [[\"shader\": \"tint\"]], \(input)).frame(width: 20, height: 20)"), [Self.red, Self.blue])
        XCTAssertEqual(try pixels("MetalView(\"stamp\", instances: [[\"x\": 10, \"y\": 10, \"width\": 20, \"height\": 20]], \(input)).frame(width: 20, height: 20)"), [Self.red, Self.blue])
    }

    func testAMaterialOfASceneReadsAView() throws {
        let scene = "Scene3D(camera: [\"position\": [0, 0, 3], \"target\": [0, 0, 0]]) { Mesh(.box).size([9, 9, 1]).material(.shader(\"glaze\", textures: [[\"element\": \"art\", \"wrap\": \"zero\"]])) }.frame(width: 20, height: 20)"
        XCTAssertEqual(try pixels(scene), [Self.blue, Self.blue])
        XCTAssertEqual(try pixels(scene, of: Self.halves + ".hidden(true)"), [Self.black, Self.black])
    }

    func testAReducedPictureIsReadAtItsLevel() throws {
        let level = try pixels(fill("reduced", "[\"element\": \"art\", \"filter\": \"trilinear\"]"))
        XCTAssertEqual(level[0], level[1])
        XCTAssertTrue(level[0][0] > 60 && level[0][2] > 60, "\(level[0])")
        XCTAssertEqual(try pixels(fill("reduced")), [Self.red, Self.blue])
    }

    func testHiddenProtectedAndForeignViewsStayClear() throws {
        XCTAssertEqual(try pixels(fill(), of: Self.halves + ".hidden(true)"), [Self.black, Self.black])
        XCTAssertEqual(try pixels(fill(), of: "ZStack { \(Self.halves) }.hidden(true)"), [Self.black, Self.black])
        XCTAssertEqual(try pixels(fill(), of: Self.halves + ".preventsCapture()"), [Self.black, Self.black])
        XCTAssertEqual(try pixels(fill(), trust: .untrusted), [Self.black, Self.black])
        XCTAssertEqual(try pixels(fill("paint", "[\"element\": \"nobody\"]")), [Self.black, Self.black])
        XCTAssertEqual(try pixels("ZStack { \(fill("paint", "[\"element\": \"loop\"]")) }.id(\"loop\")"), [Self.black, Self.black])
    }

    func testAViewIsGivenOnlyToAReaderOutsideIt() throws {
        let made = try PaintStage(Self.shaders + """
        ZStack {
            ZStack { Rect().frame(width: 5, height: 5).id("plain") }.id("around")
            ZStack { Rect().frame(width: 5, height: 5).id("inHidden") }.id("hidden").hidden(true)
            ZStack { Rect().frame(width: 5, height: 5).id("inGuarded") }.id("guarded").preventsCapture()
            ZStack { ZStack { Rect().frame(width: 5, height: 5) }.preventsCapture() }.id("holdsGuarded")
            ZStack { \(fill()).id("reader") }.id("holdsReader")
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

    func testViewsThatReadEachOtherEnd() throws {
        let one = "ZStack { MetalView(\"paint\", textures: [[\"element\": \"two\"]]).frame(width: 20, height: 20) }.id(\"one\")"
        let two = "ZStack { MetalView(\"paint\", textures: [[\"element\": \"one\"]]).frame(width: 20, height: 20) Rect().fill(\"#00FF00\").frame(width: 20, height: 20) }.id(\"two\")"
        XCTAssertEqual(try pixels(fill("paint", "[\"element\": \"one\"]"), of: one + " " + two), [Self.green, Self.green])
    }
}
