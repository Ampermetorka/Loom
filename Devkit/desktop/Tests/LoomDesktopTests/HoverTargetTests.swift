@testable import LoomDesktop
@testable import LoomRenderer
@testable import LoomCore
import LoomCompiler
import XCTest

final class HoverTargetTests: ScreenTestCase {
    func testADocumentWithoutTheModifiersIsNotSearched() throws {
        func uses(_ modifiers: String) throws -> [Bool] {
            let document = try LoomCompiler.compile("VStack { if true { Button { Image(\"face\")\(modifiers) }.onTap {} } }")
            let images = try Images(icons: nil, media: nil)
            let painter = Painter(type: Typesetter(palette: try Palette(file: nil, name: "Day"), images: images), images: images, document: document)
            return [painter.hoverColors, painter.stateContent]
        }
        XCTAssertEqual(try uses(""), [false, false])
        XCTAssertEqual(try uses(".hoverColor(.highlight)"), [true, false])
        for modifier in [".hoverImage(\"over\")", ".pressImage(\"down\")", ".hoverTint(.accent)", ".pressTint(.accent)"] {
            XCTAssertEqual(try uses(modifier), [false, true], modifier)
        }
    }
}
