@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class DustTests: XCTestCase {
    func testMeasuringTextDoesNotRetireThePaintedSpoiler() throws {
        let source = """
        state message = "||MMMM MMMM MMMM||"
        VStack { Text(message).markdown(.rich) }
        """
        let runtime = LoomTestPage(document: try LoomCompiler.compile(source))
        var element: Element?
        runtime.root.forEachDescendant { if $0.kind == .text { element = $0 } }
        let text = try XCTUnwrap(element)
        let type = try Typesetter(palette: Palette(file: nil, name: "Day"), images: Images(icons: nil, media: nil))
        type.spoilers.reveal(text)
        type.spoilers.time = Spoilers.duration
        XCTAssertEqual(type.content(text, drawing: true).marks.map(\.shown), [1])

        runtime.set("message", .string("||NNNN||"))
        runtime.flush()
        XCTAssertEqual(text.textRuns.string, "NNNN")
        _ = type.measureText(text, maxWidth: 60)
        runtime.set("message", .string("||MMMM MMMM MMMM||"))
        runtime.flush()

        _ = type.measureText(text, maxWidth: 30)
        XCTAssertEqual(type.content(text, drawing: true).marks.map(\.shown), [1])
    }

    func testHiddenTextHasNoInkUntilItIsRevealed() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("VStack { Text { Span(\"Code \"); Span(\"1234\").background(.red).spoiler() } }"))
        var text: Element?
        runtime.root.forEachDescendant { if $0.kind == .text { text = $0 } }
        let label = try XCTUnwrap(text)
        let type = try Typesetter(palette: Palette(file: nil, name: "Day"), images: Images(icons: nil, media: nil))
        XCTAssertEqual(type.content(label).spans.map(\.ink.a), [1, 0])
        XCTAssertEqual(type.content(label).backgrounds.map(\.color.a), [0])
        type.spoilers.reveal(label)
        type.spoilers.time = Spoilers.duration
        XCTAssertEqual(type.content(label).spans.map(\.ink.a), [1, 1])
        XCTAssertEqual(type.content(label).backgrounds.map(\.color.a), [1])
    }
}
