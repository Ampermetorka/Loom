import XCTest
@testable import Loom3D

final class AsciiBridge3DTests: XCTestCase {
    func testDrawFillsThePictureAndAnIncompleteFrameLeavesItEmpty() {
        var frame = AsciiInput3D(width: 18, height: 16, cols: 3, rows: 2, pixels: Array(repeating: 160, count: 18 * 16 * 4),
                                 depth: Array(repeating: 0.5, count: 18 * 16),
                                 info: Array(repeating: SIMD4(255, AsciiNodeStyle.standardDetail.rawValue, 0, 128), count: 18 * 16),
                                 config: Ascii3DConfig())
        frame.fineLevel = 2
        frame.fineRects = [SIMD4(0, 0, 2, 2)]
        let atlas = AsciiMasks3D(slot: SIMD2(6, 10), config: frame.config) { _, w, h, _ in Array(repeating: 180, count: w * h) }
        let small = AsciiMasks3D(slot: SIMD2(3, 5), config: frame.config) { _, w, h, _ in Array(repeating: 90, count: w * h) }
        var pass = AsciiBridge3D(), pixels: [UInt8] = [], pictures = Set<[UInt8]>()
        for fine in [nil, small] {
            XCTAssertTrue(pass.draw(frame, width: 17, height: 19, atlas: atlas, fine: fine, pixels: &pixels))
            XCTAssertEqual(pixels.count, 17 * 19 * 4)
            pictures.insert(pixels)
        }
        XCTAssertEqual(pictures.count, 2)
        frame.info.removeLast()
        XCTAssertFalse(pass.draw(frame, width: 17, height: 19, atlas: atlas, fine: small, pixels: &pixels))
        XCTAssertTrue(pixels.isEmpty)
    }

    func testAsciiRasterStagesOnlyOneBandPerLaneAndKeepsTheLastPartialBand() {
        let width = 512, height = 16 * RasterLane3D.bandHeight + 7
        let raster = SceneRaster3D()
        var view = SceneView3D()
        view.ascii = true
        view.background = 0xFF00_00FF
        XCTAssertTrue(raster.begin(view, width: width, height: height))
        raster.finish()
        XCTAssertLessThan(raster.bytes, width * height * 20)
        view.background = 0xFF00_FF00
        XCTAssertTrue(raster.begin(view, width: width, height: height))
        raster.finish(3..<17)
        for row in 0..<height {
            let i = (row + 1) * width - 1
            let color: [UInt8] = row < 3 * RasterLane3D.bandHeight ? [255, 0, 0, 255] : [0, 255, 0, 255]
            XCTAssertEqual(Array(raster.pixels[i * 4..<(i + 1) * 4]), color)
            XCTAssertEqual(raster.asciiInfo[i], AsciiBuffer3D.clear)
            XCTAssertEqual(raster.asciiDepth[i], 1)
        }
    }
}
