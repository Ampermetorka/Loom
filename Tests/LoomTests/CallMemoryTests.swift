import LoomCompiler
@testable import LoomCore
import XCTest

final class CallMemoryTests: XCTestCase {
    func testValuesAreFreeAfterTheUpdate() throws {
        let work = "func work(x) = [1, 2, 3].map(a => [a, x].map(b => [b, a].reduce(0, (c, d) => c + d)).reduce(0, (c, d) => c + d)).reduce(0, (c, d) => c + d)"
        let document = try LoomCompiler.compile(work + "\n" + """
        state text = nil
        func marks(t) = work(1) > 0 ? [1, 2, 3].map(n => [str(n), str(t == nil)].join("")).join(",") : ""
        VStack { Text(marks(text)) Text(marks(text) + "!") }
        """)
        let runtime = LoomRustSession(document: document, trust: .app)
        _ = runtime.flush()
        func texts() -> [String] {
            var texts: [String] = []
            runtime.root.forEachDescendant { if $0.kind == .text { texts.append($0.style.text) } }
            return texts
        }
        weak var held: LoomParsedSpans?
        for _ in 0..<3 {
            autoreleasepool {
                let spans = LoomParsedSpans(plain: "a")
                held = spans
                runtime.set("text", .spans(spans))
                _ = runtime.flush()
            }
            XCTAssertEqual(texts(), ["1false,2false,3false", "1false,2false,3false!"])
            XCTAssertNotNil(held)
            runtime.set("text", .null)
            _ = runtime.flush()
            XCTAssertNil(held)
        }
    }
}
