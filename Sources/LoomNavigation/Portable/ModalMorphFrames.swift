import CLoomBridge
import Foundation
import LoomCore
import LoomGeometry

package struct ModalMorphCorners: Equatable {
    package let bottomLeft: CGFloat, bottomRight: CGFloat, topRight: CGFloat, topLeft: CGFloat
}

package typealias ModalMorphStyle = LoomModalStyle

extension LoomModalStyle {
    package init(cornerRadius: CGFloat, controlCornerRadius: CGFloat, controlCorners: UInt, borderWidth: CGFloat, backgroundAlpha: CGFloat?, hasControl: Bool) {
        self.init(radius: cornerRadius, controlRadius: controlCornerRadius, border: borderWidth, alpha: Double(backgroundAlpha ?? 1),
                  shadow: NavigationLayout.shadowOpacity, corners: UInt8(truncatingIfNeeded: controlCorners), hasControl: hasControl)
    }
}

package typealias ModalMorphFrame = LoomModalFrame

extension LoomModalFrame {
    package var rect: CGRect { box.tokenRect }
    package var radii: ModalMorphCorners {
        .init(bottomLeft: corners.0, bottomRight: corners.1, topRight: corners.2, topLeft: corners.3)
    }
    package var contentPosition: CGPoint { CGPoint(x: position.x, y: position.y) }
    package var landingOffset: CGPoint? { landed ? CGPoint(x: offset.x, y: offset.y) : nil }
    var controlSize: CGSize { CGSize(width: control.width, height: control.height) }
    var bounds: CGRect { CGRect(origin: .zero, size: rect.size) }
    package var controlPosition: CGPoint { CGPoint(x: rect.width / 2, y: rect.height / 2) }
    package var controlBounds: CGRect { CGRect(origin: .zero, size: controlSize) }

    func position(anchor: CGPoint) -> CGPoint {
        CGPoint(x: rect.minX + anchor.x * rect.width, y: rect.minY + anchor.y * rect.height)
    }

    static func displayedBounds(_ bounds: CGRect, layerSize: CGSize, anchor: CGPoint, transform t: CGAffineTransform) -> CGRect {
        loom_modal_displayed(.init(bounds), .init(width: layerSize.width, height: layerSize.height),
                             .init(x: anchor.x, y: anchor.y), t.a, t.b, t.c, t.d, t.tx, t.ty).tokenRect
    }
}
