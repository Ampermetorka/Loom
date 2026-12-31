import LoomCore
import XCTest

final class CodeEntryTests: XCTestCase {
    func testCellsAreCenteredWithTheirGaps() {
        let cells = LoomCodeCells(count: 5, in: CGSize(width: 300, height: 61))
        XCTAssertEqual(cells.frame(0), CGRect(x: 34, y: 11, width: 40, height: 40))
        XCTAssertEqual(cells.frame(4), CGRect(x: 226, y: 11, width: 40, height: 40))
        XCTAssertEqual(LoomCodeCells(count: 1, in: CGSize(width: 60, height: 40)).frame(0), CGRect(x: 10, y: 0, width: 40, height: 40))
        XCTAssertEqual(cells.index(at: CGPoint(x: 34, y: 11)), 0)
        XCTAssertNil(cells.index(at: CGPoint(x: 74, y: 11)))
        XCTAssertEqual(cells.index(at: CGPoint(x: 265, y: 50)), 4)
        XCTAssertNil(cells.index(at: CGPoint(x: 34, y: 51)))
        XCTAssertNil(LoomCodeCells(count: 0, in: CGSize(width: 60, height: 40)).index(at: CGPoint(x: 30, y: 20)))
    }

    func testNumeralsThatAreNotDecimalDigitsDoNotFillCells() {
        XCTAssertEqual(LoomCodeEntry.digits(in: "+7 (9٣)-x"), [7, 9, 3])
        XCTAssertEqual(LoomCodeEntry.sanitized("a1b2c3d4e5", limit: 4), "1234")
        XCTAssertEqual(LoomCodeEntry.digits(in: "十1百2万3"), [1, 2, 3])
        XCTAssertEqual(LoomCodeEntry.digits(in: "⑩Ⅻ²①4"), [4])
        XCTAssertEqual(LoomCodeEntry.digits(in: "１٢۳४5"), [1, 2, 3, 4, 5])
    }
}
