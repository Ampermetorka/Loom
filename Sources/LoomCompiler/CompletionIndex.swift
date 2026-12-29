import Foundation
import LoomCore
import LoomBridge

package struct LoomBrowserSearch {
    fileprivate weak var index: LoomCompletionIndex?
    fileprivate var previous: (query: String, trust: LoomTrust, matches: Set<ObjectIdentifier>)?

    package init() {}
}

package final class LoomCompletionSession {
    package init() { LoomCompletionIndex.beginSession() }
    deinit { LoomCompletionIndex.endSession() }
}

package final class LoomCompletionScope {
    package init() { LoomCompletionIndex.observeMemoryPressure() }
    deinit { LoomCompletionIndex.purge(owner: ObjectIdentifier(self)) }
}

final class LoomCompletionIndex {
    struct SearchLabel {
        let name, lowercase, initials: String

        init(_ name: String) {
            var input = symbolQuery("search", [.string(name)])
            self.name = name
            self.lowercase = input.text() ?? ""
            self.initials = input.text() ?? ""
        }
    }

    final class IndexedFunction {
        let function: LoomFunction, library: LoomLibrary
        let leaf: String, permission: String?
        let recordShapes: [LoomCompletionHints.RecordShape]

        init(_ function: LoomFunction, library: LoomLibrary, leaf: String, recordShapes: [LoomCompletionHints.RecordShape]) {
            (self.function, self.library, self.leaf, self.recordShapes) = (function, library, leaf, recordShapes)
            permission = LoomDocCatalog.extractPermission(from: function)
        }

        var entry: LoomDocEntry { LoomDocCatalog.entry(for: function, library: library, recordShapes: recordShapes) }

    }

    struct IndexedGroup {
        let functions: [IndexedFunction], minAccess: LoomAccess, entry: LoomDocEntry
    }

    struct IndexedLibrary {
        let library: LoomLibrary, minAccess: LoomAccess, entry: LoomDocEntry, functions: [IndexedFunction]
        let directFunctions: [IndexedFunction], groups: [String: IndexedGroup], sortedGroupNames: [String]
    }

    let editor: LoomBridgeObject?

    private struct CacheKey: Equatable {
        let trust: LoomTrust, grants: Set<String>?, points: [LoomDocEntry]
        let owner: ObjectIdentifier?, libraries: [LoomLibrary], prelude: LoomDocCatalog.Prelude?
        let colors, fonts, images: [String]
        let localizationKeys: [String], hints: LoomCompletionHints

        init(_ data: LoomCompletionData) {
            (trust, grants, points) = (data.trust, data.grantedPermissions, data.pluginExtensionPoints)
            owner = data.indexScope.map(ObjectIdentifier.init)
            libraries = data.libraries
            prelude = data.prelude.map(LoomDocCatalog.Prelude.init)
            colors = data.colorTokens
            fonts = data.fontStyles
            images = data.images
            localizationKeys = data.localizationKeys
            hints = data.hints
        }
    }

    private static let cacheLock = NSLock()
    private static var cache: (key: CacheKey, index: LoomCompletionIndex)?
    private static var sessionCount = 0
    #if canImport(Darwin)
    private static let pressure: DispatchSourceMemoryPressure = {
        let source = DispatchSource.makeMemoryPressureSource(eventMask: [.warning, .critical], queue: .global(qos: .utility))
        source.setEventHandler { purge() }
        source.resume()
        return source
    }()
    #endif

    let preludeEntries, colorTokens, fontStyles: [LoomDocEntry]
    let librariesByName: [String: IndexedLibrary], sortedLibraries: [IndexedLibrary], hints: LoomCompletionHints
    private let docByName: [String: LoomDocEntry], functionDocs: [String: IndexedFunction]
    private let browserEntriesLock = NSLock()
    private var browserEntriesByFunction: [ObjectIdentifier: LoomDocEntry] = [:]
    let modifierDocs: [String: LoomDocEntry]

    static var cachedIndex: LoomCompletionIndex? {
        cacheLock.lock()
        defer { cacheLock.unlock() }
        return cache?.index
    }

    static func observeMemoryPressure() {
        #if canImport(Darwin)
        _ = pressure
        #endif
    }

