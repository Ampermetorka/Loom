import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LayerMotionTests: XCTestCase {
    @MainActor private func host(_ source: String, width: CGFloat = 80, height: CGFloat = 80) throws -> (LoomMacPageView, NSWindow) {
        let document = try LoomCompiler.compile(source, trust: .user)
        let view = openPage(document: document, frame: CGRect(x: 0, y: 0, width: width, height: height), trust: .user)
        let window = makeWindow(view)
        view.updateNow()
        return (view, window)
    }

    @MainActor private func layer(_ view: LoomMacPageView, _ id: String) throws -> CALayer {
        try XCTUnwrap(view.attachmentLayers(id: id).first)
    }

    private static let shine = ##"""
    state tint = "#FF0000"
    state angle = 0.25
    state fade = 1
    func spin() = [cos(angle), sin(angle), 0, 0, -sin(angle), cos(angle), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    ZStack(alignment: .topLeading) {
        Rect().background(tint).frame(width: 30, height: 30).id("shine")
        ZStack {
            Rect().background("#0000FF").frame(width: 10, height: 10)
            Text("x").font(size: 9)
        }.frame(width: 40, height: 40).transform(matrix: spin()).opacity(fade).offset(x: 20, y: 20).id("box")
    }
    """##

    @MainActor func testALiteralBackgroundChangeRecolorsTheLayerWithoutTheFullRender() throws {
        let (view, window) = try host(LayerMotionTests.shine)
        defer { window.close() }
        let renders = view.renderer.renders
        set(view, "tint", .string("#00FF00"))
        XCTAssertEqual(view.renderer.renders, renders)
        XCTAssertEqual(try layer(view, "shine").backgroundColor, view.renderer.theme.colorOrNil(.rgba(0x00FF00FF)))
    }

    @MainActor func testColorAnimationOnATextAddsNoOtherAnimationWhenItsTextChanges() throws {
        func animations(fading: Bool) throws -> [String] {
            let (view, window) = try host("""
            state amount = "12"
            state covered = false
            ZStack(alignment: .topLeading) {
                Text(amount).font(size: 22, weight: .semibold, design: .rounded).monospaced("digits")
                    .shadow(color: "#000000", radius: 2, x: 0, y: 1, opacity: covered ? 0.42 : 0, path: false)\(fading ? ".colorAnimation(duration: 0.45, curve: \"easeInOut\")" : "")
                    .margin(leading: covered ? 4 : 0).id("label")
            }
            """, width: 200)
            defer { window.close() }
            view.runtime.set("amount", .string("9,876.54"))
            set(view, "covered", .bool(true))
            var keys: [String] = []
            func collect(_ layer: CALayer, _ path: String) {
                keys += (layer.animationKeys() ?? []).filter { $0 != "shadowOpacity" }.map { path + ":" + $0 }
                for (index, sublayer) in (layer.sublayers ?? []).enumerated() { collect(sublayer, path + "/\(index)") }
            }
            collect(try layer(view, "label"), "")
            return keys.sorted()
        }
        XCTAssertEqual(try animations(fading: true), try animations(fading: false))
    }

    @MainActor func testAMatrixAndOpacityChangeMovesAWholeContainerWithoutTheFullRender() throws {
        let (view, window) = try host(LayerMotionTests.shine)
        defer { window.close() }
        let renders = view.renderer.renders
        view.runtime.set("angle", .double(1.1))
        set(view, "fade", .double(0.5))
        XCTAssertEqual(view.renderer.renders, renders)
        let (fresh, freshWindow) = try host(LayerMotionTests.shine.replacingOccurrences(of: "angle = 0.25", with: "angle = 1.1").replacingOccurrences(of: "fade = 1", with: "fade = 0.5"))
        defer { freshWindow.close() }
        let moved = try layer(view, "box"), expected = try layer(fresh, "box")
        XCTAssertTrue(CATransform3DEqualToTransform(moved.transform, expected.transform))
        XCTAssertEqual(moved.opacity, expected.opacity)
        XCTAssertEqual(moved.frame, expected.frame)
    }

    @MainActor func testClearingAMatrixMovesTheContainerBackToIdentityOnTheMotionPath() throws {
        let (view, window) = try host(##"""
        state turned = true
        ZStack {
            ZStack { Rect().background("#0000FF").frame(width: 10, height: 10) }.frame(width: 40, height: 40)
                .transform(matrix: turned ? [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] : nil).id("box")
        }
        """##)
        defer { window.close() }
        let renders = view.renderer.renders
        XCTAssertFalse(CATransform3DIsIdentity(try layer(view, "box").transform))
        set(view, "turned", .bool(false))
        XCTAssertEqual(view.renderer.renders, renders)
        XCTAssertTrue(CATransform3DIsIdentity(try layer(view, "box").transform))
    }
}
