import CLoomHost
import HostInput
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class LinuxPlatformTests: XCTestCase {
    func testServicesWithoutALinuxVersionComeFromTheInstalledPlatform() {
        let base = Platform.current
        let platform = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle())
        XCTAssertTrue(platform.mediaControls === base.mediaControls)
        XCTAssertTrue(platform.accessibility === base.accessibility)
        XCTAssertTrue(platform.capturePermissions === base.capturePermissions)
        XCTAssertTrue(platform.location === base.location)
        XCTAssertTrue(platform.userVerification === base.userVerification)
        XCTAssertTrue(platform.mapSnapshots === base.mapSnapshots)
        XCTAssertTrue(platform.formulaFonts === base.formulaFonts)
        XCTAssertEqual(platform.biometricsAvailable, base.biometricsAvailable)
        XCTAssertEqual(platform.distanceString(meters: 1_500), base.distanceString(meters: 1_500))
        let sound = PlatformAACEncoderConfiguration(outputSampleRate: 48_000, outputChannels: 2, bitRate: 128_000)
        XCTAssertEqual(platform.makeAACEncoder(sound) == nil, base.makeAACEncoder(sound) == nil)
        let video = PlatformH264EncoderConfiguration(width: 320, height: 240, frameRate: 30, keyFrameInterval: 30, bitRate: 500_000, timescale: 600)
        XCTAssertEqual(platform.makeH264Encoder(video) == nil, base.makeH264Encoder(video) == nil)
        let helper = IsolatedHelper(name: "helper", operations: [.echo])
        XCTAssertTrue(platform.isolatedService(helper) === base.isolatedService(helper))
    }

    func testTheInstalledPlatformReceivesTheFilmSettings() throws {
        final class Encoder: PlatformVideoEncoder {
            func start(on queue: DispatchQueue, cancelled: @escaping () -> Bool, next: @escaping () -> PlatformVideoEncodingFrame, completed: @escaping (Bool) -> Void) {}
            func cancel() {}
        }
        let base = Platform.current, encoder = Encoder(), output = FileManager.default.temporaryDirectory.appendingPathComponent("film.mp4")
        defer { Platform.install(base) }
        Platform.install(Platform.headless(videoEncoder: { settings in
            XCTAssertEqual(settings.output, output)
            XCTAssertEqual(settings.width, 128)
            XCTAssertEqual(settings.height, 96)
            XCTAssertEqual(settings.codec, .h264)
            XCTAssertEqual(settings.bitRate, 1_000_000)
            XCTAssertEqual(settings.keyFrameInterval, 3)
            return encoder
        }))
        Platform.install(LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle()))
        let film = try XCTUnwrap(PlatformVideoEncoderConfiguration(output: output, width: 128, height: 96, codec: .h264, bitRate: 1_000_000, keyFrameInterval: 3))
        XCTAssertTrue(Platform.current.makeVideoEncoder(film) === encoder)
    }

    func testTextIsMeasuredWithTheInstalledFonts() throws {
        let fonts = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle()).fonts
        XCTAssertTrue(fonts is LinuxFonts)
        let face = fonts.typeface(named: nil, size: 20)
        try XCTSkipIf(face.glyphCount == 0, "no known font is installed")
        XCTAssertLessThan(face.width(of: "ii"), face.width(of: "WW"))
        XCTAssertFalse(face.renders("\u{10FFFF}"))
    }

    func testTheUsageOfThisProcessComesFromTheKernel() throws {
        let usage = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle()).processUsage
        try XCTSkipUnless(FileManager.default.fileExists(atPath: "/proc/self/stat"))
        XCTAssertGreaterThan(try XCTUnwrap(usage.memoryBytes), 1 << 20)
        XCTAssertGreaterThanOrEqual(try XCTUnwrap(usage.cpuSeconds), 0)
    }

    func testTheApplicationMakesATrayItemOnTheBus() throws {
        let base = Platform.current.application, tray = Tray()
        let application = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), status: tray).application
        let item = try XCTUnwrap(application.makeStatusItem())
        item.setTooltip("2 unread")
        XCTAssertEqual(tray.shown?.title, "Telegram")
        XCTAssertEqual(tray.shown?.tooltip, "2 unread")
        item.remove()
        XCTAssertNil(tray.shown)
        application.dockBadgeLabel = "2"
        defer { base.dockBadgeLabel = nil }
        XCTAssertEqual(base.dockBadgeLabel, "2")
    }

    func testDisplayStaysAwakeThroughThePortal() throws {
        let bus = DesktopPortal(), base = Platform.current.application
        let application = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle(), awake: bus).application
        XCTAssertEqual(application.isRunning, base.isRunning)
        XCTAssertEqual(application.makeStatusItem() == nil, base.makeStatusItem() == nil)

        let request = try XCTUnwrap(application.keepDisplayAwake(reason: "Video Playing"))
        XCTAssertEqual(bus.reasons, ["Video Playing"])
        request.cancel()
        request.cancel()
        XCTAssertEqual(bus.closed, ["/request/1"])
    }

    func testACameraDenialNeverFallsThroughToTheDevice() throws {
        let bus = DesktopPortal()
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        XCTAssertTrue(platform.captureDevices is LinuxCaptureDevices)
        let session = try XCTUnwrap(platform.makeCameraSession(uniqueID: "missing"))
        var events: [PlatformCameraEvent] = []
        let denied = expectation(description: "permission denied")
        session.start { events.append($0); denied.fulfill() }
        XCTAssertTrue(events.isEmpty)
        bus.answer("/camera/1", 1)
        wait(for: [denied], timeout: 5)
        XCTAssertEqual(events, [.failed(.permissionDenied)])
        session.start { events.append($0) }
        XCTAssertEqual(events, [.failed(.permissionDenied), .failed(.permissionDenied)])
        XCTAssertEqual(bus.cameraTokens.count, 1)
    }

    func testACancelledCameraRequestDropsTheGrantAndResolvesTheDeviceOnRestart() throws {
        let bus = DesktopPortal()
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        let session = try XCTUnwrap(platform.makeCameraSession(uniqueID: "missing"))
        session.start { _ in XCTFail("stopped session") }
        session.stop()
        let removed = expectation(description: "device removed")
        session.start {
            XCTAssertEqual($0, .failed(.deviceRemoved))
            removed.fulfill()
        }
        bus.answer("/camera/1", 0)
        wait(for: [removed], timeout: 5)
        XCTAssertEqual(bus.cameraTokens.count, 1)
    }

    func testTheCameraIsAskedForThroughThePortal() {
        let bus = DesktopPortal()
        let permissions = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle()).capturePermissions
        XCTAssertEqual(permissions.status(of: .video), .undetermined)
        XCTAssertEqual(permissions.status(of: .audio), .granted)
        for (index, code) in [UInt32(1), 0].enumerated() {
            let answered = expectation(description: "answer \(code)")
            permissions.request(.video) {
                XCTAssertEqual($0, code == 0)
                answered.fulfill()
            }
            bus.answer("/camera/\(index + 1)", code)
            wait(for: [answered], timeout: 5)
            XCTAssertEqual(permissions.status(of: .video), code == 0 ? .granted : .denied)
        }
        XCTAssertEqual(Set(bus.cameraTokens).count, 2)
    }

    func testWithoutAPortalTheMicrophoneIsGrantedAndTheCameraAsksTheServiceUnderIt() {
        for camera in [PlatformPermissionStatus.granted, .denied] {
            let permissions = LinuxPlatform.capturePermissions(portal: nil, base: HeadlessCapturePermissions(statuses: [.video: camera]))
            for (device, status) in [(PlatformCaptureDevice.audio, PlatformPermissionStatus.granted), (.video, camera)] {
                XCTAssertEqual(permissions.status(of: device), status)
                let answered = expectation(description: "answer")
                permissions.request(device) {
                    XCTAssertEqual($0, status == .granted)
                    answered.fulfill()
                }
                wait(for: [answered], timeout: 5)
            }
        }
    }

    func testAWaylandSessionOffersTheOneSourceOfThePortalForSharingTheScreen() {
        let wayland = ["XDG_SESSION_TYPE": "wayland", "WAYLAND_DISPLAY": "wayland-0"]
        func sharing(_ types: UInt32?, _ environment: [String: String], bus: Bool = true) -> PlatformScreenSharing? {
            let cast = ScreenCast(types: types)
            return LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), screenCast: bus ? cast : nil, environment: environment).screenSharing
        }
        XCTAssertEqual(sharing(3, wayland)?.sources().map(\.id), ["desktop_capturer_pipewire"])
        XCTAssertEqual(sharing(1, wayland)?.sources().map(\.id), ["desktop_capturer_pipewire"])
        XCTAssertEqual(sharing(0, wayland)?.sources().map(\.id), [])
        XCTAssertEqual(sharing(nil, wayland)?.sources().map(\.id), [])
        XCTAssertNil(sharing(3, [:]), "no Wayland session")
        XCTAssertFalse(sharing(3, ["XDG_SESSION_TYPE": "x11", "DISPLAY": ":0"])?.sources().contains { $0.id == "desktop_capturer_pipewire" } ?? false, "an X11 session lists its own screens")
        XCTAssertNil(sharing(3, wayland, bus: false), "without the portal there is nothing to ask")
    }

    func testWhatTheServicesUnderThePlatformShareIsPassedOn() {
        let base = Platform.current
        let listed = ListedSharing()
        Platform.install(Platform.headless(screenSharing: listed))
        defer { Platform.install(base) }
        let wayland = ["XDG_SESSION_TYPE": "wayland", "WAYLAND_DISPLAY": "wayland-0"]
        XCTAssertTrue(LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), screenCast: ScreenCast(types: 3), environment: wayland).screenSharing === listed, "the list under it comes first, also in a Wayland session")
        XCTAssertTrue(LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), environment: [:]).screenSharing === listed)
    }

    func testMemoryWarningsOfThePortalReachTheMainQueueAndWakeTheWindow() {
        let bus = DesktopPortal(), wake = HostMainQueue.wake
        defer { HostMainQueue.wake = wake }
        let woken = expectation(description: "woken")
        woken.assertForOverFulfill = false
        HostMainQueue.wake = { woken.fulfill() }
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        let warned = expectation(description: "warned")
        warned.assertForOverFulfill = false
        let observation = platform.memoryPressure.observe(on: .main) { _ in
            XCTAssertTrue(Thread.isMainThread)
            warned.fulfill()
        }
        bus.warn?(255)
        wait(for: [woken, warned], timeout: 5)
        observation.cancel()
        XCTAssertNil(bus.warn)
    }

    func testACancelledObserverMissesAWarningThatIsOnItsWay() {
        let bus = DesktopPortal(), wake = HostMainQueue.wake
        defer { HostMainQueue.wake = wake }
        let woken = DispatchSemaphore(value: 0)
        HostMainQueue.wake = { woken.signal() }
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        let observation = platform.memoryPressure.observe(on: .main) { _ in XCTFail("cancelled") }
        bus.warn?(255)
        XCTAssertEqual(woken.wait(timeout: .now() + 5), .success)
        observation.cancel()
        settle()
    }

    func testNetworkPathFollowsThePortalUntilCancelled() throws {
        var asked: [UInt32] = []
        let bus = HostPortalBus(connected: true) { asked.append($0) }
        let platform: PlatformServicing = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle(), address: { nil })
        var paths: [PlatformNetworkPath] = []
        let observation = platform.network.observePath(on: .main) { path in
            XCTAssertTrue(Thread.isMainThread)
            paths.append(path)
        }
        let id = try XCTUnwrap(asked.first)
        bus.receive(reading(id, connected: true))
        settle()
        XCTAssertEqual(paths, [PlatformNetworkPath(isConnected: true, isMetered: false)])
        bus.receive(reading(id, connected: false, metered: true))
        settle()
        XCTAssertEqual(paths.last, PlatformNetworkPath(isConnected: false, isMetered: true))
        bus.receive(reading(id, connected: false, code: .max))
        settle()
        XCTAssertEqual(paths.last, .unknown)
        XCTAssertEqual(paths.count, 3)
        observation.cancel()
        bus.receive(reading(id, connected: true))
        settle()
        XCTAssertEqual(paths.count, 3)
        XCTAssertEqual(asked, [id])
    }

    func testAnotherNetworkIsReportedWhileThePortalStaysConnected() throws {
        var asked: [UInt32] = []
        let bus = HostPortalBus(connected: true) { asked.append($0) }
        let cable = Data([10, 0, 0, 2]), radio = Data([192, 168, 1, 7])
        var address: Data? = cable
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle(), address: { address })
        var paths: [PlatformNetworkPath] = []
        let observation = platform.network.observePath(on: .main) { paths.append($0) }
        let id = try XCTUnwrap(asked.first)
        bus.receive(reading(id, connected: true))
        settle()
        address = radio
        bus.receive(reading(id, connected: true))
        settle()
        XCTAssertEqual(paths, [cable, radio].map { PlatformNetworkPath(isConnected: true, isMetered: false, address: $0) })
        observation.cancel()
    }

    func testTheProxyOfTheSystemComesFromThePortal() {
        let bus = DesktopPortal()
        let platform: PlatformServicing = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        let answers: [(PortalProxyReply, SystemProxyResolution)] = [
            (.proxies(["socks5://10.0.0.1:1081", "direct://"]), .socks5(SystemProxyEndpoint(host: "10.0.0.1", port: 1081))),
            (.proxies(["direct://"]), .direct),
            (.proxies(["http://user:pass@proxy.example:3128", "direct://"]), .unavailable),
            (.proxies(["http://proxy.example:3128", "socks://user:pass@proxy.example"]), .socks5(SystemProxyEndpoint(host: "proxy.example", port: 1080))),
            (.proxies(["direct://", "socks://proxy.example"]), .direct),
            (.failed, .unavailable),
        ]
        for (reply, expected) in answers {
            bus.proxies = reply
            XCTAssertEqual(platform.systemProxy.resolve(host: "example.org"), expected)
        }
        XCTAssertEqual(bus.lookups, Array(repeating: "https://example.org:443/", count: answers.count))
    }

    func testAMissingResolverUsesTheLocalExceptionUntilThePortalStarts() {
        let bus = DesktopPortal()
        let service = LinuxSystemProxy(bus: bus, environment: {
            ["https_proxy": "socks5://proxy.example:1080", "no_proxy": "printer.local"]
        })
        XCTAssertEqual(service.resolve(host: "printer.local"), .direct)
        XCTAssertEqual(service.resolve(host: "example.org"), .socks5(SystemProxyEndpoint(host: "proxy.example", port: 1080)))
        bus.proxies = .proxies(["direct://"])
        XCTAssertEqual(service.resolve(host: "example.org"), .direct)
        bus.proxies = .failed
        XCTAssertEqual(service.resolve(host: "printer.local"), .unavailable)
    }

    func testWithoutAPortalTheProxyIsStillTheOneOfTheSystem() {
        XCTAssertTrue(LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle()).systemProxy is LinuxSystemProxy)
    }

    func testTheAddressComesFromTheRoutesOfTheSystem() {
        XCTAssertEqual(HostAddress.current(), HostAddress.current())
        XCTAssertTrue([nil, 16].contains(HostAddress.current()?.count))
    }

    func testAppearanceAndReducedMotionFollowThePortal() {
        let bus = DesktopPortal()
        bus.settings = PortalAppearanceSnapshot(colorScheme: 1, accentColor: PortalRGB(red: 0.25, green: 0.5, blue: 1), enableAnimations: false)
        let platform = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle())
        let application = platform.application, accessibility = platform.accessibility
        XCTAssertEqual(application.effectiveAppearance, .dark)
        XCTAssertEqual(application.accentColor?.red, 0.25)
        XCTAssertEqual(application.accentColor?.green, 0.5)
        XCTAssertEqual(application.accentColor?.blue, 1)
        XCTAssertTrue(accessibility.reduceMotion)

        var events: [String] = []
        let appearance = application.observeAppearance { events.append("appearance") }
        let motion = accessibility.observeDisplayOptions { events.append("motion") }
        bus.change(to: bus.settings)
        settle()
        XCTAssertEqual(events, [])

        bus.change(to: PortalAppearanceSnapshot(colorScheme: 2))
        settle()
        XCTAssertEqual(events.sorted(), ["appearance", "motion"])
        XCTAssertEqual(application.effectiveAppearance, .light)
        XCTAssertNil(application.accentColor)
        XCTAssertFalse(accessibility.reduceMotion)

        appearance.cancel()
        motion.cancel()
        bus.change(to: PortalAppearanceSnapshot(colorScheme: 1, enableAnimations: false))
        settle()
        XCTAssertEqual(events.sorted(), ["appearance", "motion"])
        XCTAssertEqual(application.effectiveAppearance, .dark)
        XCTAssertTrue(accessibility.reduceMotion)
    }

    func testTheScreenReaderIsReportedAndHearsAnnouncements() {
        for portal in [DesktopPortal(), nil] {
            var isRunning = true, spoken: [String] = []
            let changes = HostObservers(), assistive = HostAssistive(isRunning: { isRunning }, changes: changes) { spoken.append($0) }
            let accessibility = LinuxPlatform(portal: portal, notifications: nil, monitors: nil, idle: idle(), assistive: assistive).accessibility
            XCTAssertTrue(accessibility.voiceOverEnabled)
            accessibility.announce(" New message\n")
            XCTAssertEqual(spoken, ["New message"])

            var events: [String] = []
            let reader = accessibility.observeAssistiveTechnology { events.append("reader") }
            let display = accessibility.observeDisplayOptions { events.append("display") }
            isRunning = false
            let told = expectation(description: "told")
            DispatchQueue.global().async {
                changes.notify()
                told.fulfill()
            }
            wait(for: [told], timeout: 5)
            settle()
            XCTAssertEqual(events, ["reader"])
            XCTAssertFalse(accessibility.voiceOverEnabled)
            accessibility.announce("Nobody listens")
            XCTAssertEqual(spoken, ["New message"])
            reader.cancel()
            display.cancel()
        }
    }

    func testHighContrastReducesTransparency() {
        let bus = DesktopPortal()
        let accessibility = LinuxPlatform(portal: bus, notifications: nil, monitors: nil, idle: idle()).accessibility
        XCTAssertFalse(accessibility.reduceTransparency)
        XCTAssertFalse(accessibility.voiceOverEnabled)
        var changes = 0
        let observation = accessibility.observeDisplayOptions { changes += 1 }
        defer { observation.cancel() }
        bus.highContrast = true
        settle()
        XCTAssertTrue(accessibility.reduceTransparency)
        XCTAssertFalse(accessibility.reduceMotion)
        XCTAssertEqual(changes, 1)
        bus.highContrast = false
        settle()
        XCTAssertFalse(accessibility.reduceTransparency)
        XCTAssertEqual(changes, 2)
    }

    func testHostAppearanceSuppliesThemeAccentMotionAndContrast() {
        let bus = HostPortalBus(connected: true)
        var raw = LoomPortalAppearance(red: 0.25, green: 0.5, blue: 1, color_scheme: 1, has_accent: true, reduced_motion: true, high_contrast: false)
        let host = HostAppearance(read: { raw }, observe: bus.observeAppearance)
        let platform = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), appearance: host)
        let application = platform.application, accessibility = platform.accessibility
        XCTAssertEqual(application.effectiveAppearance, .dark)
        XCTAssertEqual(application.accentColor?.red, 0.25)
        XCTAssertEqual(application.accentColor?.green, 0.5)
        XCTAssertEqual(application.accentColor?.blue, 1)
        XCTAssertTrue(accessibility.reduceMotion)
        XCTAssertFalse(accessibility.reduceTransparency)

        var events: [String] = []
        let appearanceToken = application.observeAppearance { events.append("appearance") }
        let displayToken = accessibility.observeDisplayOptions { events.append("display") }
        defer { appearanceToken.cancel(); displayToken.cancel() }

        var changed = LoomPortalEvent()
        changed.kind = .appearanceChanged
        raw.high_contrast = true
        bus.receive(changed)
        settle()
        XCTAssertEqual(events, ["display"])
        XCTAssertTrue(accessibility.reduceTransparency)

        events = []
        raw.has_accent = false
        bus.receive(changed)
        settle()
        XCTAssertEqual(events, ["appearance"])
        XCTAssertNil(application.accentColor)

        events = []
        raw = LoomPortalAppearance(red: 0, green: 0, blue: 0, color_scheme: 2, has_accent: false, reduced_motion: false, high_contrast: false)
        bus.receive(changed)
        settle()
        XCTAssertEqual(events.sorted(), ["appearance", "display"])
        XCTAssertEqual(application.effectiveAppearance, .light)
        XCTAssertFalse(accessibility.reduceMotion)
        XCTAssertFalse(accessibility.reduceTransparency)
    }

    func testWithoutAPortalTheAppearanceComesFromTheInstalledPlatform() {
        let base = Platform.current
        let application = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), status: Tray()).application
        XCTAssertFalse(application === base.application)
        XCTAssertEqual(application.effectiveAppearance, base.application.effectiveAppearance)
        XCTAssertEqual(application.accentColor == nil, base.application.accentColor == nil)
    }

    func testWithoutAPortalTheInstalledPlatformKeepsTheDisplayAwake() {
        let application = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(), status: Tray()).application
        XCTAssertEqual(application.keepDisplayAwake(reason: "Video Playing") == nil, Platform.current.application.keepDisplayAwake(reason: "Video Playing") == nil)
    }

    func testIdleTimeComesFromTheReadings() {
        let platform = LinuxPlatform(portal: nil, notifications: nil, monitors: nil, idle: idle(mutter: 90_000))
        XCTAssertEqual(platform.input.idleTime, 90)
        XCTAssertEqual(platform.input.interactionIdleTime, 90)
    }

    func testEitherVariableMarksAWaylandSession() {
        XCTAssertTrue(LinuxPlatform.isWaylandSession(["XDG_SESSION_TYPE": "wayland"]))
        XCTAssertTrue(LinuxPlatform.isWaylandSession(["WAYLAND_DISPLAY": "wayland-0"]))
        XCTAssertFalse(LinuxPlatform.isWaylandSession(["XDG_SESSION_TYPE": "x11", "WAYLAND_DISPLAY": "", "DISPLAY": ":0"]))
        XCTAssertFalse(LinuxPlatform.isWaylandSession([:]))
    }

    func testTheWorkspaceReportsTheEventsOfTheSession() {
        let session = Session()
        let workspace = LinuxPlatform(portal: DesktopPortal(), notifications: nil, monitors: nil, idle: idle(), session: session).workspace
        var events: [PlatformWorkspaceEvent] = []
        let observations = PlatformWorkspaceEvent.allCases.map { event in workspace.observe(event) { events.append(event) } }
        session.send?(.locked(true)) {}
        settle()
        XCTAssertEqual(events, [.screenDidLock, .sessionDidResignActive])
        observations.forEach { $0.cancel() }
    }

    func testHostWorkspaceRoutesOpenRevealSettingsAndSessionEvents() throws {
        var opened: [String] = []
        var revealed: [String] = []
        var settings: [UInt32] = []
        var accept = true
        let session = Session()
        let host = HostWorkspace(
            base: Platform.headless().workspace,
            sessionEvents: DesktopSessionEvents(bus: session, deliver: { $0() }),
            deliver: { $0() },
            openTarget: { opened.append($0); return accept },
            revealPaths: { revealed.append($0) },
            openSettingsPage: { settings.append($0); return $0 < 3 }
        )
        let platform = LinuxPlatform(portal: HostPortalBus(connected: true), notifications: nil, monitors: nil, idle: idle(), workspaceHost: host)
        let workspace = platform.workspace
        XCTAssertTrue(workspace === host)

        let link = try XCTUnwrap(URL(string: "https://example.org/a%20b?q=1#c"))
        let file = URL(fileURLWithPath: "/tmp/example.txt")
        let second = URL(fileURLWithPath: "/tmp/second.txt")
        XCTAssertTrue(workspace.open(link))
        XCTAssertTrue(workspace.open(file))
        XCTAssertTrue(workspace.openFile("/tmp/example.txt"))
        XCTAssertEqual(opened, [link.absoluteString, "/tmp/example.txt", "/tmp/example.txt"])

        accept = false
        XCTAssertFalse(workspace.open(link))
        XCTAssertFalse(workspace.openFile("/tmp/example.txt"))

        opened = []
        XCTAssertFalse(workspace.openFile(""))
        XCTAssertFalse(workspace.openFile("a\0b"))
        for raw in ["javascript:alert(1)", "https:/missing", "file://remote/etc", "file:///etc%00x"] {
            XCTAssertFalse(workspace.open(try XCTUnwrap(URL(string: raw))), raw)
        }
        XCTAssertEqual(opened, [])

        let invalid = try ["javascript:alert(1)", "file://remote/etc", "file:///etc%00x"].map { try XCTUnwrap(URL(string: $0)) }
        workspace.activateFileViewerSelecting(invalid)
        XCTAssertEqual(revealed, [])
        workspace.activateFileViewerSelecting(invalid + [file, second])
        XCTAssertEqual(revealed, ["/tmp/example.txt\n/tmp/second.txt"])

        let pages: [PlatformSettingsPage] = [.notifications, .microphone, .camera, .speechRecognition, .sharing, .accessibility, .inputMonitoring, .storage]
        for (index, page) in pages.enumerated() {
            XCTAssertEqual(workspace.openSettings(page), index < 3)
        }
        XCTAssertEqual(settings, [0, 1, 2, 3, 4, 5, 6, 7])

        var events: [PlatformWorkspaceEvent] = []
        let observation = workspace.observe(.screenDidLock) { events.append(.screenDidLock) }
        session.send?(.locked(true)) {}
        XCTAssertEqual(events, [.screenDidLock])
        XCTAssertEqual(workspace.isScreenLocked, true)
        observation.cancel()

        let installed = LinuxPlatform(portal: HostPortalBus(connected: true), notifications: nil, monitors: nil, idle: idle())
        XCTAssertTrue(installed.workspace is HostWorkspace)
    }

    private final class Session: DesktopSessionBus {
        var send: ((DesktopSessionSignal, @escaping () -> Void) -> Void)?

        func observe(_ handler: @escaping (DesktopSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
            send = handler
            return PlatformBlockObservation {}
        }
    }

    private final class Tray: StatusNotifierBus {
        var shown: StatusNotifierItemDescriptor?

        func register(_ item: StatusNotifierItemDescriptor, reply: @escaping (Bool) -> Void) {
            shown = item
            reply(true)
        }
        func update(_ item: StatusNotifierItemDescriptor) { shown = item }
        func remove() { shown = nil }
        func observe(_ handler: @escaping (StatusNotifierEvent) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    }

    private final class ListedSharing: PlatformScreenSharing {
        func sources() -> [PlatformShareSource] { [] }
        func observeSources(_ handler: @escaping ([PlatformShareSource]) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
        func preview(of id: String, _ settings: PlatformSharePreviewSettings) -> PlatformSharePreview? { nil }
    }

    private final class ScreenCast: PortalScreenCastBus {
        let types: UInt32?
        init(types: UInt32?) { self.types = types }
        func availableSourceTypes(reply: @escaping (UInt32?) -> Void) { reply(types) }
    }

    private final class DesktopPortal: PortalBus, PortalWorkspaceBus, PortalLocationBus, PortalInhibitBus, PortalCameraBus, PortalAppearanceBus, PortalMemoryBus, PortalProxyBus, PortalContrastBus, @unchecked Sendable {
        var highContrast = false { didSet { contrastChanged?() } }
        private var contrastChanged: (() -> Void)?
        func observeContrast(_ handler: @escaping () -> Void) -> PlatformObservation {
            contrastChanged = handler
            return PlatformBlockObservation { [weak self] in self?.contrastChanged = nil }
        }

        var proxies = PortalProxyReply.missing
        var lookups: [String] = []
        func lookUpProxies(for uri: String, _ reply: @escaping @Sendable (PortalProxyReply) -> Void) {
            lookups.append(uri)
            reply(proxies)
        }

        var warn: ((UInt8) -> Void)?
        var settings: PortalAppearanceSnapshot?
        private var observers: [Int: (PortalAppearanceSignal) -> Void] = [:]
        var reasons: [String] = []
        var closed: [String] = []
        var cameraTokens: [String] = []
        private var answers: [String: (UInt32) -> Void] = [:]
        var uniqueName: String { ":1.1" }
        private var losses: [() -> Void] = []

        func read(_ reply: @escaping (PortalAppearanceSnapshot?) -> Void) { reply(settings) }
        func observe(_ handler: @escaping (PortalAppearanceSignal) -> Void) -> PlatformObservation {
            let id = observers.count
            observers[id] = handler
            return PlatformBlockObservation { [weak self] in self?.observers[id] = nil }
        }
        func change(to settings: PortalAppearanceSnapshot?) {
            self.settings = settings
            observers.values.forEach { $0(.changed) }
        }
        func onLowMemoryWarning(_ handler: @escaping (UInt8) -> Void) -> PlatformObservation {
            warn = handler
            return PlatformBlockObservation { [weak self] in self?.warn = nil }
        }
        func lose() { losses.forEach { $0() } }
        func inhibitIdle(token: String, reason: String, reply: @escaping (String?) -> Void) {
            reasons.append(reason)
            reply("/request/\(reasons.count)")
        }
        func accessCamera(token: String, reply: @escaping (String?) -> Void) {
            cameraTokens.append(token)
            reply("/camera/\(cameraTokens.count)")
        }
        func answer(_ handle: String, _ code: UInt32) { answers[handle]?(code) }
        func close(handle: String) { closed.append(handle) }
        func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation {
            losses.append(handler)
            return PlatformBlockObservation {}
        }
        func onResponse(handle: String, _ handler: @escaping (PortalFileChooserResponse) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
        func onResponse(handle: String, _ handler: @escaping (UInt32) -> Void) -> PlatformObservation {
            answers[handle] = handler
            return PlatformBlockObservation { [weak self] in self?.answers[handle] = nil }
        }
        func onLocation(session: String, _ handler: @escaping (PortalLocationUpdate) -> Void) -> PlatformObservation { PlatformBlockObservation {} }
        func onSessionClosed(session: String, _ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
        func createSession(token: String, accuracy: UInt32, reply: @escaping (String?) -> Void) { reply(nil) }
        func start(session: String, token: String, reply: @escaping (String?) -> Void) { reply(nil) }
        func close(session: String) {}
        func send(_ request: PortalFileChooserRequest, reply: @escaping (String?) -> Void) { reply(nil) }
        func openURI(_ uri: String) -> Bool { false }
        func openFile(_ path: String) -> Bool { false }
        func openDirectory(containing path: String) {}
        func showItems(_ uris: [String]) -> Bool { false }
    }

    private func reading(_ id: UInt32, connected: Bool, metered: Bool = false, code: UInt32 = 0) -> LoomPortalEvent {
        var event = LoomPortalEvent()
        event.kind = .networkChanged
        event.id = id
        event.code = code
        event.network = LoomPortalNetwork(connected: connected, metered: metered)
        return event
    }

    private func settle() {
        let settled = expectation(description: "settled")
        DispatchQueue.main.async { settled.fulfill() }
        wait(for: [settled], timeout: 5)
    }

    private func idle(mutter: UInt64? = nil) -> () -> TimeInterval {
        { mutter.map { TimeInterval($0) / 1000 } ?? 0 }
    }
}
