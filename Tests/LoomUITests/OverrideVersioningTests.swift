import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI
@testable import LoomTools

final class OverrideVersioningTests: XCTestCase {
    let key = Data((0..<32).map { UInt8($0 &* 5 &+ 1) })
    var build = "100"
    var abi = String(repeating: "a", count: 64)
    var revision: Int64 = 0
    var served: [String: String] = [:]
    var bases: [String: String] = [:]

    let v1 = """
    state on = false
    VStack {
        Text("title")
        Text("one")
        Text("two")
        Text("three")
        Text("four")
        Text("five")
        Toggle(value: on)
    }
    """

    override func setUp() {
        super.setUp()
        LoomCompilation.useInProcessCompiler()
        build = "100"
        abi = String(repeating: "a", count: 64)
        revision = 0
        served = [:]
        bases = ["s": v1]
        LoomScreenResolver.versioning = LoomOverrideVersioning(flavour: "beta", build: "100", abi: abi, revision: { [unowned self] in self.revision }, screen: { [unowned self] in self.served[$0] ?? "" })
        refreshVersioning()
    }

    override func tearDown() {
        LoomScreenResolver.versioning = nil
        LoomScreenResolver.lockedScreen = nil
        super.tearDown()
    }

    func refreshVersioning() {
        LoomScreenResolver.versioning = LoomOverrideVersioning(flavour: "beta", build: build, abi: abi, revision: { [unowned self] in self.revision }, screen: { [unowned self] in self.served[$0] ?? "" })
    }

    func resolver(_ dir: URL) -> LoomScreenResolver {
        let signer = LoomOverrideSigner { [key] in key }
        return LoomScreenResolver(directory: dir, prelude: nil, signer: signer, requireSignatures: true)
    }

    func reconciler(_ resolver: LoomScreenResolver) -> LoomOverrideReconciler {
        LoomOverrideReconciler(resolver: resolver, baseSource: { [unowned self] in self.bases[$0] }, bundledDocument: { [unowned self] id in
            self.bases[id].flatMap { try? LoomCompiler.compile($0) }
        })
    }

    func bundled(_ id: String = "s") throws -> Document { try LoomCompiler.compile(bases[id] ?? v1) }

    func shown(_ resolver: LoomScreenResolver, _ id: String = "s") throws -> Bool {
        if case .override = resolver.resolve(id: id, bundled: try bundled(id)).1 { return true }
        return false
    }

    func mine(_ base: String) -> String { base.replacingOccurrences(of: "Text(\"title\")", with: "Text(\"my title\")") }

