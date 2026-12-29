import AppKit
import Metal
import XCTest
@testable import Loom3D
@testable import LoomCompiler
import LoomCore
@testable import LoomUI

final class MaterialShaderTests: Loom3DTestCase {
    static let shaders = #"""
    shader screenLens """
    LOOM_MATERIAL(screenLens) {
        float2 bend = surface.normal.xy * float(loom_arg(u, 1, 0));
        half4 behind = inputs.sample0(surface.screen + bend);
        return u.args[0].w > 0 ? loom_color(u.args[0]) : behind;
    }
    """
    shader flatFill """
    LOOM_FILL(flatFill) { return half4(1); }
    """
    """#

    @MainActor func testCustomMaterialShadesMeshesWithDepthAndSamplesInputsInScreenSpace() throws {
        var document = try LoomCompiler.compile(Self.shaders + ##"""
        state tint = "#FF0000"
        Scene3D(camera: .perspective(fov: 40, position: [0, 0, 6], target: [0, 0, 0]), background: "#000000", shadows: false) {
            Light(.ambient, intensity: 1)
            Mesh(.box).size([6, 6, 0.2]).material(.shader("screenLens", args: [tint], textures: [["asset": "pair", "filter": "nearest"]]))
            Mesh(.box).size([0.6, 0.6, 0.6]).position([0, -1, 1]).material(.unlit).color("#00FF00")
        }.frame(width: 120, height: 80)
        """##, trust: .app)
        try LoomShaderBuild.embedLibrary(&document, file: "material.loom")
        let ctx = try XCTUnwrap(LoomShaderState.context(2, 1))
        ctx.setFillColor(NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1).cgColor)
        ctx.fill(CGRect(x: 0, y: 0, width: 1, height: 1))
        ctx.setFillColor(NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1).cgColor)
        ctx.fill(CGRect(x: 1, y: 0, width: 1, height: 1))
        let pair = try XCTUnwrap(ctx.makeImage())
        var theme = LoomTheme.light
        theme.images = { $0 == "pair" ? pair : nil }
        let view = LoomView(document: document, theme: theme, frame: NSRect(x: 0, y: 0, width: 120, height: 80), trust: .app)
        let window = SnapshotWindow(hosting: view)
        defer { window.close() }
        view.startSources()
        view.updateNow()
        guard let plugin = view.plugin(LoomScenePlugin.self), let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        guard renderer.metal.materialPipeline("screenLens", library: plugin.scene.shaderLibrary) != nil else { throw XCTSkip("LoomUI shader library unavailable") }
        let target = try XCTUnwrap(plugin.snapshotTarget(width: 240, height: 160))
        func frame() -> [UInt8] { plugin.snapshotPixels(from: target) }
        func px(_ p: [UInt8], _ x: Int, _ y: Int) -> [UInt8] { Array(p[(y * 240 + x) * 4 ..< (y * 240 + x) * 4 + 3]) }
        var p = frame()
        XCTAssertEqual(px(p, 120, 40), [0, 0, 255])
        XCTAssertEqual(px(p, 120, 124), [0, 255, 0])
        view.runtime.set("tint", .string("clear"))
        view.updateNow()
        for _ in 0..<5 { RunLoop.main.run(until: Date().addingTimeInterval(0.03)) }
        view.updateNow()
        XCTAssertNotNil((plugin.scene.materialTextures.values.first as? LoomMaterialTextures)?.textures.first ?? nil)
        p = frame()
        XCTAssertEqual(px(p, 40, 40), [0, 0, 255])
        XCTAssertEqual(px(p, 200, 40), [255, 0, 0])
        XCTAssertEqual(px(p, 120, 124), [0, 255, 0])
    }

    static let sprites = #"""
    shader paint """
    LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
    """
    shader paintPlace """
    LOOM_PLACE(paintPlace) {
        float4 at = u.args[0];
        return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
    }
    """
    """#

    @MainActor func testSpritesDrawBehindAndInFrontOfMeshesInTheScenePass() throws {
        let document = try LoomCompiler.compile(Self.sprites + ##"""
        state shade = 0.0
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
            Sprites3D("paint", [0.5, 0.5, 0.8, 0], [1, 0, 0, 1], instances: 1, place: "paintPlace", depth: .back)
            Mesh(.box).size([1, 1, 1]).material(.unlit).color("#00FF00")
            Sprites3D("paint", [0.5, 0.5, 0.1, 0], [0, 0, shade, 1], instances: 1, place: "paintPlace", depth: .front).animation(duration: 1, curve: "linear")
        }.frame(width: 100, height: 100)
        """##, trust: .user)
        let view = LoomView(document: document, theme: .light, frame: NSRect(x: 0, y: 0, width: 100, height: 100), trust: .user)
        let window = SnapshotWindow(hosting: view)
        defer { window.close() }
        view.startSources()
        view.updateNow()
        guard let plugin = view.plugin(LoomScenePlugin.self), let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        let deadline = Date().addingTimeInterval(10)
        while LoomShaders.spritePipeline("paint", place: "paintPlace", library: view.shaderLibraryKey, samples: Metal3D.sampleCount) == nil, Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        view.updateNow()
        guard LoomShaders.spritePipeline("paint", place: "paintPlace", library: plugin.scene.shaderLibrary, samples: Metal3D.sampleCount) != nil else { throw XCTSkip("LoomUI shader library unavailable") }
        let target = try XCTUnwrap(plugin.snapshotTarget(width: 200, height: 200))
        func frame(_ dt: Double = 0) -> [UInt8] { plugin.snapshotPixels(from: target, dt: dt) }
        func px(_ p: [UInt8], _ x: Int, _ y: Int) -> [UInt8] { Array(p[(y * 200 + x) * 4 ..< (y * 200 + x) * 4 + 3]) }
        var p = frame()
        XCTAssertEqual(px(p, 30, 100), [0, 0, 255], "the back sprite shows around the mesh")
        XCTAssertEqual(px(p, 85, 100), [0, 255, 0], "the mesh covers the back sprite")
        XCTAssertEqual(px(p, 100, 100), [0, 0, 0], "the front sprite covers the mesh")
        XCTAssertEqual(px(p, 2, 2), [0, 0, 0])
        XCTAssertEqual(renderer.stats.drawCalls > 0, true)
        view.runtime.set("shade", .double(1))
        view.updateNow()
        plugin.scene.time += 0.5
        plugin.scene.update(dt: 0)
        p = frame()
        XCTAssertEqual(Double(px(p, 100, 100)[0]), 127, accuracy: 3, "front sprite arguments tween on the node's curve")
        plugin.scene.time += 0.6
        plugin.scene.update(dt: 0)
        p = frame()
        XCTAssertEqual(px(p, 100, 100), [255, 0, 0])
    }

    @MainActor func testLocalInputsMatchTheCPUOnCustomGeometry() throws {
        var document = try LoomCompiler.compile(#"""
        shader sides """
        LOOM_MATERIAL(sides) {
            float3 tint = surface.local.x < 0 ? float3(1, 0, 0) : loom_color(u.args[0]).rgb;
            float facing = dot(surface.localNormal, float3(0, 0, 1)) * step(0.5, dot(surface.localView, float3(0, 0, 1)));
            float3 axis = surface.model * float3(1, 0, 0);
            return half4(half3(tint * facing * axis.x), 1);
        }
        """
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
            Mesh(geometry: ["positions": [-1, -1, 0, -0.2, -1, 0, -0.2, 1, 0, -1, 1, 0, 0.2, -1, 0, 1, -1, 0, 1, 1, 0, 0.2, 1, 0], "indices": [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]])
                .material(.shader("sides", args: ["#00FF00"]))
        }.frame(width: 100, height: 100)
        """#, trust: .app)
        try LoomShaderBuild.embedLibrary(&document, file: "sides.loom")
        let view = LoomView(document: document, theme: .light, frame: NSRect(x: 0, y: 0, width: 100, height: 100), trust: .app)
        let window = SnapshotWindow(hosting: view)
        defer { window.close() }
        view.startSources()
        view.updateNow()
        guard let plugin = view.plugin(LoomScenePlugin.self), let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        guard renderer.metal.materialPipeline("sides", library: plugin.scene.shaderLibrary) != nil else { throw XCTSkip("LoomUI shader library unavailable") }
        let p = plugin.snapshotPixels(from: try XCTUnwrap(plugin.snapshotTarget(width: 200, height: 200)))
        func px(_ x: Int, _ y: Int) -> [UInt8] { Array(p[(y * 400 + x * 2) * 4 ..< (y * 400 + x * 2) * 4 + 3]) }
        XCTAssertEqual(px(35, 50), [0, 0, 255])
        XCTAssertEqual(px(65, 50), [0, 255, 0])
        XCTAssertEqual(px(5, 5), [0, 0, 0])
    }

    @MainActor func testSubsetMaterialsDrawOnMetalBelowAppTrust() throws {
        let document = try LoomCompiler.compile(#"""
        shader halves """
        LOOM_MATERIAL(halves) {
            return surface.local.x < 0 ? half4(1, 0, 0, 1) : half4(loom_color(u.args[0]));
        }
        """
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
            Mesh(geometry: ["positions": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], "indices": [0, 1, 2, 0, 2, 3]])
                .material(.shader("halves", args: ["#00FF00"]))
        }.frame(width: 100, height: 100)
        """#, trust: .user)
        let view = LoomView(document: document, theme: .light, frame: NSRect(x: 0, y: 0, width: 100, height: 100), trust: .user)
        let window = SnapshotWindow(hosting: view)
        defer { window.close() }
        view.startSources()
        view.updateNow()
        guard let plugin = view.plugin(LoomScenePlugin.self), let renderer = plugin.renderer else { throw XCTSkip("Metal unavailable") }
        let deadline = Date().addingTimeInterval(10)
        while renderer.metal.materialPipeline("halves", library: view.shaderLibraryKey) == nil, Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        view.updateNow()
        XCTAssertNotNil(plugin.scene.shaderLibrary)
        let p = plugin.snapshotPixels(from: try XCTUnwrap(plugin.snapshotTarget(width: 200, height: 200)))
        func px(_ x: Int, _ y: Int) -> [UInt8] { Array(p[(y * 400 + x * 2) * 4 ..< (y * 400 + x * 2) * 4 + 3]) }
        XCTAssertEqual(px(35, 50), [0, 0, 255])
        XCTAssertEqual(px(65, 50), [0, 255, 0])
    }
}
