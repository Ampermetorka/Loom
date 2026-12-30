import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class ScreenResolverTests: XCTestCase {
    private final class Prelude: LoomPreludeLookup {
        var answer: (Document, LoomScreenOrigin)?
        var asked: [String] = []
        var refused: [String] = []

        func refuse(_ id: String) { refused.append(id) }

        func lookup(id: String, bundled: Document, resolver: LoomScreenResolver, opening _: Bool) -> (Document, LoomScreenOrigin)? {
            asked.append(id)
            return answer
        }
    }

    private struct Broken: Error {}

    private let key = Data((0..<32).map { UInt8($0) })
    private let base = "state query = \"\"\nText(\"served\")"
    private let changed = "state query = \"\"\nText(\"changed\")"
    private let importing = "import \"./row.loom\"\nstate query = \"\"\nVStack { Text(\"changed\") Row() }"
    private let prelude = Prelude()
    private var root: URL!
    private var overrides: URL!
    private let compilers = (LoomCompilation.compile, LoomCompilation.compileWithModules)

    override func setUp() {
        super.setUp()
        root = FileManager.default.temporaryDirectory.appendingPathComponent("loom-resolver-\(UUID().uuidString)").resolvingSymlinksInPath()
        overrides = root.appendingPathComponent("overrides")
        try? FileManager.default.createDirectory(at: overrides, withIntermediateDirectories: true)
        LoomCompilation.compile = { try LoomCompiler.compileWithSourceMap($0, prelude: $1, libraries: $2, trust: $3) }
        LoomCompilation.compileWithModules = { try LoomCompiler.compileWithSourceMap($0, prelude: $1, libraries: $2, trust: $3, modules: $4, sourceID: $5) }
    }

    override func tearDown() {
        (LoomCompilation.compile, LoomCompilation.compileWithModules) = compilers
        LoomScreenResolver.activeSkin = nil
        LoomScreenResolver.lockedScreen = nil
        LoomScreenResolver.versioning = nil
        LoomScreenResolver.sources = nil
        try? FileManager.default.removeItem(at: root)
        super.tearDown()
    }

    private func resolver() -> LoomScreenResolver {
        var resolver = LoomScreenResolver(directory: overrides, prelude: nil, signer: LoomOverrideSigner { [key] in key }, requireSignatures: true)
        resolver.preludeLookup = prelude
        return resolver
    }

    private func compile(_ source: String) throws -> Document {
        try LoomCompiler.compile(source, trust: .user)
    }

    private func origin(_ resolver: LoomScreenResolver) throws -> LoomScreenOrigin {
        let bundled = try compile(base)
        let (document, origin) = resolver.resolve(id: "news", bundled: bundled)
        if !origin.isUserChange { XCTAssertEqual(document, bundled) }
        return origin
    }

    private var change: URL { overrides.appendingPathComponent("news.loom") }

    func testOnlyASignedCopyIsShown() throws {
        var resolver = resolver()
        try resolver.writeOverride(id: "news", source: changed)
        try Data(base.utf8).write(to: change)
        XCTAssertEqual(try origin(resolver), .rejectedOverride(change, "signature does not match"))
        resolver.signer = nil
        XCTAssertEqual(try origin(resolver), .rejectedOverride(change, "no signing key"))
        XCTAssertThrowsError(try resolver.writeOverride(id: "news", source: changed))
        try FileManager.default.removeItem(at: LoomScreenResolver.signatureURL(change))
        XCTAssertEqual(try origin(resolver), .rejectedOverride(change, "not signed"))
        resolver.requireSignatures = false
        XCTAssertEqual(try origin(resolver), .override(change))
    }

    func testAProtectedScreenTakesOnlyTheProtectedComponentsOfASkin() throws {
        let replacement = try compile(changed)
        let source = root.appendingPathComponent("ocean.skin")
        let skin = LoomScreenResolver.Skin(prelude: "a", protectedPrelude: "b", source: source, isLocked: { _ in false }, isProtected: { $0 == "news" },
                                           replacement: { _ in replacement }, failed: { _ in false }, official: true)
        LoomScreenResolver.activeSkin = { skin }
        XCTAssertEqual(skin.prelude(for: "news", base: "a"), "b")
        XCTAssertEqual(skin.prelude(for: "chat", base: "a"), "a")
        XCTAssertEqual(try origin(resolver()), .bundled)
        XCTAssertEqual(prelude.asked, ["news"])
        XCTAssertTrue(LoomScreenOrigin.userPrelude(source).isOfficialSkin)
        XCTAssertFalse(LoomScreenOrigin.userPrelude(root).isOfficialSkin)
    }

    private func serve() throws -> (resolver: LoomScreenResolver, bundled: Document) {
        let served = root.appendingPathComponent("served")
        try FileManager.default.createDirectory(at: served, withIntermediateDirectories: true)
        let screen = served.appendingPathComponent("news.loom")
        try Data("import \"./row.loom\"\nstate query = \"\"\nVStack { Row() }".utf8).write(to: screen)
        try Data("component Row() { Text(\"served\") }".utf8).write(to: served.appendingPathComponent("row.loom"))
        let catalog = LoomSourceCatalog()
        catalog.update(screens: ["news": screen])
        LoomScreenResolver.sources = catalog
        let source = try XCTUnwrap(catalog.source(of: "news"))
        let bundled = try LoomCompiler.compile(source.text, trust: .user, modules: LoomModules.fileResolver(root: served), sourceID: source.url.path)
        return (resolver(), bundled)
    }

    private func changeRow(_ source: String?, at time: TimeInterval, _ resolver: LoomScreenResolver) throws {
        if let source { try resolver.writeOverride(id: "row", source: source) } else { try resolver.removeOverride(id: "row") }
        #if !os(Windows)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: time)], ofItemAtPath: overrides.path)
        #endif
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
    }

    func testAChangedModuleReachesTheScreensThatImportIt() throws {
        let (resolver, bundled) = try serve()
        let module = overrides.appendingPathComponent("row.loom")
        XCTAssertEqual(resolver.resolve(id: "news", bundled: bundled).1, .bundled)
        try changeRow("component Row() { Text(\"changed\") }", at: 1000, resolver)
        let (document, origin) = resolver.resolve(id: "news", bundled: bundled)
        XCTAssertEqual(origin, .override(module))
        XCTAssertNotEqual(document, bundled)
        try changeRow("component Row(", at: 2000, resolver)
        let (kept, rejected) = resolver.resolve(id: "news", bundled: bundled)
        XCTAssertEqual(kept, bundled)
        guard case .rejectedOverride(module, _) = rejected else { return XCTFail("\(rejected)") }
        try changeRow(nil, at: 3000, resolver)
        XCTAssertEqual(resolver.resolve(id: "news", bundled: bundled).1, .bundled)
        XCTAssertEqual(LoomScreenResolver.moduleDependents(["row"], among: ["news", "chat"]), ["news"])
    }

    func testAModuleIsCheckedWithTheScreensThatImportIt() throws {
        let (resolver, _) = try serve()
        XCTAssertNil(resolver.validateModule(id: "row", source: "component Row() { Text(\"changed\") }"))
        XCTAssertTrue(resolver.validateModule(id: "row", source: "component Line() { Text(\"changed\") }")?.hasPrefix("news does not compile with it") == true)
        XCTAssertEqual(resolver.validateModule(id: "other", source: base), "no screen imports other")
        LoomScreenResolver.lockedScreen = { $0 == "news" }
        LoomScreenResolver.sources?.update(screens: [:])
        XCTAssertFalse(resolver.isModule("row"))
    }

    func testTheCompileCacheKeepsTheLastResultOfAScreen() throws {
        let cache = LoomOverrideCompileCache()
        let document = try compile(base)
        func get(_ source: String = "a", prelude: String? = nil, trust: LoomTrust = .user, refuses: Bool = false, _ result: @escaping () throws -> Document) -> Document? {
            try? cache.document(id: "news", source: Data(source.utf8), prelude: prelude, trust: trust, refusesSensitive: refuses, compile: result)
        }
        XCTAssertEqual(get { document }, document)
        XCTAssertEqual(get { throw Broken() }, document)
        XCTAssertEqual(cache.compiles, 1)
        XCTAssertNil(get("b") { throw Broken() })
        XCTAssertNil(get("b") { document })
        XCTAssertEqual(cache.compiles, 2)
        XCTAssertNil(get("c") { throw LoomCompilation.Failure(message: "restarting", transient: true) })
        XCTAssertEqual(get("c") { document }, document)
        XCTAssertEqual(cache.compiles, 4)
        for (prelude, trust, refuses) in [("p", LoomTrust.user, false), ("p", .app, false), ("p", .app, true)] {
            XCTAssertEqual(get("c", prelude: prelude, trust: trust, refuses: refuses) { document }, document)
        }
        XCTAssertEqual(cache.compiles, 7)
    }

    func testTheCompileCacheDropsItsOldestScreen() throws {
        let cache = LoomOverrideCompileCache(), document = try compile(base)
        func get(_ id: Int) throws {
            _ = try cache.document(id: String(id), source: Data(), prelude: nil, trust: .user) { document }
        }
        let limit = LoomOverrideCompileCache.maximumEntries
        for id in 0...limit { try get(id) }
        try get(limit)
        XCTAssertEqual(cache.compiles, limit + 1)
        try get(0)
        XCTAssertEqual(cache.compiles, limit + 2)
    }

    func testAChangedScreenThatImportsIsCompiledOnce() throws {
        let (fresh, bundled) = try serve()
        let cache = LoomOverrideCompileCache()
        var resolver = fresh
        resolver.cache = cache
        try resolver.writeOverride(id: "news", source: importing)
        resolver.warm(id: "news")
        for _ in 0..<3 {
            let (document, origin) = resolver.resolve(id: "news", bundled: bundled)
            XCTAssertEqual(origin, .override(change))
            XCTAssertEqual(document, fresh.resolve(id: "news", bundled: bundled).0)
        }
        XCTAssertEqual(cache.compiles, 1)
    }

    func testAKeptScreenFollowsEverythingItsCompileReads() throws {
        var (fresh, bundled) = try serve()
        let cache = LoomOverrideCompileCache()
        let served = root.appendingPathComponent("served")
        let catalog = try XCTUnwrap(LoomScreenResolver.sources)
        func check(isShown: Bool = true, line: UInt = #line) {
            var kept = fresh
            kept.cache = cache
            let compiles = cache.compiles
            let (document, origin) = kept.resolve(id: "news", bundled: bundled)
            XCTAssertEqual(origin.isUserChange, isShown, line: line)
            XCTAssertEqual(document.encoded(), fresh.resolve(id: "news", bundled: bundled).0.encoded(), line: line)
            XCTAssertEqual(kept.resolve(id: "news", bundled: bundled).0, document, line: line)
            XCTAssertEqual(cache.compiles, compiles + 1, line: line)
        }
        func put(_ name: String, _ source: String) throws { try Data(source.utf8).write(to: served.appendingPathComponent(name)) }
        try fresh.writeOverride(id: "news", source: importing)
        check()
        try put("cell.loom", "component Cell() { Text(\"cell\") }")
        try put("row.loom", "import \"./cell.loom\"\ncomponent Row() { Cell() }")
        check()
        try put("cell.loom", "component Cell() { Text(\"updated\") }")
        check()
        try changeRow("component Row() { Text(\"caf\u{e9}\") }", at: 1000, fresh)
        check()
        try changeRow("component Row() { Text(\"cafe\u{301}\") }", at: 2000, fresh)
        check()
        let row = overrides.appendingPathComponent("row.loom")
        try Data("component Row() { Text(\"unsigned\") }".utf8).write(to: row)
        check(isShown: false)
        try FileManager.default.removeItem(at: LoomScreenResolver.signatureURL(row))
        check(isShown: false)
        try changeRow("component Row(", at: 3000, fresh)
        check(isShown: false)
        try changeRow("component Row() { Text(\"mine\") }", at: 4000, fresh)
        check()
        LoomScreenResolver.lockedScreen = { $0 == "safe" }
        try put("safe.loom", "import \"./row.loom\"\nRow()")
        catalog.update(screens: ["news": served.appendingPathComponent("news.loom"), "safe": served.appendingPathComponent("safe.loom")])
        check()
        try changeRow(nil, at: 5000, fresh)
        try FileManager.default.removeItem(at: served.appendingPathComponent("cell.loom"))
        check(isShown: false)
        try put("cell.loom", "component Cell() { Text(\"back\") }")
        check()
        LoomScreenResolver.sources = nil
        check(isShown: false)
        LoomScreenResolver.sources = catalog
        check()
        try fresh.writeComponents("let pad = 8")
        check()
        fresh.libraries = LoomLibraries()
        check()
        fresh.overrideTrust = .app
        check()
    }

    func testAScreenFollowsAModuleThatOnlyAChangedModuleImports() throws {
        var (resolver, bundled) = try serve()
        let cache = LoomOverrideCompileCache()
        resolver.cache = cache
        let cell = root.appendingPathComponent("served/cell.loom")
        try Data("component Cell() { Text(\"cell\") }".utf8).write(to: cell)
        try changeRow("import \"./cell.loom\"\ncomponent Row() { Cell() }", at: 1000, resolver)
        let first = resolver.resolve(id: "news", bundled: bundled).0
        XCTAssertEqual(resolver.resolve(id: "news", bundled: bundled).0, first)
        XCTAssertEqual(cache.compiles, 1)
        try Data("component Cell() { Text(\"updated\") }".utf8).write(to: cell)
        XCTAssertNotEqual(resolver.resolve(id: "news", bundled: bundled).0, first)
        XCTAssertEqual(cache.compiles, 2)
    }

    func testAnOpeningDuringTheWarmUpWaitsForItsCompile() throws {
        var (resolver, bundled) = try serve()
        let cache = LoomOverrideCompileCache()
        resolver.cache = cache
        try resolver.writeOverride(id: "news", source: importing)
        let compile = try XCTUnwrap(LoomCompilation.compileWithModules)
        let started = DispatchSemaphore(value: 0), opened = expectation(description: "opened")
        let proceed = DispatchSemaphore(value: 0)
        LoomCompilation.compileWithModules = {
            started.signal()
            proceed.wait()
            return try compile($0, $1, $2, $3, $4, $5)
        }
        DispatchQueue.global().async { [resolver] in resolver.warm(id: "news") }
        XCTAssertEqual(started.wait(timeout: .now() + 10), .success)
        DispatchQueue.global().async { [resolver] in
            XCTAssertEqual(resolver.resolve(id: "news", bundled: bundled).1, .override(self.change))
            opened.fulfill()
        }
        proceed.signal()
        proceed.signal()
        wait(for: [opened], timeout: 10)
        XCTAssertEqual(cache.compiles, 1)
    }

    func testTheCompileCacheAsksForTheSameModulesAgain() throws {
        let cache = LoomOverrideCompileCache()
        let document = try compile(base)
        var folder = "/served", bytes: [UInt8] = [1], brief: [UInt8]?, asked: [String?] = []
        let modules: LoomModuleResolver = { path, importer in
            asked.append(importer)
            return LoomModuleSource(id: folder + path, text: "", bytes: importer == "/a/row.loom" ? brief ?? bytes : bytes)
        }
        func compiles(_ modules: LoomModuleResolver?) throws -> Int {
            asked = []
            let kept = try cache.document(id: "news", source: Data(), prelude: nil, trust: .user, modules: modules) { modules in
                for importer in ["/a/news.loom", "/a/row.loom", "/b/cell.loom"] { _ = try modules?("./hero.ase", importer) }
                return document
            }
            XCTAssertEqual(kept, document)
            return cache.compiles
        }
        XCTAssertEqual(try compiles(modules), 1)
        XCTAssertEqual(try compiles(modules), 1)
        XCTAssertEqual(asked, ["/a/news.loom", "/a/row.loom", "/b/cell.loom"])
        brief = [3]
        XCTAssertEqual(try compiles(modules), 2)
        brief = nil
        XCTAssertEqual(try compiles(modules), 3)
        folder = "/updated"
        XCTAssertEqual(try compiles(modules), 4)
        XCTAssertEqual(try compiles(nil), 5)
        bytes = Array(repeating: 0, count: LoomOverrideCompileCache.largestImports / 3)
        XCTAssertEqual(try compiles(modules), 6)
        XCTAssertEqual(try compiles(modules), 6)
        bytes.append(0)
        XCTAssertEqual(try compiles(modules), 7)
        XCTAssertEqual(try compiles(modules), 8)
    }
}
