import Foundation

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
}
