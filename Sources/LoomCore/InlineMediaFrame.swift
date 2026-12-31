import CLoomBridge
import Foundation

package extension LoomPaintBounds {
    var cgFrame: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

public enum LoomInlineMediaFrame {
    public static func rect(from left: CGFloat, to right: CGFloat, ascent: CGFloat, descent: CGFloat) -> CGRect {
        loom_inline_band(left, right, ascent, descent, 0, 0, true, 0, false, 0).cgFrame
    }
}
