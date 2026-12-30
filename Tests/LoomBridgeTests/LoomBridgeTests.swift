import CLoomBridge
import LoomBridge
import XCTest

final class LoomBridgeTests: XCTestCase {
    func testAnAnswerIsReadWholeAndFreedOnce() throws {
        let input: [UInt8] = [0, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 7, 0, 0, 0]
        let stored: [UInt8] = [1, 16, 0, ~16, 0xFF] + input
        let answer = loom_wire_bytes_unpack(LOOM_WIRE_BYTES_DEFLATE, stored, stored.count, input.count)
        XCTAssertEqual([UInt64(answer.length), UInt64(answer.state)], [16, UInt64(LOOM_BRIDGE_DONE)])
        for length in [0, 15, 17] {
            var buffer = [UInt8](repeating: 7, count: length)
            XCTAssertFalse(loom_bridge_read(answer.id, &buffer, length))
            XCTAssertEqual(buffer, Array(repeating: 7, count: length))
        }
        XCTAssertEqual(try answer.numbers(), [0, 3, 4, 7])
        XCTAssertFalse(loom_bridge_free(answer.id))
        XCTAssertThrowsError(try answer.bytes()) { XCTAssertEqual($0 as? LoomBridgeError, .failed) }
    }

    private func numbers(in bytes: [UInt8]) -> [UInt32] {
        stride(from: 0, to: bytes.count - 3, by: 4).map { at in (0 ..< 4).reduce(0) { $0 | UInt32(bytes[at + $1]) << (8 * $1) } }
    }

    func testNumbersAreTheWholeWordsOfTheBytes() throws {
        for length in Array(0 ... 9) + [254, 255] {
            let input = (0 ..< length).map { UInt8(truncatingIfNeeded: ($0 + length) &* 0x9E37_79B9 >> 13) }
            let stored = [1, UInt8(length), 0, ~UInt8(length), 0xFF] + input
            XCTAssertEqual(try loom_wire_bytes_unpack(LOOM_WIRE_BYTES_DEFLATE, stored, stored.count, length).numbers(), numbers(in: input))
        }
    }

    func testARefusalAndAPanicAreErrors() {
        for (state, error) in [(LOOM_BRIDGE_REFUSED, LoomBridgeError.refused), (LOOM_BRIDGE_FAILED, .failed)] {
            XCTAssertThrowsError(try LoomBridgeObject(LoomBridgeAnswer(id: 0, length: 0, state: state))) { XCTAssertEqual($0 as? LoomBridgeError, error) }
        }
    }
}