    static func beginSession() {
        observeMemoryPressure()
        cacheLock.lock()
        sessionCount += 1
        cacheLock.unlock()
    }

    static func endSession() {
        cacheLock.lock()
        sessionCount -= 1
        if sessionCount == 0, cache?.key.owner == nil { cache = nil }
        cacheLock.unlock()
    }

    static func purge(owner: ObjectIdentifier? = nil) {
        cacheLock.lock()
        if owner == nil || cache?.key.owner == owner { cache = nil }
        cacheLock.unlock()
    }

    static func shared(for data: LoomCompletionData) -> LoomCompletionIndex {
        let key = CacheKey(data)
        defer { withExtendedLifetime(data.indexScope) {} }
        cacheLock.lock()
        defer { cacheLock.unlock() }
        if let cache, cache.key == key { return cache.index }
        let reusable = cache.flatMap { key.prelude == $0.key.prelude ? $0.index.preludeEntries : nil }
        let shouldCache = sessionCount > 0 || key.owner != nil
        if shouldCache { cache = nil }
        let entries = reusable ?? key.prelude.map(LoomDocCatalog.preludeEntries) ?? []
        let index = LoomCompletionIndex(data: data, preludeEntries: entries)
        if shouldCache { cache = (key, index) }
        return index
    }

