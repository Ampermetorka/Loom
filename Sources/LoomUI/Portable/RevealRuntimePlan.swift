import Foundation
import LoomCore
import LoomGeometry

public enum LoomRevealRuntimePlan {
    public static let defaultRasterScale: CGFloat = 2
    public static let fallbackFocusAlpha: CGFloat = 0.4

    static func lightColor(_ theme: LoomTheme) -> LoomColor? {
        theme.colorOrNil(.token("focus")) ?? theme.color(nil, default: "accent").copy(alpha: fallbackFocusAlpha)
    }

    public static func anchoredScrollOffset(frameMidY: CGFloat, viewportMinY: CGFloat, viewportMaxY: CGFloat, frameHeight: CGFloat, insetTop: CGFloat, insetBottom: CGFloat, currentOffset: CGFloat, center: CGFloat, scale: CGFloat, maxScrollOffset: CGFloat) -> CGFloat {
        let top = viewportMinY + insetTop + frameHeight / 2
        let bottom = viewportMaxY - insetBottom - frameHeight / 2
        let offset = currentOffset + frameMidY - min(max(top, center), bottom)
        return min(max(0, (offset * scale).rounded() / scale), maxScrollOffset)
    }

    public static func revealContentOffset(rowMinY: CGFloat, scrollMinY: CGFloat, scrollOffsetY: CGFloat) -> CGFloat {
        rowMinY - scrollMinY + scrollOffsetY
    }
}
