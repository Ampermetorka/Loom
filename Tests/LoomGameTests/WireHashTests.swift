import Foundation
import LoomWireBytes
import XCTest

final class WireHashTests: XCTestCase {
    private func hex(_ bytes: [UInt8]) -> String { bytes.map { String(format: "%02x", $0) }.joined() }

    func testKnownDigests() {
        XCTAssertEqual(hex(LoomWireSHA256.digest([UInt8]())), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        XCTAssertEqual(hex(LoomWireSHA256.digest(Array("abc".utf8))), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        XCTAssertEqual(hex(LoomWireSHA256.digest(repeatElement(UInt8(97), count: 1_000_000))), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0")
    }

    func testBase64OfEveryLengthAndWrongLetters() {
        let bytes = (0..<4000).map { (index: Int) -> UInt8 in UInt8(truncatingIfNeeded: index &* 37 >> 1) }
        for count in Array(0..<70) + [3071, 3072, 3073, 4000] {
            let data = Data(bytes.prefix(count)), text = data.base64EncodedString()
            XCTAssertEqual(LoomBase64.decode(text), data)
            XCTAssertNil(LoomBase64.decode(text + "="))
            for wrong in ["-", "=", " ", "é"] where count > 6 {
                var letters = Array(text)
                letters[count / 2] = Character(wrong)
                XCTAssertNil(LoomBase64.decode(String(letters)), "\(count) \(wrong)")
            }
        }
        for text in ["A===", "====", "AB==", "AAB=", "=AAA", "A=AA", "AA=A"] { XCTAssertNil(LoomBase64.decode(text), text) }
        XCTAssertEqual(LoomBase64.decode("AA=="), Data([0]))
        XCTAssertEqual(LoomBase64.decode("+/+/"), Data([0xFB, 0xFF, 0xBF]))
    }
}
