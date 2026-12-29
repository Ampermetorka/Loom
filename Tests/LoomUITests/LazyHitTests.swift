import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LazyHitTests: LoomUITestCase {
    private func makeView(_ source: String) throws -> LoomView {
        let view = try loomView(source, width: 400, height: 300, encoded: true)
        keepWindow(view, frame: NSRect(x: 0, y: 0, width: 400, height: 300), deferred: true)
        view.updateNow()
        return view
    }

    private func linearHit(_ e: Element, _ p: CGPoint, _ match: (Element) -> Bool) -> (Element, CGPoint)? {
        if e.style.hidden { return nil }
        if e.kind.isTransparent {
            let pin = e.isLazy ? e.pinnedRow : nil
            if let pin = pin, let r = linearHit(pin.row, CGPoint(x: p.x, y: p.y - pin.dy), match) { return r }
            for c in e.children.reversed() where c !== pin?.row { if let r = linearHit(c, p, match) { return r } }
            return nil
        }
        guard e.frame.contains(p) else { return nil }
        var local = CGPoint(x: p.x - e.frame.minX, y: p.y - e.frame.minY)
        if e.kind.isScroll { local.x += e.scrollOffset.x; local.y += e.scrollOffset.y }
        for c in e.children.reversed() { if let r = linearHit(c, local, match) { return r } }
        return match(e) ? (e, CGPoint(x: p.x - e.frame.minX, y: p.y - e.frame.minY)) : nil
    }

    private func compare(_ view: LoomView, width: CGFloat, height: CGFloat, file: StaticString = #filePath, line: UInt = #line) {
        let matches: [(Element) -> Bool] = [{ $0.style.onTap != nil }, { $0.kind == .text }, { _ in true }, { $0.kind == .rect }]
        var checked = 0
        for x in stride(from: CGFloat(0.5), to: width, by: 7.3) {
            for y in stride(from: CGFloat(0.5), to: height, by: 3.1) {
                let p = CGPoint(x: x, y: y)
                for m in matches {
                    let a = view.hit(view.runtime.root, p, m)
                    let b = linearHit(view.runtime.root, p, m)
                    XCTAssertTrue(a?.0 === b?.0 && a?.1 == b?.1, "hit differs at \(p)", file: file, line: line)
                    if b != nil { checked += 1 }
                }
                view.withPointerHits(at: p) {
                    for m in matches {
                        let a = view.hit(view.runtime.root, p, m)
                        let b = linearHit(view.runtime.root, p, m)
                        XCTAssertTrue(a?.0 === b?.0 && a?.1 == b?.1, "pointer hit differs at \(p)", file: file, line: line)
                    }
                }
            }
        }
        XCTAssertGreaterThan(checked, 100, file: file, line: line)
    }

    func testLazyListHitMatchesALinearScan() throws {
        let view = try makeView(Self.fixture("lazy-list-hit-window"))
        let scroll = try XCTUnwrap(view.firstScroll())
        for dy in [0, 517, 2900, 40000, -1200] as [CGFloat] {
            view.scroll(scroll, by: dy)
            view.updateNow()
            compare(view, width: 400, height: 300)
        }
    }
}
