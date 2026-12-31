import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices
import PlatformWindows

public final class LinuxPlatform: HostServices {
    public static var filmEncoders: PlatformMovieEncoders?
    private static var idle: LinuxIdleTime?
    public let base: PlatformServicing
    private let fprintVerification: FprintUserVerification?
    private let host: HostApplication
    private let linux: LinuxApplication
    public let filePanels: PlatformFilePanels
    public let notifications: PlatformNotifications
    public let workspace: PlatformWorkspace
    public let screens: PlatformScreens
    public let filePreviews: PlatformFilePreviews?
    public let input: PlatformInput
    public let mediaControls: PlatformMediaControls
    public let screenSharing: PlatformScreenSharing?
    private let fallbackSearchIndex: PlatformSearchIndex
    private let searchLock = NSLock()
    private var search: HostSearchBus?
    public var searchIndex: PlatformSearchIndex { searchLock.withLock { search ?? fallbackSearchIndex } }
    public let location: PlatformLocation
    public let network: PlatformNetwork
    public let systemProxy: PlatformSystemProxy
    public var application: PlatformApplication { linux }
    public let capturePermissions: PlatformCapturePermissions
    private let devices: LinuxCaptureDevices
    private let camera: (String, @escaping (PlatformCameraEvent) -> Void) -> PlatformObservation?
    public var captureDevices: PlatformCaptureDevices { devices }
    public let accessibility: PlatformAccessibility
    public let sounds: PlatformSounds
    public let secrets: PlatformSecrets
    public let processUsage: PlatformProcessUsage = LinuxProcessUsage()
    public let memoryPressure: PlatformMemoryPressure
    public let power: PlatformPower = HostPowerBus.shared
    public let pasteboard: PlatformPasteboard
    public let cursor: PlatformCursor
    private let web: HostWebViews?
    public var webViews: PlatformWebViews? { web.flatMap { $0.isAvailable ? $0 : nil } ?? base.webViews }
    public var userVerification: PlatformUserVerification { fprintVerification ?? base.userVerification }
    public let fonts: PlatformFonts = LinuxFonts()
    public var biometricsAvailable: Bool { fprintVerification?.biometry.isAvailable ?? base.biometricsAvailable }

