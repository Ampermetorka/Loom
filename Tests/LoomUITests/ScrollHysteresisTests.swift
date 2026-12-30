import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class ScrollHysteresisTests: XCTestCase {
    func testAnUnknownScreenMetaKeyStillCompiles() throws {
        XCTAssertNoThrow(try LoomCompiler.compile("meta cancelButtonState = \"cancel\"\nstate cancel = \"\"\nText(\"a\")"))
    }
}
