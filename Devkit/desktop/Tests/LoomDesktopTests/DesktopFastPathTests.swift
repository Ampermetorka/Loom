@testable import LoomRenderer
import XCTest

final class DesktopFastPathTests: XCTestCase {
    func testBytesFastPathMatchesASCIIAndUnicodeRanges() {
        XCTAssertEqual(Typesetter.bytes(of: "Hello, Loom!", from: 0, to: 5), 0..<5)
        XCTAssertEqual(Typesetter.bytes(of: "Hello, Loom!", from: -2, to: 99), 0..<12)
        XCTAssertEqual(Typesetter.bytes(of: "Hello, Loom!", from: 7, to: 7), 7..<7)
        XCTAssertEqual(Typesetter.bytes(of: "a🙂b", from: 1, to: 3), 1..<5)
        XCTAssertEqual(Typesetter.bytes(of: "Привет", from: 1, to: 4), 2..<8)
    }
}