    init(portal: (PortalCameraBus & PortalMemoryBus & PortalProxyBus)?, notifications: PlatformNotifications?, monitors: LinuxDisplaySource?, idle: LinuxIdleTime, media: PlatformMediaControls? = nil, status: StatusNotifierBus? = nil, statusItem: (() -> PlatformStatusItem)? = nil, launcher: LinuxLauncherBadge? = nil, sounds: HostSounds? = nil, secrets: SecretServiceBus? = nil, keyboard: HostKeyboard? = nil, previewer: LinuxPreviewerBus? = nil, clipboard: DesktopClipboardBus? = nil, pasteboard: PlatformPasteboard? = nil, filePanelsHost: PlatformFilePanels? = nil, workspaceHost: PlatformWorkspace? = nil, locationHost: PlatformLocation? = nil, control: HostWindowControl = HostWindowControl(), fprint: FprintBus? = nil, session: DesktopSessionBus? = nil, web: HostWebViews? = nil, shortcuts: DesktopShortcutMonitor? = nil, assistive: HostAssistive? = nil, screenCast: PortalScreenCastBus? = nil, appearance: (DesktopAppearance<PortalRGB> & PlatformAccentSource)? = nil, environment: [String: String] = ProcessInfo.processInfo.environment, devices: LinuxCaptureDevices = LinuxCaptureDevices(microphone: HostMicrophone.bus), camera: ((String, @escaping (PlatformCameraEvent) -> Void) -> PlatformObservation?)? = nil, permissions: PlatformCapturePermissions? = nil, address: @escaping () -> Data? = HostAddress.current, awake: PortalInhibitBus = HostDisplayAwake()) {
        base = Platform.current
        self.web = web
        fprintVerification = fprint.map { FprintUserVerification(bus: $0, deliver: HostMainQueue.async) }
        cursor = HostCursor(over: base.cursor)
        self.pasteboard = pasteboard ?? clipboard.map { DesktopPasteboard(bus: $0, encodePNG: HostPasteboard.png, schedule: HostMainQueue.async) } ?? base.pasteboard
        let events = session.map { DesktopSessionEvents(bus: $0, deliver: HostMainQueue.async) }
        workspace = workspaceHost
            ?? (portal as? PortalWorkspaceBus).map { [base] in PortalWorkspace(bus: $0, base: base.workspace, processShell: HostPrograms(), sessionEvents: events, deliver: HostMainQueue.async) }
            ?? (portal as? HostPortalBus).map { [base] _ in
                HostWorkspace(
                    base: PortalWorkspace(bus: HostFileBus.shared, base: base.workspace, processShell: HostPrograms(), deliver: HostMainQueue.async),
                    sessionEvents: events,
                    deliver: HostMainQueue.async
                )
            }
            ?? base.workspace
        filePreviews = previewer.map { [workspace] in LinuxFilePreviews(bus: $0, workspace: workspace, deliver: HostMainQueue.async) } ?? base.filePreviews
        filePanels = filePanelsHost ?? (portal as? HostPortalBus).map { HostFilePanels.make(bus: $0) } ?? (portal as? PortalBus).map { PortalFilePanels(bus: $0, deliver: HostMainQueue.async) } ?? base.filePanels
        location = locationHost ?? (portal as? HostPortalBus).map { HostLocation(bus: $0) } ?? base.location
        network = (portal as? HostPortalBus).map { HostNetwork(bus: $0, address: address) } ?? base.network
        systemProxy = LinuxSystemProxy(bus: portal)
        capturePermissions = permissions ?? portal.map { PortalCapturePermissions(bus: $0) } ?? base.capturePermissions
        self.devices = devices
        self.camera = camera ?? { device, receive in CameraFrames.observe(receive) { loom_camera_start($0, device, CameraFrames.frame, CameraFrames.finish) } }
        self.notifications = notifications ?? base.notifications
        screens = monitors?.makeScreens() ?? base.screens
        input = HostInput(base: base.input, idle: { idle.current }, languages: keyboard?.languages ?? { nil }, shortcuts: shortcuts)
        mediaControls = media ?? base.mediaControls
        screenSharing = base.screenSharing ?? screenCast.flatMap { LinuxWaylandScreenSharing.isWaylandSession(environment) ? LinuxWaylandScreenSharing(bus: $0) : nil }
        fallbackSearchIndex = (base as? LinuxPlatform)?.fallbackSearchIndex ?? base.searchIndex
        memoryPressure = HostMemoryPressure(LinuxMemoryPressure(bus: portal))
        let appearance = appearance ?? (portal as? PortalAppearanceBus).map { PortalAppearance(bus: $0, deliver: HostMainQueue.async) }
        accessibility = appearance == nil && assistive == nil ? base.accessibility
            : LinuxAccessibility(source: PortalAccessibilitySource(appearance: appearance, contrast: portal as? PortalContrastBus, assistive: assistive),
                                 deliver: { Thread.isMainThread ? $0() : HostMainQueue.async($0) })
        self.sounds = sounds.map { LinuxFeedback(cursorHost: $0, soundHost: $0) } ?? base.sounds
        self.secrets = secrets.map { SecretServiceSecrets(bus: $0) } ?? base.secrets
        let makeStatus = statusItem ?? status.map { bus in { LinuxStatusItem(bus: bus, id: "telegram", title: "Telegram") } }
        host = HostApplication(base: base.application, status: makeStatus, appearance: appearance, control: control)
        linux = LinuxApplication(host: host, launcher: launcher, displayAwake: portal.map { _ in PortalDisplayAwake(bus: awake) })
    }

    public static var speak: (String) -> Void = { _ in }

    public static func run(_ loop: @escaping () -> Bool) -> Bool {
        guard let platform = Platform.current as? LinuxPlatform else { return loop() }
        defer {
            if platform.mediaControls is HostMediaControls { HostMediaControls.shutdown() }
            if let notifications = platform.notifications as? HostNotifications { notifications.shutdown() }
        }
        return platform.host.run(platform.linux, loop)
    }

    public func makeCameraSession(uniqueID: String) -> PlatformCameraSession? {
        PlatformCameraStream(permissions: capturePermissions) { [camera] in camera(uniqueID, $0) }
    }

    private var openFilm: PlatformMovieOpener? {
        Self.filmEncoders.map { encoders in { PortableMovieWriter($0, $1, encoders) } }
    }

    public func makeStoryCamera() -> PlatformStoryCamera? { storyCamera() }

    public func cameraVideoRecorder(queue: DispatchQueue) -> PlatformCameraVideoRecorder? {
        openFilm.map { PortableCameraRecorder(queue: queue, makeWriter: $0) } ?? base.cameraVideoRecorder(queue: queue)
    }

    public var videoMessageMovies: PlatformVideoMessageMovies? {
        guard let editing = base.mediaEditing, let openFilm else { return base.videoMessageMovies }
        return roundMessages(makeWriter: openFilm) { HostFilmJoin.start(editing, $0, range: $1, to: $2, completion: $3) }
    }

