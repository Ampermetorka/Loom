#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import class LoomCore.LoomAlignedClock
import PlatformServices
import PlatformWindows

final class HostShell: WindowsBrowserShell {
    private static let lock = NSLock()
    private static var program: String?

    func openURI(_ uri: String) -> Bool { loom_workspace_visit(uri, "") }

    func openFile(_ path: String) -> Bool { loom_workspace_open(path, false) }

    func openBrowserItem(_ uri: String, progID: String) { _ = loom_workspace_visit(uri, progID) }

    func revealItems(_ paths: [String], inFolder folder: String) -> Bool {
        loom_workspace_reveal(paths.map { URL(fileURLWithPath: $0, isDirectory: false).absoluteString }.joined(separator: "\n"))
    }

    func openFolder(_ folder: String) { _ = openFile(folder) }

    func defaultProgID(forURLScheme scheme: String) -> String? {
        Self.lock.withLock {
            Self.program = nil
            loom_workspace_program(scheme) { HostShell.program = String(cString: $0) }
            return Self.program
        }
    }

    func recycle(_ paths: [String], completion: @escaping (Result<[String: String], Error>) -> Void) {
        HostWorkspace.move(paths.map { URL(fileURLWithPath: $0, isDirectory: false) }) { result in
            completion(result.map { Dictionary(zip(paths, $0.map(\.path)), uniquingKeysWith: { first, _ in first }) })
        }
    }
}

final class HostWorkspace: DesktopWorkspace {
    private let windows: WindowsWorkspace, program: String?
    private static let recycling = HostReplies<Result<[URL], Error>>()

    init(_ windows: WindowsWorkspace, program: String? = nil) {
        (self.windows, self.program) = (windows, program)
        super.init(base: windows, browserScheme: "windows-browser", deliver: windows.deliver)
    }

    override func runningApplication(processIdentifier: Int32) -> PlatformRunningApplication? {
        UInt32(exactly: processIdentifier).flatMap { HostRunningApplication(loom_process_find($0)) }
    }
    override var frontmostApplication: PlatformRunningApplication? { HostRunningApplication(loom_process_foreground()) }

    override func becomeDefaultApplication(toOpenURLsWithScheme scheme: String) {
        guard let program else { return super.becomeDefaultApplication(toOpenURLsWithScheme: scheme) }
        HostDesktopEntries.register(executable: program, scheme: scheme, handlerFile: "org.telegram.LinkHandler." + scheme, handlerTitle: "Telegram")
    }

    override func openURI(_ uri: String) -> Bool { windows.openURI(uri) }
    override func openWithBrowser(_ urls: [URL], application: URL) { windows.openWithBrowser(urls, application: application) }
    override func openDocument(_ file: URL) -> Bool { windows.openDocument(file) }
    override func openDocumentOrReveal(_ file: URL) {
        DispatchQueue.global(qos: .userInitiated).async { super.openDocumentOrReveal(file) }
    }

    override func iconImage(forFile path: String, pixelSize: CGSize) -> PlatformImage? {
        path.utf8.contains(0) ? nil : shellImage(loom_shell_file_icon(path, Double(pixelSize.width), Double(pixelSize.height)))
    }
    override func iconImage(forFileExtension ext: String, pixelSize: CGSize) -> PlatformImage? {
        ext.utf8.contains(0) ? nil : shellImage(loom_shell_type_icon(ext, Double(pixelSize.width), Double(pixelSize.height)))
    }
    override func openLocalFile(_ url: URL) -> Bool { loom_workspace_open(url.absoluteString, true) }
    override func openFile(_ path: String) -> Bool { !path.utf8.contains(0) && loom_workspace_open(path, false) }
    override func activateFileViewerSelecting(_ urls: [URL]) {
        _ = loom_workspace_reveal(urls.map(\.absoluteString).joined(separator: "\n"))
    }

    fileprivate static func move(_ urls: [URL], reply: @escaping (Result<[URL], Error>) -> Void) {
        let id = recycling.add(reply)
        loom_workspace_recycle(id, urls.map(\.absoluteString).joined(separator: "\n")) { id, kind, text in
            guard let reply = HostWorkspace.recycling.remove(id) else { return }
            guard kind == 1 else {
                return reply(.failure(kind == 3 ? WindowsWorkspaceError.invalidPath : WindowsWorkspaceError.recycleFailed))
            }
            reply(Result {
                try String(cString: text).split(separator: "\n").map {
                    guard let url = URL(string: String($0)) else { throw WindowsWorkspaceError.recycleFailed }
                    return url
                }
            })
        }
    }

    override func recycle(_ urls: [URL], completion: (([URL: URL], Error?) -> Void)?) {
        Self.move(urls) { [deliver] result in
            guard let completion else { return }
            deliver {
                switch result {
                case let .success(moved): completion(Dictionary(zip(urls, moved), uniquingKeysWith: { first, _ in first }), nil)
                case let .failure(error): completion([:], error)
                }
            }
        }
    }

    override func trash(_ item: URL) throws -> URL? {
        let done = DispatchSemaphore(value: 0)
        var moved: Result<[URL], Error> = .failure(WindowsWorkspaceError.recycleFailed)
        Self.move([item]) { result in
            moved = result
            done.signal()
        }
        done.wait()
        return try moved.get().first
    }
}

final class HostSessionEvents: WindowsSessionBus {
    func observe(_ handler: @escaping (WindowsSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
        HostSessionBus.shared.observe { change, handled in
            if change == .sleeping(false) { WindowsPlatform.onMain { NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil) } }
            handler(Self.signal(change), handled)
        }
    }

    private static func signal(_ change: DesktopSessionChange) -> WindowsSessionSignal {
        switch change {
        case let .sleeping(asleep): return asleep ? .suspend : .resume
        case let .displaysAsleep(asleep): return .displayPower(on: !asleep)
        case let .locked(locked): return .sessionLocked(locked)
        case let .active(active): return .sessionConnected(active)
        default: return .notificationLost
        }
    }
}
#endif
