import CLoomBridge
import Foundation

package let loomRustOnly = true
package let loomRustGeometry = loomRustOnly || ProcessInfo.processInfo.environment["TG_RUST_UI"] != "0"

extension LoomControlRect {
    init(_ p: CGPoint) { self.init(x: p.x, y: p.y, width: 0, height: 0) }
    init(_ s: CGSize) { self.init(x: 0, y: 0, width: s.width, height: s.height) }
    init(_ r: CGRect?) { self.init(x: Double(r?.minX ?? 0), y: Double(r?.minY ?? 0), width: Double(r?.width ?? .nan), height: Double(r?.height ?? 0)) }
    var frame: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

public enum LoomMenuPlacement {
    package static let inset: CGFloat = 20, margin: CGFloat = 4
    package static let topPanelOverlap: CGFloat = 40, topPanelDrop: CGFloat = 25

    public static func fit(_ at: CGFloat, length: CGFloat, limit: CGFloat, margin: CGFloat = 0) -> CGFloat {
        loom_menu_fit(at, length, limit, margin)
    }

    package static func appearanceOrigin(anchor: CGPoint, bounds: CGRect, anchorPoint: CGPoint, flipped: Bool) -> CGPoint {
        loom_menu_origin(.init(anchor), .init(bounds), .init(anchorPoint), flipped).frame.origin
    }
}

package typealias LoomMenuPlace = CLoomBridge.LoomMenuPlace

extension LoomMenuPlace {
    package init(_ content: CGSize, shown: CGRect? = nil, row: CGRect? = nil, button: CGRect? = nil, source: CGRect? = nil,
                 parent: CGRect? = nil, owner: CGRect? = nil, screen: CGRect? = nil) {
        self.init()
        (self.shown, self.row, self.button, self.source) = (.init(shown), .init(row), .init(button), .init(source))
        (self.parent, self.owner, self.screen) = (.init(parent), .init(owner), .init(screen))
        (width, height) = (content.width, content.height)
    }

    package var placed: LoomMenuPlaced { loom_menu_place(self) }
}
