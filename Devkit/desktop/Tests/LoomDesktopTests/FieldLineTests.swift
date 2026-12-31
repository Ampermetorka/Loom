@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class FieldLineTests: DesktopTextTestCase {
    private struct Opened {
        let element: Element
        let block: TextBlock
        let baseline: Double
    }

    private func layout(_ text: String, _ modifiers: String) throws -> Opened {
        let source = "state text = \"\(text)\"\nVStack { TextField(\"Name\", text: $text)\(modifiers).id(\"name\").frame(width: 200) }"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 240, height: 300), state: [:])
        screen.frame(screen.size, scale: 1, time: 0)
        screen.wakeHostedPage()
        XCTAssertTrue(screen.focus(on: "name"))
        screen.frame(screen.size, scale: 1, time: 0)
        let element = try XCTUnwrap(screen.element(withId: "name")), block = screen.fieldBlock(element)
        let caret = try XCTUnwrap(screen.typing).caret(0)
        return Opened(element: element, block: block, baseline: Double(caret.minY - screen.window(element).apply(.zero).y) + block.ascent)
    }

    func testLinesFollowTheRoundedMetricsOfTheirFont() throws {
        for size in [11, 13, 15, 17, 20, 22] {
            for lines in 1...3 {
                let field = try layout(Array(repeating: "Hg", count: lines).joined(separator: "\\n"), ".lineLimit(3).font(size: \(size))")
                let element = field.element, metrics = field.block.layout, line = LoomFieldLine(ascent: CGFloat(metrics.ascent), descent: CGFloat(metrics.descent))
                XCTAssertEqual(element.frame.height, LoomFieldLine.fieldHeight(lines: lines, advance: line.advance), "\(size) \(lines)")
                XCTAssertEqual(field.block.baselines, (0..<lines).map { Double(line.baseline + CGFloat($0) * line.advance) }, "\(size) \(lines)")
                XCTAssertLessThanOrEqual(field.block.size.height + 10, field.element.frame.height)
            }
            for text in ["Hello", ""] {
                let field = try layout(text, ".font(size: \(size))"), metrics = field.block.layout
                let line = LoomFieldLine(ascent: CGFloat(metrics.ascent), descent: CGFloat(metrics.descent))
                XCTAssertEqual(field.baseline, Double((field.element.frame.height - line.height) / 2 + line.baseline), accuracy: 0.001, "\(size) \(text)")
            }
        }
    }

    #if os(macOS)
    func testOneLineStandsWhereAppKitPutsIt() throws {
        for (size, baseline) in [(11, 18.0), (13, 19), (15, 19.5), (16, 19.5), (17, 20), (20, 21), (22, 22)] {
            for text in ["Hello", ""] {
                XCTAssertEqual(try layout(text, ".font(size: \(size))").baseline, baseline, accuracy: 0.001, "\(size) \(text)")
            }
        }
    }

    func testAFieldGrowsByTheLinesOfAppKit() throws {
        for (size, heights) in [(13, [28.0, 44, 60]), (15, [30, 48, 66]), (17, [32, 52, 72]), (20, [35, 58, 81])] {
            for (lines, height) in heights.enumerated() {
                let field = try layout(Array(repeating: "Hg", count: lines + 1).joined(separator: "\\n"), ".lineLimit(3).font(size: \(size))")
                XCTAssertEqual(Double(field.element.frame.height), height, "\(size) \(lines + 1)")
                XCTAssertLessThanOrEqual(field.block.size.height + 10, field.element.frame.height)
            }
        }
    }
    #endif

    func testTheNextLineDoesNotShowUnderTheLastOne() throws {
        func shot(_ text: String) throws -> Data {
            try PaintStage("state text = \"\(text)\"\nVStack { TextField(\"Name\", text: $text).lineLimit(2).fillWidth() }", CGSize(width: 160, height: 60)).shot()
        }
        XCTAssertEqual(try shot("One\\nTwo\\nThree"), try shot("One\\nTwo"))
    }
}
