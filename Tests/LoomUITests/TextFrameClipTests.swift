import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class TextFrameClipTests: LoomUITestCase {
    static let legacyBehaviors = [
        "1. A legacy view sets cornerRadius 10 with the continuous curve on every direct sublayer, so its text views clip glyph ink at their frame corners; CA clamps the radius to half the frame height",
        "2. A Loom Text expresses that clip with .cornerRadius(10, curve: \"continuous\").clip(): the text layer clips to its own frame with the clamped continuous corner, and the glyph raster itself is unchanged",
    ]

    private func render(_ source: String) throws -> LoomView {
        let view = try loomView(source, width: 300, height: 200, encoded: true)
        keepWindow(view, deferred: true)
        view.updateNow()
        return view
    }

    func testCentredTextClipsToItsFrameWithTheClampedContinuousCorner() throws {
        let view = try render("""
        VStack {
            Text("This call is end-to-end encrypted").font(size: 14, weight: .medium).textAlign(.center).frame(maxWidth: 260).cornerRadius(10, curve: "continuous").clip().id("clipped")
            Text("This call is end-to-end encrypted").font(size: 14, weight: .medium).textAlign(.center).frame(maxWidth: 260).id("plain")
        }
        """)
        let clipped = try XCTUnwrap(view.element(id: "clipped")?.renderObject as? TextLayer)
        let plain = try XCTUnwrap(view.element(id: "plain")?.renderObject as? TextLayer)
        XCTAssertTrue(clipped.masksToBounds, Self.legacyBehaviors[0])
        XCTAssertEqual(clipped.cornerRadius, min(10, clipped.bounds.height / 2), Self.legacyBehaviors[0])
        XCTAssertEqual(clipped.cornerCurve, .continuous, Self.legacyBehaviors[0])
        XCTAssertFalse(plain.masksToBounds)
        XCTAssertEqual(plain.cornerRadius, 0)
        XCTAssertEqual(clipped.bounds.size, plain.bounds.size, Self.legacyBehaviors[1])
        XCTAssertEqual(clipped.box?.size, plain.box?.size, Self.legacyBehaviors[1])
        XCTAssertEqual(clipped.box?.origins, plain.box?.origins, Self.legacyBehaviors[1])
    }
}
