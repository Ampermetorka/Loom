import LoomCompiler
import LoomCore
@testable import LoomTools
import XCTest

final class EditorChromeDocumentsTests: XCTestCase {
    func testConsentGateStartsWithEmptyDetail() throws {
        let document = try LoomCompiler.compile(EditorChromeDocuments.consentGate, trust: .app)
        let runtime = LoomRules(document: document, trust: .app)
        XCTAssertEqual(runtime.value(of: "detail"), .string(""))
    }
}
