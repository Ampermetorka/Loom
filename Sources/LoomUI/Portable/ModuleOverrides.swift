import Foundation
import LoomCore

extension LoomScreenResolver {
    public static func moduleDependents(_ ids: Set<String>, among screens: Set<String>) -> Set<String> {
        LoomSourceCatalog.moduleDependents(ids, among: screens, catalog: LoomScreenResolver.sources)
    }

    public static var sources: LoomSourceCatalog?

    public func isModule(_ id: String) -> Bool {
        LoomScreenResolver.sources?.isModule(id) == true
    }

    public func moduleLock(_ id: String) -> String? {
        guard let catalog = LoomScreenResolver.sources, catalog.isModule(id) else { return nil }
        return catalog.lockReason(of: id)
    }

    private static let listingLock = NSLock()
    private static var listings: [String: (stamp: Date, generation: Int, ids: [String])] = [:]

    func moduleOverrideIDs(in dir: URL, catalog: LoomSourceCatalog) -> [String] {
        let stamp = (try? dir.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? .distantPast
        let generation = catalog.generation
        LoomScreenResolver.listingLock.lock()
        let cached = LoomScreenResolver.listings[dir.path]
        LoomScreenResolver.listingLock.unlock()
        if let cached, cached.stamp == stamp, cached.generation == generation, stamp != .distantPast {
            return cached.ids
        }
        let names = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
        let ids = names.filter { $0.hasSuffix(".loom") && !LoomOverrideFileRules.isTemplate($0) && $0 != "components.loom" }
            .map { String($0.dropLast(".loom".count)) }
            .filter { catalog.isModule($0) }
            .sorted()
        LoomScreenResolver.listingLock.lock()
        LoomScreenResolver.listings[dir.path] = (stamp, generation, ids)
        LoomScreenResolver.listingLock.unlock()
        return ids
    }

    public func activeModuleOverrides() -> [String: URL] {
        guard let dir = directory, let catalog = LoomScreenResolver.sources, catalog.hasModules else { return [:] }
        var active: [String: URL] = [:]
        for id in moduleOverrideIDs(in: dir, catalog: catalog) {
            guard activeOverrideSource(id: id) != nil else { continue }
            active[id] = dir.appendingPathComponent(id + ".loom")
        }
        return active
    }

    public func moduleResolver(folder: URL?, active: [String: URL], substitute: (id: String, text: String)? = nil) -> LoomModuleResolver? {
        let overrideFiles = directory.map { dir in
            LoomModules.fileResolver(root: dir) { url, data in
                if let problem = rejection(of: url, data: data) { throw LoomOverrideError(problem) }
            }
        }
        let bundledFiles = folder.map { LoomModules.fileResolver(root: $0, validate: LoomScreenResolver.sources?.validate) }
        guard overrideFiles != nil || bundledFiles != nil else { return nil }
        let substituteRoot = folder ?? directory
        return { path, importer in
            let relative = path.hasPrefix("./") ? String(path.dropFirst(2)) : path
            guard relative.hasSuffix(".loom"), !relative.contains("/") else {
                if let bundledFiles { return try bundledFiles(path, nil) }
                guard let overrideFiles else { throw LoomOverrideError("no module folder") }
                return try overrideFiles(path, importer)
            }
            let id = String(relative.dropLast(".loom".count))
            if let substitute, substitute.id == id {
                let sourceID = substituteRoot.map { $0.resolvedFile.appendingPathComponent(relative).path } ?? relative
                return LoomModuleSource(id: sourceID, text: substitute.text)
            }
            if active[id] != nil, let overrideFiles {
                return try overrideFiles(relative, nil)
            }
            if let bundledFiles {
                return try bundledFiles(relative, nil)
            }
            guard let overrideFiles else { throw LoomOverrideError("no module folder") }
            return try overrideFiles(relative, nil)
        }
    }

    func moduleOverridden(id: String, bundled: Document) -> (Document, LoomScreenOrigin)? {
        guard !isLocked(id), let directory, let catalog = LoomScreenResolver.sources, catalog.hasModules else { return nil }
        let changed = moduleOverrideIDs(in: directory, catalog: catalog)
        guard !changed.isEmpty else { return nil }
        let imported = catalog.closure(of: id).intersection(changed)
        guard !imported.isEmpty else { return nil }
        let active = activeModuleOverrides()
        let used = imported.filter { active[$0] != nil }.sorted()
        guard let first = used.first, let url = active[first] else { return nil }
        guard let served = catalog.source(of: id) else {
            return (bundled, .rejectedOverride(url, "the source of \(id) is not available yet"))
        }
        let folder = served.url.deletingLastPathComponent()
        let prelude = effectivePrelude
        let libraries = overrideLibraries
        let trust = documentTrust
        let modules = moduleResolver(folder: folder, active: active)
        let compile = { (modules: LoomModuleResolver?) in
            try LoomCompilation.document(served.text, prelude: prelude, libraries: libraries, trust: trust, modules: modules, sourceID: served.url.path)
        }
        return checked(url, against: bundled) {
            try cache.map {
                try $0.document(id: "modules:" + id, source: Data(served.text.utf8), prelude: prelude, trust: trust, refusesSensitive: refusesSensitive,
                                libraries: libraries.libraries, sourceID: served.url.path, modules: modules, compile: compile)
            } ?? compile(modules)
        }
    }

    public func compileImporters(module id: String, source: String, limit: Int = 8) -> [(screen: String, result: Result<Document, Error>)] {
        guard let catalog = LoomScreenResolver.sources else { return [] }
        let active = activeModuleOverrides()
        var out: [(screen: String, result: Result<Document, Error>)] = []
        for screen in catalog.importers(of: id).prefix(limit) {
            guard let served = catalog.source(of: screen) else { continue }
            let own = activeOverrideSource(id: screen)
            let folder = served.url.deletingLastPathComponent()
            let modules = moduleResolver(folder: folder, active: active, substitute: (id, source))
            let sourceID = own == nil ? served.url.path : directory?.appendingPathComponent(screen + ".loom").resolvedFile.path
            let result = Result {
                try LoomCompilation.document(own ?? served.text, prelude: effectivePrelude, libraries: overrideLibraries, trust: documentTrust, modules: modules, sourceID: sourceID)
            }
            out.append((screen, result))
        }
        return out
    }

    public func validateModule(id: String, source: String) -> String? {
        if let problem = moduleLock(id) { return problem }
        let compiled = compileImporters(module: id, source: source)
        guard !compiled.isEmpty else { return "no screen imports \(id)" }
        for entry in compiled {
            switch entry.result {
            case let .success(document):
                if let problem = overrideLibraries.violation(document, trust: documentTrust) { return "\(entry.screen): \(problem)" }
            case let .failure(error):
                return "\(entry.screen) does not compile with it: \(error)"
            }
        }
        return nil
    }

}
