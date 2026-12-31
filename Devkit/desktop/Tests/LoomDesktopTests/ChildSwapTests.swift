@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
@testable import LoomCore
import XCTest

final class ChildSwapTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 200, height: 120) }

    private func open(_ transition: String, old: String = "Rect().fill(.accent)", new: String = "Rect().fill(.card)") throws -> Screen {
        return try super.open("""
        state page = 0
        state first = ""
        state second = ""
        ZStack {
            ZStack { if page == 0 { \(old).frame(width: 80, height: 40).id("old") } else { \(new).frame(width: 80, height: 40).id("new") } }.contentTransition(\"\(transition)\").id("host")
        }
        """)
    }

    private func turn(_ screen: Screen, to page: Int, at time: Double) {
        screen.runtime.set("page", .int(page))
        screen.frame(size, scale: 1, time: time)
    }

    func testOnlyTheNewFieldReceivesInputDuringTheSwap() throws {
        let screen = try open("fade", old: #"TextField("Name", text: $first)"#, new: #"TextField("City", text: $second)"#)
        XCTAssertTrue(screen.focus(on: "old"))
        weak var field = screen.typing?.element
        XCTAssertNotNil(field)
        turn(screen, to: 1, at: 1)
        XCTAssertEqual(screen.hostedPage?.observe([.string("swappingChildren"), .string("host")])?.firstFlag, true)
        XCTAssertNil(field)
        XCTAssertNil(screen.typing)
        screen.type("x")
        XCTAssertTrue(screen.focus(on: "new"))
        screen.type("y")
        XCTAssertEqual(screen.runtime.value(of: "first")?.text, "")
        XCTAssertEqual(screen.runtime.value(of: "second")?.text, "y")
    }

    func testAFlippingCardIsDrawnWithDepth() throws {
        guard loom_glass_supported() else { return }
        let screen = try open("flip", new: "Image(\"new\")")
        func deep() throws -> Bool {
            let images = try XCTUnwrap(screen.hostedPage?.presentedArt())
            return images.last { $0.name == "new" }?.projected == true
        }
        turn(screen, to: 1, at: 1)
        XCTAssertFalse(try deep())
        for step in 1...3 {
            screen.frame(size, scale: 1, time: 1.2 + Double(step) * 0.05)
            XCTAssertTrue(try deep(), "\(step)")
        }
    }
}
