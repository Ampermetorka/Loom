#if DEBUG
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomUI

public final class LoomLiveRegistry {
    public static var shared: LoomLiveRegistry?

    public let revisions = LoomLiveRevisions()
    public let root: URL
    private let bundledPrelude: String
    private let readPrelude: () -> String?
    private var currentPrelude: String
    private let readStrings: () -> [String: [String: String]]?
    private var strings: [String: [String: String]] = [:]
    private var colors: [String: LoomColor]?
    private var fonts: [String: (CGFloat, String)]?
    private let appearanceId = ".appearance"
    private let preludeId = ".prelude"
    private let librariesId = ".libraries"
    private let mocksId = ".mocks"
    private let sourcePrefix = ".source:"

    private struct Appearance: Decodable {
        let colors: [String: UInt32]?
        let fonts: [String: Font]?

        struct Font: Decodable {
            let size: CGFloat
            let weight: String
        }
    }

    private let tooling: LoomHostTooling
    private let rules: LoomLiveRules

    public var prelude: String { locked { currentPrelude } }
    private let bundledLibraries: LoomLibraries
    private var currentLibraries: LoomLibraries
    private var librariesAreBundled = true
    private var declaredModules: String?
    private let readLibraries: () -> LoomLibraries?

    public var libraries: LoomLibraries { locked { currentLibraries } }

