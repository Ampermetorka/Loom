#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import PlatformWindows
import WinSDK
import XCTest
@testable import WindowsClipboard

final class ResourceTests: XCTestCase {
    func testThePlatformReportsTheBatteryAgainAfterTheLastObserverLeft() throws {
        var status = SYSTEM_POWER_STATUS()
        XCTAssertTrue(GetSystemPowerStatus(&status))
        try XCTSkipIf(status.BatteryFlag == 255, "Windows doesn't know the battery")
        for name in ["first", "again"] {
            let reported = expectation(description: name)
            let observation = WindowsPlatform(FakeOwner()).power.observeBattery(on: .main) {
                XCTAssertTrue(Thread.isMainThread)
                XCTAssertEqual($0.percent, status.BatteryFlag & 128 == 0 ? Int(status.BatteryLifePercent) : nil)
                reported.fulfill()
            }
            wait(for: [reported], timeout: 10)
            observation.cancel()
        }
    }

    func testAWatchStartsWithTheFirstObserverAndStopsWithTheLast() {
        var steps: [String] = []
        let observers = HostObservers(start: { steps.append("start") }, stop: { steps.append("stop") })
        let first = observers.add { steps.append("first") }
        let second = observers.add { steps.append("second") }
        first.cancel()
        first.cancel()
        observers.notify()
        second.cancel()
        observers.notify()
        observers.add {}.cancel()
        XCTAssertEqual(steps, ["start", "second", "stop", "start", "stop"])
    }

    func testThePlatformReadsTheMemoryOfWindows() {
        XCTAssertTrue(WindowsPlatform(FakeOwner()).memoryPressure is HostMemory)
        let read = expectation(description: "read")
        let readings = HostMemory.levels.add { _ in read.fulfill() }
        wait(for: [read], timeout: 5)
        readings.cancel()
    }

    func testWindowsListsTheProgramWhileItKeepsTheDisplayOn() throws {
        let application = WindowsApplication(host: WindowsHostApplication(base: Platform.current.application, makeStatusItem: nil, appearance: nil),
                                             displayAwake: WindowsDisplayAwake { _ in HostAwake() })
        let name = ProcessInfo.processInfo.processName
        let existing = try powerRequests()
        XCTAssertFalse(existing.contains(name))
        let requests = try ["video", "call"].map { try XCTUnwrap(application.keepDisplayAwake(reason: $0)) }
        requests[0].cancel()
        let listed = try powerRequests()
        XCTAssertTrue(listed.contains(name), listed)
        requests[1].cancel()
        let left = try powerRequests()
        XCTAssertFalse(left.contains(name), left)
    }

    private func powerRequests() throws -> String {
        let process = Process(), output = Pipe()
        process.executableURL = URL(fileURLWithPath: #"C:\Windows\System32\powercfg.exe"#)
        process.arguments = ["/requests"]
        process.standardOutput = output
        try process.run()
        let text = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        process.waitUntilExit()
        try XCTSkipUnless(process.terminationStatus == 0, "powercfg lists requests only for an administrator")
        return text
    }
}
#endif
