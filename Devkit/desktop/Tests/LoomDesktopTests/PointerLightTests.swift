import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class PointerLightTests: XCTestCase {
    private static let shaders = """
    shader shown \"""
    LOOM_FILL(shown) { return half4(half(u.args[1].x * 0.5 + 0.5), half(u.args[1].y * 0.5 + 0.5), half(u.args[1].z * 0.5 + u.args[1].w), 1.0h); }
    \"""
    shader grain \"""
    LOOM_FILL(grain) {
        float v = 0;
        for (int i = 0; i < 1000; i++) { v += sin(float(i) * 0.01 + position.x); }
        return half4(half3(half(fract(v))), 1.0h);
    }
    \"""
    shader grainPass \"""
    LOOM_COLOR_EFFECT(grainPass) {
        float v = 0;
        for (int i = 0; i < 1000; i++) { v += sin(float(i) * 0.01 + position.x); }
        return half4(half3(half(fract(v) + u.args[1].w)), 1.0h);
    }
    \"""
    shader costly \"""
    LOOM_COLOR_EFFECT(costly) {
        float v = 0;
        for (int i = 0; i < 1000; i++) { v += sin(float(i) * 0.01 + position.x); }
        return half4(half(u.args[1].x * 0.5 + 0.5), half(u.args[1].y * 0.5 + 0.5), half(0.5 + 0.5 * fract(v)), 1.0h);
    }
    \"""
    shader lit \"""
    LOOM_COLOR_EFFECT(lit) { return half4(half(u.args[1].x * 0.5 + 0.5), half(u.args[1].y * 0.5 + 0.5), half(u.args[1].z * 0.5 + u.args[1].w), 1.0h); }
    \"""

    """

    private final class Stage: PaintStage {

        init(_ modifiers: String, view: String = "MetalView(\"shown\", 0, [0.3, 0.3, 0.3, 0.3])", state: String = "", page: String? = nil) throws {
            try super.init(PointerLightTests.shaders + """
            state on = true
            \(state)
            \(page ?? "ZStack(alignment: .topLeading) { if on { \(view).frame(width: 100, height: 100).pointerTransform(reference: \"card\", \(modifiers)).id(\"light\") } }.frame(width: 200, height: 100).id(\"card\")")
            """, CGSize(width: 200, height: 100), paper: Ink(1, 1, 1), trust: .app)
            painter.trusted = true
            draw(after: 0)
        }

        func point(_ x: Double, _ y: Double) { painter.tilts.pointer = CGPoint(x: x, y: y) }

        func settle() -> Int? { (1...600).first { _ in draw() == nil } }

        func element() throws -> Element { try XCTUnwrap(find("light")) }

        func light() throws -> SIMD4<Float> { try lit(element()).values[1] }

        private func lit(_ e: Element) -> ShaderArguments {
            var arguments = ShaderArguments([], painter.palette)
            painter.tilts.aim(&arguments, of: e)
            return arguments
        }

        func shows(_ name: String, moving: Bool) throws -> Bool {
            let e = try element(), fills = painter.portableFills, before = fills.computed, arguments = lit(e)
            XCTAssertNotNil(fills.picture(name, for: e, size: e.frame.size, magnitude: 1, arguments: arguments, time: 0, moving: moving, turn: painter.turn))
            return fills.computed == before
        }
    }

    private func shot(_ source: String, _ steps: [String] = []) throws -> Data {
        try pictureData(Self.shaders + source, CGSize(width: 100, height: 100), steps, trust: .app)
    }

    func testFillsEffectsAndPassesShowTheArgumentOfThePointer() throws {
        let waits = Array(repeating: ["--wait", "0.1"], count: 40).flatMap { $0 }
        let views: [(String) -> String] = [
            { "MetalView(\"shown\", 0, \($0)).frame(width: 40, height: 40)" },
            { "MetalView(\"blob\", \"#FF0000\", \($0)).frame(width: 40, height: 40)" },
            { "MetalView(\"shown\", 0, \($0), passes: [[\"blur\": 2]]).frame(width: 40, height: 40)" },
            { "Rect().fill(\"#00FF00\").frame(width: 40, height: 40).colorEffect(\"lit\", 0, \($0))" },
            { "MetalView(\"shown\", passes: [[\"shader\": \"lit\", \"args\": [0, \($0)], \"pointer\": 1]]).frame(width: 40, height: 40)" },
        ]
        for (index, view) in views.enumerated() {
            func page(_ argument: String, _ modifier: String = "") -> String { "ZStack { \(view(argument))\(modifier) }.fillWidth().fillHeight().id(\"card\")" }
            let follows = page("[0.3, 0.3, 0.3, 0.3]", ".pointerTransform(reference: \"card\", shaderArgument: 1)")
            let rest = try shot(page("[0, 0, 0, 0]")), corner = try shot(page("[0.98, -0.96, 1, 0]"))
            XCTAssertNotEqual(rest, corner, "\(index)")
            XCTAssertEqual(try shot(follows), rest, "\(index)")
            XCTAssertEqual(try shot(follows, ["--hover", "99,2"] + waits), corner, "\(index)")
            XCTAssertEqual(try shot(follows, ["--hover", "99,2"] + waits + ["--hover", "150,50"] + waits), rest, "\(index)")
        }
    }

    func testACostlyShaderHasThePixelsOfAMovingOneWhileTheLightMoves() throws {
        let waits = Array(repeating: ["--wait", "0.1"], count: 40).flatMap { $0 }, hover = ["--hover", "99,2"]
        for view in ["MetalView(\"grain\")", "MetalView(\"shown\", passes: [[\"shader\": \"grainPass\", \"args\": [0, 0], \"pointer\": 1]])"] {
            func page(_ modifier: String) -> String { "ZStack { \(view).frame(width: 40, height: 40).pointerTransform(reference: \"card\"\(modifier)) }.fillWidth().fillHeight().id(\"card\")" }
            let lit = page(", shaderArgument: 1"), rest = try shot(lit)
            XCTAssertNotEqual(try shot(lit, hover + ["--wait", "0.1"]), rest, view)
            XCTAssertEqual(try shot(lit, hover + waits), rest, view)
            XCTAssertEqual(try shot(page(""), hover + ["--wait", "0.1"]), rest, view)
        }
    }

    func testARollThatChangesInEveryFrameCountsAsMoving() throws {
        let stage = try Stage("shaderArgument: 1, roll: sway", view: "MetalView(\"grain\")", state: "state sway = 0.25")
        XCTAssertNil(stage.draw())
        XCTAssertTrue(try stage.shows("grain", moving: false))
        for i in 1...5 {
            XCTAssertNotNil(stage.draw(["sway": .double(Double(i) / 10)]))
            XCTAssertEqual(try stage.light().w, Float(i) / 10, accuracy: 1e-6)
            XCTAssertTrue(try stage.shows("grain", moving: true), "\(i)")
        }
        XCTAssertNil(stage.draw())
        XCTAssertTrue(try stage.shows("grain", moving: false))
        let drawn = stage.painter.portableFills.computed
        for _ in 0..<5 { XCTAssertNil(stage.draw()) }
        XCTAssertEqual(stage.painter.portableFills.computed, drawn)
    }

    func testInstancesTakeTheLightAsTheirColour() throws {
        let waits = Array(repeating: ["--wait", "0.1"], count: 40).flatMap { $0 }
        for (name, instance, atlas) in [("quad", "\"width\": 30, \"height\": 30", ""), ("atlas", "\"glyph\": \"$\"", ", textures: [[\"glyphs\": \"$\", \"size\": 30]]")] {
            func page(_ color: String, _ modifier: String = "") -> String { "ZStack { MetalView(\"\(name)\", \(color), instances: [[\"x\": 20, \"y\": 20, \(instance)]]\(atlas)).frame(width: 40, height: 40)\(modifier) }.fillWidth().fillHeight().id(\"card\")" }
            let follows = page("[0.3, 0.3, 0.3, 1]", ".pointerTransform(reference: \"card\", roll: 1, shaderArgument: 0)")
            let rest = try shot(page("[0, 0, 0, 1]")), corner = try shot(page("[0.98, 0.96, 1, 1]"))
            XCTAssertNotEqual(rest, corner, name)
            XCTAssertEqual(try shot(follows), rest, name)
            XCTAssertEqual(try shot(follows, ["--hover", "99,98"] + waits), corner, name)
        }
    }

    func testOnlyTheViewWithTheArgumentIsLit() throws {
        func page(_ light: String, _ first: String, _ second: String) -> String {
            "HStack(spacing: 0) { MetalView(\"shown\", 0, \(light))\(first).frame(width: 40, height: 40) MetalView(\"shown\", 0, [0.3, 0.3, 0.3, 0.3])\(second).frame(width: 40, height: 40) }.fillWidth().fillHeight().id(\"card\")"
        }
        let own = "[0.3, 0.3, 0.3, 0.3]", hover = ["--hover", "99,2"] + Array(repeating: ["--wait", "0.1"], count: 40).flatMap { $0 }
        let follows = page(own, ".pointerTransform(reference: \"card\", shaderArgument: 1)", ".pointerTransform(reference: \"card\")")
        XCTAssertEqual(try shot(follows, hover), try shot(page("[0.98, -0.96, 1, 0]", "", "")))
        let plain = page(own, ".pointerTransform(reference: \"card\")", ".pointerTransform(reference: \"card\", shaderArgument: 8)")
        XCTAssertEqual(try shot(plain, hover), try shot(page(own, "", "")))
    }

    func testACostlyChainGetsSharpAfterTheLightStopsAndThenNothingIsDrawnAgain() throws {
        hold(GlassHost.capturing, false) { GlassHost.capturing = $0 }
        let stage = try Stage("shaderArgument: 1, shaderFps: 20", view: "MetalView(\"shown\", passes: [[\"shader\": \"costly\", \"args\": [0, 0], \"pointer\": 1]])")
        XCTAssertNotNil(stage.settle())
        for (x, y, goal) in [(150.0, 25.0, SIMD4<Float>(0.5, -0.5, 1, 0)), (250, 50, .zero)] {
            XCTAssertNil(stage.draw(after: 3))
            stage.point(x, y)
            XCTAssertNotNil(stage.draw())
            var moving = 0, resting = 0
            while try stage.light() != goal, moving < 600 {
                XCTAssertNotNil(stage.draw())
                moving += 1
            }
            let drawn = stage.painter.portableFills.computed
            while stage.draw() != nil, resting < 600 { resting += 1 }
            XCTAssertTrue((10..<300).contains(moving) && (2..<300).contains(resting), "\(moving) \(resting)")
            XCTAssertEqual(stage.painter.portableFills.computed, drawn)
            for _ in 0..<10 { XCTAssertNil(stage.draw()) }
            XCTAssertEqual(stage.painter.portableFills.computed, drawn)
        }
    }
}
