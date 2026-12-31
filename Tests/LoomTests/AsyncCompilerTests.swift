import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class AsyncCompilerTests: XCTestCase {
    private func testLibraries() -> LoomLibraries {
        let api = LoomLibrary(name: "api", summary: "Test async API.", functions: [
            LoomFunction("secret", [], kind: .async, access: .app, summary: "App-only async."),
            LoomFunction("ping", [], kind: .action, access: .public, summary: "Sync action."),
            LoomFunction("confirm", ["event", "title", "text"], kind: .action, access: .user, summary: "Legacy event confirm."),
            LoomFunction("confirm", ["title", "text"], kind: .async, access: .user, summary: "Async confirm."),
        ])
        return LoomLibraries.standard.merged(with: LoomLibraries([api]))
    }

    private func compile(_ source: String) throws -> Document { try LoomCompiler.compile(source, libraries: testLibraries()) }

    func testFunctionUsesDistinguishOverloadsAndTrackEdits() throws {
        var doc = try compile("""
        import api
        on confirmed(ok) { api.ping() }
        on go() {
            if true {
                api.confirm("confirmed", "T", "B")
                let ok = await api.confirm("T", "B")
            }
        }
        Text("test")
        """)
        let uses = try XCTUnwrap(doc.functionUses)
        XCTAssertEqual(Set(uses.filter { $0.0 == "api.confirm" }.compactMap { $0.1 }), [.async, .action])
        let libs = testLibraries()
        XCTAssertNil(libs.violation(doc, trust: .user))
        doc.functions.append("api.secret")
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("api.secret needs app access"))
        doc.functions.removeLast()
        let index = try XCTUnwrap(doc.functions.firstIndex(of: "api.confirm"))
        doc.functions[index] = "api.secret"
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("api.secret"))
    }

    func testDocumentCachesAsyncFlagAcrossActionEditsAndDecode() throws {
        let libs = testLibraries()
        var doc = try compile("""
        import api
        on go() { api.ping() }
        Text("ok")
        """)
        XCTAssertEqual(Mirror(reflecting: doc).descendant("hasAsyncActions") as? Bool, false)
        XCTAssertTrue(libs.resolve(doc, trust: .user).asyncAllowed.isEmpty)
        let sync = doc
        let index = Int(try XCTUnwrap(doc.handlers.first?.action))
        doc.actions[index].ops = [.awaitHost(function: 0, args: [], timeout: -1, resultLocal: -1, resume: -1, catchLocal: -1, onError: -1)]
        doc.functions[0] = "api.secret"
        XCTAssertTrue(doc.hasAsyncActions)
        XCTAssertFalse(sync.hasAsyncActions)
        XCTAssertEqual(libs.resolve(doc, trust: .user).asyncAllowed, [false])
        XCTAssertTrue(try Document(data: doc.encoded()).hasAsyncActions)
        XCTAssertTrue(try XCTUnwrap(libs.violation(doc, trust: .user)).contains("needs app access"))
        doc.actions[index] = Action(ops: [])
        XCTAssertFalse(doc.hasAsyncActions)
        doc.actions[index].exclusive = true
        XCTAssertTrue(doc.hasAsyncActions)
        doc.actions.removeAll()
        XCTAssertFalse(doc.hasAsyncActions)
    }
}
