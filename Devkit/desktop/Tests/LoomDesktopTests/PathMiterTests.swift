@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class PathMiterTests: XCTestCase {
    private static let size = 200, tip = 80

    private func shot(_ body: String) throws -> TestPNG.Picture {
        let source = "ZStack { \(body) }.frame(width: \(Self.size), height: \(Self.size)).background(\"#ffffff\")"
        return try XCTUnwrap(TestPNG.decode(pictureData(source, CGSize(width: Self.size, height: Self.size), ["--scale", "1"])))
    }

    private func height(_ picture: TestPNG.Picture) throws -> Int {
        let rows = (0..<picture.height).filter { y in (0..<picture.width).contains { picture.rgb($0, y).r < 200 } }
        return Self.tip - (try XCTUnwrap(rows.first))
    }

    func testAMaskThatIsScaledOnOneAxisIsStretchedWithItsCutPoint() throws {
        let line = "M97 180 L100 80 L103 180"
        let masked = "Rect().fill(\"#000000\").frame(width: \(Self.size), height: \(Self.size)).mask(path: \"\(line)\", stroke: 8)", scale = ".scale(x: 4, y: 1)"
        XCTAssertEqual(try height(shot(masked + scale)), try height(shot(masked)))
        XCTAssertTrue((60...68).contains(try height(shot(masked + ".blend(\"multiply\")" + scale))))
    }
}
