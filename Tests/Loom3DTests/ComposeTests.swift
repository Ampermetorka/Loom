import XCTest
import AppKit
@testable import Loom3D
@testable import Loom2D
@testable import LoomUI
import LoomCompiler
import LoomCore
import LoomTools

final class ComposeTests: Loom3DTestCase {
    override func setUp() {
        super.setUp()
        Loom2D.install()
    }

    override func view(_ source: String, trust: LoomTrust = .app, size: CGSize = CGSize(width: 400, height: 400)) throws -> LoomView {
        try super.view(source, trust: trust, size: size)
    }

    static let settings = """
    state on = false
    state taps = 0
    state near = false
    Scene3D(camera: .perspective(fov: 45, position: [0, 2, 8], target: [0, 1, 0]), background: "#1d2433") {
        Light(.ambient, intensity: 0.5)
        Mesh(.plane).size([20, 1, 20]).color("#3a4660")
        Mesh(.box).size([1, 1, 1]).position([2.5, 0.5, -1]).id("cube")
        if near { Mesh(.box).size([4, 4, 0.2]).position([-0.5, 1, 3]).id("wall") }
        Panel3D(width: 3) {
            VStack(spacing: 10) {
                Toggle(isOn: $on).id("switch")
                Button("Tap") { taps += 1 }.id("button")
            }.padding(16).frame(width: 240).background("#ffffff").cornerRadius(14)
        }.position([-0.5, 1.2, 0]).rotation([0, 25, 0]).id("card")
    }.frame(width: 400, height: 400)
    """

    func testPanelsAreLayersOfTheScene() throws {
        let v = try view(ComposeTests.settings)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        XCTAssertTrue(p.needs.contains(.transforms))
        XCTAssertNotNil(v.renderer.composer)
        let card = try XCTUnwrap(v.element(withId: "card"))
        let layer = try XCTUnwrap(card.renderObject as? CALayer)
        let sceneLayer = try XCTUnwrap(p.container?.renderObject as? CALayer)
        XCTAssertTrue(layer.superlayer === sceneLayer, "panel layers live in the scene's layer")
        XCTAssertNotNil(v.element(withId: "switch")?.renderObject as? CALayer, "the subtree stays real layers")
    }

    func testManyNewTexturePanelsRasterOverSeveralFramesWithinABudget() throws {
        let panels = (0..<5).map { "Panel3D(.texture, width: 2) { Text(\"sign \($0)\").font(size: 20).frame(width: 200, height: 80) }.position([\(Double($0) * 2.2 - 4.4), 1, 0]).id(\"p\($0)\")" }.joined(separator: "\n")
        LoomScenePlugin.panelRasterBudget = 0
        defer { LoomScenePlugin.panelRasterBudget = 0.004 }
        let v = LoomView(document: try LoomCompiler.compile("Scene3D(camera: .perspective(fov: 50, position: [0, 2, 9], target: [0, 1, 0]), background: \"#000\") {\n\(panels)\n}.frame(width: 400, height: 240)"), frame: NSRect(x: 0, y: 0, width: 400, height: 240), trust: .app)
        v.startSources()
        v.updateNow()
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        guard p.renderer != nil else { throw XCTSkip("Metal unavailable") }
        var drawn = [p.panelTextures.values.filter { $0.current >= 0 }.count]
        while drawn.count < 7 {
            p.render(dt: 0)
            drawn.append(p.panelTextures.values.filter { $0.current >= 0 }.count)
        }
        XCTAssertEqual(Array(drawn.drop { $0 == 0 }.prefix(5)), [1, 2, 3, 4, 5], "one new panel per frame when the budget is spent, so a nightfall full of signs doesn't stall a frame")
        XCTAssertFalse(p.panelRastersDeferred)
    }

