import AppKit
import Metal
import XCTest
import LoomCore
import LoomCompiler
@testable import LoomUI

final class DocumentLayerTests: XCTestCase {
    func testMeasuredParagraphPreservesTextKitGlyphsAtAFractionalDocumentOrigin() throws {
        let source = """
        state spans = []
        Text(spans: spans).shadow(color: "#000000", radius: 2, x: 0, y: 1, opacity: 0.4, path: false)
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let content = LoomCoreTextBackend.Label("Office 🎈\nمرحبا", font: NSFont.systemFont(ofSize: 21), color: .red)
        let paragraph = LoomTextKitParagraph(content, width: 146, padding: 4)
        let size = CGSize(width: 146, height: ceil(paragraph.size.height))
        let layout = try XCTUnwrap(paragraph.layout(size: size))
        XCTAssertEqual(layout.lines.count, 2)
        let registry = LoomHostText(limit: 1)
        let spans = LoomHostText.spans(id: "note", generation: registry.register("note", layout), text: content.string)
        let origin = CGPoint(x: -73.5, y: -35.5)
        for scale: CGFloat in [1, 2] {
            func bitmap() throws -> CGContext {
                let context = try XCTUnwrap(CGContext(data: nil, width: Int(200 * scale), height: Int(100 * scale), bitsPerComponent: 8, bytesPerRow: 0,
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
                context.scaleBy(x: scale, y: -scale)
                context.translateBy(x: 100, y: -50)
                return context
            }
            let host = LoomLayerHost(document: doc, initialState: ["spans": spans], size: size, trust: .app, scale: scale, hostTextRegistry: registry)
            let snapshot = try bitmap()
            LoomLayerSnapshot.render(host, in: snapshot, at: origin)
            let reference = try bitmap()
            reference.setShadow(offset: CGSize(width: 0, height: -scale), blur: 4 * scale, color: NSColor.black.withAlphaComponent(0.4).cgColor)
            paragraph.draw(in: reference, at: origin)
            XCTAssertEqual(try XCTUnwrap(snapshot.makeImage()?.dataProvider?.data) as Data, try XCTUnwrap(reference.makeImage()?.dataProvider?.data) as Data)
        }
    }

    func testContentShadowUsesTheComposedAlphaAndFlippedOffset() throws {
        let source = """
        ZStack {
            ZStack {
                Rect().fill("#ff0000").frame(width: 8, height: 4)
            }.shadow(color: "#000000", radius: 1, x: 0, y: 6, opacity: 0.5, path: false)
        }.frame(width: 24, height: 24)
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        for scale in [1, 2] {
            let host = LoomLayerHost(document: doc, size: CGSize(width: 24, height: 24), trust: .user, scale: CGFloat(scale))
            let pixels = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: host)))
            XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 12 * scale, y: 18 * scale)).alphaComponent, 0.5, accuracy: 0.06)
            XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 12 * scale, y: 6 * scale)).alphaComponent, 0)
            XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 12 * scale, y: 12 * scale)).redComponent, 1)
        }
    }

    func testContentShadowSpreadsAsFarAsInCoreAnimation() throws {
        let source = """
        ZStack {
            ZStack {
                Rect().fill("#ffffff").frame(width: 80, height: 80)
            }.shadow(color: "#000000", radius: 12, x: 0, y: 0, opacity: 0.5, path: false)
        }.frame(width: 160, height: 160)
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let host = LoomLayerHost(document: doc, size: CGSize(width: 160, height: 160), trust: .user, scale: 1)
        let actual = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: host)))
        let expected = try coreAnimationImage(of: host.layer)
        for distance in stride(from: 0, through: 28, by: 4) {
            let a = try XCTUnwrap(actual.colorAt(x: 120 + distance, y: 80)).alphaComponent
            let b = try XCTUnwrap(expected.colorAt(x: 120 + distance, y: 80)).alphaComponent
            XCTAssertEqual(a, b, accuracy: 0.04, "\(distance) px from the edge")
        }
    }

    func testOriginalPathKeepsLocalPointsAndRoundCaps() throws {
        let source = """
        Path("M7 8L11 8L11 5").contentMode("original").border("#ff0000", width: 2).lineCap("round").frame(width: 20, height: 12)
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let host = LoomLayerHost(document: doc, size: CGSize(width: 20, height: 12), trust: .user, scale: 2)
        let pixels = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: host)))
        XCTAssertGreaterThan(try XCTUnwrap(pixels.colorAt(x: 14, y: 16)).alphaComponent, 0.95)
        XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 1, y: 1)).alphaComponent, 0)
        XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 20, y: 22)).alphaComponent, 0)
    }

    func testTextRasterKeepsItsBaselineAndOrientation() throws {
        let source = """
        state smooth = false
        Text(spans: [["text": "33%"]]).font(size: 12, weight: .semibold).color("#000000").smoothFonts(smooth)
            .lineLimit(1).frame(width: 36, height: 16).textAlign(.trailing).offset(y: -1)
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: "33%", attributes: [.font: font, .foregroundColor: NSColor.black]))
        let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
        for scale: CGFloat in [1, 2] {
            let host = LoomLayerHost(document: doc, initialState: ["smooth": .bool(scale == 1)], size: CGSize(width: 36, height: 16), trust: .app, scale: scale)
            let image = try XCTUnwrap(LoomLayerSnapshot.image(of: host, space: space))
            let ctx = try XCTUnwrap(CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.bytesPerRow, space: space, bitmapInfo: image.bitmapInfo.rawValue))
            ctx.scaleBy(x: scale, y: scale)
            ctx.translateBy(x: 0, y: 16)
            ctx.scaleBy(x: 1, y: -1)
            ctx.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
            ctx.setAllowsFontSubpixelPositioning(true)
            ctx.setShouldSubpixelPositionFonts(true)
            ctx.setAllowsFontSmoothing(scale == 1)
            ctx.setShouldSmoothFonts(scale == 1)
            ctx.textPosition = CGPoint(x: CTLineGetPenOffsetForFlush(line, 1, 36), y: floor(CTFontGetAscent(font) + CTFontGetDescent(font)) - 2)
            CTLineDraw(line, ctx)
            XCTAssertEqual(try XCTUnwrap(image.dataProvider?.data) as Data, try XCTUnwrap(ctx.makeImage()?.dataProvider?.data) as Data)
        }
    }

    func testSourceOutOnlyClearsWithinItsOwnBounds() throws {
        let source = """
        ZStack(alignment: .topLeading) {
            Rect().fill("#ffffff").frame(width: 12, height: 8)
            Rect().fill("#ffffff").frame(width: 6, height: 8).blend("sourceOut")
        }
        """
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let host = LoomLayerHost(document: doc, size: CGSize(width: 12, height: 8), trust: .app, scale: 2)
        let pixels = NSBitmapImageRep(cgImage: try XCTUnwrap(LoomLayerSnapshot.image(of: host)))
        XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 3, y: 3)).alphaComponent, 0)
        XCTAssertEqual(try XCTUnwrap(pixels.colorAt(x: 19, y: 3)).alphaComponent, 1)
    }
}
