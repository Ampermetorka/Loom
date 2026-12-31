@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class PressTests: DesktopTextTestCase {
    func testEmbeddedFilterPreservesTheOuterField() throws {
        let size = CGSize(width: 200, height: 80)
        let window = try Screen(document: LoomCompiler.compile("""
        VStack(spacing: 0) {
            TextField("Search").fillWidth().frame(height: 40)
            Media("screen:filters").fillWidth().frame(height: 40)
        }
        """), title: "", size: size, state: [:])
        let filters = try Screen(document: LoomCompiler.compile("Rect().fillWidth().fillHeight().takesFocus(false).onTap { emit(\"filter\") }"), title: "", size: size, state: [:])
        var taps = 0
        filters.hear { _, _ in taps += 1 }
        window.embedded = { $0 == "screen:filters" ? filters : nil }
        window.frame(size, scale: 1, time: 0)
        for y in [20, 60] {
            window.click(CGPoint(x: 100, y: y))
        }
        XCTAssertEqual(taps, 1)
        XCTAssertTrue(window.editing)
    }
}
