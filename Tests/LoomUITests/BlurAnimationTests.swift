import XCTest
@testable import LoomCore

final class BlurAnimationTests: XCTestCase {
    func testKeyframeParsingClampsItsTimesAndReadsThePhase() {
        XCTAssertEqual(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "offset": .double(-3)]))?.offset, 0)
        XCTAssertEqual(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "offset": .double(1e9)]))?.offset, 3600)
        XCTAssertTrue(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "phase": .string("global")]))?.globalPhase == true)
        XCTAssertFalse(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "phase": .string("global"), "since": .double(42)]))?.globalPhase ?? true)
        XCTAssertFalse(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "phase": .string("local")]))?.globalPhase ?? true)
        XCTAssertEqual(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "settle": .double(-1)]))?.settle, 0)
        XCTAssertEqual(LoomKeyframes.parse(.record(["scale": .list([.int(1), .int(2)]), "settle": .double(1e9)]))?.settle, 60)
        XCTAssertEqual(LoomKeyframes.parse(.record(["blur": .list([.int(0), .int(3)])]))?.values["blur"], [0, 3])
    }
}
