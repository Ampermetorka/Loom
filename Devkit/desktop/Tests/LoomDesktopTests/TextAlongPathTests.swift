import XCTest

final class TextAlongPathTests: DesktopTextTestCase {
    private func source(_ arguments: String) -> String {
        "ZStack { Text(\"Along the edge\").font(size: 14).frame(width: 140, height: 100).alongPath(\(arguments)) }.frame(width: 200, height: 160)"
    }

    func testEveryArgumentChangesThePicture() throws {
        for theme in ["Day", "Night"] {
            let base = "radius: 20"
            var seen: Set<Data> = [try PaintStage("ZStack { Text(\"Along the edge\").font(size: 14).frame(width: 140, height: 100) }.frame(width: 200, height: 160)", theme: theme).shot()]
            let variants = [base, "radius: 50", base + ", offset: 30", base + ", inset: 12", base + ", anchor: \"center\"", base + ", tracking: 3", base + ", repeat: 2", base + ", rect: [10, 10, 100, 70]"]
            for arguments in variants { seen.insert(try PaintStage(source(arguments), theme: theme).shot()) }
            XCTAssertEqual(seen.count, variants.count + 1, theme)
        }
    }

    func testTextWithASpanBackgroundStaysOnItsLine() throws {
        let label = "Text { Span(\"Plain \"); Span(\"filled\").background(.red) }.frame(width: 140, height: 100)"
        XCTAssertEqual(try PaintStage(label + ".alongPath(radius: 20)").shot(), try PaintStage(label).shot())
    }
}
