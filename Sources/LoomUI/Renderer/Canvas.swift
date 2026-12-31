import CLoomHost
import Foundation
import LoomCore

public struct Radii: Equatable {
    var tl = 0.0, tr = 0.0, br = 0.0, bl = 0.0
    var isSmooth = false

    init() {}

    init(_ all: Double, isSmooth: Bool = false) {
        (tl, tr, br, bl) = (all, all, all, all)
        self.isSmooth = isSmooth
    }

    func clamped(_ size: CGSize) -> Radii {
        let limit = Double(max(0, min(size.width, size.height))) / 2
        return map { min(max(0, $0), limit) }
    }

    func map(_ f: (Double) -> Double) -> Radii {
        var r = self
        r.tl = f(tl)
        r.tr = f(tr)
        r.br = f(br)
        r.bl = f(bl)
        return r
    }

    var isZero: Bool { tl == 0 && tr == 0 && br == 0 && bl == 0 }
}

public struct Canvas {
    public static var empty: Canvas { Canvas() }

    var t = Affine()
    var alpha = 1.0
    var scale = 1.0

    func moved(_ place: Affine) -> Canvas {
        var canvas = self
        canvas.t = place.then(t)
        return canvas
    }

    func fill(_ rect: CGRect, _ ink: Ink?) { fill(rect, Radii(), ink) }

    func fill(_ rect: CGRect, _ radii: Radii, _ ink: Ink?) {
        guard rect.width > 0, rect.height > 0, alpha > 0, let ink else { return }
        let area = t.area(rect), c = radii.isZero ? radii : radii.map { $0 * t.magnitude }
        guard area.width > 0, area.height > 0 else { return }
        if c.isSmooth { loom_smooth_corners(true) }
        loom_quad(Float(area.left), Float(area.top), Float(area.width), Float(area.height), Float(c.tl), Float(c.tr), Float(c.br), Float(c.bl), ink.faded(alpha).packed, 0, 0)
    }

    public func text(_ block: TextBlock, x: Double, y: Double, width: Double, align: Align, tint: Ink? = nil, lines: Range<Int>? = nil) {
        let ink = (tint ?? .clear).packed, rise = (block.ascent - block.descent) / 2
        for line in lines ?? 0..<block.lines {
            let p = t.line(x + block.lead(line, width: width, align: align), y + block.baselines[line], width: block.widths[line], rise: rise)
            guard p.scale > 0 else { continue }
            loom_text_paint(block.id, UInt32(line), Float(p.x), Float(p.y), Float(p.scale), Float(alpha), tint != nil, ink)
        }
    }
}