    private init(data: LoomCompletionData, preludeEntries: [LoomDocEntry]) {
        editor = data.makeEditorIndex()
        var docs: [String: LoomDocEntry] = [:]
        var modDocs: [String: LoomDocEntry] = [:]

        for entry in LoomDocCatalog.viewEntries { docs[entry.name] = entry }
        for entry in LoomDocCatalog.modifierEntries {
            modDocs[entry.name] = entry
            if docs[entry.name] == nil { docs[entry.name] = entry }
        }
        let extraSpanMods: [(String, String, String)] = [
            ("italic", ".italic()", "Applies italic styling to a Span."),
            ("rounded", ".rounded()", "Uses SF Rounded font design inside a Span."),
            ("code", ".code()", "Styles a Span as inline monospaced code on a rounded fill."),
            ("spoiler", ".spoiler()", "Hides a Span under interactive animated spoiler dust."),
            ("emoji", ".emoji(fileId: string)", "Replaces a Span with an inline custom emoji or animated sticker."),
            ("link", ".link(target: string)", "Makes a Span a clickable link routed to onLink."),
        ]
        for (name, sig, summary) in extraSpanMods {
            let entry = LoomDocEntry(name: name, qualifiedName: ".\(name)", category: "Modifiers · Span", kind: .modifier, signature: sig, summary: summary, example: "Span(\"text\").\(name)()", insertTemplate: "\(name)()", sourceLocation: .languageDoc(topic: "text", section: "Spans"))
            if modDocs[name] == nil { modDocs[name] = entry }
            if docs[name] == nil { docs[name] = entry }
        }
        for entry in LoomDocCatalog.stdlibEntries + LoomDocCatalog.timerEntries + [LoomDocCatalog.cancelTimerEntry] { docs[entry.name] = entry }
        for entry in LoomDocCatalog.builtinTypeEntries + LoomDocCatalog.keywordEntries where docs[entry.name] == nil { docs[entry.name] = entry }
        self.preludeEntries = preludeEntries
        for entry in preludeEntries { docs[entry.name] = entry }

        self.colorTokens = data.colorTokens.map { token in
            LoomDocEntry(name: token, qualifiedName: ".\(token)", category: "Theme Colours", kind: .token, signature: ".\(token)", summary: "Theme colour token .\(token).", example: ".color(.\(token))", insertTemplate: token)
        }
        self.fontStyles = data.fontStyles.map { style in
            LoomDocEntry(name: style, qualifiedName: ".\(style)", category: "Font Styles", kind: .token, signature: ".\(style)", summary: "Theme font style .\(style).", example: ".font(.\(style))", insertTemplate: style)
        }
        var libMap: [String: IndexedLibrary] = [:]
        var libList: [IndexedLibrary] = []
        var functionDocs: [String: IndexedFunction] = [:]
        for lib in data.libraries.sorted(by: { $0.name < $1.name }) {
            let libEntry = LoomDocCatalog.libraryEntry(lib)
            functionDocs[lib.name] = nil
            docs[lib.name] = libEntry
            let minAccess = lib.functions.map(\.access).min() ?? .public
            var indexedFunctions: [IndexedFunction] = []
            var direct: [IndexedFunction] = []
            var grouped: [String: [IndexedFunction]] = [:]
            for fn in lib.functions {
                let short = fn.name.hasPrefix(lib.name + ".") ? String(fn.name.dropFirst(lib.name.count + 1)) : fn.name
                let parts = short.split(separator: ".")
                let leaf = parts.last.map(String.init) ?? short
                let group = parts.count > 1 ? parts.dropLast().joined(separator: ".") : nil
                let idxFn = IndexedFunction(fn, library: lib, leaf: leaf, recordShapes: data.hints.recordShapes)
                docs[fn.name] = nil
                functionDocs[fn.name] = idxFn
                indexedFunctions.append(idxFn)
                if let group {
                    grouped[group, default: []].append(idxFn)
                } else {
                    direct.append(idxFn)
                }
            }

            var groupMap: [String: IndexedGroup] = [:]
            for (groupName, members) in grouped {
                let fullName = "\(lib.name).\(groupName)"
                let gMinAccess = members.map { $0.function.access }.min() ?? .public
                let perms = Set(members.compactMap(\.permission))
                let permLabel = perms.count == 1 ? perms.first : (perms.isEmpty ? nil : perms.sorted().joined(separator: ", "))
                let sampleNames = members.prefix(5).map { $0.leaf }.joined(separator: ", ")
                let gSummary = "\(members.count) functions (\(sampleNames)\(members.count > 5 ? ", …" : ""))"
                let gEntry = LoomDocEntry(
                    name: groupName,
                    qualifiedName: fullName,
                    category: "\(lib.name) · \(groupName)",
                    kind: .library,
                    signature: "\(fullName).*",
                    access: gMinAccess,
                    permission: permLabel,
                    summary: gSummary,
                    detail: "\(lib.name) group \(groupName) with \(members.count) functions: \(members.map { $0.leaf }.joined(separator: ", ")).",
                    example: members.first?.entry.example,
                    insertTemplate: groupName + ".",
                    sourceLocation: .library(name: lib.name, function: members.first?.function.name)
                )
                functionDocs[fullName] = nil
                docs[fullName] = gEntry
                groupMap[groupName] = IndexedGroup(functions: members, minAccess: gMinAccess, entry: gEntry)
            }

            let idxLib = IndexedLibrary(library: lib, minAccess: minAccess, entry: libEntry, functions: indexedFunctions,
                                        directFunctions: direct, groups: groupMap, sortedGroupNames: groupMap.keys.sorted())
            libMap[lib.name] = idxLib
            libList.append(idxLib)
        }

        self.librariesByName = libMap
        self.sortedLibraries = libList
        self.hints = data.hints
        self.docByName = docs
        self.functionDocs = functionDocs
        self.modifierDocs = modDocs
    }

    func doc(named name: String) -> LoomDocEntry? {
        docByName[name] ?? functionDocs[name]?.entry
    }

    private func browserEntries(for functions: [IndexedFunction], trust: LoomTrust, candidates: Set<ObjectIdentifier>?) -> [(ObjectIdentifier, LoomDocEntry)] {
        browserEntriesLock.lock()
        defer { browserEntriesLock.unlock() }
        return functions.compactMap { function in
            guard trust.allows(function.function.access) else { return nil }
            let id = ObjectIdentifier(function)
            guard candidates?.contains(id) != false else { return nil }
            if let cached = browserEntriesByFunction[id] { return (id, cached) }
            let entry = function.entry
            browserEntriesByFunction[id] = entry
            return (id, entry)
        }
    }

