@testable import LoomCore
import XCTest

final class FieldCommandTests: XCTestCase {
    func testCommandsOfAFieldAreReadByName() {
        XCTAssertEqual(LoomFieldCommand.read("cancelOperation:").command, .cancel)
        XCTAssertEqual(LoomFieldCommand.read("deleteBackward:").command, .deleteBackward)
        XCTAssertEqual(LoomFieldCommand.read("insertNewline:").command, .submit)
        for name in ["insertLineBreak:", "moveUp:", "insertNewline", ""] { XCTAssertNil(LoomFieldCommand.read(name).command, name) }
    }

    func testMovementCommandsHaveKeyNames() {
        let names = ["moveUp:": "up", "moveDown:": "down", "insertTab:": "tab", "insertBacktab:": "tab", "scrollPageUp:": "pageUp", "pageUp:": "pageUp",
                     "scrollPageDown:": "pageDown", "pageDown:": "pageDown", "cancelOperation:": "escape"]
        for (command, key) in names { XCTAssertEqual(LoomFieldCommand.read(command).key, key, command) }
        for name in ["insertNewline:", "deleteBackward:", "moveLeft:", "moveUp", "moveUp:\0extra", "", "moveUp:" + String(repeating: "a", count: 65536)] { XCTAssertNil(LoomFieldCommand.read(name).key, name) }
    }
}
