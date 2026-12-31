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
        XCTAssertEqual(field.commitCount, 2)
    }

    func testBoundsClampingOnRangesAndQueries() {
        var editor = LoomFieldEditor(text: "hi😀", sessionID: 1)
        _ = editor.event(.setSelection, start: -50, end: 500, session: 1)
        XCTAssertEqual(editor.edit.selection, 0..<4)

        _ = editor.event(.setSelection, start: 3, end: 3, session: 1)
        XCTAssertEqual(editor.edit.selection, 2..<2)

        _ = editor.event(.setSelection, start: 4, end: 1, session: 1)
        XCTAssertEqual(editor.edit.selection, 1..<4)
        XCTAssertEqual(editor.edit.selected, "i😀")

        _ = editor.event(.setRegion, start: 3, end: -4, session: 1)
        XCTAssertEqual(editor.edit.marked, 0..<4)

        let negativeDelete = editor.event(.deleteAroundComposition, start: -1, end: 0, session: 1)
        XCTAssertTrue(negativeDelete.rejected)
        XCTAssertEqual(editor.text, "hi😀")

        let negativeCodePointDelete = editor.event(.deleteCodePoints, start: 0, end: -2, session: 1)
        XCTAssertTrue(negativeCodePointDelete.rejected)
        XCTAssertEqual(editor.text, "hi😀")
    }
}
