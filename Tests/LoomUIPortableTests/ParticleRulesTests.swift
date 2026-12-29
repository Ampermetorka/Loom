import LoomCompiler
@testable import LoomCore
import XCTest

final class ParticleRulesTests: XCTestCase {
    func testOnlyAParticlesViewCanAskForSpriteKit() throws {
        func usesSpriteKit(_ view: String) throws -> Bool {
            let session = LoomLayoutSession(document: try LoomCompiler.compile("ZStack { \(view).frame(width: 10, height: 10) }"), measurer: ZeroTextMeasurer())
            _ = session.layout(in: CGSize(width: 100, height: 100))
            func find(_ e: Element) -> Element? { e.style.particles != .null || e.kind == .particles ? e : e.children.lazy.compactMap(find).first }
            return LoomParticles.usesSpriteKit(try XCTUnwrap(find(session.runtime.root)))
        }
        XCTAssertTrue(try usesSpriteKit("Particles(engine: \"spritekit\")"))
        XCTAssertTrue(try usesSpriteKit("Particles(\"fire.sks\")"))
        XCTAssertFalse(try usesSpriteKit("Particles(birthRate: 4)"))
        XCTAssertFalse(try usesSpriteKit("Rect().particles(engine: \"spritekit\")"))
    }
}
