@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class GlassTests: DesktopTextTestCase {
    override func setUp() {
        hold(GlassSetting.requested, .gpui) { GlassSetting.requested = $0 }
        hold(GlassSetting.supported, { true }) { GlassSetting.supported = $0 }
    }

    func testGlassOptionAndSettingChooseTheBackend() throws {
        XCTAssertEqual(try Options(["screen.loom", "--glass", "flat"]).glass, .flat)
        XCTAssertNil(try Options(["screen.loom"]).glass)
        XCTAssertThrowsError(try Options(["screen.loom", "--glass", "metal"]))
        GlassSetting.requested = .flat
        XCTAssertEqual(GlassSetting.active, .flat)
        XCTAssertEqual(GlassSetting.summary, "glass: flat")
        GlassSetting.requested = .gpui
        GlassSetting.supported = { false }
        XCTAssertEqual(GlassSetting.active, .flat)
        XCTAssertEqual(GlassSetting.summary, "glass: flat, this renderer has no effects for gpui")
    }

    func testMouseStepsKeepTheButtonBetweenThem() throws {
        let options = try Options(["screen.loom", "--mouse-down", "1,2", "--mouse-drag", "3,4", "--mouse-up", "5,6"])
        let kinds = options.steps.compactMap { step -> UInt32? in
            if case let .mouse(kind, _, _) = step { return kind }
            return nil
        }
        XCTAssertEqual(kinds, [1, 3, 2])
    }
}
