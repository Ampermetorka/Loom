import XCTest
@testable import LoomCore
@testable import LoomUI

final class ShaderInstanceMotionTests: XCTestCase {
    func testShaderInstanceParsingClampsPortableValues() throws {
        let packed = 33.0 * 65536 + 153 * 256 + 73
        let instance = try XCTUnwrap(LoomShaderInstance(.record(["x": .double(2_000_000), "args": .list([.double(packed), .double(-20_000_000), .double(0.5)])])))
        XCTAssertEqual(instance.values[0], 1_000_000)
        XCTAssertEqual(instance.values[7], Float(packed))
        XCTAssertEqual(instance.values[8], -16_777_216)
        XCTAssertEqual(instance.values[9], 0.5)
        XCTAssertNil(LoomShaderInstance(.record(["x": .double(.nan)])))
    }

    func testTrailsAreExpandedAndBoundedWithoutAHost() {
        let record = LoomRecord(["args": .list([.int(1), .int(2), .int(1), .int(0)]),
                                "trail": .record(["move": .list([.int(200), .int(0)]), "frame": .double(1.0 / 120)])])
        let one = LoomShaderInstance.list(.list([.record(record)]), limit: 100)
        XCTAssertEqual(one?.count, LoomShaderTrail.maxCopies)
        XCTAssertNil(LoomShaderInstance.list(.list(Array(repeating: .record(record), count: 6)), limit: 100))
        XCTAssertNil(LoomShaderInstance.list(.list([.record(["trail": .record([:])])]), limit: 100))
        var still = record
        still["trail"] = .record([:])
        XCTAssertEqual(LoomShaderInstance.list(.list([.record(still)]), limit: 100)?.count, 1)
    }
}
