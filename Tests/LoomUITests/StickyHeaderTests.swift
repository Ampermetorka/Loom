import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class StickyHeaderTests: LoomUITestCase {
    static let source = """
    state items = []
    ScrollView {
        List(spacing: 0) {
            for item in items key item.id {
                Rect().fill(item.c).frame(height: item.h).fillWidth().sticky(item.header).id("h\\(item.id)")
            }
        }
    }
    """

    static func rows(sections: Int) -> Value {
        var out: [Value] = []
        for s in 0..<sections {
            out.append(.record(["id": .int(1_000_000 + s), "c": .string("#336699"), "h": .double(30), "header": .bool(true)]))
            for r in 0..<5 { out.append(.record(["id": .int(s * 100 + r), "c": .string("#cccccc"), "h": .double(44), "header": .bool(false)])) }
        }
        return .list(out)
    }

    func make(_ items: Value, source: String = StickyHeaderTests.source) throws -> LoomView {
        let view = try loomView(source, width: 400, height: 600, encoded: true)
        keepWindow(view, style: [.titled])
        view.runtime.set("items", items)
        view.updateNow(); project(view)
        return view
    }

    private func project(_ view: LoomView) {
        view.rustPage?.flushPendingSync()
        if view.rustPage?.liveSlide().distance == 0 { XCTAssertTrue(view.runtime.pageSession?.adoptFrames(view.runtime, placed: true) == true) }
    }

    func scroll(_ view: LoomView, to y: CGFloat) {
        let s = view.firstScroll()!; view.scroll(s, by: y - s.scrollOffset.y); project(view)
    }

    private func raised(_ layer: CALayer) -> Bool { layer.superlayer?.sublayers?.last === layer }
    private func headerLayer(_ view: LoomView, row: Int) -> CALayer? {
        guard let r = view.runtime.lazyForEaches.first?.lazyRows?[row], let id = view.runtime.rowKey(of: r)?.asInt else { return nil }
        return view.attachmentLayers(id: "h\(id)").first
    }

    private static let mixed = """
    state items = []
    ScrollView {
        List(spacing: 0) {
            for item in items key item.id {
                if item.header { Rect().fill("#336699").frame(height: 30).fillWidth().sticky().id("h\\(item.id)") }
                Rect().fill(item.c).frame(height: 44).fillWidth().id("b\\(item.id)").onTap { emit("row", item.id) }
            }
        }
    }
    """

    private func views(_ view: LoomView, row: Int) throws -> [(top: CGFloat, layer: CALayer?)] {
        let element = try XCTUnwrap(view.runtime.lazyForEaches.first?.lazyRows?[row]), id = try XCTUnwrap(view.runtime.rowKey(of: element)?.asInt)
        return try ["h", "b"].map {
            let name = "\($0)\(id)", layer = view.attachmentLayers(id: name).first
            let rect = try XCTUnwrap(view.rustPage?.rect(of: name, skipHidden: false))
            if let layer { XCTAssertEqual(rect, layer.convert(layer.bounds, to: view.layer)) }
            return (rect.minY + view.firstScroll()!.scrollOffset.y, layer)
        }
    }

    func testAnAnimatedUpdateLeavesThePinnedHeaderOfAMixedRowAtRest() throws {
        let view = try make(Self.rows(sections: 12), source: Self.mixed)
        view.structuralAnimation = 0.2
        scroll(view, to: 100)
        guard case var .list(items) = Self.rows(sections: 12) else { return XCTFail() }
        items.insert(.record(["id": .int(-5), "c": .string("#000000"), "h": .double(44), "header": .bool(false)]), at: 4)
        view.runtime.set("items", .list(items))
        view.updateNow(); project(view)
        let layers = try views(view, row: 0)
        XCTAssertEqual(try XCTUnwrap(layers.first).top, view.firstScroll()!.scrollOffset.y)
        XCTAssertEqual(try layers.map { try XCTUnwrap($0.layer).animationKeys() ?? [] }, [[], []])
    }

    func testAnimatedUpdateKeepsThePinnedHeader() throws {
        let view = try make(Self.rows(sections: 12))
        view.structuralAnimation = 0.2
        let fe = try XCTUnwrap(view.runtime.lazyForEaches.first)
        scroll(view, to: 100)
        guard case var .list(items) = Self.rows(sections: 12) else { return XCTFail() }
        items.insert(.record(["id": .int(-5), "c": .string("#000000"), "h": .double(44), "header": .bool(false)]), at: 4)
        view.runtime.set("items", .list(items))
        view.updateNow(); project(view)
        XCTAssertTrue(fe.pinnedHeader?.row === fe.lazyRows?[0])
        XCTAssertEqual(headerLayer(view, row: 0)?.frame.minY, view.firstScroll()!.scrollOffset.y)
        XCTAssertTrue(raised(try XCTUnwrap(headerLayer(view, row: 0))))
    }

    func testStickyInsideAConditionalBranch() throws {
        let source = """
        state items = []
        ScrollView {
            List(spacing: 0) {
                for item in items key item.id {
                    if item.header {
                        Rect().fill(item.c).frame(height: item.h).fillWidth().sticky().id("h\\(item.id)")
                    } else {
                        Rect().fill(item.c).frame(height: item.h).fillWidth()
                    }
                }
            }
        }
        """
        let view = try make(Self.rows(sections: 12), source: source)
        let fe = try XCTUnwrap(view.runtime.lazyForEaches.first)
        XCTAssertEqual(try view.runtime.headers(fe).sticky, Array(stride(from: 0, to: 72, by: 6)))
        scroll(view, to: 235)
        _ = try XCTUnwrap(fe.lazyRows?[0])
        let l = try XCTUnwrap(headerLayer(view, row: 0))
        XCTAssertEqual(l.frame.minY, 220)
        XCTAssertTrue(raised(l))
    }

    func testTheHeaderOfTheNextListPushesThePinnedHeader() throws {
        let source = try Self.fixture("row-pin-next-list")
        let view = try rendered(source, width: 300, height: 400)
        func top(_ id: String) -> CGFloat? { view.rustPage?.rect(of: id, skipHidden: false)?.minY }
        scroll(view, to: 400)
        XCTAssertEqual(top("a0"), 0)
        scroll(view, to: 780)
        XCTAssertEqual(top("b0"), 20)
        XCTAssertEqual(top("a0"), -20)
        scroll(view, to: 900)
        XCTAssertEqual(top("b0"), 0)
        let first = try XCTUnwrap(view.runtime.lazyForEaches.first)
        XCTAssertNil(view.attachmentLayers(id: "a0").first)
        XCTAssertNil(first.pinnedHeader)
        XCTAssertLessThan(first.frame.minY + (try XCTUnwrap(first.rowOffsets.first)) - view.firstScroll()!.scrollOffset.y, -40)
    }
}
