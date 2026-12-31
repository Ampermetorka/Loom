@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SecretDotsTests: DesktopTextTestCase {
    private func open(_ text: String, _ modifiers: String = "", binding: String = ", text: $text", rightToLeft: Bool = false) throws -> (screen: Screen, field: TypedField) {
        let source = "state kind = \"\"\nstate text = \"\(text)\"\nVStack { TextField(\"Password\"\(binding)).secure()\(modifiers).id(\"password\").frame(width: 200) }"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 240, height: 100), state: [:], rightToLeft: rightToLeft)
        screen.frame(screen.size, scale: 1, time: 0)
        XCTAssertTrue(screen.focus(on: "password"))
        screen.frame(screen.size, scale: 1, time: 0)
        let field = try XCTUnwrap(screen.typing)
        return (screen, field)
    }

    func testTheCaretStandsBetweenDotsAndClicksReachIt() throws {
        for rightToLeft in [false, true] {
            let (screen, field) = try open("a👩‍👧b", rightToLeft: rightToLeft)
            let offsets = [0, 1, 6, 7], carets = try offsets.map(field.caret)
            for index in 0..<3 {
                let left = carets[index].minX, right = carets[index + 1].minX, midX = (left + right) / 2, step = right - left
                XCTAssertGreaterThan(step, 4)
                for (part, offset) in [(-0.25, offsets[index]), (0.25, offsets[index + 1])] {
                    screen.click(CGPoint(x: midX + step * CGFloat(part), y: carets[index].midY))
                    XCTAssertEqual(field.edit.caret, offset)
                }
            }
            let selected = try field.caret(0..<7)
            XCTAssertTrue(selected.minX <= carets[0].minX && selected.maxX >= carets[3].minX)
        }
    }

    func testEveryBackspaceTakesAWholeDotAndIsReportedAsDeleted() throws {
        for (hidden, presses) in [(true, 4), (false, 7)] {
            let (screen, field) = try open("", ".secure(\(hidden)).secretField(\"password\").onChange { kind = newValue.kind }", binding: "")
            screen.type("รหัสที่")
            XCTAssertEqual(screen.runtime.value(of: "kind"), "type")
            for left in (0..<presses).reversed() {
                screen.runtime.set("kind", "")
                screen.key("backspace", modifiers: 0)
                XCTAssertEqual(hidden ? field.edit.text.count : field.edit.length, left)
                XCTAssertEqual(screen.runtime.value(of: "kind"), "delete")
            }
            screen.runtime.set("kind", "")
            screen.key("backspace", modifiers: 0)
            XCTAssertEqual(screen.runtime.value(of: "kind"), "")
        }
    }

    func testALongPasswordWorksAtBothEnds() throws {
        let count = 10_000
        for rightToLeft in [false, true] {
            let (screen, field) = try open(String(repeating: "a", count: count), rightToLeft: rightToLeft)
            for (key, end, neighbor, part) in [("home", 0, 1, -0.25), ("end", count, count - 1, 0.25)] {
                screen.key(key, modifiers: 0)
                screen.frame(screen.size, scale: 1, time: 0)
                XCTAssertEqual(field.edit.caret, end)
                let caret = try field.caret(end), shown = try XCTUnwrap(screen.fieldFrame(field.session)).insetBy(dx: 10, dy: 0)
                XCTAssertTrue(caret.minX >= shown.minX && caret.maxX <= shown.maxX, "\(caret) \(shown)")
                let beside = try field.caret(neighbor)
                let midX = (caret.minX + beside.minX) / 2, step = abs(beside.minX - caret.minX)
                field.select(count / 2..<count / 2)
                screen.click(CGPoint(x: midX + step * CGFloat(part), y: caret.midY))
                XCTAssertEqual(field.edit.caret, end)
            }
        }
    }
}
