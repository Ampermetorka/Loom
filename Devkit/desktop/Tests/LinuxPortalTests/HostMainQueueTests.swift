import CLoomHost
import Foundation
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class HostMainQueueTests: XCTestCase {
    private let wake = HostMainQueue.wake
    private var kept: [Any] = []

    override func tearDown() { HostMainQueue.wake = wake }

    func testTheWindowWakesAfterTheWorkWasQueued() {
        var order: [String] = []
        let woken = expectation(description: "woken")
        HostMainQueue.wake = {
            DispatchQueue.main.async {
                order.append("woken")
                woken.fulfill()
            }
        }
        DispatchQueue.global().async { HostMainQueue.async { order.append("work") } }
        wait(for: [woken], timeout: 5)
        XCTAssertEqual(order, ["work", "woken"])
    }

    func testAnswersOfThePortalAndOfNotificationsWakeTheWindow() {
        let portal = ClosedPortal()
        let platform = LinuxPlatform(portal: portal, notifications: ClosedNotifications(), monitors: nil, idle: LinuxPlatform.systemIdleTime())
        let camera = PortalCapturePermissions(bus: ClosedPortal())
        assertWakes("file panel") { kept.append(platform.filePanels.open(PlatformOpenPanelRequest(), host: .modal) { _ in }) }
        assertWakes("location") { kept.append(platform.location.requestFix(accuracy: .street) { _ in }) }
        assertWakes("camera") { camera.request(.video) { _ in } }
        assertWakes("known permission") { camera.request(.audio) { _ in } }
        kept.append(platform.application.observeAppearance {})
        assertWakes("appearance") { portal.turnDark() }
        assertWakes("notifications") { platform.notifications.requestAuthorization { _ in } }
    }

    func testTheTrayAndMediaKeysWakeTheWindow() {
        let tray = HostStatusItem(), player = HostMediaControls()
        assertWakes("tray click") { tray.receive(2) }
        assertWakes("tray menu") { tray.receive(4, name: "open") }
        assertWakes("media key") { player.receive(LoomPlayerEvent(kind: .nextTrack, connection: 0, seconds: 0)) }
        assertWakes("media seek") { player.receive(LoomPlayerEvent(kind: .seek, connection: 0, seconds: 12)) }
    }

    func testPendingPortalRepliesAreAnsweredWhenBusDisconnects() throws {
        final class Collector: @unchecked Sendable {
            private let lock = NSLock()
            var values: [String] = []
            func append(_ value: String) { lock.withLock { values.append(value) } }
        }
        var sent: [UInt32] = []
        let bus = HostPortalBus(connected: true) { sent.append($0) }
        let answers = Collector()
        let shortcut = try XCTUnwrap(PortalShortcut(id: "talk", description: "Talk", preferredTrigger: nil))
        bus.send(PortalFileChooserRequest(open: PlatformOpenPanelRequest(), host: .modal, token: "open")) { answers.append($0 == nil ? "chooser:nil" : "chooser:ok") }
        bus.createSession(token: "loc", accuracy: 1) { answers.append($0 == nil ? "loc:nil" : "loc:ok") }
        bus.start(session: "/s", token: "start") { answers.append($0 == nil ? "start:nil" : "start:ok") }
        bus.inhibitIdle(token: "idle", reason: "Video") { answers.append($0 == nil ? "inhibit:nil" : "inhibit:ok") }
        bus.accessCamera(token: "cam") { answers.append($0 == nil ? "cam:nil" : "cam:ok") }
        bus.createSession(token: "sc", sessionToken: "ss") { answers.append($0 == nil ? "sc:nil" : "sc:ok") }
        bus.bind(session: "/s", shortcut: shortcut, parent: "", token: "bind") { answers.append($0 == nil ? "bind:nil" : "bind:ok") }
        bus.readNetworkStatus { answers.append($0 == nil ? "net:nil" : "net:ok") }
        bus.availableSourceTypes { answers.append($0 == nil ? "cast:nil" : "cast:ok") }
        bus.lookUpProxies(for: "https://example.org") {
            if case .failed = $0 { answers.append("proxy:failed") } else { answers.append("proxy:other") }
        }
        bus.read { answers.append($0 == nil ? "appearance:nil" : "appearance:ok") }

        XCTAssertEqual(sent.count, 11)
        XCTAssertEqual(bus.pendingReplyCount, 11)
        XCTAssertTrue(answers.values.isEmpty)

        var wakes = 0
        HostMainQueue.wake = { wakes += 1 }
        var lost = LoomPortalEvent()
        lost.kind = .lost
        bus.receive(lost)

        XCTAssertEqual(bus.pendingReplyCount, 0)
        XCTAssertEqual(answers.values.sorted(), [
            "appearance:nil", "bind:nil", "cam:nil", "cast:nil", "chooser:nil",
            "inhibit:nil", "loc:nil", "net:nil", "proxy:failed", "sc:nil", "start:nil",
        ])
        XCTAssertGreaterThan(wakes, 0)

        var lateAnswered = false
        bus.readNetworkStatus {
            XCTAssertNil($0)
            lateAnswered = true
        }
        XCTAssertTrue(lateAnswered)
        XCTAssertEqual(sent.count, 11)
        XCTAssertEqual(bus.pendingReplyCount, 0)
    }

    func testPendingNotificationRepliesAreAnsweredWhenBusDisconnects() {
        var sent: [UInt32] = []
        let bus = HostNotificationBus(connection: 1, connected: true) {
            sent.append($0)
            return true
        }
        var answers: [String] = []
        let call = DesktopNotificationCall(PlatformNotificationRequest(identifier: "1", title: "Hi", body: "Body"), reply: nil, capabilities: DesktopNotificationCapabilities([]))
        bus.capabilities { answers.append($0 == nil ? "caps:nil" : "caps:ok") }
        bus.isInhibited { answers.append($0 == nil ? "inhibited:nil" : "inhibited:ok") }
        bus.notify(call, replaces: 0) { answers.append($0 == nil ? "notify:nil" : "notify:ok") }

        XCTAssertEqual(sent.count, 3)
        XCTAssertEqual(bus.pendingReplyCount, 3)
        XCTAssertTrue(answers.isEmpty)

        var wakes = 0
        HostMainQueue.wake = { wakes += 1 }
        var lost = LoomNotificationEvent()
        lost.kind = .lost
        bus.receive(lost)

        XCTAssertEqual(bus.pendingReplyCount, 0)
        XCTAssertEqual(answers.sorted(), ["caps:nil", "inhibited:nil", "notify:nil"])
        XCTAssertGreaterThan(wakes, 0)

        var lateAnswered = false
        bus.capabilities {
            XCTAssertNil($0)
            lateAnswered = true
        }
        XCTAssertTrue(lateAnswered)
        XCTAssertEqual(sent.count, 3)
        XCTAssertEqual(bus.pendingReplyCount, 0)

        let failing = HostNotificationBus(connection: 0, connected: true)
        var failedImmediately = false
        failing.capabilities {
            XCTAssertNil($0)
            failedImmediately = true
        }
        XCTAssertTrue(failedImmediately)
        XCTAssertEqual(failing.pendingReplyCount, 0)
    }

    private func assertWakes(_ name: String, _ ask: () -> Void) {
        let woken = expectation(description: name)
        HostMainQueue.wake = { woken.fulfill() }
        ask()
        wait(for: [woken], timeout: 5)
    }
}

