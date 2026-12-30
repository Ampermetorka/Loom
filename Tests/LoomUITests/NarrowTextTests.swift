import AppKit
import LoomCore
import XCTest

final class NarrowTextTests: XCTestCase {
    func testTextInABoxNarrowerThanALetterHoldsALetterAndItsSpacesPerLine() {
        let text = LoomTypesetter.Text("one two three four five six", font: .systemFont(ofSize: 13)), line = text.containerSize(width: 1000).height
        XCTAssertEqual(text.containerSize(width: 4), CGSize(width: 4, height: line * 22))
    }
}
