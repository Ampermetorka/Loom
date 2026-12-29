import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class HotUpdateTests: XCTestCase {
    final class M: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            let n = CGFloat(element.style.text.utf8.count) * 7
            return n <= maxWidth ? CGSize(width: n, height: 17) : CGSize(width: maxWidth, height: 17 * (n / max(1, maxWidth)).rounded(.up))
        }
        func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }
    }

    static let source = """
    state tick = 0
    state show = true
    state hide = false
    state items = [1, 2, 3]
    ScrollView {
        VStack(spacing: 2) {
            for i in range(12) {
                HStack(spacing: 8) {
                    Text("Row \\(i)")
                    Spacer()
                    if i % 3 == 0 && show { Text("\\(tick + i) s").hidden(hide && i == 3) }
                    Text("\\((tick * 7 + i) % 100)").opacity((tick + i) % 2 == 0 ? 1 : 0.5)
                }.padding(h: 12, v: 4)
            }
            Group {
                Text("a").hidden(hide)
                if show { Text("b \\(tick)") }
                for x in items { Text("item \\(x) \\(tick)") }
            }
        }
    }
    """

    func clearAsRenderer(_ e: Element, keepChildrenTouched: Bool) {
        e.touched = keepChildrenTouched && e.parent != nil
        e.dirty = []
        for c in e.children { clearAsRenderer(c, keepChildrenTouched: keepChildrenTouched) }
    }

    private func assertFrames(_ page: LoomRustSession, match fresh: LoomRustSession, in size: CGSize, _ message: String, file: StaticString = #filePath, line: UInt = #line) {
        LoomHostLayout(measurer: M()).placePage(fresh, in: size)
        var actual: [CGRect] = [], expected: [CGRect] = []
        frames(page.root, &actual)
        frames(fresh.root, &expected)
        XCTAssertEqual(actual, expected, message, file: file, line: line)
    }

    func testEveryChangedElementIsTouchedUpToTheRootInEachFlush() throws {
        let rt = try loomRuntime(HotUpdateTests.source)
        let le = LoomHostLayout(measurer: M())
        let size = CGSize(width: 320, height: 600)
        le.placePage(rt, in: size)
        for step in 1...6 {
            clearAsRenderer(rt.root, keepChildrenTouched: step % 2 == 1)
            rt.set("tick", .int(step))
            let r = rt.flush()
            XCTAssertTrue(r.needsLayout)
            XCTAssertFalse(r.changed.isEmpty)
            for e in r.changed {
                if e.dirty.contains(.layout) {
                    XCTAssertNil(e.measuredFor)
                    XCTAssertTrue(e.subtreeNeedsLayout)
                }
                var p: Element? = e
                while let x = p {
                    XCTAssertTrue(x.touched)
                    p = x.parent
                }
            }
            le.placePage(rt, in: size)
            let fresh = try XCTUnwrap(LoomHeadlessPage.open(document: rt.document, initialState: ["tick": .int(step)], trust: .untrusted))
            assertFrames(rt, match: fresh, in: size, "step \(step)")
        }
    }

    func testTextChangeKeepsLayoutChildrenAndHiddenChangeRebuildsThem() throws {
        let rt = try loomRuntime(HotUpdateTests.source)
        let le = LoomHostLayout(measurer: M())
        le.placePage(rt, in: CGSize(width: 320, height: 600))
        let stack = rt.root.children[0]
        let rows = stack.layoutChildren
        XCTAssertEqual(rows.count, 12 + 1 + 1 + 3)
        let row0 = rows[0]
        _ = row0.layoutChildren
        rt.set("tick", .int(5))
        _ = rt.flush()
        XCTAssertNotNil(row0.cachedLayoutChildren)
        XCTAssertNotNil(stack.cachedLayoutChildren)
        rt.set("hide", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(stack.layoutChildren.count, 12 + 0 + 1 + 3)
        XCTAssertEqual(rows[3].layoutChildren.count, 3)
        rt.set("show", .bool(false))
        _ = rt.flush()
        XCTAssertEqual(stack.layoutChildren.count, 12 + 0 + 0 + 3)
        XCTAssertEqual(rows[3].layoutChildren.count, 3)
        XCTAssertEqual(rows[0].layoutChildren.count, 3)
    }
}
