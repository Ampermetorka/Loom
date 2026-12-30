import XCTest
import LoomCore

final class NumericTextTests: XCTestCase {
    func testArabicNumberSeparatorsArePartOfANumericUpdate() {
        XCTAssertTrue(LoomStreamedText.isNumericUpdate("الرصيد ٩٩٩", "الرصيد ١٬٠٠٠"))
        XCTAssertTrue(LoomStreamedText.isNumericUpdate("۹", "۱۰٫۵"))
    }
}
