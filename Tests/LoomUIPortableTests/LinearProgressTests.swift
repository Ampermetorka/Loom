import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class LinearProgressTests: XCTestCase {
    private let bounds = CGRect(x: 0, y: 0, width: 210, height: 21)

    private func geometry(_ options: LoomRecord, height: CGFloat = 4) -> LoomLinearGeometry {
        var g = LoomLinearGeometry()
        g.options = LoomLinearOptions(.record(options))
        g.height = height
        g.insets = Insets(leading: 4, trailing: 6)
        return g
    }

    func testOptionsKeepDefaults() {
        XCTAssertEqual(LoomLinearOptions(.string("x")), LoomLinearOptions(.null))
        let o = LoomLinearOptions(.record(["align": "center", "round": true, "live": false]))
        XCTAssertEqual(o.align, .center)
        XCTAssertFalse(o.live)
        XCTAssertFalse(o.scrubUsesControlWidth)
    }

    func testContainerFollowsAlignmentInsetsAndPixels() {
        XCTAssertEqual(geometry([:]).container(in: bounds, scale: 2), CGRect(x: 4, y: 17, width: 200, height: 4))
        XCTAssertEqual(geometry(["align": "top"]).container(in: bounds, scale: 2), CGRect(x: 4, y: 0, width: 200, height: 4))
        XCTAssertEqual(geometry(["align": "center"]).container(in: bounds, scale: 2).minY, 8.5)
        XCTAssertEqual(geometry(["align": "center"]).container(in: bounds, scale: 1).minY, 8)
    }

    func testPointerFractionsClampToTheTrack() {
        let track = geometry([:])
        XCTAssertEqual([-5, 4, 104, 204, 300].map { track.fraction(atX: $0, bounds: bounds, scale: 1) }, [0, 0, 0.5, 1, 1])
        XCTAssertEqual(track.fraction(atX: 5, bounds: CGRect(x: 0, y: 0, width: 10, height: 4), scale: 1), 0)
    }
}
