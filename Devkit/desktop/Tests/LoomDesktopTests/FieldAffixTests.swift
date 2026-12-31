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
        let field: TypedField
        let element: Element

        var block: TextBlock { screen.fieldBlock(element) }
        var area: CGRect { CGRect(x: 10, y: 0, width: element.frame.width - 20, height: element.frame.height) }

        func caret(_ range: Range<Int>) throws -> CGRect {
            let origin = screen.window(element).apply(.zero)
            return try field.caret(range).offsetBy(dx: -origin.x, dy: -origin.y)
        }

        func caret(_ offset: Int) throws -> CGRect { try caret(offset..<offset) }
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
        let field = try XCTUnwrap(screen.typing)
        return Opened(screen: screen, field: field, element: try XCTUnwrap(field.element))
    }

    private func width(_ text: String, in opened: Opened) -> Double {
        Double(opened.screen.type.line(text, TokenList.face(opened.element, opened.screen.type.palette), Ink(0, 0, 0)).size.width)
    }

    func testALongTextShowsThePrefixAtItsStartAndTheSuffixAtItsEnd() throws {
        let opened = try open(botName, name: "a_long_name_for_a_field", width: 90)
        func shown() throws -> ClosedRange<Double> {
            opened.screen.frame(size, scale: 1, time: 0)
            let edit = opened.field.edit, before = width("@" + edit[0..<edit.caret], in: opened)
            let left = before - Double(try opened.caret(edit.caret).minX - opened.area.minX)
            return left...left + Double(opened.area.width)
        }
        let end = width("@a_long_name_for_a_fieldbot", in: opened)
        XCTAssertGreaterThan(end, Double(opened.area.width))
        opened.press("end")
        XCTAssertTrue(try shown().contains(end - 1))
        opened.press("home")
        XCTAssertEqual(try shown().lowerBound, 0, accuracy: 1)
        XCTAssertLessThanOrEqual(try opened.caret(0).maxX, opened.area.maxX)
    }
}
