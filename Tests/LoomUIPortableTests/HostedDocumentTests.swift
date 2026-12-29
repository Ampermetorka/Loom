import LoomCompiler
import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class HostedDocumentTests: XCTestCase {
    private struct Still: LoomHitWalkHost {
        static func localPose(_ e: Element) -> LoomTransform3D? { nil }
        static func inHitShape(_ e: Element, _ p: CGPoint) -> Bool { true }
    }

    func testTheTopmostClickableElementTakesTheClick() throws {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        state hit = "none"
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 80, height: 80).onTap { hit = "back" }
            Rect().frame(width: 40, height: 40).onTap { hit = "front" }
            Rect().frame(width: 40, height: 40).margin(top: 40).onTap { hit = "disabled" }.disabled(true)
            Rect().frame(width: 40, height: 40).margin(leading: 40, top: 40).hidden(true).onTap { hit = "hidden" }
            Rect().frame(width: 20, height: 20)
        }.frame(width: 200, height: 200)
        """), measurer: ZeroTextMeasurer())
        _ = session.layout(in: CGSize(width: 200, height: 200))
        let document = LoomHostedDocument(runtime: session.runtime, host: Still())
        for (x, y, expected) in [(10, 10, "front"), (30, 60, "back"), (60, 60, "back"), (60, 10, "back")] as [(CGFloat, CGFloat, String)] {
            session.runtime.set("hit", .string("none"))
            XCTAssertTrue(document.takesClick(at: CGPoint(x: x, y: y)))
            XCTAssertTrue(document.click(at: CGPoint(x: x, y: y)))
            XCTAssertEqual(session.runtime.value(of: "hit"), .string(expected))
        }
        XCTAssertFalse(document.takesClick(at: CGPoint(x: 120, y: 120)))
        XCTAssertFalse(document.click(at: CGPoint(x: 120, y: 120)))
    }
}
