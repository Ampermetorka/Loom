#if LOOM_PORTABLE
import Foundation
import LoomApp; import LoomCore
import LoomGeometry

public struct LoomInkScene {
    public let document: Document
    public let root: Element
    public let frame: CGRect
    public let theme: LoomTheme
    public let labels: [String: LoomCoreTextBackend.Label]
    package let session: LoomRustSession?
}

public protocol LoomInkBackend: LoomPictureBackend {
    func image(of scene: LoomInkScene, width: Int, height: Int, space: LoomColorSpace?, over previous: LoomPixelImage?) -> LoomPixelImage?
}

public final class LoomContextInk {
    let page: LoomInkPage
    private let measurer = TextSystem(theme: .light)
    private var resources = 0
    private var fonts = Value.null
    private var labels: [String: LoomCoreTextBackend.Label] = [:]

    public init(document: Document, trust: LoomTrust) { page = LoomInkPage(document, trust, measurer) }

    public func prepare(state: [String: Value], size: CGSize, theme: LoomTheme, fonts: [String: LoomFont], labels: [String: LoomCoreTextBackend.Label] = [:]) {
        let resolved = resolve(theme: theme, fonts: fonts)
        let refonts = !measurer.theme.sameFonts(resolved)
        measurer.theme = resolved
        if refonts { measurer.reset() }
        self.labels = labels
        resources &+= 1
        let colors = resolved.colors.compactMapValues { LoomTheme.srgbComponents($0).map { Value.list($0.map { .double(min(1, max(0, $0))) }) } }
        guard page.session?.request([.string("theme"), .record(colors), .null]) != nil else { return }
        let fonts = LoomThemeFonts.table(resolved.fontSizes, own: resolved.nativeFonts.mapValues(FontSpec.init)) { source, size, weight in
            let family = source == .host ? .current : resolved.fontFamily ?? .system
            return family == .system ? nil : FontSpec(family.font(size, weight: weight))
        }
        if fonts != self.fonts {
            guard page.session?.request([.string("send"), .null, .list([.int(10), fonts]), .bool(false)]) != nil else { return }
            page.session?.stats.fontTables &+= 1
            self.fonts = fonts
        }
        page.place(state, size, scale: 2, resources: resources, dark: resolved.isDark)
    }

    private var inkBackend: LoomInkBackend? { LoomPictureBackends.current as? LoomInkBackend }

    package var scene: LoomInkScene {
        LoomInkScene(document: page.document, root: page.root, frame: CGRect(origin: .zero, size: size), theme: measurer.theme, labels: labels, session: page.session)
    }

    public func attachmentImage() -> LoomImage? { renderedImage(scale: 2).map { LoomImage($0, size: size) } }

    public func renderedImage(scale: CGFloat, colorSpace: LoomColorSpace? = nil, over previous: LoomPixelImage? = nil) -> LoomPixelImage? {
        guard let pixels = Self.renderPixels(in: CGRect(origin: .zero, size: size), scale: scale, over: previous) else { return nil }
        return inkBackend?.image(of: scene, width: pixels.width, height: pixels.height, space: colorSpace, over: previous)
    }

    public func renderedImage(pixelWidth: Int, pixelHeight: Int, space: LoomColorSpace, quality: LoomPictureDrawing.Quality = .automatic, isOpaque: Bool = false) -> LoomPixelImage? {
        guard size.width > 0, size.height > 0, pixelWidth > 0, pixelHeight > 0 else { return nil }
        return inkBackend?.image(of: scene, width: pixelWidth, height: pixelHeight, space: space, over: nil)
    }

    @discardableResult
    public func draw(in context: LoomDrawingContext, dirtyRect: CGRect, flipped: Bool = true) -> Bool {
        (context as? LoomBitmapContext)?.draw(self, dirtyRect: dirtyRect) == true
    }

    var drawnFrame: CGRect { drawnFrame(of: page.root, from: .zero) }

    private func drawnFrame(of element: Element, from origin: CGPoint) -> CGRect {
        let style = element.style, frame = element.frame.offsetBy(dx: origin.x + style.offsetX, dy: origin.y + style.offsetY)
        guard !style.hidden else { return .null }
        guard [.rect, .circle, .zstack, .vstack, .hstack, .spacer].contains(element.kind) || element.kind.isTransparent, style.snapshot.isPlainLeaf,
              !LoomInkShadow.isNeeded(by: style), LoomInkTurn(style, frame: frame) == LoomInkTurn.none else { return .infinite }
        let isDrawn = style.background != nil || style.borderWidth > 0 || element.kind == .rect || element.kind == .circle
        return element.children.reduce(isDrawn ? frame.insetBy(dx: -1, dy: -1) : .null) { $0.union(drawnFrame(of: $1, from: element.kind.isTransparent ? origin : frame.origin)) }
    }

    func picture(in visible: CGRect, scale: CGFloat) -> (image: LoomPixelImage, frame: CGRect)? {
        let whole = CGRect(origin: .zero, size: size), shared = whole.intersection(visible)
        guard scale > 0, !shared.isNull, !shared.isEmpty else { return nil }
        guard let backend = LoomPictureBackends.current as? LoomContextPictureBackend else { return renderedImage(scale: scale).map { ($0, whole) } }
        let left = (shared.minX * scale).rounded(.down), top = (shared.minY * scale).rounded(.down)
        let right = (shared.maxX * scale).rounded(.up), bottom = (shared.maxY * scale).rounded(.up)
        let region = CGRect(x: left / scale, y: top / scale, width: (right - left) / scale, height: (bottom - top) / scale)
        return backend.image(of: scene, region: region, scale: scale).map { ($0, region) }
    }
}
#endif
