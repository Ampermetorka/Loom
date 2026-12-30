import AppKit
import LoomCompiler
import LoomCore
import LoomUI
import simd
import XCTest
@testable import Loom2D

final class DeformablePhysicsTests: XCTestCase {
    private func makeView(_ source: String) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 440, height: 480), trust: .app)
        view.updateNow()
        return view
    }

    func testDeformableLayerAndModelAreFreed() throws {
        Loom2D.install()
        weak var released: LoomPhysicsPlugin?
        weak var drawing: CALayer?
        try autoreleasepool {
            let view = try makeView("""
            Physics { Circle().frame(width: 50, height: 50).body(.soft).id("soft") }.frame(width: 180, height: 120)
            """)
            let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
            plugin.tick(1 / 60)
            released = plugin
            XCTAssertNotNil(plugin.query("p2d.body", [.string("soft")]).asRecord)
            let shape = try XCTUnwrap(view.shapes().first)
            drawing = shape
            XCTAssertNotNil(shape.path)
        }
        XCTAssertNil(released)
        CATransaction.flush()
        XCTAssertNil(drawing?.superlayer)
    }
}
