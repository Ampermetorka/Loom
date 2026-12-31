import Foundation

public enum LoomInlineMediaFrame {
    public static func rect(from left: CGFloat, to right: CGFloat, ascent: CGFloat, descent: CGFloat) -> CGRect {
        let width = right.rounded(.up) - left.rounded(.down)
        return CGRect(x: left.rounded(.down) - 1, y: (-ascent).rounded(.down) - 2, width: width + width.truncatingRemainder(dividingBy: 2) + 4, height: (ascent + descent).rounded(.up) + 4)
    }
}
