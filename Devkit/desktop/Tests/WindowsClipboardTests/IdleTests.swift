#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import WinSDK
import XCTest

final class IdleTests: XCTestCase {
    func testIdleTimeOfTheRunningSession() throws {
        guard ProcessInfo.processInfo.environment["LOOM_IDLE_SMOKE"] != nil else { throw XCTSkip("LOOM_IDLE_SMOKE is not set") }
        movePointer()
        XCTAssertLessThan(loom_idle_time(), 1)
        Thread.sleep(forTimeInterval: 2)
        XCTAssertEqual(loom_idle_time(), 2, accuracy: 0.8)
        movePointer()
        XCTAssertLessThan(loom_idle_time(), 1)
    }

    private func movePointer() {
        mouse_event(DWORD(MOUSEEVENTF_MOVE), 5, 5, 0, 0)
        Thread.sleep(forTimeInterval: 0.2)
    }
}
#endif
