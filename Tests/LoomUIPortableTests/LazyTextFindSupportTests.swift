import XCTest
import LoomCore
@testable import LoomUI

final class LazyTextFindSupportTests: XCTestCase {
    func testSupportsStyleRequiresAllFlagsClean() {
        XCTAssertTrue(LoomLazyTextFindSupport.supportsStyle(
            secretTextEmpty: true,
            counterEmpty: true,
            rollIsNull: true,
            hasNonShapeEffects: false,
            hasKeyframes: false,
            aboveNatives: false,
            belowNatives: false
        ))
        XCTAssertFalse(LoomLazyTextFindSupport.supportsStyle(
            secretTextEmpty: false,
            counterEmpty: true,
            rollIsNull: true,
            hasNonShapeEffects: false,
            hasKeyframes: false,
            aboveNatives: false,
            belowNatives: false
        ))
        XCTAssertFalse(LoomLazyTextFindSupport.supportsStyle(
            secretTextEmpty: true,
            counterEmpty: true,
            rollIsNull: true,
            hasNonShapeEffects: true,
            hasKeyframes: false,
            aboveNatives: false,
            belowNatives: false
        ))
        XCTAssertFalse(LoomLazyTextFindSupport.supportsStyle(
            secretTextEmpty: true,
            counterEmpty: true,
            rollIsNull: true,
            hasNonShapeEffects: false,
            hasKeyframes: true,
            aboveNatives: false,
            belowNatives: false
        ))
    }
}
