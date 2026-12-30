import XCTest
import AppKit
@testable import Loom2D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class GameTests: Loom2DTestCase {
    func view(_ source: String, trust: LoomTrust = .app, size: CGSize = CGSize(width: 400, height: 600)) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: trust)
        v.startSources()
        v.updateNow()
        return v
    }

    func testKeysDragAndDrop() throws {
        let v = try view("""
        state keys = []
        state drags = 0
        state dropped = ""
        state flung = 0
        on key(code, down) { keys = keys + ["\\(code):\\(down)"] }
        on drag(id, x, y) { drags += 1 }
        on drop(id, x, y, vx, vy) { dropped = id; flung = vx }
        Physics(gravity: [0, 0]) {
            Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic, drag: true).id("box")
        }.frame(width: 400, height: 600)
        """)
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        func key(_ type: NSEvent.EventType, _ code: UInt16, _ chars: String) -> NSEvent {
            NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code)!
        }
        XCTAssertTrue(p.keyDown(v, event: key(.keyDown, 123, "\u{F702}")))
        XCTAssertTrue(p.keyUp(v, event: key(.keyUp, 123, "\u{F702}")))
        XCTAssertTrue(p.keyDown(v, event: key(.keyDown, 0, "a")))
        XCTAssertEqual(v.runtime.value(of: "keys"), .list([.string("left:true"), .string("left:false"), .string("a:true")]))
        let down = NSEvent.mouseEvent(with: .leftMouseDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        XCTAssertTrue(p.mouseDown(v, at: CGPoint(x: 200, y: 300), event: down))
        XCTAssertTrue(try p.solver().held)
        for i in 1...10 {
            _ = p.mouseDragged(v, at: CGPoint(x: 200 + i * 10, y: 300))
            p.tick(1 / 60)
        }
        XCTAssertGreaterThanOrEqual(v.runtime.value(of: "drags")?.asInt ?? 0, 9)
        _ = p.mouseUp(v, at: CGPoint(x: 300, y: 300))
        XCTAssertEqual(v.runtime.value(of: "dropped"), .string("box"))
        XCTAssertGreaterThan(v.runtime.value(of: "flung")?.asDouble ?? 0, 0)
    }
}

extension LoomView {
    func shapes(in root: CALayer? = nil) -> [CAShapeLayer] {
        let layer = root ?? self.layer ?? contentLayer
        var result: [CAShapeLayer] = []
        if let shape = layer as? CAShapeLayer, shape.path != nil { result.append(shape) }
        for child in layer.sublayers ?? [] { result += shapes(in: child) }
        if let mask = layer.mask { result += shapes(in: mask) }
        return result
    }
}
