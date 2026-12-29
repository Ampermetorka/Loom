@testable import LoomCore
import XCTest

final class OverlayOptionsTests: XCTestCase {
    func testOnlyANonemptyNameInstallsAHandler() {
        for value in [Value.null, .string("x"), .record([:]), .record(["then": .string("")])] {
            XCTAssertNil(LoomOverlayOptions(value).then)
        }
        XCTAssertEqual(LoomOverlayOptions(.record(["then": .string("land")])).then, "land")
    }

    func testARectangleNeedsFourFiniteNumbers() {
        XCTAssertEqual(LoomOverlayOptions.rect(.list([.int(1), .double(2.5), .int(3), .int(4)])), CGRect(x: 1, y: 2.5, width: 3, height: 4))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3)])))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3), .string("x")])))
        XCTAssertNil(LoomOverlayOptions.rect(.list([.int(1), .int(2), .int(3), .double(.nan)])))
        XCTAssertNil(LoomOverlayOptions.rect(.string("id")))
    }
}
