import Foundation
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class HostStatusBusTests: XCTestCase {
    private let wake = HostMainQueue.wake

    override func setUp() {
        HostMainQueue.wake = {}
    }

    override func tearDown() {
        HostStatusBus.current?.receive(5)
        HostStatusBus.calls.sync {}
        HostMainQueue.wake = wake
    }

    func testStaleClosedDoesNotClearNewerSingleton() throws {
        let first = try XCTUnwrap(HostStatusBus.connect(using: { true }))
        XCTAssertTrue(HostStatusBus.current === first)

        first.receive(5)
        XCTAssertNil(HostStatusBus.current)

        let second = try XCTUnwrap(HostStatusBus.connect(using: { true }))
        XCTAssertFalse(first === second)
        XCTAssertTrue(HostStatusBus.current === second)

        first.receive(5)
        XCTAssertTrue(HostStatusBus.current === second)

        let reconnected = try XCTUnwrap(HostStatusBus.connect(using: { true }))
        XCTAssertTrue(reconnected === second)
    }

    func testStaleQueuedOperationsDoNotTouchNewerTray() throws {
        let lock = NSLock()
        var firstCalls: [String] = []
        var secondCalls: [String] = []
        var wakeCount = 0

        let first = try XCTUnwrap(HostStatusBus.connect(using: { true }) {
            HostStatusBus(
                publishItem: { item, entries, _ in
                    lock.withLock {
                        firstCalls.append(contentsOf: entries.map { $0.separator ? "separator" : "command" })
                        firstCalls.append("publish:\(item.id)")
                    }
                },
                registerItem: {
                    lock.withLock { firstCalls.append("register") }
                    return true
                },
                withdrawItem: { lock.withLock { firstCalls.append("withdraw") } }
            )
        })

        let menu = [
            PlatformStatusMenuItem(id: "open", title: "Open"),
            PlatformStatusMenuItem.separator(id: "sep"),
        ]
        let firstItem = StatusNotifierItemDescriptor(id: "first", title: "First", iconName: nil, tooltip: "", menu: menu)
        let secondItem = StatusNotifierItemDescriptor(id: "second", title: "Second", iconName: nil, tooltip: "", menu: menu)

        let entered = DispatchSemaphore(value: 0)
        let release = DispatchSemaphore(value: 0)
        HostStatusBus.calls.async {
            entered.signal()
            release.wait()
        }
        entered.wait()

        let replied = expectation(description: "stale register replies false")
        var replyValue: Bool?
        first.register(firstItem) { accepted in
            replyValue = accepted
            replied.fulfill()
        }
        first.update(firstItem)
        first.remove()

        first.receive(5)
        XCTAssertNil(HostStatusBus.current)

        let second = try XCTUnwrap(HostStatusBus.connect(using: { true }) {
            HostStatusBus(
                publishItem: { item, entries, _ in
                    lock.withLock {
                        secondCalls.append(contentsOf: entries.map { $0.separator ? "separator" : "command" })
                        secondCalls.append("publish:\(item.id)")
                    }
                },
                registerItem: {
                    lock.withLock { secondCalls.append("register") }
                    return true
                },
                withdrawItem: { lock.withLock { secondCalls.append("withdraw") } }
            )
        })
        XCTAssertFalse(first === second)
        XCTAssertTrue(HostStatusBus.current === second)

        second.update(secondItem)
        XCTAssertTrue(lock.withLock { secondCalls.isEmpty })

        HostMainQueue.wake = { lock.withLock { wakeCount += 1 } }
        release.signal()
        HostStatusBus.calls.sync {}

        wait(for: [replied], timeout: 5)
        XCTAssertEqual(replyValue, false)
        XCTAssertGreaterThanOrEqual(lock.withLock { wakeCount }, 1)
        XCTAssertTrue(lock.withLock { firstCalls.isEmpty })
        XCTAssertEqual(lock.withLock { secondCalls }, ["command", "separator", "publish:second"])
    }

    private func drainMainQueue() {
        let drained = expectation(description: "drained")
        DispatchQueue.main.async { drained.fulfill() }
        wait(for: [drained], timeout: 5)
    }

    private func descriptor(_ menu: [PlatformStatusMenuItem]) -> StatusNotifierItemDescriptor {
        StatusNotifierItemDescriptor(id: "tray", title: "Tray", iconName: nil, tooltip: "", menu: menu)
    }

    func testPublishesNestedMenuAsOneBatch() throws {
        let name = "e\u{301}\0x"
        let child = PlatformStatusMenuItem(id: name, title: "M_ute", isEnabled: false, isChecked: true)
        let parent = PlatformStatusMenuItem(id: "parent", title: "Menu", children: [child, .separator])
        let accented = PlatformStatusMenuItem(id: "é", title: "a_\u{301}b_\u{fe0f}_\0_")
        let escaped = PlatformStatusMenuItem(id: "a\0b", title: "__\0_")
        let item = descriptor([parent, PlatformStatusMenuItem(id: "", title: ""), accented, escaped])
        let published = expectation(description: "one batch")
        published.assertForOverFulfill = true
        let bus = try XCTUnwrap(HostStatusBus.connect(using: { true }) {
            HostStatusBus(publishItem: { descriptor, entries, text in
                XCTAssertEqual(descriptor, item)
                XCTAssertEqual(entries.map(\.children), [2, 0, 0, 0, 0, 0])
                XCTAssertEqual(entries.map(\.separator), [false, false, true, false, false, false])
                XCTAssertEqual(entries.map(\.checked), [false, true, false, false, false, false])
                XCTAssertEqual(entries.map(\.enabled), [true, false, false, true, true, true])
                func bytes(_ start: Int, _ end: Int) -> [UInt8] { Array(text[start..<end]) }
                XCTAssertEqual(entries.map { bytes($0.name.start, $0.name.end) }, ["parent", name, "", "", accented.id, escaped.id].map { Array($0.utf8) })
                XCTAssertEqual(entries.map { bytes($0.key.start, $0.key.end) }, ["parent", "é\0x", "", "", accented.id, escaped.id].map { Array($0.utf8) })
                let labels = ["Menu", "M__ute", "", "", accented.title.replacingOccurrences(of: "_", with: "__"), "____\0__"]
                XCTAssertEqual(entries.map { bytes($0.label.start, $0.label.end) }, labels.map { Array($0.utf8) })
                XCTAssertEqual(entries.map { $0.name.start == $0.key.start }, [true, false, true, true, true, true])
                published.fulfill()
            })
        })
        bus.update(item)
        HostStatusBus.calls.sync {}
        wait(for: [published], timeout: 5)
    }

    func testMenuEventsKeepOriginalNames() throws {
        let bus = try XCTUnwrap(HostStatusBus.connect(using: { true }))
        var names: [[UInt8]] = []
        let token = bus.observe { event in
            XCTAssertTrue(Thread.isMainThread)
            guard case let .menuItem(name) = event else { return XCTFail("Expected a menu event") }
            names.append(Array(name.utf8))
        }
        defer { token.cancel() }
        let original = ["e\u{301}\0x", "", "old"]
        for name in original { bus.receive(4, name: name) }
        drainMainQueue()
        XCTAssertEqual(names, original.map { Array($0.utf8) })
    }
}
