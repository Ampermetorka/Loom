import LoomCompiler
import LoomCore
import XCTest

final class GeometryPublishingTests: XCTestCase {
    func testAReturnToThePreviousFrameWaitsUntilTheLayoutSettles() throws {
        let document = try LoomCompiler.compile("""
        state box = ["width": 0]
        state fixed = 0
        state widths = []
        VStack {
            Rect().frame(width: fixed > 0 ? fixed : (box.width == 50 ? 80 : 50), height: 10)
                .id("rect").geometry($box).onChange { widths.append(newValue.width) }
        }
        """)
        let page = LoomLayoutSession(document: document, measurer: FixedMeasurer())
        page.engine.presentsPlacement = true
        for (fixed, widths, placed) in [(0, [50, 80], 50), (80, [50, 80], 80), (50, [50, 80, 50], 50)] {
            page.runtime.set("fixed", .int(fixed))
            let root = page.layout(in: CGSize(width: 100, height: 60))
            XCTAssertEqual(LoomInputLookup.element(id: "rect", in: root)?.frame.width, CGFloat(placed))
            let published = widths.map(Value.int)
            XCTAssertEqual(page.runtime.value(of: "widths"), .list(published))
            guard case let .record(box)? = page.runtime.value(of: "box") else { return XCTFail("Missing geometry") }
            XCTAssertEqual(box["width"], published.last)
        }
    }

    func testGeometryFeedbackStopsAfterFourChangesPerLayout() throws {
        let document = try LoomCompiler.compile("""
        state box = null
        state width = 50
        VStack { Rect().frame(width: width, height: 10).id("rect").geometry($box).onChange { width += 1 } }
        """)
        let page = LoomLayoutSession(document: document, measurer: FixedMeasurer())
        page.engine.presentsPlacement = true
        for width in [54, 58] {
            let root = page.layout(in: CGSize(width: 100, height: 60))
            XCTAssertEqual(page.runtime.value(of: "width"), .int(width))
            XCTAssertEqual(LoomInputLookup.element(id: "rect", in: root)?.frame.width, CGFloat(width))
            guard case let .record(box)? = page.runtime.value(of: "box") else { return XCTFail("Missing geometry") }
            XCTAssertEqual(box["width"], .int(width - 1))
        }
    }
}
