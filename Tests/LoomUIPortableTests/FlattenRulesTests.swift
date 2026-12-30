import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomUI
import XCTest

final class FlattenRulesTests: XCTestCase {
    private func check(_ sources: [String], _ expected: Bool, line: UInt = #line, _ rule: (Element) -> Bool) throws {
        for source in sources { XCTAssertEqual(try root(source, rule), expected, source, line: line) }
    }

    func testOnlyRowsWithoutLiveViewsAreOnePicture() throws {
        try check([
            #"HStack { Text("Title"); Spacer(); VStack { Image("star"); Rect(); Circle(); Divider() } }"#,
            #"HStack { for n in [1, 2] { Text("a") } }"#,
        ], true, Flattener.hasFlatKinds)
        try check([
            #"HStack { Text("a"); ScrollView { Text("b") } }"#,
            #"HStack { VStack { Toggle(value: false) } }"#,
            "state level = 0.5\nHStack { Slider(value: $level) }",
            "state tab = 0\nHStack { Segments(titles: [\"A\", \"B\"], binding: $tab) }",
            "state rows = [1, 2]\nHStack { for row in rows { Text(\"a\") }.onMove { rows = rows } }",
        ], false, Flattener.hasFlatKinds)
    }
}
