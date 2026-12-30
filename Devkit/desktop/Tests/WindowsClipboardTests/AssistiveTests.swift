#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows
import XCTest
@testable import WindowsClipboard

private final class InertSettings: WindowsSettingsSource {
    func currentSettings() -> WindowsSystemSettingsSnapshot { WindowsSystemSettingsSnapshot() }
    func observeChanges(_ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
}

final class AssistiveTests: XCTestCase {
    func testWindowsPlatformReportsScreenReaderChangesAndSanitizesAnnouncements() {
        var isRunning = false
        var spoken: [String] = []
        let reader = HostObservers()
        let source = HostAssistive(isRunning: { isRunning }, changes: reader) { spoken.append($0) }
        let appearance = WindowsAppearanceCenter(source: InertSettings(), deliver: { $0() })
        let accessibility = WindowsAccessibility(appearance: appearance, assistive: source, deliver: { $0() })

        var changes = 0
        let token = accessibility.observeAssistiveTechnology { changes += 1 }
        defer { token.cancel() }

        XCTAssertFalse(accessibility.voiceOverEnabled)
        accessibility.announce("Ignored while inactive")
        XCTAssertTrue(spoken.isEmpty)

        reader.notify()
        XCTAssertEqual(changes, 0)

        isRunning = true
        reader.notify()
        XCTAssertTrue(accessibility.voiceOverEnabled)
        XCTAssertEqual(changes, 1)

        reader.notify()
        XCTAssertEqual(changes, 1)

        accessibility.announce("   ")
        XCTAssertTrue(spoken.isEmpty)
        accessibility.announce("  Hello\0 world  ")
        XCTAssertEqual(spoken, ["Hello world"])

        isRunning = false
        reader.notify()
        XCTAssertFalse(accessibility.voiceOverEnabled)
        XCTAssertEqual(changes, 2)
    }

    func testPlatformWiresInjectedAssistiveSource() {
        var spoken: [String] = []
        let source = HostAssistive(isRunning: { true }, changes: HostObservers()) { spoken.append($0) }
        let appearance = WindowsAppearanceCenter(source: InertSettings(), deliver: { $0() })
        let platform = WindowsPlatform(FakeOwner(), appearance: appearance, assistive: source)
        XCTAssertTrue(platform.accessibility is WindowsAccessibility)
        XCTAssertTrue(platform.accessibility.voiceOverEnabled)
        platform.accessibility.announce("Connected")
        XCTAssertEqual(spoken, ["Connected"])
    }

    func testAnAnnouncementReachesTheApp() {
        let heard = expectation(description: "spoken")
        WindowsPlatform.speak = { if $0 == "Sent" { heard.fulfill() } }
        defer { WindowsPlatform.speak = { _ in } }
        HostAssistive().announce("Sent")
        wait(for: [heard], timeout: 5)
    }

    #if os(Windows)
    func testNativeHostAssistiveReadsAndObserves() {
        let host = HostAssistive()
        _ = host.currentAssistiveState()

        for _ in 0..<20 {
            let observation = host.observeChanges {}
            observation.cancel()
        }

        let fired = expectation(description: "assistive change")
        let observation = host.observeChanges { fired.fulfill() }
        HostAssistive.changed()
        wait(for: [fired], timeout: 5)
        observation.cancel()
    }
    #endif
}
#endif
