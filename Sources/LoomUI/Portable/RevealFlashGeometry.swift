import Foundation
import LoomCore

enum LoomRevealFlashGeometry {
    static func scrollAncestor(_ e: Element) -> Element? {
        var p = e.layoutParent
        while let x = p, x.kind != .scroll { p = x.layoutParent }
        return p
    }
}
