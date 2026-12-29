import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class StaticStyleTests: XCTestCase {
    func testSharedAppearanceCopiesOnWrite() throws {
        let document = try Document(data: LoomCompiler.compile("""
        state rows = [1, 2, 3]
        state width = 1
        VStack {
            for row in rows {
                Rect().border("#123456", 2).shadow(radius: 3).frame(width: 40, height: 40).opacity(row == 2 ? 0.5 : 1)
            }
        }
        """).encoded())
        let runtime = LoomRustSession(document: document, trust: .app)
        func rows(_ runtime: LoomRustSession) -> [Element] { runtime.root.children[0].children.flatMap(\.children) }
        let rects = rows(runtime)
        XCTAssertEqual(rects.count, 3)
        let shared = try XCTUnwrap(rects[2].storedStyle.rare)
        rects[1].updateStyle { $0.borderWidth = 9 }
        XCTAssertEqual(rects[1].storedStyle.borderWidth, 9)
        XCTAssertEqual(rects[2].storedStyle.borderWidth, 2)
        XCTAssertEqual(rects[0].storedStyle.borderWidth, 2)
        XCTAssertEqual(shared.v.borderWidth, 2)
    }
}
