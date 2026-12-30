import Foundation
import LoomCore

struct LayerPart {
    var picture: UInt32?
    var leaving: UInt32?
    var arrival = 1.0
    var fill: Ink?
    var tint: Ink?
    var shape: CGRect
    var ground: CGRect?
    var pictureFrame: CGRect
    var radii = Radii()
    var opacity = 1.0
    var turn = 0.0
    var blend: Blend?
    var blink: Range<Double>?
    var cuts: [(rect: CGRect, radii: Radii)] = []
    var document: (name: String, frame: CGRect, scale: CGSize)?

    typealias Embed = (String, Canvas, CGRect) -> Void

    static func picture(of parts: [LayerPart], filling size: CGSize) -> UInt32? {
        let shown = parts.filter { $0.picture != nil || $0.leaving != nil || ($0.fill?.a ?? 0) > 0 || $0.document != nil }
        guard let part = shown.first else { return nil }
        let frame = part.pictureFrame, isWhole = abs(frame.minX) + abs(frame.minY) + abs(frame.width - size.width) + abs(frame.height - size.height) < 0.5
        let isPlain = part.leaving == nil && (part.fill?.a ?? 0) == 0 && part.document == nil && part.tint == nil && part.blend == nil
        return shown.count == 1 && isWhole && isPlain && part.radii == Radii() && part.cuts.isEmpty && part.opacity == 1 && part.arrival == 1 && part.turn == 0 ? part.picture : nil
    }

    func draw(on canvas: Canvas, at origin: CGPoint, time: Double, embed: Embed) {
        let c = canvas.moved(Double(origin.x), Double(origin.y), opacity: opacity)
        draw(on: c, inside: cuts[...], time: time, embed: embed)
    }

    private func draw(on canvas: Canvas, inside cuts: ArraySlice<(rect: CGRect, radii: Radii)>, time: Double, embed: Embed) {
        if let cut = cuts.first {
            canvas.clipping(cut.rect, cut.radii, mixes: blend != nil) { draw(on: $0, inside: cuts.dropFirst(), time: time, embed: embed) }
            return
        }
        var c = canvas
        if turn != 0 {
            let x = Double(shape.midX), y = Double(shape.midY)
            c.t = Affine.translation(-x, -y).then(.rotation(turn * .pi / 180)).then(.translation(x, y)).then(c.t)
        }
        if let blend, c.mixed(nil, blend, {
            paint(on: $0, time: time, embed: embed)
            return true
        }) { return }
        paint(on: c, time: time, embed: embed)
    }

    private func paint(on canvas: Canvas, time: Double, embed: Embed) {
        var c = canvas
        if let ground { c.clipping(shape, radii) { $0.fill(ground, fill) } } else { c.fill(shape, radii, fill) }
        if let leaving { _ = c.image(leaving, shape, picture: pictureFrame, radii, time: time, tint: nil) }
        if let document {
            c.clipping(shape, radii) { inner in
                let placement = Affine.scale(document.scale.width, document.scale.height).then(.translation(Double(document.frame.minX), Double(document.frame.minY)))
                embed(document.name, inner.moved(placement), CGRect(origin: .zero, size: document.frame.size))
            }
        }
        guard let picture else { return }
        c.alpha *= arrival
        _ = c.image(picture, shape, picture: pictureFrame, radii, time: time, tint: tint)
    }
}
