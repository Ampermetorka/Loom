import CLoomBridge
@testable import LoomCore
import XCTest

final class MetalGlassPyramidPassesTests: XCTestCase {
    private func plan(noBaseMip: Bool = false, mips: Int = 4, yUp: Bool = false, downsampleCapture: Bool = true,
                      captureHalf: Bool = false, lossyBounds: Bool = true) -> MetalGlassPyramidPlan {
        var raw = LoomGlassPyramid()
        raw.cpx = 2
        raw.downsampleCapture = downsampleCapture
        raw.yUp = yUp
        raw.capSize = LoomGlassPixels(x: 160, y: 96)
        raw.dst0 = LoomGlassPixels(x: 256, y: 128)
        raw.noBaseMip = noBaseMip
        raw.mips = mips
        raw.captureHalf = captureHalf
        raw.texCoordBase = LoomGlassPixels(x: -8, y: -12)
        raw.capOriginCanvas = LoomGlassPixels(x: 40, y: yUp ? 144 : 60)
        raw.storedSize = noBaseMip ? LoomGlassPixels(x: 128, y: 64) : raw.dst0
        raw.captureLossyByRule = lossyBounds && !captureHalf
        raw.pyramidLossyByRule = lossyBounds
        return MetalGlassPyramidPlan(raw)
    }

    func testLevelsFollowTheBaseLevel() {
        let full = plan()
        XCTAssertEqual(full.blurredLevel, 1)
        XCTAssertEqual(full.copiedLevels, 0...1)
        XCTAssertEqual(full.downsampledLevels, 2..<4)
        let short = plan(noBaseMip: true, mips: 3)
        XCTAssertEqual(short.blurredLevel, 0)
        XCTAssertEqual(short.copiedLevels, 0...0)
        XCTAssertEqual(short.downsampledLevels, 1..<3)
        XCTAssertTrue(plan(mips: 2).downsampledLevels.isEmpty)
        XCTAssertTrue(plan(mips: 1).downsampledLevels.isEmpty)
        XCTAssertEqual(plan(mips: 1).copiedLevels, 0...0)
    }

    func testSizesHalveFromTheStoredLevel() {
        let full = plan(), short = plan(noBaseMip: true)
        XCTAssertEqual((0..<4).map { full.levelSize($0).width }, [256, 128, 64, 32])
        XCTAssertEqual((0..<4).map { full.levelSize($0).height }, [128, 64, 32, 16])
        XCTAssertEqual((0..<3).map { short.levelSize($0).width }, [128, 64, 32])
        XCTAssertEqual([full.levelSize(0).width, full.levelSize(0).height], full.storedSize)
        XCTAssertEqual([short.levelSize(0).width, short.levelSize(0).height], short.storedSize)
        XCTAssertEqual(full.levelSize(20).width, 1)
        XCTAssertEqual(full.levelSize(20).height, 1)
        for plan in [full, short] {
            XCTAssertEqual(plan.blurredSize.width, 128)
            XCTAssertEqual(plan.blurredSize.height, 64)
        }
    }

    func testParametersForTheThreeKindsOfPass() {
        XCTAssertEqual(plan().captureParameters(rootPixels: [800, 600], originPixels: [12, 34]), [40, 60, 160, 96, 2, 1, 800, 600, 0, 12, 34])
        XCTAssertEqual(plan(yUp: true).captureParameters(rootPixels: [800, 600], originPixels: [12, 34]), [40, 144, 160, 96, 2, 1, 800, 600, 1, 12, 34])
        XCTAssertEqual(plan().copyParameters(width: 128, height: 64, edgeMode: 2), [-8, -12, 159, 95, 128, 64, 2, 0, 96])
        XCTAssertEqual(plan(yUp: true).copyParameters(width: 128, height: 64, edgeMode: 1), [-8, -12, 159, 95, 128, 64, 1, 1, 96])
        XCTAssertEqual(plan().downsampleParameters(width: 64, height: 32), [64, 32, 0.015625, 0.03125, 0])
        XCTAssertEqual(plan(yUp: true).downsampleParameters(width: 64, height: 32), [64, 32, 0.015625, 0.03125, 1])
        XCTAssertEqual(plan(downsampleCapture: false).captureParameters(rootPixels: [800, 600], originPixels: [12, 34])[5], 0)
    }

    func testCompressionFollowsTheOptionsAndTheBounds() {
        var options = MetalGlassOptions()
        XCTAssertTrue(plan(yUp: true).compressesCapture(options))
        XCTAssertFalse(plan().compressesCapture(options))
        let half = plan(yUp: true, captureHalf: true)
        XCTAssertFalse(half.compressesCapture(options))
        let odd = plan(yUp: true, lossyBounds: false)
        XCTAssertFalse(odd.compressesCapture(options))
        XCTAssertTrue(plan().compressesLevels(options))
        XCTAssertFalse(odd.compressesLevels(options))
        options.compressionRule = false
        XCTAssertFalse(plan(yUp: true).compressesCapture(options))
        XCTAssertTrue(odd.compressesLevels(options))
        options.captureLossy = true
        XCTAssertTrue(odd.compressesCapture(options))
        XCTAssertFalse(half.compressesCapture(options))
        options.pyramidLossy = false
        XCTAssertFalse(plan().compressesLevels(options))
    }

    func testTheGlassProgramRunsTheseShapesOfPass() throws {
        let scene = MetalGlassRecipe(dark: true).scene(canvas: [400, 300], elements: [([100, 100, 120, 80], 24)])
        let glass = try XCTUnwrap(MetalGlassPlan(scene: scene, pad: 8)), pyramid = glass.pyramid
        let builder = GlassProgramBuilder(frame: .crop(glass))
        XCTAssertTrue(builder.glass(GlassProgramGlass(plan: glass)))
        let passes = builder.steps.filter { [.capture, .copyBase, .copyBlur, .downsample].contains($0.entry) }
        XCTAssertEqual(passes.count, 1 + pyramid.copiedLevels.count + pyramid.downsampledLevels.count)
        let targets = passes.dropFirst().compactMap { step -> Int? in
            if case let .texture(_, mip) = step.target { return mip }
            return nil
        }
        XCTAssertEqual(targets, Array(0..<pyramid.mips))
    }
}
