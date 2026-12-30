import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class GlassSceneLayoutTests: XCTestCase {
    private let size = CGSize(width: 520, height: 340)

    func testModeKeepsOnlyTheActiveSurfaceAndAsksNoMore() {
        func unexpected() -> Bool { XCTFail("Unneeded backend lookup"); return true }
        func cleanup(_ mode: GlassSurfaceMode) -> [GlassSurfaceMode.Cleanup] {
            var removed: [GlassSurfaceMode.Cleanup] = []
            mode.clearUnused { removed.append($0) }
            return removed
        }
        XCTAssertEqual(cleanup(.init(glass: false, baked: unexpected(), hosted: unexpected())), [.baked, .legacy, .hosted])
        XCTAssertEqual(cleanup(.init(glass: true, baked: true, hosted: unexpected())), [.legacy, .hosted])
        XCTAssertEqual(cleanup(.init(glass: true, baked: false, hosted: true)), [.baked, .legacy])
        XCTAssertEqual(cleanup(.init(glass: true, baked: false, hosted: false)), [.baked, .hosted])
    }
}
