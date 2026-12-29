@testable import LoomCore
import XCTest

final class OverlayEffectPlanTests: XCTestCase {
    private let row = CGRect(x: 10, y: 100, width: 200, height: 30)

    private func options(_ fields: [String: Value]) -> LoomOverlayOptions { LoomOverlayOptions(.record(LoomRecord(fields))) }

    func testAnEffectWithoutAFlightKeepsItsFrame() throws {
        let still = try XCTUnwrap(OverlayEffectPlan.play(at: row, options([:]), rightToLeft: false))
        XCTAssertEqual(still.frame(at: 1), row)
    }

    func testOnlyTrustedDocumentsRunManyEffects() {
        XCTAssertEqual(LoomTrust.allCases.map(OverlayEffectPlan.limit), [8, 8, 64])
    }
}
