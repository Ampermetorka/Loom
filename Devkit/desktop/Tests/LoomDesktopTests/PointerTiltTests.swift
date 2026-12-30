@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

func pointerPicture(_ source: String, _ arguments: [String], trust: LoomTrust? = nil) throws -> Data {
    let stage = try PaintStage(source, CGSize(width: 100, height: 100), trust: trust)
    let steps = try Options(["pointer.loom"] + arguments).steps
    let capturing = GlassHost.capturing
    GlassHost.capturing = true
    defer { GlassHost.capturing = capturing }
    return try captureData(stage.size, frame: { _ in stage.frame(stage.time) }, step: { index in
        guard index < steps.count else { return false }
        switch steps[index] {
        case let .hover(x, y): stage.screen.move(CGPoint(x: x, y: y), held: false)
        case let .wait(seconds): stage.time += seconds
        default: XCTFail("Unexpected pointer step")
        }
        return true
    })
}

final class PointerTiltTests: XCTestCase {
    func testClicksFollowTheProjectedLayer() throws {
        let size = CGSize(width: 200, height: 100)
        let screen = try Screen(document: LoomCompiler.compile("""
        ZStack(alignment: .topLeading) { Rect().frame(width: 40, height: 100).pointerTransform(reference: "card", parallaxX: 100, raw: true).id("layer") }
            .frame(width: 200, height: 100).id("card")
        """), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        screen.frame(size, scale: 1, time: 0)
        XCTAssertNotNil(screen.hit(CGPoint(x: 10, y: 50)) { $0.style.id == "layer" })
        XCTAssertNil(screen.hit(CGPoint(x: 120, y: 50)) { $0.style.id == "layer" })
        screen.move(CGPoint(x: 199, y: 50), held: false)
        for i in 1...100 { screen.frame(size, scale: 1, time: Double(i) / 60) }
        XCTAssertNil(screen.hit(CGPoint(x: 10, y: 50)) { $0.style.id == "layer" })
        XCTAssertEqual(screen.hit(CGPoint(x: 120, y: 50)) { $0.style.id == "layer" }?.local, CGPoint(x: 21, y: 50))
    }

    func testThePictureMovesWithThePointer() throws {
        func shot(_ modifiers: String, _ steps: [String]) throws -> Data {
            let source = "ZStack { Rect().fill(\"#ff0000\").frame(width: 40, height: 40)\(modifiers) }.fillWidth().fillHeight().id(\"card\")"
            return try pointerPicture(source, steps)
        }
        let tilt = ".pointerTransform(reference: \"card\", parallaxX: 20, raw: true)", waits = Array(repeating: ["--wait", "0.1"], count: 30).flatMap { $0 }
        let rest = try shot("", [])
        XCTAssertEqual(try shot(tilt, []), rest)
        XCTAssertNotEqual(try shot(tilt, ["--hover", "99,50"] + waits), rest)
        XCTAssertEqual(try shot(tilt, ["--hover", "99,50"] + waits + ["--hover", "150,50"] + waits), rest)
    }
}
