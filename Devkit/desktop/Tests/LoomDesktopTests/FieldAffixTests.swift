@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class FieldAffixTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 300, height: 120) }
    private let botName = #".prefix("@").suffix(name == "" ? "" : "bot")"#

    private struct Opened {
        let screen: Screen
        let field: Field
        let element: Element

        var layout: FieldLayout { FieldLayout(element, screen.type, field: field, texts: screen.painter.texts) }
        var name: String? { screen.runtime.value(of: "name")?.asString }

        func click(_ x: CGFloat, clicks: Int = 1) {
            let p = screen.window(element).apply(CGPoint(x: x, y: element.frame.height / 2))
            screen.click(p, clicks: clicks)
        }

        func press(_ keys: String...) { for key in keys { screen.key(key, modifiers: 0) } }
    }

    private func open(_ modifiers: String, name: String = "", width: Int = 200, rightToLeft: Bool = false) throws -> Opened {
        let screen = try super.open("""
        state name = "\(name)"
        VStack(alignment: .leading) { TextField("Name of the bot", text: $name)\(modifiers).id("name").frame(width: \(width)) }
        """, rightToLeft: rightToLeft)
        XCTAssertTrue(screen.focus(on: "name"))
        screen.frame(size, scale: 1, time: 0)
        let field = try XCTUnwrap(screen.painter.field)
        return Opened(screen: screen, field: field, element: try XCTUnwrap(field.element))
    }

    private func width(_ text: String, in opened: Opened) -> Double {
        Double(opened.screen.type.line(text, TokenList.face(opened.element, opened.screen.type.palette), Ink(0, 0, 0)).size.width)
    }

    func testALongTextShowsThePrefixAtItsStartAndTheSuffixAtItsEnd() throws {
        let opened = try open(botName, name: "a_long_name_for_a_field", width: 90)
        func shown() -> ClosedRange<Double> {
            opened.screen.frame(size, scale: 1, time: 0)
            let left = opened.field.shift
            return left...left + Double(opened.layout.area.width)
        }
        let end = width("@a_long_name_for_a_fieldbot", in: opened)
        XCTAssertGreaterThan(end, Double(opened.layout.area.width))
        opened.press("end")
        XCTAssertTrue(shown().contains(end))
        opened.press("home")
        XCTAssertEqual(shown().lowerBound, 0)
        XCTAssertLessThanOrEqual(opened.layout.caret(0).maxX, opened.layout.area.maxX)
    }
}
