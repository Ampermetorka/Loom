@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class SilhouetteTests: ScreenTestCase {
    private func square(_ side: Int, _ color: String = "#FF0000") -> String { "Rect().fill(\"\(color)\").frame(width: \(side), height: \(side))" }

    private func framed(_ side: Int, _ look: String, _ color: String = "#FF0000") -> String {
        "ZStack { \(square(side, color)) }.frame(width: 60, height: 60)\(look)"
    }

    private func shot(_ body: String) throws -> Data {
        let screen = try make("ZStack { \(body) }.fillWidth().fillHeight()", size: CGSize(width: 100, height: 100))
        return try pictureData(screen)
    }

    func testARadiusGrowsInsideTheFrameOfTheView() throws {
        let grown = try shot(framed(20, ".alphaMorphology(radius: 6, color: \"#0000FF\")"))
        XCTAssertNotEqual(grown, try shot(framed(20, "", "#0000FF")))
        XCTAssertNotEqual(grown, try shot(framed(20, ".alphaMorphology(radius: 7, color: \"#0000FF\")")))
        XCTAssertEqual(try shot(square(60) + ".alphaMorphology(radius: 6, color: \"#0000FF\")"), try shot(square(60, "#0000FF")))
    }
}
