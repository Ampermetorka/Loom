import XCTest
import AppKit
@testable import Loom2D
import LoomCompiler
import LoomCore
@testable import LoomUI

final class PluginTests: Loom2DTestCase {
    func view(_ source: String, trust: LoomTrust = .app, size: CGSize = CGSize(width: 400, height: 600)) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: trust)
        v.updateNow()
        return v
    }

    func run(_ p: LoomPhysicsPlugin, seconds: Double) {
        for _ in 0..<Int(seconds * 60) { p.tick(1 / 60.0) }
    }

    func testRustPageOwnsBodiesAndBurst() throws {
        let previous = LoomRustPage.isOn, old = getenv("TG_RUST_UI").map { String(cString: $0) }
        setenv("TG_RUST_UI", "1", 1); LoomRustPage.isOn = true
        defer { LoomRustPage.isOn = previous; if let old { setenv("TG_RUST_UI", old, 1) } else { unsetenv("TG_RUST_UI") } }
        let v = try view("""
        import p2d
        Physics {
            Rect().frame(width: 20, height: 20).body(.dynamic).id("ball")
            Button("Go") { p2d.burst(100, 100, 20) }
        }.frame(width: 200, height: 200).id("stage")
        """)
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        XCTAssertTrue(p.usesPageScene)
        XCTAssertTrue(v.rustDeferredLayout)
        p.perform("p2d.burst", [.double(100), .double(100), .double(20)])
        var confetti = try XCTUnwrap(v.runtime.handle?.observe([.string("confetti"), .string("stage")]))
        XCTAssertEqual(confetti.count(), 20)
        XCTAssertFalse(Mirror(reflecting: p).children.contains { $0.label == "bodies" })
    }

    func testPageAppliesAnImpulseOnceWithAFixedTickHandler() throws {
        let v = try view("""
        import p2d
        state ticks = 0
        on fixedTick(dt) { ticks += 1 }
        on launch() { p2d.push("ball", 100, 0) }
        on inspect() { let ball = p2d.body("ball") }
        Physics(gravity: [0, 0]) {
            Rect().frame(width: 20, height: 20).body(.dynamic, drag: true).id("ball")
        }.frame(width: 200, height: 200)
        """)
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        XCTAssertTrue(p.usesPageScene)
        XCTAssertTrue(v.handle("launch"))
        v.updateNow()
        guard case let .record(body) = p.query("p2d.body", [.string("ball")]) else { return XCTFail("missing ball") }
        XCTAssertEqual(try XCTUnwrap(body["vx"]?.asDouble), 100, accuracy: 0.01)
        let ball = try XCTUnwrap(v.element(id: "ball"))
        let before = try XCTUnwrap(p.transform(for: ball))
        for _ in 0..<6 { p.tick(1 / 60) }
        let after = try XCTUnwrap(p.hitTransform(for: ball))
        XCTAssertGreaterThan(after.m41, before.m41 + 5)
        XCTAssertGreaterThan(v.runtime.value(of: "ticks")?.asInt ?? 0, 0)
        XCTAssertFalse(Mirror(reflecting: p).children.contains { $0.label == "bodies" })
    }

    func testDocumentsWithoutPhysicsGetNoPlugin() throws {
        let v = try view("VStack { Text(\"a\"); Rect().frame(width: 10, height: 10) }")
        XCTAssertNil(v.plugin(LoomPhysicsPlugin.self))
    }

    func testRenderedFrameFollowsBodiesAndTheirDescendants() throws {
        let v = try view("""
        Physics(gravity: [0, 1500]) {
            VStack(spacing: 0) { Text("label").frame(width: 60, height: 20).id("label") }.frame(width: 80, height: 40).offset(x: 40, y: 20).body(.dynamic).id("box")
            Rect().frame(width: 400, height: 20).offset(x: 0, y: 500).body(.static).id("floor")
        }.frame(width: 400, height: 600)
        """)
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        run(p, seconds: 2)
        let box = try XCTUnwrap(v.elements { $0.style.id == "box" }.first)
        let label = try XCTUnwrap(v.elements { $0.style.id == "label" }.first)
        let rendered = v.renderedFrame(box)
        XCTAssertEqual(rendered.maxY, 500, accuracy: 2, "the box rests on the floor")
        XCTAssertEqual(rendered.width, 80, accuracy: 0.5)
        XCTAssertLessThan(try v.unposed("box").maxY, 100, "the layout frame stays where the body started")
        let l = v.renderedFrame(label)
        XCTAssertEqual(l.minY - rendered.minY, try v.unposed("label").minY - v.unposed("box").minY, accuracy: 0.5)
    }
}
