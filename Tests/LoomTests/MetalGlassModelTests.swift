import CLoomBridge
import Foundation
@testable import LoomCore
import XCTest

final class MetalGlassModelTests: XCTestCase {
    func testPackerFlags() {
        let scene = MetalGlassRecipe().scene(elements: [([100, 75, 200, 150], 12)])
        var words = GlassProgramWords(uniformCapacity: 96)
        words.inputs(scene.inputs)
        let flags = words.uniforms(LOOM_GLASS_FLAGS, count: 3)
        XCTAssertEqual(flags, [1, 1, 1])
    }

    func testPackingStopsAtSixteenWithoutReadingUnrelatedSceneOptions() throws {
        typealias U = MetalGlassUniforms
        var scene = MetalGlassRecipe().scene(elements: [([10, 20, 72, 32], 8)])
        scene.elements = (0..<U.maxElements).map { i in
            MetalGlassElement(frame: [Double(i), 20, 72, 32], cornerRadius: 8)
        }
        scene.elements[0].stretch = CGSize(width: 2, height: 0.75)
        scene.shapeTransform = [5, 6, 1, 1.125]
        scene.inputs.colors["FaceColorMatrixFillColor"] = nil
        let capture = try XCTUnwrap(MetalGlassPlan(scene: scene, pad: 0)).pyramid.geometry
        let values = MetalGlassPacker.pack(scene: scene, capture: capture)
        let elements = Int(LOOM_GLASS_U_ELEMENTS)
        XCTAssertEqual(values[Int(LOOM_GLASS_U_ELEMENT_COUNT)], 16)
        XCTAssertEqual(values[elements + 15 * Int(LOOM_GLASS_U_ELEMENT_STRIDE)], 51)
        XCTAssertEqual(Array(values[elements + 2...elements + 3]), [2, 0.75])
        XCTAssertEqual(Array(values[Int(LOOM_GLASS_U_SHAPE_XFORM)..<Int(LOOM_GLASS_U_BACKDROP_CLARITY)]), [5, 6, 1, 1.125])
        scene.elements.append(MetalGlassElement(frame: [], cornerRadius: 1))
        scene.rim?.matrix = []
        scene.inputs.colors["FaceColorMatrixFillColor"] = [0.5]
        XCTAssertEqual(MetalGlassPacker.pack(scene: scene, capture: capture).map(\.bitPattern), values.map(\.bitPattern))
    }

    func testUniformMatricesArePaddedAndTintStopsRepeatTheirLastValue() {
        var tint = MetalGlassRecipe.systemBlueTint(dark: false)
        tint.matrix = [-0.125, 1.125]
        tint.distances = [4, 7]
        tint.alphas = [0.25]
        let values = MetalGlassTintPacker.pack(tint, offscreen8: true)
        XCTAssertEqual(values.count, 36)
        XCTAssertEqual(Array(values[..<2]), [-0.125, 1.125])
        XCTAssertTrue(values[2..<20].allSatisfy { $0 == 0 })
        XCTAssertEqual(values[20], Float(tint.clamp).half)
        XCTAssertEqual(Array(values[22..<28]), [4, 7, 7, 0.25, 0.25, 0.25])
        XCTAssertEqual(values[33], 1)
        var rim = MetalGlassRim()
        rim.matrix = Array(repeating: 3, count: 24)
        rim.clamp = 0.25
        let r = MetalGlassRimPacker.pack(rim, gamma: 2)
        XCTAssertEqual(Array(r[..<20]), Array(repeating: 3, count: 20))
        XCTAssertEqual(r[20], 0.5)
    }

    func testVibrantUniformsKeepTheClipAndDirectGlowDistinct() {
        let clip = CGRect(x: 8, y: 10, width: 30, height: 24)
        var v = MetalGlassVibrant(matrix: MetalGlassVibrant.offset(0.25), opacity: 0.7, clip: (clip, 3),
                                  boxShadow: (CGPoint(x: 20, y: 19), 20), offscreen8: true, glow: true, floors: true)
        v.stretch = CGSize(width: 0.75, height: 1.5)
        let canvas = CGSize(width: 100, height: 80)
        let p = v.parameters(canvas: canvas, scale: 1.5, gamma: 2)
        XCTAssertEqual(p.count, 76)
        XCTAssertEqual(p[21], Float(MetalGlassVibrant.layerOpacity(0.7)))
        XCTAssertEqual(Array(p[37...38]), [0.75, 1.5])
        XCTAssertEqual(Array(p[40...47]), [8, 10, 30, 24, 3, 1, 1, 2])
        XCTAssertEqual(Array(p[62...69]), [1, 1, 11, 68, 58, 106, 120, 1])
        XCTAssertEqual(p[74], 1)
        v.direct = true
        let direct = v.parameters(canvas: canvas, scale: 1.5, gamma: 2)
        XCTAssertEqual(direct[47], 1)
        XCTAssertEqual(Array(direct[62...69]), [1, 1, 0, 0, 150, 120, 120, 2])
    }
}
