#if os(Linux) || os(Windows)
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class RustHostedPointerTests: XCTestCase {
    func testTheRustPageTakesThePointerAndSwiftKeepsThePresses() throws {
        let was = RustHostedPage.isOn
        defer { RustHostedPage.isOn = was }
        let size = CGSize(width: 400, height: 300)
        let source = """
        state count = 0
        state other = 0
        on ping() { emit("check") }
        VStack(spacing: 0) {
            Text("\\(count) \\(other)").frame(width: 400, height: 60)
            Text("Press").frame(width: 400, height: 60).background(.gray).pressColor(.red).onTap { count += 1 }
            Text("Off").frame(width: 400, height: 60).pressColor(.red).disabled(true)
            Text("Row").frame(width: 400, height: 60).cursor("pointingHand").onTap { other += 1; emit("check") }
        }.frame(width: 400, height: 300, alignment: .top)
        """
        RustHostedPage.isOn = true
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        _ = try pictureData(screen, steps: [.click(200, 90), .wait(1), .click(200, 210), .wait(1)])
        XCTAssertTrue(screen.drawsRustPage)
        XCTAssertEqual(screen.runtime.value(of: "count"), .int(1))
        XCTAssertEqual(screen.runtime.value(of: "other"), .int(1))
        var direct: [Bool] = []
        screen.emitted = { [weak screen] _, _ in direct.append(screen?.runtime.isHandlingDirectInput == true); return true }
        screen.hostedPointer([[.int(0), .int(200), .int(210), .int(1)]], at: .zero, modifiers: 0)
        screen.hostedPointer([[.int(1), .int(200), .int(210), .null, .bool(false)]], at: .zero, modifiers: 0)
        XCTAssertTrue(screen.send("ping"))
        XCTAssertEqual(direct, [true, false])
        XCTAssertFalse(screen.runtime.isHandlingDirectInput)
    }
}
#endif
