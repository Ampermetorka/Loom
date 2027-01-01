import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI
import XCTest

final class StripWheelRouteTests: XCTestCase {
    private func page(_ source: String, rightToLeft: Bool = false) throws -> Element {
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: LoomCompiler.compile(source), trust: .untrusted)), engine = LoomHostLayout(measurer: ZeroTextMeasurer())
        engine.rightToLeft = rightToLeft
        engine.placePage(runtime, in: CGSize(width: 200, height: 200))
        return runtime.root
    }

    func testAPassingStripStartsAtItsRightEdgeInARightToLeftLayout() throws {
        let strip = try page("ScrollView(.horizontal, wheel: \"pass\") { for i in range(12) key i { Rect().frame(width: 90, height: 40) } }", rightToLeft: true)
        XCTAssertEqual(strip.scrollOffset.x, 880)
        XCTAssertEqual(strip.passingWheelDistance(-3), -3)
        XCTAssertNil(strip.passingWheelDistance(3))
    }
}
