import LoomCompiler
import LoomCore
import XCTest

final class ToggleChoiceTests: XCTestCase {
    private func open(_ toggle: String) throws -> LoomRustSession {
        let runtime = LoomRustSession(document: try LoomCompiler.compile("state on = false\nstate busy = false\n\(toggle)"))
        _ = runtime.flush()
        XCTAssertEqual(runtime.root.kind, .toggle)
        return runtime
    }

    func testAControlledOrDisabledSwitchKeepsNoChoice() throws {
        let plain = try open("Toggle(value: on)"), off = try open("Toggle(value: on).disabled(true)"), controlled = try open("Toggle(value: on).controlled()")
        XCTAssertTrue(LoomToggleChoice.isKept(by: plain.root, in: plain.root))
        XCTAssertFalse(LoomToggleChoice.isKept(by: plain.root, in: off.root))
        XCTAssertFalse(LoomToggleChoice.isKept(by: off.root, in: plain.root))
        XCTAssertFalse(LoomToggleChoice.isKept(by: controlled.root, in: plain.root))
    }
}
