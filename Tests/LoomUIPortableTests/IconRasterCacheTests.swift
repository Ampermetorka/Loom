import Foundation
import XCTest
import LoomApp; import LoomCompiler; import LoomCore
@testable import LoomUI

final class IconRasterCacheTests: XCTestCase {
    private struct Drawing: Equatable {
        let icon: UInt64
        let width: Int
        let mask: Bool
    }

    private final class Recorder {
        let cache: LoomIconRasterCache
        var drawings: [Drawing] = []
        var draws: (Drawing) -> LoomPixelImage? = { _ in nil }

        init(byteLimit: Int = 1 << 20, countLimit: Int = 16) {
            cache = LoomIconRasterCache(byteLimit: byteLimit, countLimit: countLimit)
        }

        @discardableResult
        func image(_ icon: LoomVector, _ width: Int, mask: Bool = true) -> LoomPixelImage? {
            cache.image(icon, width: width, height: 8, mask: mask) {
                let drawing = Drawing(icon: icon.digest, width: width, mask: mask)
                drawings.append(drawing)
                return draws(drawing)
            }
        }
    }

    private func icon(_ width: Int) throws -> LoomVector { try LoomSVG.compile("<svg width='\(width)' height='8' viewBox='0 0 \(width) 8'/>").vector }

    func testAnIconThatCannotBeDrawnIsNotTriedAgain() throws {
        let recorder = Recorder(), star = try icon(10)
        for _ in 0..<3 { XCTAssertNil(recorder.image(star, 10)) }
        XCTAssertEqual(recorder.drawings.count, 1)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 2, misses: 1, bytes: 0, count: 1))
    }

    func testMasksAndColourRastersOfOneSizeAreSeparate() throws {
        let recorder = Recorder(), star = try icon(10)
        recorder.image(star, 10, mask: true)
        recorder.image(star, 10, mask: false)
        recorder.image(star, 10, mask: true)
        XCTAssertEqual(recorder.drawings, [Drawing(icon: star.digest, width: 10, mask: true), Drawing(icon: star.digest, width: 10, mask: false)])
        XCTAssertEqual(recorder.cache.statistics.count, 2)
    }

    func testTwoIconsOfOneSizeAreSeparate() throws {
        let recorder = Recorder(), star = try icon(10), dot = try icon(12)
        for icon in [star, dot, star] { recorder.image(icon, 10) }
        XCTAssertEqual(recorder.drawings.map(\.icon), [star.digest, dot.digest])
    }

    func testClearingDropsImagesButKeepsTheCounters() throws {
        let recorder = Recorder(), star = try icon(10)
        recorder.image(star, 10)
        recorder.image(star, 10)
        recorder.cache.removeAll()
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 1, bytes: 0, count: 0))
        recorder.image(star, 20)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 2, bytes: 0, count: 1))
    }

    func testTheCountLimitDropsTheOldestRaster() throws {
        let recorder = Recorder(countLimit: 2), star = try icon(10)
        for width in [10, 20, 30, 20, 10] { recorder.image(star, width) }
        XCTAssertEqual(recorder.drawings.map(\.width), [10, 20, 30, 10])
        XCTAssertEqual(recorder.cache.statistics.count, 2)
    }

    func testConcurrentRequestsDrawOnce() throws {
        let recorder = Recorder(), star = try icon(10)
        DispatchQueue.concurrentPerform(iterations: 64) { _ in recorder.image(star, 10) }
        XCTAssertEqual(recorder.drawings.count, 1)
        XCTAssertEqual(recorder.cache.statistics.hits, 63)
    }

    #if !canImport(CoreGraphics)
    func testKnownRastersAreReturnedAndTheByteLimitCountsTheirRows() throws {
        let recorder = Recorder(byteLimit: 128), star = try icon(10)
        let small = try XCTUnwrap(LoomPixelImage(width: 1, height: 8, bytesPerRow: 8, pixels: [UInt8](repeating: 0, count: 64)))
        let large = try XCTUnwrap(LoomPixelImage(width: 2, height: 8, bytesPerRow: 16, pixels: [UInt8](repeating: 0, count: 128)))
        recorder.draws = { $0.width == 1 ? small : large }
        XCTAssertTrue(recorder.image(star, 1) === small)
        XCTAssertTrue(recorder.image(star, 1) === small)
        XCTAssertEqual(recorder.cache.statistics.bytes, 64)
        XCTAssertTrue(recorder.image(star, 2) === large)
        XCTAssertEqual(recorder.cache.statistics, LoomIconRasterStatistics(hits: 1, misses: 2, bytes: 128, count: 1))
    }
    #endif
}