    public var declarationsChanged: Bool { locked { !librariesAreBundled } }
    private let queue = DispatchQueue(label: "loom.checkout", qos: .userInitiated)
    private let lock = NSLock()
    private func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }
    private var registered: [String: URL] = [:]
    private var paths: [String: URL] = [:]
    private var events: LoomSourceEvents?
    private var pendingFlush: DispatchWorkItem?

    public init(root: URL, prelude: String, preludePath: String? = nil, preludeFamiliesPath: String? = nil, libraries: LoomLibraries, readPrelude: @escaping () -> String? = { nil },
                librariesPath: String? = nil, readLibraries: @escaping () -> LoomLibraries? = { nil },
                readStrings: @escaping () -> [String: [String: String]]? = { nil }, tooling: LoomHostTooling = LoomHostProfile.current.tooling,
                debounce: TimeInterval = 0.15, longestDelay: TimeInterval = 1) {
        let bytes = try? LoomToolRequest.run("live", ["action": "root", "root": root.path])
        self.root = bytes.map { URL(fileURLWithPath: String(decoding: $0, as: UTF8.self)) } ?? root.standardizedFileURL
        self.tooling = tooling
        self.bundledPrelude = prelude
        self.currentPrelude = prelude
        self.readPrelude = readPrelude
        let canonicalRoot = self.root
        let absolute = { (path: String) in canonicalRoot.appendingPathComponent(path).path }
        let open = try? Array(JSONSerialization.data(withJSONObject: ["action": "open", "debounce": debounce.isFinite ? debounce : 0, "longest": longestDelay.isFinite ? longestDelay : 0]))
        self.rules = LoomLiveRules(watch: open.flatMap { try? LoomBridgeObject(loom_cli_request(5, $0, $0.count)) }, themePath: tooling.themeOverridePath.map(absolute), preludePath: preludePath.map(absolute),
                                   librariesPath: librariesPath.map(absolute), preludeFamiliesDirectory: preludeFamiliesPath.map { absolute($0) + "/" })
        self.readStrings = readStrings
        self.bundledLibraries = libraries
        self.currentLibraries = libraries
        self.readLibraries = readLibraries

        let directories = tooling.sourceDirectories.map { self.root.appendingPathComponent($0).path }
            .filter { FileManager.default.fileExists(atPath: $0) }
        events = LoomSourceEvents(directories, on: queue) { [weak self] in self?.received($0, rescan: $1) }
        queue.async { [weak self] in
            guard let self else { return }
            self.indexSources()
            self.reloadPrelude()
            if self.reloadLibraries() { self.reload(Set(self.registeredIDs).union(self.revisions.snapshotIDs)) }
            for id in self.revisions.observedIDs where id.hasPrefix(self.sourcePrefix) {
                self.revisions.notify(id: id)
            }
            self.reloadAppearance()
            if self.events == nil { self.keepPolling() }
        }
    }

    public func sourceURL(for id: String) -> URL? { locked { paths[id] } }

    public func checkoutSource(for id: String) -> String? {
        guard let path = sourceURL(for: id), let bytes = try? rules.input("source", ["root": root.path, "path": path.path]) else { return nil }
        return String(decoding: bytes, as: UTF8.self)
    }

    public func observeLibraries(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: librariesId, handler)
    }

    public func observeMocks(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: mocksId, handler)
    }

    public var openScreenIDs: [String] { revisions.observedIDs.filter { !$0.hasPrefix(".") }.sorted() }

    public func mockURL(for id: String) -> URL? {
        guard let source = sourceURL(for: id) else { return nil }
        let stem = source.deletingPathExtension()
        return ["mock.json", "mock.loom"].map { stem.appendingPathExtension($0) }.first { FileManager.default.fileExists(atPath: $0.path) }
    }

    private var registeredIDs: [String] { locked { Array(registered.keys) } }

    public func register(id: String, bundledSource: URL) {
        let added = locked {
            guard registered[id] == nil else { return false }
            registered[id] = bundledSource
            return true
        }
        if added { queue.async { [weak self] in self?.reload([id]) } }
    }

    public var liveAppearance: LoomUIContext.LiveAppearance { .init(theme: theme, observe: observeAppearance) }

    private func observeAppearance(_ handler: @escaping () -> Void) -> LoomLiveRevisions.Subscription {
        revisions.subscribe(id: appearanceId, handler)
    }

    public func localizationKeys(language: String) -> [String] { locked { strings[language].map { Array($0.keys) } ?? [] } }

    public func localized(_ key: String, language: String) -> String? { locked { strings[language]?[key] } }

    public func theme(_ base: LoomTheme) -> LoomTheme {
        let (colors, fonts) = locked { (self.colors, self.fonts) }
        var theme = base
        if let colors { theme.colors.merge(colors) { _, edited in edited } }
        if let fonts { theme.fontSizes.merge(fonts) { _, edited in edited } }
        return theme
    }

    private func reloadAppearance() {
        let next = try? rules.read(Appearance?.self, "appearance", [:])
        let nextColors = next?.colors?.mapValues { LoomTheme.rgb($0 >> 8, CGFloat($0 & 255) / 255) }
        let nextFonts = next?.fonts?.mapValues { ($0.size, $0.weight) }
        let nextStrings = readStrings()
        lock.lock()
        let changed = next != nil || (nextStrings.map { strings != $0 } ?? false)
        if next != nil {
            colors = nextColors
            fonts = nextFonts
        }
        if let nextStrings { strings = nextStrings }
        lock.unlock()
        if changed { revisions.notify(id: appearanceId) }
    }

    private func indexSources() {
        var request: [String: Any] = ["root": root.path, "poll": events == nil]
        request["localization"] = tooling.localizationDirectory.map { root.appendingPathComponent($0).path }
        guard let index = try? rules.read([String: String].self, "index", request) else { return }
        locked { paths = index.mapValues { URL(fileURLWithPath: $0) } }
    }

    private func keepPolling() {
        let start = DispatchTime.now()
        schedule("poll", ["registered": registeredIDs, "observed": Array(revisions.observedIDs)])
        let spent = Double(DispatchTime.now().uptimeNanoseconds - start.uptimeNanoseconds) / 1e9
        queue.asyncAfter(deadline: .now() + max(0.1, spent * 20)) { [weak self] in self?.keepPolling() }
    }

    package func compilations(of id: String) -> Int {
        queue.sync { (try? rules.read(Int.self, "compilations", ["id": id])) ?? 0 }
    }

    package func deliver(_ changedPaths: [String], rescan: Bool) {
        queue.async { [weak self] in self?.received(changedPaths, rescan: rescan) }
    }

    private func received(_ changedPaths: [String], rescan: Bool) {
        schedule("watch", ["changes": changedPaths, "rescan": rescan])
    }

    private func schedule(_ action: String, _ fields: [String: Any]) {
        var request = fields
        request["now"] = DispatchTime.now().uptimeNanoseconds
        guard let due = try? rules.read(UInt64.self, action, request), due > 0 else { return }
        pendingFlush?.cancel()
        let flush = DispatchWorkItem { [weak self] in self?.flushPending() }
        pendingFlush = flush
        queue.asyncAfter(deadline: DispatchTime(uptimeNanoseconds: due), execute: flush)
    }

    private func reloadPrelude() {
        let next = readPrelude() ?? bundledPrelude
        lock.lock()
        let changed = currentPrelude != next
        currentPrelude = next
        lock.unlock()
        if changed {
            _ = try? rules.input("prelude", ["bundled": next == bundledPrelude], bytes: Data(next.utf8))
            revisions.notify(id: preludeId)
        }
    }

    private func reloadLibraries() -> Bool {
        guard rules.librariesPath != nil, let next = readLibraries() else { return false }
        lock.lock()
        let changed = currentLibraries.libraries != next.libraries
        if changed {
            librariesAreBundled = next.libraries == bundledLibraries.libraries
            currentLibraries = librariesAreBundled ? bundledLibraries : next
        }
        lock.unlock()
        if changed {
            declareLibraries()
            revisions.notify(id: librariesId)
        }
        return changed
    }

    private func declareLibraries() {
        declaredModules = LoomHostModules.source
        do {
            let host = try LoomToolRequest.environment(libraries, prelude: nil)
            _ = try rules.read(Bool.self, "declare", ["host": host, "bundledPrelude": bundledPrelude])
        } catch {
            NSLog("Loom checkout libraries: %@", String(describing: error))
        }
    }

    private func flushPending() {
        pendingFlush = nil
        guard let change = try? rules.read(LoomLiveRules.Effects.self, "effects", [:]) else { return }
        if change.reloadsPrelude { reloadPrelude() }
        let librariesChanged = change.reloadsLibraries && reloadLibraries()
        if change.reloadsAppearance { reloadAppearance() }
        if change.reloadsMocks { revisions.notify(id: mocksId) }

        let request: [String: Any] = ["root": root.path, "known": Array(Set(registeredIDs).union(revisions.snapshotIDs)),
                                      "librariesChanged": librariesChanged, "observed": Array(revisions.observedIDs)]
        guard let plan = try? rules.read(LoomLiveRules.Plan.self, "plan", request) else { return }
        if let index = plan.index { locked { paths = index.mapValues { URL(fileURLWithPath: $0) } } }
        for id in plan.notifications { revisions.notify(id: id) }
        reload(plan.compile, retryingFailures: plan.retry)
    }

    private func reload(_ ids: Set<String>, retryingFailures: Set<String> = []) {
        guard !ids.isEmpty else { return }
        if declaredModules != LoomHostModules.source { declareLibraries() }
        let observed = revisions.observedIDs
        for id in ids.intersection(observed).sorted() + ids.subtracting(observed).sorted() {
            let bundled = locked { registered[id] }
            let snapshot = revisions.snapshot(for: id)
            guard bundled != nil || snapshot != nil || observed.contains(id) else { continue }
            var fields: [String: Any] = ["root": root.path, "id": id, "retry": retryingFailures.contains(id)]
            fields["bundled"] = bundled?.path
            guard let answer = try? rules.input("reload", fields), let status = answer.first else { continue }
            switch status {
            case 0: NSLog("Loom checkout %@: %@", id, String(decoding: answer.dropFirst(), as: UTF8.self))
            case 1: if snapshot?.hasDocument == true { revisions.publish(id: id, document: nil) }
            default: revisions.publish(id: id, compiled: Data(answer.dropFirst()))
            }
        }
    }
}
#endif
