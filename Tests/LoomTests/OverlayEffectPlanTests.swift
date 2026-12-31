@testable import LoomCore
import XCTest

final class OverlayEffectPlanTests: XCTestCase {
    func testOnlyTrustedDocumentsRunManyEffects() {
        XCTAssertEqual(LoomTrust.allCases.map(OverlayEffectPlan.limit), [8, 8, 64])
    }
}
