@testable import LoomCore
import XCTest

final class MetalGlassOverlaysTests: XCTestCase {
    private let foreground: MetalGlassForeground = {
        var f = MetalGlassForeground()
        f.refractionAmount = 3
        f.refractionHeight = 4
        f.edgeStart = -6
        return f
    }()

    private func scene() -> MetalGlassScene {
        MetalGlassRecipe().scene(canvas: [400, 300], elements: [([100, 100, 120, 80], 24)])
    }

    func testTheRimIsDrawnOnlyWhenItShows() throws {
        var scene = scene()
        scene.rim?.opacity = 0.8
        let rim = try XCTUnwrap(scene.rim)
        let whole = try XCTUnwrap(scene.rimValues())
        XCTAssertEqual(whole, MetalGlassRimPacker.pack(rim, gamma: scene.renderOptions.targetGamma))
        let faded = try XCTUnwrap(scene.rimValues(opacity: 0.25))
        XCTAssertEqual(faded.indices.filter { faded[$0] != whole[$0] }, [50])
        XCTAssertEqual(faded[50], Float(rim.opacity * 0.25))
        XCTAssertNotNil(scene.rimValues(opacity: 0))
        scene.rim?.opacity = 0
        XCTAssertNil(scene.rimValues())
        scene.rim = nil
        XCTAssertNil(scene.rimValues())
        scene.rim = rim
        scene.renderOptions.drawRim = false
        XCTAssertNil(scene.rimValues())
    }

    func testTheRimFollowsTheTargetGamma() throws {
        var scene = scene()
        scene.rim?.clamp = 0.5
        scene.renderOptions.targetGamma = 1
        let linear = try XCTUnwrap(scene.rimValues())
        scene.renderOptions.targetGamma = 2
        let encoded = try XCTUnwrap(scene.rimValues())
        XCTAssertEqual(linear[20], 0.5)
        XCTAssertEqual(encoded[20], Float(0.5.squareRoot()), accuracy: 1e-6)
    }
}
