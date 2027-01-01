import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

final class HostWorkspace: DesktopWorkspace {
    private let openTarget: (String) -> Bool
    private let revealPaths: (String) -> Void
    private let openSettingsPage: (UInt32) -> Bool
    #if os(Linux)
    private let trashService: DesktopTrash
    private let trashQueue: DispatchQueue
    #endif

    init(
        base: PlatformWorkspace,
        sessionEvents: DesktopSessionSource? = nil,
        deliver: @escaping (@escaping () -> Void) -> Void = HostMainQueue.async,
        openTarget: @escaping (String) -> Bool = { loom_portal_open($0) },
        revealPaths: @escaping (String) -> Void = { loom_portal_reveal($0) },
        openSettingsPage: @escaping (UInt32) -> Bool = { loom_portal_open_settings($0) }
    ) {
        self.openTarget = openTarget
        self.revealPaths = revealPaths
        self.openSettingsPage = openSettingsPage
        #if os(Linux)
        self.trashService = DesktopTrash()
        self.trashQueue = DispatchQueue(label: "org.telegram.trash", qos: .userInitiated)
        #endif
        super.init(base: base, sessionEvents: sessionEvents, deliver: deliver)
    }

    override var frontmostApplication: PlatformRunningApplication? { HostRunningApplication(loom_process_foreground()) }

    override func openLocalFile(_ url: URL) -> Bool {
        Self.localFilePath(url).map(openTarget) ?? false
    }

    override func openURI(_ uri: String) -> Bool {
        openTarget(uri)
    }

    @discardableResult override func openFile(_ path: String) -> Bool {
        guard !path.isEmpty, !path.contains("\0") else { return false }
        return open(URL(fileURLWithPath: path))
    }

    override func activateFileViewerSelecting(_ urls: [URL]) {
        let paths = urls.compactMap { Self.localFilePath($0) }.filter { !$0.contains("\n") }
        guard !paths.isEmpty else { return }
        revealPaths(paths.joined(separator: "\n"))
    }

    @discardableResult override func openSettings(_ page: PlatformSettingsPage) -> Bool {
        openSettingsPage(Self.settingsCode(for: page))
    }

    #if os(Linux)
    override func recycle(_ urls: [URL], completion: (([URL: URL], Error?) -> Void)?) {
        let deliver = self.deliver
        trashQueue.async { [trashService] in
            trashService.recycle(urls) { moved, error in if let completion { deliver { completion(moved, error) } } }
        }
    }

    override func trash(_ item: URL) throws -> URL? {
        try trashService.trash(item)
    }
    #endif

    private static func localFilePath(_ url: URL) -> String? {
        guard url.isFileURL,
              ["", "localhost"].contains(url.host?.lowercased() ?? ""),
              url.user == nil, url.password == nil, url.port == nil,
              url.query == nil, url.fragment == nil,
              url.path.hasPrefix("/"),
              !url.path.utf8.contains(0),
              !url.absoluteString.contains("%00") else { return nil }
        return url.path
    }

    private static func settingsCode(for page: PlatformSettingsPage) -> UInt32 {
        switch page {
        case .notifications: 0
        case .microphone: 1
        case .camera: 2
        case .speechRecognition: 3
        case .sharing: 4
        case .accessibility: 5
        case .inputMonitoring: 6
        case .storage: 7
        }
    }
}
