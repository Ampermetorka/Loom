@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class MaskOutlineTests: XCTestCase {
    private func shot(_ mask: String, _ modifiers: String = "", scale: Int = 1, depth: Int = 0) throws -> Data {
        var view = "ZStack { Rect().fill(\"red\") Rect().fill(\"blue\").frame(width: 30, height: 80) }.frame(width: 80, height: 80).mask(path: \(mask))\(modifiers)"
        for _ in 0..<depth { view = "ZStack { \(view) }.frame(width: 80, height: 80).mask(path: \"M0 0 H80 V80 H0 Z\")" }
        return try pictureData("ZStack { \(view) }.frame(width: 100, height: 100)", CGSize(width: 100, height: 100), ["--scale", String(scale)])
    }

    private func bands(_ rows: ClosedRange<Int>...) -> String {
        "\"" + rows.map { "M10 \($0.lowerBound) H70 V\($0.upperBound) H10 Z" }.joined(separator: " ") + "\""
    }

    private func line(_ widths: String, _ rule: String = ", fillRule: \"evenOdd\"", path: String = "M10 40 H70") -> String { "\"\(path)\", outline: \(widths)\(rule)" }

    func testARingInsideManyMasksKeepsItsHole() throws {
        XCTAssertEqual(try shot(line("[20, 8]"), depth: 15), try shot(bands(30...36, 44...50), depth: 15))
        XCTAssertEqual(try shot(line("[20, 8]"), depth: 15), try shot(line("[20, 8]")))
    }
}
