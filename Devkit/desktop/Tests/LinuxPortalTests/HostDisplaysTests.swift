import CLoomHost
import Foundation
import HostInput
import PlatformServices
import XCTest
@testable import LinuxPortal

final class HostDisplaysTests: XCTestCase {
    func testMonitorsOfTheRunningSession() throws {
        guard let expected = ProcessInfo.processInfo.environment["LOOM_MONITORS_SMOKE"] else { throw XCTSkip("LOOM_MONITORS_SMOKE is not set") }
        let screens = try XCTUnwrap(HostDisplays.connect())
        let found = screens.all.map { "\(Int($0.frame.minX)),\(Int($0.frame.minY)) \(Int($0.frame.width))x\(Int($0.frame.height)) @\($0.backingScaleFactor) \($0.maximumFramesPerSecond)" }
        XCTAssertEqual(found.sorted().joined(separator: " | "), expected)
        XCTAssertTrue(screens.all.contains(try XCTUnwrap(screens.main)))
    }

    func testTheApplicationNamesTheComputer() {
        let application = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: { 0 }).application
        XCTAssertFalse(application.deviceModelName.isEmpty)
        XCTAssertEqual(application.deviceModelName, HostText.read(loom_device_model))
    }
}
