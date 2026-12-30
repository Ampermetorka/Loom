import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class PluginLanguageTests: XCTestCase {
    private func compile(_ source: String, libraries: LoomLibraries = .standard) throws -> Document {
        try Document(data: LoomCompiler.compile(source, libraries: libraries, trust: .user).encoded())
    }

    private func wait(until condition: () -> Bool) {
        let end = Date().addingTimeInterval(1)
        while !condition(), Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.005)) }
        XCTAssertTrue(condition())
    }

    func testScopedMessagesAndJournal() throws {
        let source = """
        import events
        import journal
        state received = ""
        on send() { events.send("selected", "one"); journal.print("sent") }
        on message(topic, payload) { received = payload }
        Text(received)
        """
        let document = try compile(source)
        let scope = LoomDocumentScope()
        let other = LoomDocumentScope()
        let first = try XCTUnwrap(LoomHeadlessPage.open(document: document, libraries: scope.libraries(), trust: .user))
        let second = try XCTUnwrap(LoomHeadlessPage.open(document: document, libraries: scope.libraries(), trust: .user))
        let outside = try XCTUnwrap(LoomHeadlessPage.open(document: document, libraries: other.libraries(), trust: .user))
        XCTAssertTrue(scope.attach(first))
        XCTAssertTrue(scope.attach(second))
        XCTAssertTrue(other.attach(outside))
        XCTAssertFalse(other.attach(second))
        first.handle("send")
        wait { second.value(of: "received") == .string("one") }
        XCTAssertEqual(outside.value(of: "received"), .string(""))
        XCTAssertEqual(scope.journalEntries, ["sent"])
        XCTAssertTrue(other.journalEntries.isEmpty)
    }

    func testReopeningWithOtherScopeBindingsUsesNewScope() throws {
        let document = try compile("""
        import journal
        on log(value) { journal.print(value) }
        Text("")
        """)
        let first = LoomDocumentScope(), second = LoomDocumentScope()
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, libraries: first.libraries(), trust: .user))
        XCTAssertTrue(first.attach(runtime))
        runtime.libraries = second.libraries()
        runtime.trust = .app
        runtime.handle("log", [.string("moved")])
        XCTAssertTrue(first.journalEntries.isEmpty)
        XCTAssertEqual(second.journalEntries, ["moved"])
    }

    func testDebuggerPausesAndResumesWithoutRetainingRuntime() throws {
        guard LoomDiagnostics.isAvailable else { return }
        let doc = try compile("""
        state value = 0
        on increment() { value += 1 }
        Text(value)
        """)
        let recorder = LoomDiagnostics()
        let debugger = LoomActionDebugger()
        recorder.actionDebugger = debugger
        debugger.breakpoints = Set(doc.handlers.map(\.action))
        var runtime = recorder.withRecording { LoomHeadlessPage.open(document: doc, trust: .user) }
        runtime?.handle("increment")
        XCTAssertEqual(runtime?.value(of: "value"), .int(0))
        XCTAssertNotNil(debugger.pausedAction)
        debugger.step()
        XCTAssertEqual(runtime?.value(of: "value"), .int(1))
        runtime?.handle("increment")
        weak let weakRuntime = runtime
        runtime = nil
        XCTAssertNil(weakRuntime)
        debugger.continueExecution()
    }
}
