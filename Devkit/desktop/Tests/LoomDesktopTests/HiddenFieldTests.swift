@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class HiddenFieldTests: DesktopTextTestCase {
    private let ways = ["click", "app"]
    private let secure = [(".secure(hidden)", ", text: $word"), (".secure(hidden)", "")]
    private let role = [(".secretField(hidden ? \"key\" : \"\")", ""), (".secretField(hidden ? \"key\" : \"\").secure(hidden)", "")]

    private func page(_ modifiers: String, _ binding: String, _ way: String) throws -> Screen {
        let screen = try open("state hidden = false\nstate word = \"\"\nVStack { TextField(\"Input\"\(binding))\(modifiers).id(\"field\").fillWidth(); TextField(\"Other\").id(\"other\").fillWidth() }")
        let e = try element(screen, "field")
        if way == "click" { screen.click(screen.window(e).apply(CGPoint(x: 30, y: e.frame.height / 2))) } else { XCTAssertTrue(screen.focus(on: "field")) }
        draw(screen)
        type("open", screen)
        return screen
    }

    private func draw(_ screen: Screen) { for _ in 0..<2 { screen.frame(size, scale: 1, time: 0) } }

    private func type(_ text: String, _ screen: Screen) {
        for letter in text { screen.type(String(letter)) }
        draw(screen)
    }

    private func hide(_ hidden: Bool, _ screen: Screen) {
        screen.runtime.set("hidden", .bool(hidden))
        draw(screen)
    }

    private func length(_ screen: Screen) -> Int { screen.accessNodes().first?.value.count ?? -1 }

    private func assertTellsNothing(_ screen: Screen, _ name: String, line: UInt = #line) {
        XCTAssertEqual(length(screen), 0, name, line: line)
        XCTAssertEqual(screen.activeEditor?.text ?? "", "", name, line: line)
        XCTAssertTrue(screen.text("field").isEmpty, name, line: line)
    }

    func testATextStaysWhenItsFieldIsHiddenAndShownAgain() throws {
        for (modifiers, binding) in secure {
            for way in ways {
                let screen = try page(modifiers, binding, way), name = "\(modifiers) \(binding) \(way)"
                XCTAssertEqual(length(screen), 4, name)
                hide(true, screen)
                assertTellsNothing(screen, name)
                type("xy", screen)
                assertTellsNothing(screen, name)
                for hidden in [false, true, false] {
                    hide(hidden, screen)
                    if hidden { assertTellsNothing(screen, name) } else { XCTAssertEqual(length(screen), 6, name) }
                }
            }
        }
    }

    func testUndoAfterHidingTellsNothing() throws {
        for (modifiers, binding) in secure + role {
            for way in ways {
                let screen = try page(modifiers, binding, way), name = "\(modifiers) \(binding) \(way)"
                hide(true, screen)
                for modifiers: UInt32 in [18, 18, 19] {
                    screen.key("z", modifiers: modifiers)
                    draw(screen)
                    assertTellsNothing(screen, name)
                }
            }
        }
    }

    func testAHiddenFieldKeepsItsTextWithoutTheFocus() throws {
        for (modifiers, binding) in secure {
            for way in ways {
                let screen = try page(modifiers, binding, way), name = "\(modifiers) \(binding) \(way)"
                hide(true, screen)
                XCTAssertTrue(screen.focus(on: "other"))
                draw(screen)
                assertTellsNothing(screen, name)
                hide(false, screen)
                XCTAssertEqual(length(screen), 4, name)
            }
        }
    }

    func testAFieldThatTurnsSecretKeepsItsTextToItselfAndIsEmptyWhenItTurnsOpen() throws {
        for (modifiers, binding) in role {
            for way in ways {
                let screen = try page(modifiers, binding, way), name = "\(modifiers) \(way)"
                hide(true, screen)
                assertTellsNothing(screen, name)
                XCTAssertEqual(screen.hostedPage?.secretText("key")?.count, 4, name)
                hide(false, screen)
                XCTAssertEqual(length(screen), 0, name)
                XCTAssertNil(screen.hostedPage?.secretText("key"), name)
                hide(true, screen)
                XCTAssertEqual(screen.hostedPage?.secretText("key")?.count, 0, name)
            }
        }
    }

    func testAPageThatClosesWhileItsFieldIsHiddenLeavesNothing() throws {
        for (modifiers, binding) in secure + role {
            for way in ways {
                let name = "\(modifiers) \(binding) \(way)"
                weak var closed: Screen?
                weak var texts: FieldTexts?
                func visit() throws {
                    let screen = try page(modifiers, binding, way)
                    (closed, texts) = (screen, screen.painter.texts)
                    hide(true, screen)
                    screen.unfocus()
                }
                try visit()
                XCTAssertNil(closed, name)
                XCTAssertNil(texts, name)
                let next = try page(modifiers, binding, way)
                XCTAssertEqual(length(next), 4, name)
            }
        }
    }
}
