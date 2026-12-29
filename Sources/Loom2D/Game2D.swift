import Foundation
import LoomCore
import LoomGame
import LoomUI

final class LoomSpriteLayer: P2GameDrawing {
    let layer: LoomPluginLayer
    var shown: Int32 = -1
    var shownFlip = false
    var shownAtlas = false

    init() {
        layer = LoomPlainLayer.make()
        layer.magnificationFilter = .nearest
        layer.minificationFilter = .nearest
        layer.contentsGravity = .resize
        layer.actions = ["contents": NSNull(), "contentsRect": NSNull(), "transform": NSNull(), "bounds": NSNull(), "position": NSNull()]
    }

    func remove() { layer.removeFromSuperlayer() }
}

extension LoomGameRules2D.Sprite {
    var picture: LoomSpriteLayer? { drawing as? LoomSpriteLayer }
}

final class LoomGame2D: LoomGameRules2D {
    var atlases: [String: CGImage] = [:]
    var loading: [String: LoomImageRequest] = [:]

    override var atlasArea: Int { atlases.values.reduce(0) { $0 + $1.width * $1.height } }
    override func holdsAtlas(_ key: String) -> Bool { atlases[key] != nil }
}

extension LoomPhysicsPlugin {
    func moveContent(_ shown: P2CameraView?) -> Bool {
        guard let layer = container?.renderObject as? LoomPluginLayer else { return false }
        guard let shown else {
            LoomLayerTransaction.begin(animated: false)
            layer.sublayerTransform = LoomPluginLayerPose.identity
            LoomLayerTransaction.commit()
            return true
        }
        let z = CGFloat(shown.zoom)
        let wasDisabled = LoomLayerTransaction.actionsDisabled
        LoomLayerTransaction.disableActions()
        layer.sublayerTransform = LoomPluginLayerPose.scale(x: z, y: z, movedBy: shown.offset)
        LoomLayerTransaction.actionsDisabled = wasDisabled
        return true
    }

    func contentTransformHere(for element: Element) -> CGAffineTransform? {
        guard element === container, let shown = cameraView else { return nil }
        let origin = shown.contentOrigin, z = CGFloat(shown.zoom)
        return CGAffineTransform(translationX: origin.x, y: origin.y).scaledBy(x: 1 / z, y: 1 / z)
    }

    func attachSpriteLayer(_ i: Int) {
        let s = game.sprites[i]
        guard let picture = s.picture, let host = s.element.renderObject as? LoomPluginLayer else { return }
        if picture.layer.superlayer !== host {
            LoomLayerTransaction.begin(animated: false)
            host.addSublayer(picture.layer)
            LoomLayerTransaction.commit()
            picture.shown = -1
        }
        if picture.layer.frame != host.bounds {
            LoomLayerTransaction.begin(animated: false)
            picture.layer.frame = host.bounds
            LoomLayerTransaction.commit()
        }
        drawSprite(i)
    }

    func drawSprite(_ i: Int) {
        let s = game.sprites[i]
        guard let picture = s.picture, let atlas = game.atlases[s.atlas] else { return }
        let frame = s.animator.frame(in: s.sheet), flip = facesLeft(s)
        guard frame != picture.shown || flip != picture.shownFlip || !picture.shownAtlas else { return }
        guard let rect = P2Atlas.unitRect(s.sheet.sourceRect(frame: frame), width: atlas.width, height: atlas.height) else {
            picture.layer.contents = nil
            picture.shownAtlas = false
            return
        }
        picture.layer.contents = atlas
        picture.layer.contentsRect = rect
        picture.layer.transform = flip ? LoomPluginLayerPose.scale(x: -1, y: 1) : LoomPluginLayerPose.identity
        picture.shown = frame
        picture.shownFlip = flip
        picture.shownAtlas = true
    }

    func readAtlas(_ key: String, _ image: String, _ pixels: LoomPixelArt?) {
        guard game.atlases[key] == nil else { return }
        if let pixels {
            game.atlases[key] = LoomPhysicsPlugin.image(pixels)
            return
        }
        guard game.loading[key] == nil, let source = view?.images else { return }
        var delivered: CGImage?
        var sync = true
        let request = source.loadImage(image, size: .zero, scale: 1) { [weak self] img, _ in
            guard let img else { return }
            if sync {
                delivered = img
            } else {
                self?.atlasLoaded(key, img)
            }
        }
        sync = false
        if let delivered { game.atlases[key] = delivered } else if let request { game.loading[key] = request }
    }

    func atlasLoaded(_ key: String, _ image: CGImage) {
        game.loading[key] = nil
        game.atlases[key] = image
        for i in game.sprites.indices where game.sprites[i].atlas == key {
            game.sprites[i].picture?.shownAtlas = false
            drawSprite(i)
        }
    }

    static func image(_ art: LoomPixelArt) -> CGImage? {
        let bytes = art.premultipliedRGBA()
        guard let provider = CGDataProvider(data: Data(bytes) as CFData) else { return nil }
        return CGImage(width: art.width, height: art.height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: art.width * 4,
                       space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
                       bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }

    func renderGame(_ alpha: Float) {
        applyCamera(alpha)
        for i in game.sprites.indices { drawSprite(i) }
    }
}
