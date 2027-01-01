import CLoomHost
import Foundation
import PlatformServices
import XCTest
@testable import LinuxPortal

final class LauncherTests: XCTestCase {
    func testTheLabelReachesTheLauncherAndTheInstalledApplication() {
        let saved = Platform.current, base = saved.application
        defer {
            Platform.install(saved)
            base.dockBadgeLabel = nil
        }
        var labels: [String?] = []
        Platform.install(LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: { 0 }, control: HostWindowControl(watch: { _ in }, quit: {}, badge: { labels.append($0) })))
        let application = Platform.current.application
        application.dockBadgeLabel = "2"
        XCTAssertTrue(LinuxPlatform.run {
            for label in ["3", "3", "12", "new", nil, "7"] { application.dockBadgeLabel = label }
            XCTAssertEqual(application.dockBadgeLabel, base.dockBadgeLabel)
            application.terminate()
            application.dockBadgeLabel = "8"
            return true
        })
        XCTAssertEqual(labels, ["2", "2", "3", "12", "new", nil, "7", nil])
    }

    func testTheApplicationIsIdentifiedByItsDesktopFile() {
        XCTAssertEqual(HostFiles.text(loom_host_identify()), "telegram")
    }

    func testTheCountOnTheSessionBus() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_LAUNCHER_SMOKE"] == "1")
        XCTAssertTrue(LinuxPlatform.install())
        let application = Platform.current.application
        XCTAssertTrue(LinuxPlatform.run {
            for label in ["3", "120", nil, "5"] {
                application.dockBadgeLabel = label
                Thread.sleep(forTimeInterval: 0.3)
            }
            Thread.sleep(forTimeInterval: 3)
            return true
        })
    }
}