    func browserSections(trust: LoomTrust, importedLibraries: Set<String>, documentEntries: [LoomDocEntry], moduleEntries: [LoomDocEntry], pluginExtensionPoints: [LoomDocEntry], query: String, filter: LoomBrowserFilter, search: inout LoomBrowserSearch) -> [LoomBrowserSection] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        func matches(_ entry: LoomDocEntry) -> Bool {
            guard !q.isEmpty else { return true }
            return entry.name.lowercased().contains(q)
                || entry.qualifiedName.lowercased().contains(q)
                || entry.category.lowercased().contains(q)
                || entry.summary.lowercased().contains(q)
                || (entry.permission?.lowercased().contains(q) ?? false)
        }

        var sections: [LoomBrowserSection] = []

        if filter == .all {
            for (title, entries) in [
                ("This Document", documentEntries),
                ("Imported Modules", moduleEntries),
                ("Language", LoomDocCatalog.keywordEntries + LoomDocCatalog.builtinTypeEntries),
            ] {
                let items = entries.filter(matches)
                if !items.isEmpty {
                    sections.append(LoomBrowserSection(title: title, items: items))
                }
            }
        }

        if filter == .all || filter == .libraries {
            let points = pluginExtensionPoints.filter { entry in
                entry.access.map(trust.allows) != false && matches(entry)
            }
            if !points.isEmpty { sections.append(LoomBrowserSection(title: "Plugin Extension Points", items: points)) }
            let canNarrow = !q.isEmpty && q.utf8.count <= 64 && q.utf8.allSatisfy { (32...126).contains($0) }
            let candidates = search.previous.flatMap {
                canNarrow && search.index === self && $0.trust == trust && q.hasPrefix($0.query) ? $0.matches : nil
            }
            var hits = Set<ObjectIdentifier>()
            func matchingEntries(_ functions: [IndexedFunction]) -> [LoomDocEntry] {
                browserEntries(for: functions, trust: trust, candidates: candidates).compactMap { id, entry in
                    guard matches(entry) else { return nil }
                    if canNarrow { hits.insert(id) }
                    return entry
                }
            }

            let priority = hints.libraryRanks
            let orderedLibs = sortedLibraries.sorted { a, b in
                let ai = importedLibraries.contains(a.library.name)
                let bi = importedLibraries.contains(b.library.name)
                if ai != bi { return ai }
                let pa = priority[a.library.name] ?? 100
                let pb = priority[b.library.name] ?? 100
                if pa != pb { return pa < pb }
                return a.library.name < b.library.name
            }
            for lib in orderedLibs {
                guard trust.allows(lib.minAccess) else { continue }
                let isImported = importedLibraries.contains(lib.library.name)
                if !lib.sortedGroupNames.isEmpty {
                    for gName in lib.sortedGroupNames {
                        guard let group = lib.groups[gName], trust.allows(group.minAccess) else { continue }
                        let items = matchingEntries(group.functions)
                        if !items.isEmpty {
                            sections.append(LoomBrowserSection(title: "\(lib.library.name) · \(gName)", libraryName: lib.library.name, imported: isImported, items: items))
                        }
                    }
                    let directItems = matchingEntries(lib.directFunctions)
                    if !directItems.isEmpty {
                        sections.append(LoomBrowserSection(title: lib.library.name, libraryName: lib.library.name, imported: isImported, items: directItems))
                    }
                } else {
                    let items = matchingEntries(lib.functions)
                    if !items.isEmpty {
                        sections.append(LoomBrowserSection(title: lib.library.name, libraryName: lib.library.name, imported: isImported, items: items))
                    }
                }
            }
            search.index = self
            search.previous = canNarrow ? (q, trust, hits) : nil
        }

        let catalogSections: [(LoomBrowserFilter, String, [LoomDocEntry])] = [
            (.prelude, "Prelude Components", preludeEntries),
            (.stdlib, "Standard Library", LoomDocCatalog.stdlibEntries),
            (.timers, "Timers", LoomDocCatalog.timerEntries + [LoomDocCatalog.cancelTimerEntry]),
            (.views, "Views", LoomDocCatalog.viewEntries),
            (.modifiers, "Modifiers", LoomDocCatalog.modifierEntries),
        ]
        for (sectionFilter, title, entries) in catalogSections where filter == .all || filter == sectionFilter {
            let items = entries.filter(matches)
            if !items.isEmpty {
                sections.append(LoomBrowserSection(title: title, items: items))
            }
        }

        return sections
    }
}
