import XCTest
import LoomCompiler
import LoomCore

final class ActionInterningTests: XCTestCase {
    func testInternedActionsRoundTripThroughSwiftDecoder() throws {
        let buttons = (0..<40).map { "Button(\"Choice \($0)\") { selected = \($0) }" }.joined(separator: "\n")
        let library = LoomLibrary(name: "api", summary: "Test API", functions: [
            LoomFunction("fetch", [], kind: .async, access: .public, summary: "Fetch.")
        ])
        let document = try LoomCompiler.compile("""
        import api
        state selected = -1
        VStack {
            \(buttons)
            Button("Async") { await api.fetch(); selected = 99 }
            Button("Sync continuation") { selected = 99 }
            Button("First choice again") { selected = 0 }
        }
        """, libraries: LoomLibraries.standard.merged(with: LoomLibraries([library])))
        let decoded = try Document(data: document.encoded())
        XCTAssertEqual(decoded.encoded(), document.encoded())
    }
}
