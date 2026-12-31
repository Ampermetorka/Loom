#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import class LoomCore.LoomAlignedClock
import PlatformServices
import PlatformWindows
import WinSDK
import XCTest
@testable import WindowsClipboard

final class WorkspaceTests: XCTestCase {
    private var workspace: PlatformWorkspace { WindowsPlatform(FakeOwner()).workspace }

    private func file(_ name: String) throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("loom-\(UUID().uuidString)-\(name)")
        try Data(name.utf8).write(to: url)
        return url
    }

    private func recycle(_ urls: [URL]) -> (moved: [URL: URL], error: Error?) {
        var result: (moved: [URL: URL], error: Error?) = ([:], nil)
        let done = expectation(description: "recycled")
        workspace.recycle(urls) { moved, error in
            XCTAssertTrue(Thread.isMainThread)
            result = (moved, error)
            done.fulfill()
        }
        wait(for: [done], timeout: 20)
        return result
    }

    func testRecycledFilesMoveToTheRecycleBin() throws {
        let files = [try file("a #1.txt"), try file("東京.txt")]
        let result = recycle(files + files)
        XCTAssertNil(result.error)
        XCTAssertEqual(Set(result.moved.keys), Set(files))
        for (from, to) in result.moved {
            XCTAssertFalse(FileManager.default.fileExists(atPath: from.path))
            XCTAssertTrue(from.lastPathComponent.hasSuffix(try String(contentsOf: to, encoding: .utf8)))
            try FileManager.default.removeItem(at: to)
            let record = to.lastPathComponent.replacingOccurrences(of: "$R", with: "$I")
            try FileManager.default.removeItem(at: to.deletingLastPathComponent().appendingPathComponent(record))
        }
    }

    func testAFileThatIsNotThereIsAnError() throws {
        let result = recycle([URL(fileURLWithPath: #"C:\loom-missing\file.txt"#)])
        XCTAssertEqual(result.error as? WindowsWorkspaceError, .recycleFailed)
        XCTAssertTrue(result.moved.isEmpty)
    }

    func testMissingFilesAndOtherSchemesDoNotOpen() {
        XCTAssertFalse(workspace.openFile(#"C:\loom-missing\file.txt"#))
        XCTAssertFalse(workspace.open(URL(fileURLWithPath: #"C:\loom-missing\file.txt"#)))
        XCTAssertFalse(workspace.open(URL(string: "file://localhost/C$/Windows/win.ini")!))
        XCTAssertFalse(workspace.open(URL(string: "loom-unknown:value")!))
    }

    func testTheRegistryKeepsWhatIsWritten() {
        let registry = HostRegistry(), key = "Software\\Loom-" + UUID().uuidString, shell = key + "\\shell"
        let command = #""C:\Телеграм 1\App.exe" -- "%1""#, variable = Array(#"%TEMP%\a.exe"#.utf16) + [0]
        defer { XCTAssertEqual(RegDeleteTreeW(HKEY_CURRENT_USER, Array(key.utf16) + [0]), ERROR_SUCCESS) }
        XCTAssertNil(registry.string("", inUserKey: shell))
        for (name, value) in ["": command, "URL Protocol": "", "long": String(repeating: "a", count: 5_000)] {
            XCTAssertTrue(registry.setString(value, for: name, inUserKey: shell), name)
        }
        XCTAssertEqual(["", "URL Protocol", "long", "other"].map { registry.string($0, inUserKey: shell) }, [command, "", "", nil])
        XCTAssertEqual(RegSetKeyValueW(HKEY_CURRENT_USER, Array(key.utf16) + [0], nil, DWORD(REG_EXPAND_SZ), variable, DWORD(variable.count * 2)), ERROR_SUCCESS)
        XCTAssertEqual(registry.string("", inUserKey: key), #"%TEMP%\a.exe"#)
        XCTAssertFalse(registry.hasPackageIdentity)
    }

    func testTheDefaultBrowserIsOnlyKnownForWebLinks() {
        XCTAssertNotNil(workspace.urlForApplication(toOpen: URL(string: "https://telegram.org")!))
        XCTAssertNil(HostShell().defaultProgID(forURLScheme: "loom-unknown"))
    }

    func testWaitingWindowsMessagesDoNotHoldBackBlocksForTheMainThread() {
        var ran = false
        for _ in 0..<3 { XCTAssertTrue(PostThreadMessageW(GetCurrentThreadId(), UINT(WM_NULL), 0, 0)) }
        DispatchQueue.main.async { ran = true }
        WindowsPlatform.drain()
        XCTAssertTrue(ran)
    }

    func testSleepAndWakeReachTheObserversOnTheMainThread() {
        let workspace = self.workspace
        var events: [String] = []
        let woke = expectation(description: "wake")
        let clock = NotificationCenter.default.addObserver(forName: LoomAlignedClock.clockDidChange, object: nil, queue: nil) { _ in events.append("clock") }
        defer { NotificationCenter.default.removeObserver(clock) }
        let sleep = workspace.observe(.willSleep) { events.append("sleep") }
        let wake = workspace.observe(.didWake) {
            XCTAssertTrue(Thread.isMainThread)
            events.append("wake")
            woke.fulfill()
        }
        let bus = HostSessionBus.shared
        for asleep in [true, false] { bus.receive(0, id: bus.lastID, on: asleep, delay: 0) }
        wait(for: [woke], timeout: 10)
        XCTAssertEqual(events.filter { $0 != "clock" }, ["sleep", "wake"])
        XCTAssertEqual(events.filter { $0 == "clock" }.count, 1)
        sleep.cancel()
        wake.cancel()
    }

    private func sessionWindow() -> HWND? {
        var window: HWND?, process: DWORD = 0
        let end = Date().addingTimeInterval(10)
        repeat {
            window = FindWindowExW(nil, window, Array("LoomSessionWatch".utf16) + [0], nil)
            GetWindowThreadProcessId(window, &process)
            if window == nil { Thread.sleep(forTimeInterval: 0.01) }
        } while (window == nil || process != GetCurrentProcessId()) && Date() < end
        for _ in 0..<3 { SendMessageW(window, UINT(WM_NULL), 0, 0) }
        return window
    }

    @discardableResult private func change(_ window: HWND, _ codes: [WPARAM]) -> [WindowsSessionSignal] {
        let lock = NSLock(), end = Date().addingTimeInterval(10)
        var signals: [WindowsSessionSignal] = []
        let observation = HostSessionEvents().observe { signal, _ in
            if signal != .displayPower(on: true) { lock.withLock { signals.append(signal) } }
        }
        defer { observation.cancel() }
        for code in codes { SendMessageW(window, UINT(WM_WTSSESSION_CHANGE), code, 0) }
        while lock.withLock({ signals.count }) < codes.count, Date() < end { Thread.sleep(forTimeInterval: 0.01) }
        return lock.withLock { signals }
    }

    func testTheSignalsOfTheSessionArriveInOrder() throws {
        let workspace = self.workspace, window = try XCTUnwrap(sessionWindow())
        XCTAssertEqual(change(window, [7, 7, 4, 3, 8]), [.sessionLocked(true), .sessionLocked(true), .sessionConnected(false), .sessionConnected(true), .sessionLocked(false)])
        withExtendedLifetime(workspace) {}
    }

    func testALockedScreenAndRemoteDesktopReachTheWorkspaceOnce() throws {
        let workspace = self.workspace, window = try XCTUnwrap(sessionWindow())
        var seen: [String] = []
        let names: [(PlatformWorkspaceEvent, String)] = [
            (.screenDidLock, "lock"), (.screenDidUnlock, "unlock"), (.sessionDidResignActive, "leave"), (.sessionDidBecomeActive, "return"),
        ]
        func events(after codes: [WPARAM]) -> [String] {
            change(window, codes)
            let delivered = expectation(description: "delivered")
            DispatchQueue.main.async { delivered.fulfill() }
            wait(for: [delivered], timeout: 10)
            defer { seen = [] }
            return seen
        }
        let observations = names.map { event, name in
            workspace.observe(event) {
                XCTAssertTrue(Thread.isMainThread)
                seen.append(name)
            }
        }
        defer { observations.forEach { $0.cancel() } }
        _ = events(after: [1, 8])
        XCTAssertEqual(events(after: [7, 7]), ["lock", "leave"])
        XCTAssertEqual(events(after: [4, 3]), [])
        XCTAssertEqual(events(after: [8]), ["unlock", "return"])
        XCTAssertEqual(events(after: [4, 3]), ["leave", "return"])
    }
}
#endif
