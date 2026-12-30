#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomCore
import LoomUI

final class PicturePixels: LoomPictureBackend {
    private lazy var palette = try? Palette(file: nil, name: "Day")

    static func show(_ image: LoomPixelImage, as id: UInt32, change: CGRect? = nil) -> Bool {
        let by = change ?? .zero
        #if os(macOS)
        guard let pixels = LoomBitmap.packedRows(image) else { return false }
        return loom_image_show_rows(id, UInt32(image.width), UInt32(image.height), UInt32(image.width * 4), pixels, pixels.count, change != nil, Float(by.origin.x), Float(by.origin.y), Float(by.size.width), Float(by.size.height))
        #else
        return loom_image_show_rows(id, UInt32(image.width), UInt32(image.height), UInt32(image.bytesPerRow), image.pixels, image.pixels.count, change != nil, Float(by.origin.x), Float(by.origin.y), Float(by.size.width), Float(by.size.height))
        #endif
    }

    func image(of picture: LoomVectorPicture) -> LoomPixelImage? {
        let width = picture.size.width * picture.scale, height = picture.size.height * picture.scale
        guard width > 0, height > 0, width.isFinite, height.isFinite, max(width, height) <= 4096 else { return nil }
        let columns = max(1, Int(width.rounded())), rows = max(1, Int(height.rounded()))
        guard let pixels = picture.vector.pixels(width: columns, height: rows, current: Ink(0, 0, 0, 1)),
              let image = LoomBitmap.image(pixels, width: columns, height: rows, bytesPerRow: columns * 4, space: LoomRasterSpace.sRGB) else { return nil }
        return LoomImage(image).image(scale: 1, tint: picture.tint)
    }

    func image(of symbol: LoomSymbolPicture) -> LoomImage? {
        guard Images.isSymbol(symbol.name), symbol.name.utf8.count <= 128,
              let made = SystemSymbol(.init(name: symbol.name, points: Double(symbol.size), weight: symbol.weight.number, scale: Double(min(symbol.scale, 8)))) else { return nil }
        defer { loom_image_symbol_close(made.id) }
        let width = Int(loom_image_width(made.id)), height = Int(loom_image_height(made.id))
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        guard loom_image_copy(made.id, &pixels, pixels.count) else { return nil }
        return LoomPixelImage(width: width, height: height, bytesPerRow: width * 4, pixels: pixels).map { LoomImage($0, size: made.size) }
    }
}

extension LoomPixelImage {
    public static func of(rgba: [UInt8], width: Int, height: Int) -> LoomPixelImage? {
        var pixels = rgba
        for start in stride(from: 0, to: pixels.count - 3, by: 4) { pixels.swapAt(start, start + 2) }
        return LoomPixelImage(width: width, height: height, bytesPerRow: width * 4, pixels: pixels)
    }
}

extension PicturePixels: LoomTextPictureBackend {
    func image(of texts: [LoomPlacedText], width: Int, height: Int, scale: CGFloat) -> LoomPixelImage? {
        guard Thread.isMainThread, let palette else { return nil }
        return textPicture(texts.flatMap { HostedText($0.layout, generation: 0, palette: palette).rustSteps(at: $0.origin, current: Ink($0.color) ?? Ink(0, 0, 0), covers: false) }, width, height, scale)
    }

    private func textPicture(_ steps: [Value], _ width: Int, _ height: Int, _ scale: CGFloat) -> LoomPixelImage? {
        guard width > 0, height > 0, scale.isFinite, scale > 0 else { return nil }
        let size = CGSize(width: CGFloat(width) / scale, height: CGFloat(height) / scale)
        let w = Value.double(Double(size.width)), h = Value.double(Double(size.height))
        let node = Node(kind: .text, props: [Prop(.text, .constant(" ")), Prop(.id, .constant("label")), Prop(.width, .constant(w)), Prop(.height, .constant(h))])
        let page = LoomContextInk(document: Document(nodes: [node]))
        page.prepare(state: [:], size: size, theme: .light)
        let packet = Value.list([.string("ink:label"), .int(0), .int(0), w, h, .null, .int(1), .list(steps)])
        guard page.scene.session?.handle?.observe([.string("hostTextLayouts"), .list([packet])]) != nil else { return nil }
        return draw(page.scene, region: CGRect(origin: .zero, size: size), scale: Double(scale)).image(width: width, height: height)
    }
}

extension PictureSheet {
    static func image(_ size: CGSize, scale: CGFloat, with painter: Painter? = nil, _ paint: (Canvas) -> Void) -> LoomPixelImage? {
        PictureSheet().draw(size, scale: Double(scale), with: painter, paint).image
    }
}

