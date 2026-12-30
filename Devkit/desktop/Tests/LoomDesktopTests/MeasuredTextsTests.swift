import LoomCore
import XCTest
@testable import LoomRenderer

final class MeasuredTextsTests: XCTestCase {
    private func makeType() throws -> Typesetter {
        prepareDesktopText()
        return try Typesetter(palette: Palette(file: nil, name: "Day"), images: Images(icons: nil, media: nil))
    }

    func testTextsWithoutANewLetterKeepTheirShapesWhenAFontArrives() throws {
        let type = try makeType(), face = Face(family: Palette.system, size: 13, weight: 400)
        let sizes = { ["Hello, world", "שלום עולם", "👩‍👧 family"].map { type.oneLine($0, face).size } }, first = sizes(), blocks = Set(type.blocks.values.map(\.id))
        XCTAssertEqual(blocks.count, 3)
        XCTAssertFalse(type.forgetShapes())
        XCTAssertEqual(Set(type.blocks.values.map(\.id)), blocks)
        XCTAssertEqual(sizes(), first)
    }
}