private final class ClosedPortal: PortalBus, PortalWorkspaceBus, PortalLocationBus, PortalInhibitBus, PortalCameraBus, PortalAppearanceBus, PortalMemoryBus, PortalNetworkBus, PortalProxyBus, @unchecked Sendable {
    let uniqueName = ":1.1"
    private var isDark = false
    private var changed: ((PortalAppearanceSignal) -> Void)?

    func turnDark() {
        isDark = true
        changed?(.changed)
    }
    func read(_ reply: @escaping (PortalAppearanceSnapshot?) -> Void) { reply(isDark ? PortalAppearanceSnapshot(colorScheme: 1) : nil) }
    func observe(_ handler: @escaping (PortalAppearanceSignal) -> Void) -> PlatformObservation {
        changed = handler
        return PlatformBlockObservation {}
    }

    func send(_ request: PortalFileChooserRequest, reply: @escaping (String?) -> Void) { reply(nil) }
    func createSession(token: String, accuracy: UInt32, reply: @escaping (String?) -> Void) { reply(nil) }
    func start(session: String, token: String, reply: @escaping (String?) -> Void) { reply(nil) }
    func inhibitIdle(token: String, reason: String, reply: @escaping (String?) -> Void) { reply(nil) }
    func accessCamera(token: String, reply: @escaping (String?) -> Void) { reply(nil) }
    func onResponse(handle: String, _ handler: @escaping (PortalFileChooserResponse) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func onResponse(handle: String, _ handler: @escaping (UInt32) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func onLocation(session: String, _ handler: @escaping (PortalLocationUpdate) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func onSessionClosed(session: String, _ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func close(handle: String) {}
    func close(session: String) {}
    func onLowMemoryWarning(_ handler: @escaping (UInt8) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func readNetworkStatus(_ reply: @escaping (PortalNetworkStatus?) -> Void) { reply(nil) }
    func onNetworkChange(_ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func lookUpProxies(for uri: String, _ reply: @escaping @Sendable (PortalProxyReply) -> Void) { reply(.failed) }
    func openURI(_ uri: String) -> Bool { false }
    func openFile(_ path: String) -> Bool { false }
    func openDirectory(containing path: String) {}
    func showItems(_ uris: [String]) -> Bool { false }
}

private final class ClosedNotifications: DesktopNotificationBus {
    func observe(_ handler: @escaping (DesktopNotificationSignal) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func capabilities(_ reply: @escaping ([String]?) -> Void) { reply(nil) }
    func notify(_ call: DesktopNotificationCall, replaces: UInt32, reply: @escaping (UInt32?) -> Void) { reply(nil) }
    func close(id: UInt32) {}
}
