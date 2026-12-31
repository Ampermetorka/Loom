import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI
@testable import LoomTools

extension UserPreludeTests {
    var skinFile: URL { directory.appendingPathComponent("Skins/test.tgskin") }

    func relaunch(abi: String = "abi-1", signer: LoomOverrideSigner? = nil, bundled: (folder: URL, build: String)? = nil) -> (LoomUserPrelude, LoomScreenResolver, () -> Int) {
        let store = LoomUserPrelude(), before = providerCalls
        return (store, install(store, abi: abi, warm: false, signer: signer, bundled: bundled), { self.providerCalls - before })
    }

    func testARelaunchShowsSkinnedScreensBeforeTheWarmUp() throws {
        activateSkin(inset: 23)
        _ = install(LoomUserPrelude())
        let before = counter.counts.main + counter.counts.background

        let (store, resolver, asked) = relaunch()
        XCTAssertTrue(store.isPrimed)
        let main = try bundled("settings.main")
        let (document, origin) = resolver.resolve(id: "settings.main", bundled: main)
        XCTAssertEqual(origin, .userPrelude(skinFile), "the first resolve after a relaunch already takes the skinned copy")
        XCTAssertEqual(text(document), "23")
        XCTAssertEqual(text(resolver.resolve(id: "settings.rows", bundled: try bundled("settings.rows")).0), "14")
        XCTAssertEqual(resolver.resolve(id: "settings.rows", bundled: try bundled("settings.rows")).1, .userPrelude(skinFile))
        let locked = try bundled("settings.locked")
        XCTAssertEqual(resolver.resolve(id: "settings.locked", bundled: locked).1, .bundled)
        XCTAssertEqual(store.status(id: "pay.sheet"), .inactive)
        guard case let .userPreludeFallback(_, reason) = resolver.resolve(id: "player", bundled: try bundled("player")).1 else { return XCTFail("a refused screen keeps its reason") }
        XCTAssertTrue(reason.contains("host.logout"), reason)
        XCTAssertEqual(asked(), 0, "nothing lists or reads screen sources before the warm-up")
        XCTAssertEqual(counter.counts.main + counter.counts.background, before, "nothing compiles")

        settle(store) { $0.refresh() }
        XCTAssertEqual(store.compiles, 0)
        let (again, againOrigin) = resolver.resolve(id: "settings.main", bundled: main)
        XCTAssertEqual(againOrigin, .userPrelude(skinFile))
        XCTAssertTrue(again.identityToken === document.identityToken, "the warm-up confirms the restored copy instead of replacing it")
        XCTAssertEqual(resolver.resolve(id: "player", bundled: try bundled("player")).1, .userPreludeFallback(skinFile, reason))
    }

    func testTheLaunchIndexFollowsTheSkinTheAbiAndTheKey() throws {
        activateSkin(inset: 23)
        _ = install(LoomUserPrelude())
        let main = try bundled("settings.main")

        activateSkin(inset: 16)
        let (changed, changedResolver, _) = relaunch()
        XCTAssertFalse(changed.isPrimed, "another skin never takes the previous skin's copies")
        XCTAssertEqual(changedResolver.resolve(id: "settings.main", bundled: main).1, .bundled)

        activateSkin(inset: 23)
        XCTAssertFalse(relaunch(abi: "abi-2").0.isPrimed, "a new app build compiles again")
        XCTAssertFalse(relaunch(signer: LoomOverrideSigner { Data(repeating: 9, count: 32) }).0.isPrimed, "an index signed with another key is ignored")
        XCTAssertTrue(relaunch().0.isPrimed)

        let index = cacheDirectory.appendingPathComponent("launch.index")
        var bytes = try Data(contentsOf: index)
        bytes[bytes.count - 2] ^= 1
        try bytes.write(to: index)
        XCTAssertFalse(relaunch().0.isPrimed, "a tampered index is never read")

        LoomScreenResolver.activeSkin = nil
        XCTAssertFalse(relaunch().0.isPrimed, "without a skin nothing is restored")
    }

