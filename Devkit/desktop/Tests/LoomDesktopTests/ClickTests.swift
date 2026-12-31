@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class ClickTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 200, height: 100) }
    override var holdsClock: Bool { true }
    private let point = CGPoint(x: 100, y: 50), beside = CGPoint(x: 5, y: 5)

    private func down(_ screen: Screen, _ p: CGPoint, clicks: Int = 1, modifiers: UInt32 = 0) { screen.down(p, button: 0, clicks: clicks, modifiers: modifiers) }
    private func up(_ screen: Screen, _ p: CGPoint, clicks: Int = 1, modifiers: UInt32 = 0) { screen.up(p, button: 0, clicks: clicks, modifiers: modifiers) }

    func testAFieldUnderSelectableTextTakesThePress() throws {
        for (field, focused) in [("TextField(\"Name\")", true), ("SearchField(\"Find\")", true), ("SearchField(\"Find\").disabled(true)", false)] {
            let screen = try open("""
            ZStack {
                Rect().frame(width: 200, height: 100).onTap { emit("behind") }
                \(field).id("field").frame(width: 200, height: 100)
                Text("Readable text").selectable()
            }
            """)
            for clicks in 1...2 {
                down(screen, point, clicks: clicks)
                up(screen, point, clicks: clicks)
            }
            XCTAssertEqual((screen.rustFieldElement)?.style.id == "field", focused, field)
            XCTAssertNil(screen.selectedText, field)
            XCTAssertEqual(events, [], field)
        }
    }

    private let controls: [(source: String, x: CGFloat)] = [
        ("SearchField(\"Find\")", 60), ("TokenField(\"To\", text: $text, tokens: [])", 60), ("ColorPicker(color: \"#ff0000\").onChange { emit(\"color\") }", 60),
        ("TimePicker(time: [\"hours\": 9, \"minutes\": 5])", 160), ("CodeField(count: 2)", 60), ("KeyEntry(text: \"12\", selection: [0, 0]).onChange { emit(\"entry\") }", 60),
    ]
    private let button = "Rect().fill(\"#336699\").frame(width: 200, height: 100).onTap { emit(\"button\") }"

    private func covering(_ control: String, _ cover: String) throws -> Screen {
        prepareDesktopText()
        return try open("state text = \"\"\nZStack { \(control).frame(width: 200, height: 100)\n\(cover) }")
    }

    private func click(_ screen: Screen, x: CGFloat) -> (events: [String], isFocused: Bool) {
        let p = CGPoint(x: x, y: 50)
        events = []
        down(screen, p)
        up(screen, p)
        return (events, screen.painter.field != nil || screen.isRustTyping)
    }

    func testOtherViewsLeaveThePressToTheControlUnderThem() throws {
        for (control, x) in controls {
            for cover in [button, button + ".aboveNatives().hitThrough()", button + ".opacity(0).aboveNatives()", "HStack { Spacer() }.frame(width: 200, height: 100).aboveNatives()"] {
                let result = try click(covering(control, cover), x: x)
                XCTAssertFalse(result.events.contains("button"), control + cover)
                XCTAssertTrue(result.isFocused || !result.events.isEmpty, control + cover)
            }
        }
    }

    func testAFieldInsideAViewAboveNativesTakesItsPress() throws {
        for content in ["SearchField(\"Name\").id(\"inside\").frame(width: 200, height: 100)", "Rect().frame(width: 200, height: 80); TextField(\"Name\").id(\"inside\").frame(width: 200, height: 20)"] {
            let screen = try covering("SearchField(\"Find\")", "VStack(spacing: 0) { \(content) }.background(\"#336699\").aboveNatives()")
            XCTAssertTrue(click(screen, x: 60).isFocused, content)
            XCTAssertEqual((screen.rustFieldElement)?.style.id, "inside", content)
        }
    }

    func testALabelInAViewAboveNativesLeavesThePressToItsOwnField() throws {
        for field in ["TextField(\"\")", "SearchField(\"\")"] {
            let screen = try covering("SearchField(\"Find\")", "ZStack { \(field).id(\"inside\").frame(width: 200, height: 100); Text(\"Name\").frame(width: 200, height: 100) }.background(\"#336699\").aboveNatives()")
            XCTAssertTrue(click(screen, x: 60).isFocused, field)
            XCTAssertEqual((screen.rustFieldElement)?.style.id, "inside", field)
        }
    }

    func testARightClickAboveNativesDoesNotOpenTheMenuOfTheFieldUnderIt() throws {
        for (cover, opens) in [(button, true), (button + ".aboveNatives()", false)] {
            let screen = try covering("SearchField(\"Find\")", cover)
            screen.click(point, button: 1)
            XCTAssertEqual(screen.painter.menu != nil, opens, cover)
            XCTAssertEqual(screen.typing != nil, opens, cover)
        }
    }
}
