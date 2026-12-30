import Foundation
import LoomCore
import LoomGeometry

enum LoomEffectGeometry {
    static func fit(_ box: CGRect, in bounds: CGRect) -> CGAffineTransform { LoomPathPlacement.fit(box, in: bounds.size) }
    static func pathTransform(boundingBox: CGRect, in bounds: CGRect, contentMode: String) -> CGAffineTransform { LoomPathPlacement.transform(boundingBox: boundingBox, in: bounds.size, contentMode: contentMode) }
}
