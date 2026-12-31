@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TransformMatrixTests: XCTestCase {
    private let size = CGSize(width: 240, height: 200)
    private var captured = false

    private func open(_ body: String) throws -> Screen {
        let source = "state m = nil\nZStack { \(body) }.frame(width: 240, height: 200)"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        return screen
    }

    private func draw(_ screen: Screen, at time: Double = 0) -> Affine? {
        screen.frame(size, scale: 1, time: time)
        guard let art = screen.hostedPage?.presentedArt() else { XCTFail("Missing Rust drawing"); return nil }
        captured = art.last?.projected == true
        return art.last?.place
    }

    private func face(_ modifiers: String) throws -> Screen {
        try open("ZStack { Media(\"ink\").frame(width: 40, height: 20) }.frame(width: 40, height: 20)\(modifiers).onTap { emit(\"tap\") }.accessibilityLabel(\"Face\")")
    }

    private func point(_ p: CGPoint, _ x: Double, _ y: Double, line: UInt = #line) {
        XCTAssertEqual(Double(p.x), x, accuracy: 1e-7, line: line)
        XCTAssertEqual(Double(p.y), y, accuracy: 1e-7, line: line)
    }

    private func pointed(_ modifiers: String) throws -> (screen: Screen, pose: Affine) {
        let screen = try face(modifiers)
        _ = draw(screen)
        screen.move(CGPoint(x: 130, y: 105), held: false)
        for i in 1...120 { _ = draw(screen, at: Double(i) / 60) }
        return (screen, try XCTUnwrap(draw(screen, at: 3)))
    }

    func testThePointerMovesThePictureBeforeTheMatrixAndLeavesTheClicks() throws {
        let (screen, pose) = try pointed(".pointerTransform(parallaxX: 40, raw: true).transform(matrix: [2, 0, 0, 1, 0, 0])")
        point(pose.apply(.zero), 120, 90)
        XCTAssertTrue(captured)
        point(try XCTUnwrap(screen.hit(CGPoint(x: 100, y: 100), Screen.interactive)).local, 10, 10)
        XCTAssertNil(screen.hit(CGPoint(x: 180, y: 100), Screen.interactive))
    }
}
