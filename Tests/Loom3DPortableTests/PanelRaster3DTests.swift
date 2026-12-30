@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomSIMD
import XCTest

final class PanelRaster3DTests: XCTestCase {
    private let side = 100
    private var driver = SceneDriver3D(trust: .app)
    private var shown: LoomTestPage?

    private func stage(_ nodes: String, look: String = "") throws -> LoomTestPage {
        LoomTestPage(document: try LoomCompiler.compile("""
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000") {
            \(nodes)
        }\(look).frame(width: 100, height: 100)
        """), trust: .app)
    }

    private func panel(_ look: String) -> String {
        "Panel3D(.texture, width: 2) { Rect() }.frame(width: 100, height: 100)\(look)"
    }

    private func draw(_ runtime: LoomTestPage, _ texels: [SIMD4<UInt8>] = [SIMD4(255, 0, 0, 255)], width: Int = 1) throws -> Bool {
        shown = runtime
        let scene = try runtime.scene3D(CGFloat(side))
        scene.forEachDescendant { if $0.style.panel3d != .null { $0.frame = CGRect(x: 0, y: 0, width: 100, height: 100) } }
        driver.holdsPanels = true
        driver.sync(scene)
        let height = texels.count / width
        for view in driver.panelViews(backing: 1) {
            driver.show(PanelPicture3D(width: width, height: height, extent: CGSize(width: width, height: height), texels: texels), for: view.element)
        }
        return driver.draw(width: side, height: side)
    }

    private func pixel(_ x: Int, _ y: Int) -> [UInt8] { Array(driver.pixels[(y * side + x) * 4..<(y * side + x) * 4 + 4]) }

    private func centers() throws -> SceneRaster3D {
        var view = driver.view
        view.ascii = true
        let raster = SceneRaster3D(), quads = try XCTUnwrap(driver.panels).quads(driver.scene)
        XCTAssertTrue(raster.draw(driver.scene, view, width: side, height: side, panels: quads))
        return raster
    }

    func testAPanelIsPartOfTheAsciiPictureWithItsOwnLook() throws {
        let nodes = ["Mesh(.box).size([4, 4, 0.2]).position([0, 0, -1]).material(.unlit(\"#0000ff\"))",
                     "Mesh(.box).size([1, 1, 0.2]).position([-0.5, 0, 1]).material(.unlit(\"#00ff00\"))",
                     panel(".material(.unlit).ascii(.glow, fill: 0.5)")].joined(separator: "; ")
        let texels = [SIMD4<UInt8>(255, 0, 0, 255), SIMD4(128, 0, 0, 128)]
        XCTAssertTrue(try draw(try stage(nodes), texels, width: 2))
        let raster = try centers()
        let places = [(10, 50), (28, 50), (28, 30), (71, 50)].map { $1 * side + $0 }
        XCTAssertEqual(places.map { Array(raster.pixels[$0 * 4..<$0 * 4 + 4]) }, [[0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 255], [128, 0, 127, 255]])
        XCTAssertEqual(places.map { [raster.asciiInfo[$0].y, raster.asciiInfo[$0].z] }, [[0, 0], [0, 0], [3, 1], [3, 1]])
        XCTAssertEqual(raster.asciiSets[1], F4(1, 0.5, 0, 1))
        let depths = places.map { raster.asciiDepth[$0] }
        XCTAssertLessThan(depths[1], depths[2])
        XCTAssertLessThan(depths[2], depths[0])
        XCTAssertEqual(depths[2], depths[3], accuracy: 1e-5)

        let whole = try stage(panel(".material(.unlit)"), look: ".ascii(true, cell: [10, 10], ramp: \"#\", edges: false, crisp: true)")
        driver = SceneDriver3D(trust: .app)
        driver.glyphMask = { _, width, height, _ in Array(repeating: 255, count: width * height) }
        XCTAssertTrue(try draw(whole))
        XCTAssertGreaterThan(Int(pixel(50, 50)[0]), Int(pixel(10, 50)[0]) + 60)
        XCTAssertFalse(driver.draw(width: side, height: side))
    }

    func testHitsAreInThePanelNearestFirstAndStopAtAMesh() throws {
        let near = panel(".position([0.5, 0, 1]).id(\"near\")"), far = panel(".id(\"far\")")
        let runtime = try stage(near + "; " + far)
        XCTAssertTrue(try draw(runtime))
        let both = driver.panelHits(at: CGPoint(x: 60, y: 40))
        XCTAssertEqual(both.map { $0.element.style.id }, ["near", "far"])
        XCTAssertEqual(try XCTUnwrap(both.last).point.x, 70, accuracy: 0.01)
        XCTAssertEqual(try XCTUnwrap(both.last).point.y, 30, accuracy: 0.01)
        XCTAssertEqual(driver.panelHits(at: CGPoint(x: 30, y: 40)).map { $0.element.style.id }, ["far"])
        XCTAssertTrue(driver.panelHits(at: CGPoint(x: 10, y: 40)).isEmpty)
        let covered = try stage(far + "; Mesh(.box).size(0.2).position([0, 0, 1])")
        XCTAssertTrue(try draw(covered))
        XCTAssertTrue(driver.panelHits(at: CGPoint(x: 60, y: 40)).isEmpty)
    }
}