extension PictureSheet.Result {
    var image: LoomPixelImage? {
        guard case let .drawn(width, height, texels) = self else { return nil }
        return LoomBitmap.image(PictureSheet.bgra(texels), width: width, height: height, bytesPerRow: width * 4, space: LoomRasterSpace.sRGB)
    }
}

extension PicturePixels: LoomInkBackend {
    private func draw(_ scene: LoomInkScene, region: CGRect, scale: Double) -> PictureSheet.Result {
        guard let session = scene.session, let handle = session.handle?.id, let palette = try? Palette(scene.theme),
              let images = try? Images(icons: nil, media: nil) else { return .failed }
        images.wear(scene.theme)
        let borrowsFonts = loom_ink_begin()
        defer { if borrowsFonts { loom_ink_end() } }
        let painter = Painter(type: Typesetter(palette: palette, images: images), images: images, document: scene.document)
        painter.isFixture = true
        painter.scale = CGFloat(scale)
        let thread = Thread.current.threadDictionary, previous = thread[Images.inkKey]
        thread[Images.inkKey] = painter
        defer { thread[Images.inkKey] = previous }
        if !scene.labels.isEmpty {
            var pending = scene.labels, labels: [Value] = []
            scene.root.forEachInSubtree { e in
                guard e.kind == .text, !e.style.id.isEmpty, let label = pending.removeValue(forKey: e.style.id) else { return }
                let color = scene.theme.color(e.effectiveForeground, default: "text")
                let layout = label.replacingForeground(color).layout(width: .greatestFiniteMagnitude)
                labels.append(layout.map { HostedText($0, generation: 0, palette: palette).rustPacket(id: "ink:" + e.style.id, generation: 0) }
                    ?? .list([.string("ink:" + e.style.id), .int(0), .int(0), .int(0), .int(0), .null, .int(0), .list([])]))
            }
            for start in stride(from: 0, to: labels.count, by: 512) {
                let batch = Array(labels[start...].prefix(512))
                guard session.handle?.observe([.string("hostTextLayouts"), .list(batch)]) != nil else { return .failed }
            }
        }
        var shown = false
        let image = PictureSheet().draw(region.size, scale: scale, with: painter) { _ in
            shown = loom_host_page_public_picture(handle, Float(scene.frame.width), Float(scene.frame.height), Float(min(scale, 64)), -Float(region.minX), -Float(region.minY))
        }
        return shown ? image : .failed
    }

    func image(of scene: LoomInkScene, width: Int, height: Int, space: LoomColorSpace?, over previous: LoomPixelImage?) -> LoomPixelImage? {
        guard scene.frame.width > 0, scene.frame.height > 0 else { return nil }
        let scale = max(Double(width) / Double(scene.frame.width), Double(height) / Double(scene.frame.height))
        return draw(scene, region: scene.frame, scale: scale).image(width: width, height: height, over: previous, space: space, fits: true)
    }
}

private extension PictureSheet.Result {
    func image(width: Int, height: Int, over previous: LoomPixelImage? = nil, space: LoomColorSpace? = nil, fits: Bool = false) -> LoomPixelImage? {
        guard let image = self.image else { return nil }
        if previous == nil, image.width == width, image.height == height, space == nil { return image }
        var drawing = LoomPictureDrawing(size: CGSize(width: width, height: height), space: space)
        if let previous { drawing.draw(previous, in: drawing.bounds, blend: .copy) }
        drawing.draw(image, in: fits ? drawing.bounds : CGRect(x: 0, y: 0, width: image.width, height: image.height), quality: .high)
        return drawing.image()
    }
}

extension PicturePixels: LoomContextPictureBackend {
    func image(of text: LoomHostTextLayout, in frame: CGRect, scale: CGFloat) -> LoomPixelImage? {
        let width = Int((frame.width * scale).rounded()), height = Int((frame.height * scale).rounded())
        guard let palette = try? Palette(.light) else { return nil }
        let hosted = HostedText(text, generation: 0, palette: palette)
        return textPicture(hosted.rustSteps(at: CGPoint(x: -frame.minX, y: -frame.minY), current: Ink(0, 0, 0), covers: true), width, height, scale)
    }

    func image(of ink: LoomInkScene, region: CGRect, scale: CGFloat) -> LoomPixelImage? {
        let width = Int((region.width * scale).rounded()), height = Int((region.height * scale).rounded())
        guard width > 0, height > 0 else { return nil }
        let drawn = draw(ink, region: region, scale: Double(scale))
        return drawn.image(width: width, height: height)
    }
}
#endif
