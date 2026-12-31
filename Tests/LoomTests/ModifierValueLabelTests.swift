import LoomCore
import XCTest
@testable import LoomCompiler

final class ModifierValueLabelTests: XCTestCase {
    func testNoDocumentedLabelSetsAnotherProperty() throws {
        for entry in LoomDocCatalog.modifierEntries where !entry.name.hasPrefix("on") {
            guard let label = entry.parameters.first?.name, let own = PropKey.named(entry.name),
                  let document = try? LoomCompiler.compile("Text(\"a\").\(entry.name)(\(label): 3)") else { continue }
            let keys = document.nodes.flatMap(\.props).map(\.key).filter { $0 != .text }
            XCTAssertTrue(keys.contains(own) || !keys.contains { $0 == PropKey.named(label) }, ".\(entry.name)(\(label):) sets \(keys)")
        }
    }
}
