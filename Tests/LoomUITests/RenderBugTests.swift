import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class RenderBugTests: XCTestCase {
    func render(_ source: String, width: CGFloat = 400, height: CGFloat = 600) throws -> (LoomView, NSWindow) {
        let view = try loomView(source, width: width, height: height, encoded: true)
        let window = makeWindow(view, style: [.titled])
        view.updateNow()
        return (view, window)
    }

    func assertLayersFollowLayout(_ view: LoomView, _ label: String, file: StaticString = #filePath, line: UInt = #line) {
        var checked = 0
        func visit(_ e: Element) {
            if e.style.hidden { return }
            if let frame = view.renderer.layerFrameInRoot(e) {
                var expected = view.absoluteFrame(e)
                if e.kind == .divider || e.kind == .image || e.kind == .spinner { expected = expected.inset(by: e.style.padding) }
                expected = loomSnapPixels(expected, scale: view.renderer.scale)
                XCTAssertEqual(frame.minX, expected.minX, accuracy: 0.01, "\(label): \(e.kind) \(e.style.id) x", file: file, line: line)
                XCTAssertEqual(frame.minY, expected.minY, accuracy: 0.01, "\(label): \(e.kind) \(e.style.id) \(e.style.text.prefix(20)) y", file: file, line: line)
                XCTAssertEqual(frame.height, expected.height, accuracy: 0.01, "\(label): \(e.kind) \(e.style.id) height", file: file, line: line)
                checked += 1
            }
            e.children.forEach(visit)
        }
        visit(view.runtime.root)
        XCTAssertGreaterThan(checked, 0, label, file: file, line: line)
    }

    func testPressWithoutGlassReachesTheExternalGlassPress() throws {
        let (view, window) = try render("""
        state taps = 0
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).background("#ff0000").onTap { taps = taps + 1 }.id("button")
        }.frame(width: 200, height: 200)
        """)
        var calls: [(String, Bool, LoomGlassPressMotion)] = []
        view.externalGlassPress = { element, transform, motion in
            calls.append((element.style.id, transform != nil, motion))
            return true
        }
        defer { window.close() }
        for (type, x, motion) in [(NSEvent.EventType.leftMouseDown, 20.0, LoomGlassPressMotion.liftOn), (.leftMouseDragged, 32, .immediate), (.leftMouseUp, 20, .liftOff)] {
            let count = calls.count
            send(type, to: view, CGPoint(x: x, y: view.isFlipped ? 20 : 180), at: ProcessInfo.processInfo.systemUptime)
            XCTAssertEqual(calls.count, count + 1)
            XCTAssertEqual(calls.last?.0, "button")
            XCTAssertEqual(calls.last?.1, motion != .liftOff)
            XCTAssertEqual(calls.last?.2, motion)
        }
    }

    func index(_ view: LoomView, _ id: String) throws -> Int {
        let l = try XCTUnwrap(view.attachmentLayers(id: id).first, id)
        return try XCTUnwrap(l.superlayer?.sublayers?.firstIndex { $0 === l }, id)
    }

    func testLayerInsertedByIfStaysBelowLaterSiblings() throws {
        let (view, window) = try render("""
        state on = false
        VStack(spacing: 8, alignment: .leading) {
            Text("toggle").padding(10).background("#dddddd").id("toggle")
            ZStack {
                if on { Rect().fillWidth().fillHeight().cornerRadius(20).background("#e0efff").id("bg") }
                Text("5").id("fg")
            }.frame(width: 52, height: 40)
            ZStack {
                if on { VStack { Rect().frame(width: 20, height: 20).background("#ff0000").id("nested") } }
                Rect().frame(width: 30, height: 30).background("#00ff00").id("cover")
            }.frame(width: 52, height: 40).background("#ffffff")
            Spacer()
        }.padding(10)
        """)
        set(view, "on", .bool(true))
        XCTAssertLessThan(try index(view, "toggle"), try index(view, "bg"))
        XCTAssertLessThan(try index(view, "bg"), try index(view, "fg"))
        XCTAssertLessThan(try index(view, "nested"), try index(view, "cover"))
        set(view, "on", .bool(false))
        set(view, "on", .bool(true))
        XCTAssertLessThan(try index(view, "bg"), try index(view, "fg"))
        XCTAssertLessThan(try index(view, "nested"), try index(view, "cover"))
        _ = window
    }

    func testItemInsertedIntoAZStackForEachKeepsDocumentOrder() throws {
        let (view, window) = try render("""
        state items = ["a", "c"]
        ZStack {
            for x in items { Rect().frame(width: 40, height: 40).background("#ff000040").id(x) }
        }.frame(width: 100, height: 100).background("#ffffff")
        """)
        set(view, "items", .list([.string("a"), .string("b"), .string("c")]))
        XCTAssertLessThan(try index(view, "a"), try index(view, "b"))
        XCTAssertLessThan(try index(view, "b"), try index(view, "c"))
        set(view, "items", .list([.string("z"), .string("a"), .string("b"), .string("c")]))
        XCTAssertLessThan(try index(view, "z"), try index(view, "a"))
        _ = window
    }

    func testPathMorphInsideAMaskKeepsTheContentTiming() throws {
        let (view, window) = try render("""
        state t = 0
        state ps = ["M0 0 L100 50 L200 0", "M0 50 L100 0 L200 50", "M0 20 L100 30 L200 10"]
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 200, height: 50).fill("red").mask { Path(ps[t]).frame(width: 200, height: 50).fill(.text).animation(duration: 0.5, curve: "linear").id("area") }
            Path(ps[t]).frame(width: 200, height: 50).border("#007aff", 1).animation(duration: 0.5, curve: "linear").id("line")
        }.frame(width: 200, height: 50)
        """)
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }
        func shape(_ id: String) throws -> CAShapeLayer {
            try XCTUnwrap((view.element(id: id)?.renderObject as? CALayer)?.sublayers?.compactMap { $0 as? CAShapeLayer }.first, id)
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        for (step, wait) in [(1, 0.2), (2, 0.0)] {
            set(view, "t", .int(step))
            let area = try XCTUnwrap(try shape("area").animation(forKey: "path") as? CABasicAnimation)
            let line = try XCTUnwrap(try shape("line").animation(forKey: "path") as? CABasicAnimation)
            XCTAssertEqual(area.duration, line.duration)
            XCTAssertEqual(area.beginTime, line.beginTime)
            XCTAssertEqual(area.timingFunction, line.timingFunction)
            XCTAssertEqual(area.fromValue as! CGPath?, line.fromValue as! CGPath?, "step \(step): the mask starts where the line is")
            XCTAssertEqual(try shape("area").path, try shape("line").path)
            RunLoop.main.run(until: Date().addingTimeInterval(wait))
        }
    }

    func white(in layer: CALayer) -> Int {
        let p = [UInt8]((try? picture(of: layer, layer.bounds)) ?? Data())
        return stride(from: 0, to: p.count, by: 4).filter { i in (0 ..< 4).allSatisfy { p[i + $0] > 230 } }.count
    }
}
