import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LayoutBoundaryTests: XCTestCase {
    func testAnInheritedColorChangeRepaintsAGlassWave() throws {
        let runtime = try loomRuntime("""
        state warm = false
        VStack { GlassWave(level: 0.5) }.color(warm ? .red : .blue)
        """, trust: .app)
        _ = runtime.flush()
        let wave = try XCTUnwrap(runtime.root.children.first)
        wave.dirty = []
        runtime.set("warm", .bool(true))
        _ = runtime.flush()
        XCTAssertTrue(wave.dirty.contains(.paint))
    }

    func testRemovedLazyListLeavesTheRegistryAndIsFreed() throws {
        let rt = try loomRuntime("""
        state show = true
        VStack {
            if show {
                List {
                    for i in range(20) { Text("row \\(i)") }
                }
            }
        }
        """)
        weak var list: Element?
        weak var visible: Element?
        weak var retired: Element?
        do {
            let fe = try XCTUnwrap(rt.lazyForEaches.first)
            list = fe
            visible = rt.realize(fe, row: 0)
            retired = try XCTUnwrap(rt.realize(fe, row: 1))
            rt.unrealize(fe, row: 1)
        }
        _ = rt.flush()
        XCTAssertNotNil(visible)
        XCTAssertNil(list?.lazyRows?[1] ?? nil)
        rt.set("show", .bool(false))
        _ = rt.flush()
        XCTAssertTrue(rt.lazyForEaches.isEmpty)
        XCTAssertNil(list)
        XCTAssertNil(visible)
        XCTAssertNil(retired)
        rt.set("show", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.lazyForEaches.count, 1)
    }
}
