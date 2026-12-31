@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ViewSizeTests: XCTestCase {
    private let source = """
    meta widthState = "wide"
    meta heightState = "tall"
    state wide = 0
    state tall = 0
    Text(wide > 400 ? "Two columns" : "One column").id("columns")
    """

    private func open(_ source: String) throws -> Screen {
        try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 300, height: 200), state: [:])
    }

    private func values(_ screen: Screen) -> [Value?] { ["wide", "tall"].map { screen.runtime.value(of: $0) } }

    func testAnEmbeddedDocumentFollowsItsOwnSize() throws {
        let window = try open("VStack { Media(\"screen:child\").frame(width: 120, height: 80) }"), child = try open(source)
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(CGSize(width: 640, height: 480), scale: 1, time: 0)
        XCTAssertEqual(values(child), [120, 80])
    }
}
