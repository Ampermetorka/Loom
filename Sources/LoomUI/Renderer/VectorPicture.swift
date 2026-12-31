import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry

extension Affine {
    init(_ t: CGAffineTransform) {
        self.init(a: Double(t.a), b: Double(t.b), c: Double(t.c), d: Double(t.d), tx: Double(t.tx), ty: Double(t.ty))
    }
}

extension VectorContent {
    func pathBounds(_ n: VectorNode, at transform: Affine, moves: Bool = false) -> CGRect {
        pathBounds(n, at: transform.cg, moves: moves)
    }
}

enum PictureFrame {
    static let side = 4096.0, pixels = Double(1 << 23)
}

extension LoomVector {
    func pixels(width: Int, height: Int, current: Ink, icon: Images.Icon? = nil, plate: Ink? = nil, tint: UInt32? = nil) -> [UInt8]? {
        let sides = 1...Int(PictureFrame.side)
        guard sides ~= width, sides ~= height, size.width > 0, size.height > 0 else { return nil }
        let whole = CGRect(x: 0, y: 0, width: width, height: height), parts = icon?.parts(size, in: whole), rect = parts?.picture ?? whole
        let inside = Affine(content.fit(size)).then(.scale(Double(rect.width / size.width), Double(rect.height / size.height)))
            .then(.translation(Double(rect.minX), Double(rect.minY))).then(parts?.turn ?? Affine())
        let area = parts?.plate?.0 ?? .zero, bytes = encoded()
        let placement = LoomVectorPlacement(sx: inside.a, sy: inside.d, tx: inside.tx, ty: inside.ty,
            plate: LoomPictureRect(x: area.minX, y: area.minY, width: area.width, height: area.height),
            radius: parts?.plate?.1.tl ?? 0, color: plate?.packed ?? 0)
        let applied = parts?.plate == nil ? UInt64.max : tint.map(UInt64.init) ?? .max
        return try? loom_picture_vector(width, height, current.packed, applied, placement, bytes, bytes.count).bytes()
    }
}