    func testAFirstStartTakesThePagesOfTheAppOnlyWhenTheyMatchIt() throws {
        activateSkin(inset: 23)
        let user: URL = cacheDirectory, pages = user.deletingLastPathComponent().appendingPathComponent("pages"), signer = LoomUserPrelude.bundledSigner
        cacheDirectory = pages
        _ = install(LoomUserPrelude(), abi: LoomUserPrelude.bundledABI(build: "1"), signer: signer)
        let main = try bundled("settings.main"), page = try XCTUnwrap(cacheFile(of: "settings.main", signer: signer))
        let other = skin(inset: 23, file: "other")
        LoomScreenResolver.activeSkin = { other }
        _ = install(LoomUserPrelude(), abi: LoomUserPrelude.bundledABI(build: "1"), signer: signer)
        activateSkin(inset: 23)
        cacheDirectory = user
        func start(build: String = "1", primed: Bool, compiles: Int, shows: String, line: UInt = #line) {
            try? FileManager.default.removeItem(at: user)
            let (store, resolver, _) = relaunch(abi: "abi-1", bundled: (pages, build))
            XCTAssertEqual(store.isPrimed, primed, line: line)
            if primed { _ = resolver.resolve(id: "settings.main", bundled: main) }
            settle(store) { $0.refresh() }
            XCTAssertEqual(store.compiles, compiles, line: line)
            XCTAssertEqual(text(resolver.resolve(id: "settings.main", bundled: main).0), shows, line: line)
        }
        start(primed: true, compiles: 0, shows: "23")
        start(build: "2", primed: false, compiles: 3, shows: "23")
        activateSkin(inset: 16)
        start(primed: false, compiles: 3, shows: "16")
        activateSkin(inset: 23)
        let source = sources["settings.main"]
        sources["settings.main"] = "state on = false\nText(pageInset + 1)"
        start(primed: true, compiles: 1, shows: "24")
        sources["settings.main"] = source

        var bytes = try Data(contentsOf: page)
        bytes[bytes.count - 1] ^= 1
        try bytes.write(to: page)
        start(primed: true, compiles: 1, shows: "23")
        XCTAssertEqual(try Data(contentsOf: page), bytes, "the folder of the app is never written")
        for file in try FileManager.default.contentsOfDirectory(at: pages, includingPropertiesForKeys: nil) where file.pathExtension == "sig" {
            try LoomOverrideSigner.encode(Data(repeating: 1, count: 32)).write(to: file)
        }
        start(primed: false, compiles: 3, shows: "23")
    }

    func testAPageOfTheAppIsUsedInAnotherFolderWhenItsModuleIsTheSame() throws {
        activateSkin(inset: 23)
        let root = cacheDirectory.deletingLastPathComponent(), text = "import \"./row.loom\"\nFeedRow()"
        func start(_ name: String, row: String, abi: String, signer: LoomOverrideSigner? = nil, bundled: (folder: URL, build: String)? = nil) throws -> Int {
            let folder = root.appendingPathComponent(name).resolvingSymlinksInPath(), store = LoomUserPrelude()
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try "component FeedRow() { Text(\"\\(pageInset) \(row)\") }".write(to: folder.appendingPathComponent("row.loom"), atomically: true, encoding: .utf8)
            cacheDirectory = root.appendingPathComponent(name + "-pages")
            _ = install(store, abi: abi, signer: signer, bundled: bundled, screens: {
                $0([LoomUserPrelude.Screen(id: "news.home", sourceID: folder.path + "/news.home.loom", modules: LoomModules.fileResolver(root: folder), source: { Data(text.utf8) })])
            })
            return store.compiles
        }
        XCTAssertEqual(try start("packed", row: "a", abi: LoomUserPrelude.bundledABI(build: "1"), signer: LoomUserPrelude.bundledSigner), 1)
        let pages = (folder: root.appendingPathComponent("packed-pages"), build: "1")
        XCTAssertEqual(try start("same", row: "a", abi: "abi-1", bundled: pages), 0)
        XCTAssertEqual(try start("changed", row: "b", abi: "abi-1", bundled: pages), 1)
        XCTAssertEqual(try start("collision", row: "b", abi: LoomUserPrelude.bundledABI(build: "1"), bundled: pages), 1)
        XCTAssertEqual(try start("again", row: "a", abi: "abi-1", bundled: pages), 0)
    }
}
