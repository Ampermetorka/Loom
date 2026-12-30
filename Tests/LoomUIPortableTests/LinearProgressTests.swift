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

    func testOptionsKeepDefaultsAndSkipMalformedRanges() {
        XCTAssertEqual(LoomLinearOptions(.string("x")), LoomLinearOptions(.null))
        let o = LoomLinearOptions(.record(["align": "center", "round": true, "radius": 3, "fetching": 0.5, "live": false,
                                           "ranges": .list([.list([0.1, 0.2]), .list([0.4, 0.3]), .list([0.5]), 7])]))
        XCTAssertEqual(o.align, .center)
        XCTAssertTrue(o.round)
        XCTAssertFalse(o.live)
        XCTAssertEqual(o.radius, 3)
        XCTAssertEqual(o.fetching, 0.5)
        XCTAssertEqual(o.ranges, [0.1..<0.2])
        XCTAssertNil(o.preview)
    }

    func testRangesWithoutEndsKeepFiniteFramesOnATrackWithoutWidth() {
        let g = geometry(["ranges": .list([.list(["-inf", "inf"]), .list(["nan", 1]), .list([0, .double(.nan)])])])
        XCTAssertEqual(g.options.ranges, [-1e7..<1e7])
        XCTAssertEqual(g.frame(of: g.options.ranges[0], in: CGRect(x: 0, y: 0, width: 0, height: 4), scale: 2), CGRect(x: 0, y: 0, width: 0, height: 4))
    }

    func testPlaybackNeedsADurationAndTruncatesTheSeek() {
        XCTAssertNil(LoomLinearOptions.playback(.record(["begin": 1])))
        let p = LoomLinearOptions.playback(.record(["duration": 10, "seek": 2.9]))
        XCTAssertEqual(p, LoomLinearOptions.Playback(duration: 10, begin: nil, offset: 0, speed: 1, seek: 2))
        XCTAssertNil(LoomLinearOptions.playback(.record(["duration": 10, "seek": .double(1e300)]))?.seek)
    }

}
