#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomApp; import LoomCore
import LoomNavigation
@_spi(LoomDesktop) import LoomRenderer
import LoomUI
#if LOOM_PLATFORM_SERVICES && os(Linux)
import LinuxPortal
#endif
#if LOOM_PLATFORM_SERVICES
import PlatformServices
#endif

extension Desktop {
    #if os(Linux) || os(Android)
    static func runMainQueue() {
        for _ in 0..<16 where loom_host_main_queue_waits() || RunLoopAlarm.isDue { _ = RunLoop.main.run(mode: .default, before: .distantPast) }
    }
    #elseif os(Windows)
    static func runMainQueue() { loom_host_run_main_queue() }
    #endif

    #if os(macOS)
    private static let requests = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0) { _, _ in
        PresentedWindows.shared.settle()
        if loom_host_asks() { loom_host_signal() }
    }
    #endif

    static func followMainQueue() {
        #if os(macOS)
        CFRunLoopAddObserver(CFRunLoopGetMain(), requests, .commonModes)
        #elseif os(Linux) || os(Android)
        guard loom_host_watch_main_queue() else { return }
        loom_host_attend { RunLoopAlarm.attend(Desktop.runMainQueue) }
        #else
        if loom_host_watch_main_queue({ RunLoopAlarm.ring() }) { RunLoopAlarm.ring() }
        #endif
        pause = { seconds in
            let end = Date().addingTimeInterval(seconds), arrival = ahead, movesTheShot = Shot.start != nil && nextFrame == nil
            defer { ahead = arrival }
            while Date() < end {
                if movesTheShot { ahead = arrival - min(seconds, max(0, end.timeIntervalSinceNow)) }
                _ = RunLoop.main.run(mode: .default, before: min(end, Date().addingTimeInterval(0.02)))
            }
        }
    }
}

extension DesktopStage {
    func show() {
        #if LOOM_PLATFORM_SERVICES
        hasPasteContent = { Platform.current.pasteboard.availableType(from: [.string, .rtf, .rtfd, .html, .png, .tiff, .pdf, .init("public.jpeg"), .fileURL, .fileNames]) != nil }
        #endif
        Desktop.stage = self
        Desktop.screen = screen
    }
}

public final class LoomHostProgram {
    public static let arguments: Set<String> = ["--size", "--min-size", "--place", "--scale", "--verbose", "--glass", "--shot", "--element", "--tree", "--click", "--tap", "--menu", "--hover", "--scroll", "--type", "--key",
                                                "--key-down", "--key-up", "--preedit", "--commit", "--drag", "--drop", "--select", "--swipe", "--pinch", "--wait", "--mouse-down", "--mouse-drag", "--mouse-up"]
    #if LOOM_PLATFORM_SERVICES && os(Linux)
    public static var filmEncoders: PlatformMovieEncoders? {
        get { LinuxPlatform.filmEncoders }
        set { LinuxPlatform.filmEncoders = newValue }
    }
    #endif
    public let size: CGSize
    public var staysInTray = false {
        didSet { loom_host_stay_in_tray(staysInTray) }
    }
    private let options: Options

    public init(_ arguments: [String], size: CGSize, identity: HostIdentity? = nil) throws {
        if let unknown = arguments.first(where: { $0.hasPrefix("--") && !Self.arguments.contains($0) }) { throw Failure("unknown option \(unknown)") }
        options = try Options(arguments)
        #if os(Linux) || os(Android) || os(Windows)
        ZoneData.install()
        #endif
        self.size = options.size ?? size
        #if os(Windows)
        SystemTimeZone.use()
        SystemTimeZone.follow()
        #endif
        Log.verbose = options.verbose
        GlassSetting.requested = options.glass
        Desktop.installPlatform(followsSystem: options.followsSystem, identity: identity)
        if options.shot == nil {
            HostAudio.install()
            Desktop.installSpeller(inBackground: true)
        }
        Desktop.followMainQueue()
        if options.shot != nil { Desktop.beginShot() }
        DesktopStage.install(presenter: PresentedWindows.shared)
    }

    public func run(_ window: LoomViewWindow, title: String, buttons: CGPoint? = nil) throws -> Bool {
        window.root.frame.size = size
        let stage = try DesktopStage(window, title: title)
        stage.show()
        if let buttons { Desktop.main.coverTitleBar(buttons: buttons) }
        PresentedWindows.shared.start(with: stage)
        defer { PresentedWindows.shared.end() }
        return try Desktop.run(stage.screen, options)
    }
}
#endif
