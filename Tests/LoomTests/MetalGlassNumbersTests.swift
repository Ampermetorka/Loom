import Foundation
@testable import LoomCore
import XCTest

final class MetalGlassNumbersTests: XCTestCase {
    func testEveryNameHasItsOwnNumber() {
        XCTAssertEqual(MetalGlassNumber.names.count, MetalGlassNumber.allCases.count)
        XCTAssertEqual(Set(MetalGlassNumber.names), Set(MetalGlassInputs.serverDefaults.keys).union(["KeyFillHighlightSpreadSDR"]))
        var inputs = MetalGlassInputs()
        for (k, name) in MetalGlassNumber.names.enumerated() { inputs.numbers[name] = Double(k) + 0.5 }
        for (number, name) in zip(MetalGlassNumber.allCases, MetalGlassNumber.names) {
            XCTAssertEqual("\(number)".lowercased(), name.lowercased())
            XCTAssertEqual(MetalGlassNumber(name: name), number)
            XCTAssertEqual(inputs.num(number), Double(number.rawValue) + 0.5, name)
            XCTAssertEqual(inputs.num(name), Double(number.rawValue) + 0.5, name)
        }
    }

    func testANumberThatIsNotSetReadsTheDefaultAndStaysUnset() {
        var inputs = MetalGlassInputs()
        for name in MetalGlassNumber.names {
            XCTAssertFalse(inputs.has(name))
            XCTAssertNil(inputs.numbers[name])
            XCTAssertEqual(inputs.num(name), MetalGlassInputs.serverDefaults[name] ?? 0, name)
        }
        inputs.numbers[.keyFillHighlightSpread] = 2
        XCTAssertEqual(inputs.num(.keyFillHighlightSpreadSDR), 2)
        XCTAssertFalse(inputs.has("KeyFillHighlightSpreadSDR"))
        var twin = inputs
        twin["BlurRadius"] = MetalGlassInputs.serverDefaults["BlurRadius"] ?? 0
        XCTAssertNotEqual(inputs, twin)
        twin.numbers["BlurRadius"] = nil
        XCTAssertEqual(inputs, twin)
        XCTAssertEqual(inputs.hashValue, twin.hashValue)
        XCTAssertEqual(inputs.num("NoSuchNumber"), 0)
    }

    func testTheUniformsHoldTheNumbersOfTheirNames() {
        var scene = MetalGlassRecipe().scene(elements: [([100, 75, 200, 150], 12)])
        for (k, name) in MetalGlassNumber.names.enumerated() { scene.inputs.numbers[name] = 0.25 + Double(k) / 128 }
        let u = MetalGlassPacker.pack(scene: scene, capture: MetalGlassPyramidPlan(scene: scene).geometry)
        typealias U = MetalGlassUniforms
        let places: [(Int, String)] = [
            (U["inner_refraction_amount"], "InnerRefractionAmount"), (U["outer_refraction_amount"], "OuterRefractionAmount"),
            (U["refraction_threshold0"], "RefractionDistance0"), (U["refraction_threshold1"], "RefractionDistance1"), (U["edge_bleed_amount"], "BleedAmount"),
            (U["shadow_amount"], "ShadowAmount"), (U["shadow_contribution"], "ShadowVibrancyContribution"), (U["ring_shadow_stroke_width"], "RingShadowStrokeWidth"),
            (U["ring_shadow_radius"], "RingShadowBlurRadius"), (U["aberration_offset"], "AberrationOffset"), (U["sdr_white_value"], "SDRHoldingToneWhite"),
            (U["blur_dist0"], "BlurDistance0"), (U["blur_dist0"] + 1, "BlurDistance1"), (U["blur_dist0"] + 2, "BlurDistance2"), (U["blur_dist0"] + 3, "BlurDistance3"),
            (U["blur_alpha0"], "BlurOpacity0"), (U["edge_bleed_dist0"], "BleedDistance0"), (U["edge_bleed_dist1"], "BleedDistance1"),
            (U["edge_bleed_opacity"], "BleedOpacity"), (U["face_opacity"], "FaceOpacity"), (U["shadow_dist_offset"], "ShadowDistanceOffset"),
            (U["shadow_opacity"], "ShadowOpacity"), (U["refraction_opacity"], "RefractionOpacity"), (U["sdr_shadow_dist0"], "SDRGradientDistance0"),
            (U["ring_shadow_opacity"], "RingShadowOpacity"), (U["ring_shadow_mask"], "RingShadowMask"), (U["key_fill_highlight_height"], "KeyFillHighlightHeight"),
            (U["key_fill_highlight_effect_offset"], "KeyFillHighlightEffectOffset"), (U["key_fill_highlight_color_bias"], "KeyFillHighlightColorBias"),
            (U["aberration_amount"], "AberrationAmount"),
        ]
        for (place, name) in places {
            let half = (U["face_cm0"]..<U["shadow_cm0"] + 12).contains(place) || (U["blur_alpha0"]..<U["aberration_dir"] + 2).contains(place)
            let value = Float(scene.inputs.num(name))
            XCTAssertEqual(u[place], half ? value.half : value, name)
        }
        XCTAssertEqual(u[U["blur_alpha0"] + 3], Float(scene.inputs.num("BlurOpacity2") - scene.inputs.num("BlurOpacity3")).half)
        XCTAssertEqual(Array(u[U["sdf_tr"]..<U["sdf_tr"] + 4]), [1, 0, 0, 1])
    }

    func testUniformListsAreClampedPaddedAndWrittenInOrder() throws {
        let values: [Float] = [1, -0.0, .infinity, -.infinity, .nan, 2.5]
        let padded = GlassProgramBuilder.padded(values, 8)
        XCTAssertEqual(padded.map(\.bitPattern), [Float(1), -0.0, 1e30, -1e30, .nan, 2.5, 0, 0].map(\.bitPattern))
        XCTAssertEqual(GlassProgramBuilder.padded(values, 2).map(\.bitPattern), [Float(1), -0.0].map(\.bitPattern))
        let step = GlassProgramStep(shader: .body, entry: .glassFrag, target: .frame,
                                    action: .draw(blend: .replace, first: 0, count: 3, area: [0, 0, 1, 1]),
                                    bindings: [.uniform(padded), .storage(values)])
        let program = GlassProgram(bounds: [0, 0, 1, 1], textures: [], images: [], steps: [step])
        let encoded = try XCTUnwrap(program.encoded())
        let words: [UInt32] = [5, 8] + padded.map(\.bitPattern) + [6, 6] + values.map(\.bitPattern)
        let expected = words.flatMap { word in (0..<4).map { UInt8(truncatingIfNeeded: word >> ($0 * 8)) } }
        XCTAssertEqual(Array(encoded.suffix(expected.count)), expected)
    }
}

extension Float {
    var half: Float {
        let step = Float(sign: .plus, exponent: max(exponent, -14) - 10, significand: 1)
        let rounded = (magnitude / step).rounded(.toNearestOrEven) * step
        return (self < 0 ? -1 : 1) * (rounded > 65504 ? .infinity : rounded)
    }
}