    func testRecordIsSignedAndBoundToItsCopy() throws {
        let dir = tempDir()
        let resolver = resolver(dir)
        try resolver.writeOverride(id: "s", source: mine(v1), request: "rename the title", baseSource: v1)
        let record = try XCTUnwrap(resolver.record(id: "s"))
        XCTAssertEqual(record.state, .current)
        XCTAssertEqual(record.request, "rename the title")
        XCTAssertEqual(record.base, LoomOverrideBase(flavour: "beta", build: "100", revision: 0, abi: abi, screen: ""))
        XCTAssertEqual(record.baseSource, LoomOverrideRecord.sha256(v1))
        XCTAssertFalse(record.diff.isEmpty)
        XCTAssertTrue(FileManager.default.fileExists(atPath: LoomScreenResolver.signatureURL(resolver.recordURL(id: "s")).path))
        XCTAssertTrue(try shown(resolver))

        try resolver.writeOverride(id: "s", source: mine(v1), request: "make the toggle bigger", baseSource: v1)
        XCTAssertEqual(resolver.record(id: "s")?.request, "rename the title\nmake the toggle bigger")
        XCTAssertEqual(resolver.record(id: "s")?.created, record.created)

        let url = resolver.recordURL(id: "s")
        var tampered = try JSONSerialization.data(withJSONObject: record.json, options: [.sortedKeys])
        tampered.append(32)
        try tampered.write(to: url)
        XCTAssertNil(resolver.record(id: "s"))
        XCTAssertFalse(try shown(resolver))
        try (mine(v1) + "\n").write(to: dir.appendingPathComponent("s.loom"), atomically: true, encoding: .utf8)
        XCTAssertFalse(try shown(resolver), "a copy that doesn't match its record is never shown")

        try resolver.writeOverride(id: "s", source: mine(v1), baseSource: v1)
        try FileManager.default.copyItem(at: dir.appendingPathComponent("s.loom"), to: dir.appendingPathComponent("t.loom"))
        try FileManager.default.copyItem(at: dir.appendingPathComponent("s.loom.sig"), to: dir.appendingPathComponent("t.loom.sig"))
        try FileManager.default.copyItem(at: url, to: resolver.recordURL(id: "t"))
        try FileManager.default.copyItem(at: LoomScreenResolver.signatureURL(url), to: LoomScreenResolver.signatureURL(resolver.recordURL(id: "t")))
        XCTAssertNil(resolver.record(id: "t"), "a record moved to another screen does not verify")

        try resolver.removeOverride(id: "s")
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: LoomScreenResolver.signatureURL(url).path))
    }

    func testSignatureSidecarWithANonASCIICharacterIsRejected() {
        let sidecar = Data((String(repeating: "0", count: 62) + "é\n").utf8)
        XCTAssertNil(LoomOverrideSigner.decode(sidecar))
        XCTAssertEqual(LoomOverrideSigner { [key] in key }.verify(fileName: "s.loom", data: Data(), sidecar: sidecar), .mismatch)
    }

    func testWatcherMapsRecordFilesToTheirScreen() {
        XCTAssertEqual(LoomOverrideWatcher.screenId(ofFile: "main.split.loom.record"), "main.split")
        XCTAssertEqual(LoomOverrideWatcher.screenId(ofFile: "main.split.loom.record.sig"), "main.split")
        XCTAssertEqual(LoomOverrideWatcher.screenId(ofFile: "main.split.loom"), "main.split")
        XCTAssertNil(LoomOverrideWatcher.screenId(ofFile: "main.split.record"))
    }

    func testAgentWriteReloadsWithBaselineImportsAndHonoursSignedSibling() throws {
        let dir = tempDir()
        let screens = tempDir()
        defer {
            try? FileManager.default.removeItem(at: dir)
            try? FileManager.default.removeItem(at: screens)
        }
        let base = screens.appendingPathComponent("s.loom")
        let part = "import \"./label.loom\"\ncomponent Row { Text(label) }"
        let label = "let label = \"Baseline\""
        let source = "import \"./parts.loom\"\nstate count = 0\nRow()"
        try source.write(to: base, atomically: true, encoding: .utf8)
        try part.write(to: screens.appendingPathComponent("parts.loom"), atomically: true, encoding: .utf8)
        try label.write(to: screens.appendingPathComponent("label.loom"), atomically: true, encoding: .utf8)
        func host() -> LoomDirectoryHost {
            LoomDirectoryHost(bundled: { ["s": base] }, overrides: dir, renderDirectory: dir, prelude: nil,
                              context: { LoomUIContext(theme: .light, localize: { $0 }) },
                              signer: LoomOverrideSigner { [key] in key }, requireSignatures: true)
        }
        let edited = source.replacingOccurrences(of: "count = 0", with: "count = 1")
        let written = LoomAgentTools(host: host()).call("loom_write_screen", ["id": "s", "source": edited])
        XCTAssertEqual(written["ok"] as? Bool, true, "\(written)")
        let fresh = host()
        let bundled = try XCTUnwrap(fresh.bundledDocument(of: "s"))
        let origin = LoomScreenOrigin.override(dir.appendingPathComponent("s.loom"))
        XCTAssertEqual(fresh.resolver.resolve(id: "s", bundled: bundled).1, origin)
        let sibling = dir.appendingPathComponent("label.loom")
        XCTAssertFalse(FileManager.default.fileExists(atPath: sibling.path))
        let custom = Data("let label = \"Custom\"".utf8)
        try custom.write(to: sibling)
        guard case .rejectedOverride = fresh.resolver.resolve(id: "s", bundled: bundled).1 else {
            return XCTFail("an unsigned override module must fail validation")
        }
        let signature = try XCTUnwrap(fresh.resolver.signer?.signature(fileName: "label.loom", data: custom))
        try LoomOverrideSigner.encode(signature).write(to: LoomScreenResolver.signatureURL(sibling))
        let result = fresh.resolver.resolve(id: "s", bundled: bundled)
        XCTAssertEqual(result.1, origin)
        XCTAssertTrue(result.0.encoded().range(of: Data("Custom".utf8)) != nil)
    }

    func testLargeOverrideRecordsAndMergesAcrossBuildAndRevision() throws {
        let dir = tempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let resolver = resolver(dir)
        let padding = (0 ..< 2200).map { "// original line \($0)" }.joined(separator: "\n")
        let base = v1 + "\n" + padding
        let ours = base.replacingOccurrences(of: "// original line", with: "// customized line")
        try resolver.writeOverride(id: "s", source: ours, baseSource: base)
        let record = try XCTUnwrap(resolver.record(id: "s"))
        XCTAssertFalse(record.diff.isEmpty)
        XCTAssertEqual(record.baseSource, LoomOverrideRecord.sha256(base))
        build = "101"
        revision = 2
        served["s"] = "new-screen"
        bases["s"] = mine(base)
        refreshVersioning()
        XCTAssertEqual(reconciler(resolver).reconcile(id: "s"), .reapplied)
        XCTAssertEqual(resolver.activeOverrideSource(id: "s").map(LoomOverrideRecord.sha256), LoomOverrideRecord.sha256(mine(ours)))
    }

    func testLargeEscapedDiffRoundTripsWithinTheSignedRecordLimit() throws {
        let dir = tempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let resolver = resolver(dir)
        let base = "//" + String(repeating: "\"", count: 850_000) + "\nText(\"old\")"
        let ours = "//" + String(repeating: "\\", count: 850_000) + "\nText(\"old\")"
        try resolver.writeOverride(id: "s", source: ours, baseSource: base)
        let record = try XCTUnwrap(resolver.record(id: "s"))
        XCTAssertEqual(record.baseSource, LoomOverrideRecord.sha256(base))
        XCTAssertFalse(record.diff.isEmpty)
    }

    func testAgentToolsRecordTheRequestAndReportVersions() throws {
        let dir = tempDir()
        let screens = tempDir()
        let base = screens.appendingPathComponent("s.loom")
        try v1.write(to: base, atomically: true, encoding: .utf8)
        let host = LoomDirectoryHost(bundled: { ["s": base] }, overrides: dir, renderDirectory: tempDir(), prelude: nil,
                                     context: { LoomUIContext(theme: .light, localize: { $0 }) }, signer: LoomOverrideSigner { [key] in key }, requireSignatures: true)
        let tools = LoomAgentTools(host: host)
        let written = tools.call("loom_write_screen", ["id": "s", "source": mine(v1), "request": "rename the title"])
        XCTAssertEqual(written["version"] as? Int, 1, "\(written)")
        let report = tools.call("loom_version", [:])
        XCTAssertEqual(report["flavour"] as? String, "beta")
        XCTAssertEqual(report["build"] as? String, "100")
        let changes = try XCTUnwrap(report["changes"] as? [[String: Any]])
        XCTAssertEqual(changes.first?["state"] as? String, "current")
        XCTAssertEqual(changes.first?["request"] as? String, "rename the title")
        XCTAssertEqual(changes.first?["shown"] as? Bool, true)
        XCTAssertEqual(tools.call("loom_read_screen", ["id": "s"])["source"] as? String, mine(v1))

        let v2 = v1.replacingOccurrences(of: "Text(\"title\")", with: "Text(\"Title\")")
        try v2.write(to: base, atomically: true, encoding: .utf8)
        build = "101"
        refreshVersioning()
        XCTAssertEqual(tools.call("loom_read_screen", ["id": "s"])["source"] as? String, v2, "a stale change is not what the agent reads")
        guard case .pending = host.reconciler.reconcile(id: "s") else { return XCTFail() }
        XCTAssertEqual(host.screens().first?.origin, "bundled, change waiting to be redone")
        let pending = try XCTUnwrap(tools.call("loom_pending_changes", [:])["changes"] as? [[String: Any]])
        XCTAssertEqual(pending.first?["id"] as? String, "s")
        XCTAssertEqual(pending.first?["request"] as? String, "rename the title")
        XCTAssertTrue((pending.first?["diff"] as? String)?.contains("+    Text(\"my title\")") == true)
        let failed = try XCTUnwrap(tools.call("loom_pending_changes", ["failed": "s", "reason": "no title"])["changes"] as? [[String: Any]])
        XCTAssertEqual(failed.first?["state"] as? String, "failed")
    }
}
