import CLoomHost
import Foundation
import PlatformServices

public final class HostWebViews: PlatformWebViews {
    public let opensLockedDownPages = false
    public static var makePane: () -> HostWebPane? = { nil }
    private let helper: String
    let folder: String

    init(helper: String, folder: String) { (self.helper, self.folder) = (helper, folder) }

    static func installed(app: String? = nil, data: URL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0],
                          environment: [String: String] = ProcessInfo.processInfo.environment, program: String? = Bundle.main.executablePath) -> HostWebViews? {
        let beside = program.map { URL(fileURLWithPath: $0).resolvingSymlinksInPath().deletingLastPathComponent().appendingPathComponent("loom-webkit").path }
        guard let helper = environment["LOOM_WEBKIT"] ?? beside, FileManager.default.isExecutableFile(atPath: helper) else { return nil }
        let folder = data.appendingPathComponent(app ?? "org.telegram.loom.desktop").appendingPathComponent("Web")
        let earlier = data.appendingPathComponent(HostLauncher.applicationID(HostLauncher.desktopFile(environment: environment))).appendingPathComponent("web")
        if app != nil, FileManager.default.fileExists(atPath: earlier.path), !FileManager.default.fileExists(atPath: folder.path) {
            try? FileManager.default.createDirectory(at: folder.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            try? FileManager.default.moveItem(at: earlier, to: folder)
            try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder.path)
        }
        return HostWebViews(helper: helper, folder: folder.path)
    }

    private(set) lazy var isAvailable = HostWebEngine.shared.start(helper)

    public func makeView(_ setup: PlatformWebViewSetup, _ handler: @escaping (PlatformWebEvent) -> Void) -> PlatformWebView {
        let opens = !setup.isLockedDown && HostWebEngine.shared.start(helper)
        let page = HostWebPage(opens ? options(setup) : nil, loaders: setup.loaders, pane: opens ? Self.makePane() : nil, handler)
        if page.id == 0 { page.leavePane() }
        return page
    }

    public func canLoad(scheme: String) -> Bool { HostWebEngine.shared.send("loads", ["scheme": scheme]) }

    func options(_ setup: PlatformWebViewSetup) -> [String: Any] {
        let store: String
        switch setup.store {
        case .shared: store = "shared"
        case .ephemeral: store = "private"
        case let .profile(id): store = id.uuidString.lowercased()
        }
        return [
            "folder": folder, "store": store, "message": setup.messageName, "schemes": setup.loaders.keys.map { $0.lowercased() }.sorted(),
            "inspectable": setup.isInspectable, "transparent": setup.isTransparent, "scrolls": setup.scrollsVertically,
            "scripts": setup.scripts.map { ["source": $0.source, "end": $0.time == .documentEnd, "main": $0.mainFrameOnly] },
        ]
    }

    public func clearCache() { if HostWebEngine.shared.start(helper) { HostWebEngine.shared.send("clear", ["folder": folder]) } }
}
