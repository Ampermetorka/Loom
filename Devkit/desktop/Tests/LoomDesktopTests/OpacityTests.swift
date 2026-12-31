@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class OpacityTests: PictureTestCase {
    private func square(_ color: String, _ side: Int = 40) -> String { "Rect().fill(\"\(color)\").frame(width: \(side), height: \(side))" }

    func testACoveredChildDoesNotShowThrough() throws {
        let top = square("#0000ff"), covered = "\(square("#ff0000")) \(top)", same = "\(top) \(top)"
        XCTAssertEqual(try shot("ZStack { \(covered) }.opacity(0.5)"), try shot("ZStack { \(same) }.opacity(0.5)"))
        XCTAssertEqual(try shot("ZStack { \(covered) }.offset(x: 5, y: 3).opacity(0.5)"), try shot("ZStack { \(same) }.offset(x: 5, y: 3).opacity(0.5)"))
        XCTAssertEqual(try shot("ZStack { \(covered) Text(\"🙂\") }.opacity(0.5)"), try shot("ZStack { \(same) Text(\"🙂\") }.opacity(0.5)"))
        XCTAssertEqual(try shot("ZStack { ZStack { \(covered) }.opacity(0.5) \(top) }.rotation(20)"), try shot("ZStack { ZStack { \(same) }.opacity(0.5) \(top) }.rotation(20)"))
        XCTAssertNotEqual(try shot("ZStack { \(square("#ff0000")).opacity(0.5) \(top).opacity(0.5) }"), try shot("ZStack { \(covered) }.opacity(0.5)"))
    }
}
