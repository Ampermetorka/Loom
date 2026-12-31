@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class AppearanceTests: ScreenTestCase {
    func testRootAppearsOnceAndCanCreateAnotherView() throws {
        let screen = try make("""
        state ready = false
        VStack {
            if ready { Text("Loaded").onAppear { emit("child") } }
        }.onAppear { emit("root"); ready = true }
        """)
        var events: [String] = []
        screen.hear { name, _ in events.append(name) }
        screen.frame(size, scale: 1, time: 0)
        XCTAssertEqual(events, ["root", "child"])
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(events, ["root", "child"])
    }
}
