import Foundation

package enum LoomMediaScrollMaskPlan {
    package static func shouldKeepMask(visibleRect: CGRect?) -> Bool {
        visibleRect != nil
    }

    package static func shouldUpdateFrame(current: CGRect, next: CGRect) -> Bool {
        current != next
    }
}