    func testTexturePanelsRedrawOnlyWhenTheirViewsChange() throws {
        let v = try view(ComposeTests.settings.replacingOccurrences(of: "Panel3D(width: 3)", with: "Panel3D(.texture, width: 3)") + "\nText(\"outside \\(taps)\")")
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        let card = try XCTUnwrap(v.element(withId: "card"))
        XCTAssertTrue(CATransform3DEqualToTransform(try XCTUnwrap(card.renderObject as? CALayer).transform, LoomScenePlugin.hiddenPanel), "the layers aren't composited")
        let hit = try XCTUnwrap(p.hitTransform(for: card))
        XCTAssertNotEqual(hit.m14, 0, "taps map through the projection")
        guard p.renderer != nil else { return }
        let t = try XCTUnwrap(p.panelTextures[ObjectIdentifier(card)])
        XCTAssertEqual(t.rasters, 1)
        XCTAssertGreaterThan(p.stats.panelTextureBytes, 0)
        XCTAssertLessThanOrEqual(p.stats.panelTextureBytes, LoomScenePlugin.panelTextureCap[.app]!)
        t.animateUntil = 0
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, 1, "an unchanged panel isn't redrawn")
        v.runtime.set("taps", .int(5))
        v.updateNow()
        t.animateUntil = 0
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, 1, "a change outside the panel doesn't redraw it")
        v.runtime.set("on", .bool(true))
        v.updateNow()
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, 2, "a change inside does")
    }

    func testStillTexturePanelsStopRedrawingAfterTheirChangeAndRedrawWhenContentsArrive() throws {
        let v = try view("state n = 0\nScene3D(camera: .perspective(fov: 45, position: [0, 2, 8], target: [0, 1, 0])) {\n    Panel3D(.texture, width: 3) { Text(\"count \\(n)\").padding(8) }.id(\"card\")\n}.frame(width: 400, height: 300)")
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        guard p.renderer != nil else { return }
        let card = try XCTUnwrap(v.element(withId: "card"))
        let t = try XCTUnwrap(p.panelTextures[ObjectIdentifier(card)])
        let first = t.rasters
        v.runtime.set("n", .int(1))
        v.updateNow()
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, first + 1, "a change inside redraws the panel")
        p.render(dt: 0)
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, first + 1, "with nothing animating inside, the panel stops redrawing right after its change")
        p.panelContentsChanged()
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, first + 2, "an image or text that arrives later redraws it once")
        p.render(dt: 0)
        XCTAssertEqual(t.rasters, first + 2)
    }

    func testScenesWithoutPanelsAndPhysicsWithoutBodiesKeepCulling() throws {
        let a = try view("Scene3D(camera: .ortho(size: 8)) { Mesh(.box) }.frame(height: 200)")
        XCTAssertNotNil(a.plugin(LoomScenePlugin.self))
        XCTAssertNil(a.renderer.composer)
        XCTAssertFalse(a.hitTransforms)
        let b = try view("import p2d\nPhysics { Button(\"Go\") { p2d.confetti() } }.frame(width: 300, height: 300)")
        XCTAssertNotNil(b.plugin(LoomPhysicsPlugin.self))
        XCTAssertNil(b.renderer.composer)
        let c = try view("VStack { Text(\"plain\") }")
        XCTAssertNil(c.composer)
    }

    func testNativeControlsInAPanelSitOnTheProjectedPanel() throws {
        final class Stub: LoomNativeControl {
            let view = NSView()
            func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
        }
        let source = try XCTUnwrap(GalleryFixtures.page("loom3d-native")).source
        let ignored = LoomView.framesIgnoreOcclusion
        LoomView.framesIgnoreOcclusion = true
        defer { LoomView.framesIgnoreOcclusion = ignored }
        let context = LoomUIContext(theme: .light, localize: { $0 }, nativeControls: [.toggle], makeNativeControl: { _, _ in Stub() })
        let window = NSWindow(contentRect: NSRect(x: -14000, y: 40, width: 600, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        window.orderFrontRegardless()
        let v = LoomView(document: try LoomCompiler.compile(source), context: context, frame: .zero, trust: .app)
        v.updateNow()
        window.contentView?.addSubview(v)
        v.frame = NSRect(x: 0, y: 0, width: 600, height: 400)
        v.updateNow()
        let toggle = try XCTUnwrap(v.element(withId: "panel.sounds"))
        let native = try XCTUnwrap(v.nativeView(for: toggle))
        let card = try XCTUnwrap(v.element(withId: "panel"))
        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if let placed = v.renderer.layerFrameInRoot(toggle), placed.width > 1,
               ((card.renderObject as? CALayer)?.transform.m14 ?? 0) != 0,
               abs(native.frame.minX - placed.minX) <= 0.5,
               abs(native.frame.minY - placed.minY) <= 0.5 {
                break
            }
            RunLoop.current.run(mode: .default, before: Date(timeIntervalSinceNow: 0.01))
        }
        let placed = try XCTUnwrap(v.renderer.layerFrameInRoot(toggle))
        XCTAssertNotEqual((card.renderObject as? CALayer)?.transform.m14 ?? 0, 0, "the frame clock projected the panel")
        XCTAssertEqual(native.frame.minX, placed.minX, accuracy: 0.5, "the native switch follows its toggle once the frame clock has projected the panel and the panel content has settled, without waiting for a document update")
        XCTAssertEqual(native.frame.minY, placed.minY, accuracy: 0.5)
        XCTAssertGreaterThan(native.frame.minX, v.renderedFrame(card).midX, "the switch is at the trailing side of the panel")
    }
}
