import XCTest
import LoomCore

final class FieldEditModelTests: XCTestCase {
    func testACopyKeepsItsOwnUndo() {
        var field = LoomTextEdit("A")
        XCTAssertTrue(field.replace(with: "B"))
        var copy = field
        field.reset("C")
        copy.revert()
        XCTAssertEqual(copy.text, "A")
        XCTAssertTrue(field.replace(with: "D"))
        XCTAssertEqual(field.text, "CD")
    }
}
