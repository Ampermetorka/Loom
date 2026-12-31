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
}
