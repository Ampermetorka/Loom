import Foundation

extension Canvas {
    var unturned: Canvas {
        var canvas = self
        (canvas.alpha, canvas.fade) = (alpha * fade, 1)
        return canvas
    }

    func snapped(_ point: CGPoint) -> CGPoint {
        guard t.isStraight, let back = t.inverse else { return point }
        let spot = t.apply(Double(point.x), Double(point.y)), (x, y) = back.apply((spot.x * scale).rounded() / scale, (spot.y * scale).rounded() / scale)
        return CGPoint(x: x, y: y)
    }
}
