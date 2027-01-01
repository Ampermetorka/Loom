#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry
import LoomNavigation

final class LoomContextPaintTiles {
    private var tiles: LoomBridgeObject?
    private var layers: [UInt64: SimpleLayer] = [:]
    private let texts = LoomContextTexts()
    var plan: LoomContextPaint?
    private(set) var paintedPixels = 0
    private(set) var isStale = false

    func invalidate(_ rect: CGRect? = nil) {
        isStale = tiles?.use { loom_picture_tiles_invalidate($0, rect == nil, LoomPictureRect(rect ?? .zero)) } ?? false
    }

    func layers(size: CGSize, scale: CGFloat, visible: CGRect) -> [SimpleLayer] {
        let state = withExtendedLifetime(tiles) { loom_picture_tiles_prepare(tiles?.id ?? 0, size.width, size.height, scale, plan != nil, LoomPictureRect(visible)) }
        if state.id != 0 { tiles = try? LoomBridgeObject(state) }
        guard let tiles else { return [] }
        var shown: [SimpleLayer] = [], painted = false, canvas: LoomLayerCanvas?
        while true {
            let tile = withExtendedLifetime(canvas) { tiles.use { loom_picture_tiles_next($0, painted, canvas?.layer.id ?? 0) } }
            (painted, canvas) = (false, nil)
            switch Int(tile.kind) {
            case LOOM_TILE_PAINT:
                painted = true
                if let plan, let drawn = LoomLayerCanvas(covering: tile.device.rect) {
                    paintedPixels += drawn.layout.width * drawn.layout.height
                    let context = LoomContextCanvas(layer: drawn.layer, texts: texts)
                    context.scale(x: scale, y: scale)
                    plan.replay(on: context, dirtyRect: tile.frame.rect); context.flush()
                    canvas = drawn
                }
            case LOOM_TILE_RETIRE:
                layers[tile.key] = nil
            case LOOM_TILE_CLEAR:
                layers[tile.key]?.contents = nil
            case LOOM_TILE_UPDATE:
                guard let bytes = try? tile.pixels.bytes() else { continue }
                let layer = layers[tile.key] ?? SimpleLayer()
                layer.contentsScale = scale
                layer.frame = tile.frame.rect
                layer.contents = LoomBitmap.image(bytes, width: tile.width, height: tile.height, bytesPerRow: tile.width * 4, space: LoomRasterSpace.sRGB)
                layers[tile.key] = layer
                if layer.contents != nil { shown.append(layer) }
            case LOOM_TILE_SHOW:
                if let layer = layers[tile.key], layer.contents != nil { shown.append(layer) }
            default: isStale = tile.stale; return shown
            }
        }
    }
}

public extension LoomView {
    func setContextualPaint(_ paint: LoomContextPaint?) {
        guard let contextPaint else { return }
        contextPaint.plan = paint
        contextPaint.invalidate()
        LoomHostMotion.requestFrame(in: window, reason: 148)
    }

    func setContextualPaint(_ paint: LoomContextPaint?, invalidating rect: CGRect) {
        guard let contextPaint else { return }
        contextPaint.plan = paint
        guard !rect.isNull, !rect.isEmpty else { return }
        contextPaint.invalidate(rect)
        LoomHostMotion.requestFrame(in: window, reason: 149)
    }

    func contextPaintLayers(visible: CGRect) -> [SimpleLayer] {
        contextPaint?.layers(size: bounds.size, scale: backingScaleFactor, visible: visible) ?? []
    }
}
#endif
