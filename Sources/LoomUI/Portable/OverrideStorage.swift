import Foundation

extension LoomOverrideRecord {
    public init(data: Data) throws {
        try self.init(data: data, isValidScreenID: LoomScreenResolver.isValidScreenId)
    }
}

extension LoomOverrideHistory {
    public static func isValidID(_ id: String) -> Bool {
        isValidID(id, isValidScreenID: LoomScreenResolver.isValidScreenId)
    }

    public init(data: Data) throws {
        try self.init(data: data, isValidScreenID: LoomScreenResolver.isValidScreenId)
    }
}

public struct LoomOverrideHistoryStore {
    public let resolver: LoomScreenResolver
    public var now: () -> Date = Date.init

    public init(resolver: LoomScreenResolver) {
        self.resolver = resolver
    }

    public func url(id: String) -> URL? {
        guard let directory = resolver.directory, LoomOverrideHistory.isValidID(id) else { return nil }
        return directory.appendingPathComponent(LoomOverrideHistory.fileName(id: id))
    }

    public func load(id: String) throws -> LoomOverrideHistory? {
        guard let url = url(id: id) else { throw LoomOverrideError("bad screen id") }
        guard let info = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]) else { return nil }
        guard info.isRegularFile == true, let size = info.fileSize, size <= LoomOverrideHistory.maxBytes else {
            throw LoomOverrideError("the change history of \(id) is not a regular file of at most \(LoomOverrideHistory.maxBytes) bytes")
        }
        let data = try Data(contentsOf: url)
        switch resolver.signature(of: url, data: data) {
        case .signed:
            break
        case .mismatch:
            throw LoomOverrideError("the change history of \(id) failed its signature check")
        case .unsigned, .noKey:
            if resolver.requireSignatures { throw LoomOverrideError("the change history of \(id) is not signed") }
        }
        let history = try LoomOverrideHistory(data: data)
        guard history.id == id else { throw LoomOverrideError("the change history belongs to another screen") }
        return history
    }

    public func history(id: String) throws -> LoomOverrideHistory {
        if let stored = try load(id: id) { return stored }
        return seeded(id: id)
    }

    public func prepare(id: String) -> LoomOverrideHistory {
        (try? history(id: id)) ?? seeded(id: id)
    }

    func seeded(id: String) -> LoomOverrideHistory {
        let date = now()
        var history = LoomOverrideHistory(id: id, created: date)
        guard let source = shownSource(id: id) else { return history }
        let record = id == LoomOverrideHistory.componentsID ? nil : resolver.record(id: id)
        history.versions = [LoomOverrideHistory.Version(version: 1, request: record?.request ?? "", date: record?.updated ?? date, summary: "Earlier change",
                                                         source: source, base: record?.base, baseSource: record?.baseSource ?? "", diff: record?.diff ?? "")]
        history.current = 1
        history.created = min(date, record?.created ?? date)
        return history
    }

    public func shownSource(id: String) -> String? {
        let url: URL?
        if id == LoomOverrideHistory.componentsID {
            url = resolver.componentsURL
        } else {
            url = resolver.overrideURL(id: id)
        }
        guard let url, url.pathExtension == "loom", let data = try? resolver.readSource(url), resolver.rejection(of: url, data: data) == nil else { return nil }
        return String(data: data, encoding: .utf8)
    }
}