    public static func copyThroughPasteboard() -> ((String) -> Bool)? {
        let board = Platform.current.pasteboard
        guard board is HostPasteboard || board is DesktopPasteboard else { return nil }
        return { board.copy($0) }
    }

    static func isWaylandSession(_ environment: [String: String]) -> Bool {
        environment["XDG_SESSION_TYPE"] == "wayland" || environment["WAYLAND_DISPLAY"]?.isEmpty == false
    }

    static func systemIdleTime(environment: [String: String] = ProcessInfo.processInfo.environment) -> LinuxIdleTime {
        LinuxIdleTime(isWaylandSession: isWaylandSession(environment), mutter: { UInt64(exactly: loom_idle_mutter()) }, screenSaver: { UInt32(exactly: loom_idle_screen_saver()) })
    }

    static func globalShortcuts(environment: [String: String] = ProcessInfo.processInfo.environment) -> DesktopShortcutMonitor? {
        guard !isWaylandSession(environment), environment["DISPLAY"]?.isEmpty == false else { return nil }
        return WindowsGlobalShortcuts(host: HostShortcuts(), onMain: HostMainQueue.async)
    }

    private func reconfigureSearch(_ endpoint: (busName: String, objectPath: String)?) -> Bool {
        var previous: HostSearchBus?
        let changed = searchLock.withLock {
            guard endpoint != nil || search != nil else { return false }
            previous = search
            search = HostSearchBus.install(endpoint)
            return true
        }
        withExtendedLifetime(previous) {}
        return changed
    }

    static func capturePermissions(portal: PortalCameraBus?, base: PlatformCapturePermissions) -> PlatformCapturePermissions {
        portal.map { PortalCapturePermissions(bus: $0) } ?? CapturePermissionsWithoutPortal(camera: base)
    }

    @discardableResult public static func install(app: String? = nil, icon: String? = nil, searchProvider: (busName: String, objectPath: String)? = nil) -> Bool {
        if let picture = icon.flatMap({ HostFiles.picture(at: $0, pixels: 256) }) {
            HostWindowIcon.fallback = HostProgramIcon(picture.image)
            HostWindowIcon.show(nil)
        }
        if let platform = Platform.current as? LinuxPlatform, platform.reconfigureSearch(searchProvider) { return true }
        let portal = HostPortalBus.connect()
        let notifications = HostNotifications.connect()
        let monitors = HostMonitors.connect()
        let media = HostMediaControls.connect()
        let status = HostStatusItem.connect()
        let launcher = HostLauncher.connect()
        let secrets = HostSecretBus.connect()
        let keyboard = HostKeyboard.connect()
        let previewer = HostPreviewer.connect()
        let pasteboard = HostPasteboard.connect(schedule: HostMainQueue.async)
        let fprint = HostFprintBus.connect()
        let idle = systemIdleTime()
        loom_host_identify(HostLauncher.applicationID())
        LinuxPlatform.idle = idle
        loom_input_observe { LinuxPlatform.idle?.inputReceived() }
        let platform = LinuxPlatform(portal: portal, notifications: notifications, monitors: monitors, idle: idle, media: media, statusItem: status, launcher: launcher, sounds: HostSounds(), secrets: secrets, keyboard: keyboard, previewer: previewer, pasteboard: pasteboard, fprint: fprint, session: HostSessionBus.shared, web: HostWebViews.installed(app: app), shortcuts: globalShortcuts(),
                                     assistive: HostAssistive { text in HostMainQueue.async { speak(text) } }, screenCast: portal,
                                     appearance: HostAppearance(observe: HostPortalBus.shared.observeAppearance),
                                     permissions: capturePermissions(portal: portal, base: Platform.current.capturePermissions))
        platform.search = HostSearchBus.install(searchProvider)
        Platform.install(platform)
        return portal != nil || notifications != nil || monitors != nil || media != nil || status != nil || launcher != nil || secrets != nil || keyboard != nil || previewer != nil || pasteboard != nil || fprint != nil
    }
}

private final class HostProgramIcon: PlatformApplicationIcon {
    private let image: PlatformImage
    var size: CGSize { CGSize(width: image.width, height: image.height) }

    init(_ image: PlatformImage) { self.image = image }

    func bitmap(pixelSize: CGSize) -> PlatformImage? {
        pixelSize == size ? image : image.resized(width: Int(pixelSize.width), height: Int(pixelSize.height))
    }
}
