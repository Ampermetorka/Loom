import XCTest
import LoomCore

final class FieldEditModelTests: XCTestCase {
    func testReplacingTheContentsKeepsTheSessionAndACopyKeepsItsOwnUndo() {
        var field = LoomFieldEditor(text: "A", sessionID: 41)
        XCTAssertTrue(field.event(.commitText, "B", cursor: 1, session: 41).committed)
        var copy = field
        field.edit = LoomTextEdit("C")
        XCTAssertTrue(copy.event(.revertEdit).committed)
        XCTAssertEqual(copy.text, "A")
        XCTAssertTrue(field.event(.commitText, "D", cursor: 1, session: 99).rejected)
        XCTAssertTrue(field.event(.commitText, "D", cursor: 1, session: 41).committed)
        XCTAssertEqual(field.text, "CD")
    }
}
