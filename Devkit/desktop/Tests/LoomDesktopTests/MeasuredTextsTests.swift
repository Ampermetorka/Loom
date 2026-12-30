import LoomCore
import XCTest
@testable import LoomRenderer

final class MeasuredTextsTests: DesktopTextTestCase {
    func testTextsWithoutANewLetterKeepTheirShapesWhenAFontArrives() throws {
        let type = try typesetter(), face = Face(family: Palette.system, size: 13, weight: 400)
        let sizes = { ["Hello, world", "שלום עולם", "👩‍👧 family"].map { type.oneLine($0, face).size } }, first = sizes(), blocks = Set(type.blocks.values.map(\.id))
        XCTAssertEqual(blocks.count, 3)
        XCTAssertFalse(type.forgetShapes())
        XCTAssertEqual(Set(type.blocks.values.map(\.id)), blocks)
        XCTAssertEqual(sizes(), first)
    }
}
