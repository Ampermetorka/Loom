import XCTest
import AppKit
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class SceneVisibilityAndPanelTests: Loom3DTestCase {
    private func shown(_ source: String) throws -> (view: LoomView, window: NSWindow, plugin: LoomScenePlugin) {
        let result = try hosted(source)
        result.plugin.render(dt: 0)
        return result
    }

    func testControlAndRightClicksDoNotTapAScene() throws {
        let (view, window, _) = try shown("""
        state taps = 0
        on tap3d(id, x, y, z) { taps += 1 }
        Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
            Mesh(.plane).size([20, 1, 20]).id("ground")
        }.frame(width: 400, height: 300)
        """)
        func send(_ type: NSEvent.EventType, _ point: CGPoint, flags: NSEvent.ModifierFlags = []) {
            sendMouse(type, at: point, in: view, window: window, flags: flags)
            view.updateNow()
        }
        let a = CGPoint(x: 200, y: 180)
        send(.leftMouseDown, a, flags: .control)
        send(.leftMouseUp, a, flags: .control)
        send(.rightMouseDown, a)
        send(.rightMouseUp, a)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0, "control and right clicks don't tap")
        send(.leftMouseDown, a)
        send(.leftMouseUp, a)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 1)
    }

    func testHoverHoldsDuringADrag() throws {
        let (view, window, p) = try shown("""
        state seen = ""
        state camX = 0.0
        on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
        Scene3D(camera: .ortho(size: 8, position: [camX, 10, 0.01], target: [camX, 0, 0]), shadows: false) {
            Mesh(.plane).size([60, 1, 60]).hoverable(false)
            Mesh(.box).size([2, 1, 2]).position([-2, 0.5, 0]).id("a")
            Mesh(.box).size([2, 1, 2]).position([2, 0.5, 0]).id("b")
        }.onDrag { camX = 0 - dx / 50 }.frame(width: 400, height: 300)
        """)
        func settle() {
            view.updateNow()
            p.render(dt: 0)
            for _ in 0..<3 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.01))
                view.updateNow()
            }
        }
        func send(_ type: NSEvent.EventType, _ point: CGPoint) {
            sendMouse(type, at: point, in: view, window: window)
            settle()
        }
        func seen() -> String { view.runtime.value(of: "seen")?.asString ?? "" }
        func wait(for expected: String) -> String {
            let deadline = Date().addingTimeInterval(2)
            while seen() != expected, Date() < deadline { settle() }
            return seen()
        }
        let c = p.viewProj * F4(-2, 0.5, 0, 1)
        let a = CGPoint(x: CGFloat((c.x / c.w + 1) / 2) * 400, y: CGFloat((1 - c.y / c.w) / 2) * 300)
        send(.mouseMoved, a)
        XCTAssertEqual(wait(for: "[a]"), "[a]")
        send(.leftMouseDown, a)
        for step in 1...8 { send(.leftMouseDragged, CGPoint(x: a.x - CGFloat(step) * 25, y: a.y)) }
        XCTAssertNotEqual(view.runtime.value(of: "camX")?.asDouble ?? 0, 0, "the drag pans the camera")
        XCTAssertEqual(seen(), "[a]", "nothing flickers while the scene slides under the cursor")
        send(.leftMouseUp, CGPoint(x: a.x - 200, y: a.y))
        XCTAssertEqual(wait(for: "[a][b]"), "[a][b]", "the hover catches up once the drag ends")
    }

    func testNewPanelsStayHiddenUntilTheSceneHasPlacedThem() throws {
        for mode in [".layers", ".texture"] {
            let view = try loomView("""
            state show = false
            Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
                Mesh(.plane).size([20, 1, 20])
                Mesh(.box).position([0, 1, 0]).spin([0, 90, 0])
                if show {
                    Panel3D(\(mode), width: 2) { Text("ring").padding(8).background("#ffffff") }.position([3, 0.05, 1]).rotation([-90, 0, 0])
                }
            }.frame(width: 400, height: 300)
            """, width: 400, height: 300)
            view.startSources()
            view.updateNow()
            let p = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
            p.render(dt: 0)
            view.runtime.set("show", .bool(true))
            view.updateNow()
            var panel: Element?
            view.runtime.root?.forEachDescendant { e in if panel == nil, e.style.panel3d != .null { panel = e } }
            let layer = try XCTUnwrap(panel?.renderObject as? CALayer, mode)
            XCTAssertFalse(!layer.isHidden && CATransform3DIsIdentity(layer.transform), "\(mode): a new panel never shows at its 2D frame before the scene places it")
            XCTAssertNotNil(p.hitTransform(for: try XCTUnwrap(panel)))
            p.render(dt: 0)
            if mode == ".layers" { XCTAssertNotEqual(layer.transform.m11, 0, "placed in 3D on the scene's next frame") }
        }
    }

    func testOnlyInteractivePanelContentBlocksScenePointerEvents() throws {
        let (view, window, p) = try shown("""
        state seen = ""
        state taps = ""
        state pressed = 0
        on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
        on tap3d(id, x, y, z) { taps = taps + "[" + id + "]" }
        Scene3D(camera: .ortho(size: 8, position: [0, 10, 0.01], target: [0, 0, 0]), shadows: false) {
            Mesh(.plane).size([40, 1, 40]).hoverable(false)
            Mesh(.box).size([2, 1, 2]).position([-2.5, 0.5, 0]).id("bed")
            Mesh(.box).size([2, 1, 2]).position([0, 0.5, 0]).id("well")
            Mesh(.box).size([2, 1, 2]).position([2.5, 0.5, 0]).id("barn")
            Panel3D(.layers, width: 1.6, depth: .front) { Text("Ann Lee").padding(6).background("#000000").foreground("#ffffff") }.position([-2.5, 1.2, 0]).rotation([-90, 0, 0])
            Panel3D(.layers, width: 1.6, depth: .front) { Button("Sell") { pressed += 1 }.padding(6) }.position([0, 1.2, 0]).rotation([-90, 0, 0])
            Panel3D(.layers, width: 1.6, depth: .front) { Button("Pass") { pressed += 10 }.padding(6) }.position([2.5, 1.2, 0]).rotation([-90, 0, 0]).hoverable(false)
        }.frame(width: 400, height: 300)
        """)
        view.updateNow()
        func send(_ type: NSEvent.EventType, _ point: CGPoint) {
            sendMouse(type, at: point, in: view, window: window)
            view.updateNow()
        }
        func screen(_ x: Float) -> CGPoint {
            let c = p.viewProj * F4(x, 1.2, 0, 1)
            return CGPoint(x: CGFloat((c.x / c.w + 1) / 2) * 400, y: CGFloat((1 - c.y / c.w) / 2) * 300)
        }
        func value(_ name: String) -> String { view.runtime.value(of: name)?.asString ?? "" }
        send(.mouseMoved, screen(-2.5))
        XCTAssertEqual(value("seen"), "[bed]", "a plain-text plate doesn't hide the bed behind it")
        send(.leftMouseDown, screen(-2.5))
        send(.leftMouseUp, screen(-2.5))
        XCTAssertEqual(value("taps"), "[bed]")
        send(.mouseMoved, screen(0))
        XCTAssertEqual(value("seen"), "[bed][]", "a button in a panel takes the pointer")
        send(.leftMouseDown, screen(0))
        send(.leftMouseUp, screen(0))
        XCTAssertEqual(view.runtime.value(of: "pressed")?.asInt, 1)
        XCTAssertEqual(value("taps"), "[bed]")
        send(.mouseMoved, screen(2.5))
        XCTAssertEqual(value("seen"), "[bed][][barn]", ".hoverable(false) on a panel lets the pointer through")
        send(.leftMouseDown, screen(2.5))
        send(.leftMouseUp, screen(2.5))
        XCTAssertEqual(value("taps"), "[bed][barn]")
    }

    func testInvisibleGroupHidesThePanelLayer() throws {
        let v = try view("""
        Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
            Group {
                Panel3D(.layers, width: 2) { Text("HIDDEN").padding(4) }.position([0, 2, 0])
            }.visible(false)
        }.frame(width: 400, height: 300)
        """)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        XCTAssertEqual((p.scene.panels.first?.element?.renderObject as? CALayer)?.isHidden, true)
    }
}
