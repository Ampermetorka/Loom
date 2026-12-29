@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class BlendTests: XCTestCase {
    func testUnsupportedBlendSkipsTheCanvasCaptureBody() throws {
        let root = try XCTUnwrap(LoomTestPage(document: LoomCompiler.compile("Rect()")).root)
        let blend = try XCTUnwrap(Blend("multiply"))
        let size = CGSize(width: 40, height: 40)
        _ = try paintedData(size) { _ in
            var blendCalls = 0
            var fadeCalls = 0
            let canvas = Canvas(alpha: 0.5, supportsBlendCapture: false)
            XCTAssertFalse(canvas.mixed(root, blend) { _ in
                blendCalls += 1
                return true
            })
            XCTAssertTrue(canvas.faded { inner in
                fadeCalls += 1
                inner.fill(CGRect(x: 8, y: 8, width: 20, height: 20), Ink(rgb: 0xff0000))
                inner.fill(CGRect(x: 12, y: 12, width: 20, height: 20), Ink(rgb: 0x00ff00))
                return true
            })
            XCTAssertEqual(blendCalls, 0)
            XCTAssertEqual(fadeCalls, 1)
        }
    }

    func testNestedBlendPaintsThePlacedAndClippedContentOnceWithOrWithoutCapture() throws {
        let size = CGSize(width: 60, height: 40)

        func paint(blend: String, opacity: Double, clip: String = ".clip()", x: Int = 5, captureBlend: Bool = false) throws -> Data {
            let document = try LoomCompiler.compile("""
            ZStack {
                ZStack {
                    Media("probe").frame(width: 48, height: 28)\(blend)
                }.frame(width: 30, height: 20).cornerRadius(5)\(clip).offset(x: \(x), y: 3).opacity(\(opacity))\(blend)
            }.frame(width: 60, height: 40)
            """)
            let images = try Images(icons: nil, media: nil)
            let type = Typesetter(palette: try Palette(file: nil, name: "Day"), images: images)
            let session = LoomLayoutSession(document: document, measurer: type)
            let painter = Painter(type: type, images: images, document: document)
            let root = session.layout(in: size)
            var draws = 0
            painter.embed = { _, _, canvas, bounds, _, _ in
                draws += 1
                XCTAssertEqual(canvas.mixing != nil, captureBlend)
                XCTAssertEqual(canvas.alpha, 1)
                XCTAssertEqual(canvas.fade, opacity)
                canvas.fill(bounds, Ink(rgb: 0xff0000))
                canvas.fill(bounds.insetBy(dx: 12, dy: 8), Ink(rgb: 0x00ff00))
                return true
            }
            return try paintedData(size) { _ in
                draws = 0
                _ = painter.paint(root, size: size, background: Ink(rgb: 0x0000ff), on: Canvas(supportsBlendCapture: captureBlend))
                XCTAssertEqual(draws, 1)
            }
        }

        for opacity in [1.0, 0.5] {
            let plain = try paint(blend: "", opacity: opacity)
            XCTAssertEqual(try paint(blend: ".blend(\"multiply\")", opacity: opacity), plain)
            XCTAssertNotEqual(try paint(blend: ".blend(\"multiply\")", opacity: opacity, captureBlend: true), plain)
            XCTAssertNotEqual(try paint(blend: "", opacity: opacity, clip: ""), plain)
            XCTAssertNotEqual(try paint(blend: "", opacity: opacity, x: 0), plain)
        }
        XCTAssertNotEqual(try paint(blend: "", opacity: 1), try paint(blend: "", opacity: 0.5))
    }
}
