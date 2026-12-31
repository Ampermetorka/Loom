import LoomCore
import XCTest

final class GlassLookTests: XCTestCase {
    func testBakedAndBlurredGlassIsNoLens() {
        let baked: Value = ["material": "glass", "look": "baked", "forceBlur": true], blurred: Value = ["material": "glass", "forceBlur": true]
        XCTAssertTrue(MetalGlassLook.isGlass(["material": "glass", "look": "live", "forceBlur": false]))
        XCTAssertTrue([baked, blurred, ["look": "live"], "glass", .null].allSatisfy { !MetalGlassLook.isGlass($0) })
        XCTAssertTrue(MetalGlassLook.isBaked(baked))
        XCTAssertTrue([blurred, ["look": "baked"], ["material": "window", "look": "baked"], "baked"].allSatisfy { !MetalGlassLook.isBaked($0) })
    }

    func testSegmentedLayoutMatchesKnownSizesAndAdvances() {
        for name in ["xl", "extraLarge", "x-large", "unified", "l", "large", "expanded", "r", "Regular", "compact", "unifiedCompact"] { XCTAssertTrue(MetalGlassSegmentedLayout.isSize(name), name) }
        for name in ["", "small", "mini", "xxl"] { XCTAssertFalse(MetalGlassSegmentedLayout.isSize(name), name) }
        XCTAssertEqual(MetalGlassSegmentedLayout.controlSize(name: "xl", advances: [24, 25, 36]), CGSize(width: 151, height: 36))
        XCTAssertEqual(MetalGlassSegmentedLayout.controlSize(name: "large", advances: [23.5, 34]), CGSize(width: 94.5, height: 28))
        XCTAssertEqual(MetalGlassSegmentedLayout.controlSize(name: "regular", advances: []), CGSize(width: 4, height: 24))
    }
}
