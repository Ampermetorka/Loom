import Foundation

public struct LoomTextStreamPlan: Equatable {
    public struct Transition: Equatable {
        public let plan: LoomTextStreamPlan
        public let outgoingSuffix: CGRect?

        public init(old: String, new: String, aligned: Bool, hasRightToLeft: Bool,
                    oldSize: CGSize, newSize: CGSize, oldOutset: CGSize, newOutset: CGSize, interrupted: CGFloat?,
                    advance: (_ isOld: Bool, _ prefixUnits: Int) -> (line: CGFloat, caret: CGFloat)?) {
            let prefix = aligned && !hasRightToLeft ? LoomStreamedText.sharedPrefix(old, new) : 0
            func edge(_ isOld: Bool, _ width: CGFloat, _ outset: CGSize) -> CGFloat {
                guard prefix > 0, let measured = advance(isOld, prefix) else { return -outset.width }
                return LoomTextStreamPlan.advance(line: measured.line, caret: measured.caret, width: width)
            }
            let newPrefix = edge(false, newSize.width, newOutset)
            plan = LoomTextStreamPlan(size: newSize, outset: newOutset, start: min(newPrefix, interrupted ?? newPrefix), interrupted: interrupted != nil)
            outgoingSuffix = interrupted == nil && prefix < old.utf16.count ? LoomTextStreamPlan.suffix(of: oldSize, from: edge(true, oldSize.width, oldOutset), outset: oldOutset) : nil
        }
    }

    public static let edgeWidth: CGFloat = 26
    public static let fadeOut = 0.12
    public static let fadeIn = 0.06
    public static let timing = LoomTiming.bezier(0.3, 0.1, 0.4, 1)

    public let start: CGFloat
    public let end: CGFloat
    public let wait: Double
    public let duration: Double
    public let cover: CGRect
    public let outset: CGFloat
    private let interrupted: Bool

    public init(size: CGSize, outset: CGSize, start: CGFloat, interrupted: Bool) {
        self.start = start
        self.outset = outset.width
        self.interrupted = interrupted
        end = size.width + outset.width + Self.edgeWidth
        wait = interrupted ? 0 : 0.13
        duration = min(0.5, max(0.22, Double(end - start) / 420))
        cover = CGRect(x: -outset.width, y: -outset.height, width: end + outset.width + Self.edgeWidth, height: size.height + outset.height * 2)
    }

    public var from: CGFloat { start + outset }
    public var to: CGFloat { end + outset }
    public var solid: CGRect { CGRect(x: 0, y: 0, width: to, height: cover.height) }
    public var edge: CGRect { CGRect(x: to, y: 0, width: Self.edgeWidth, height: cover.height) }

    public static func visiblePrefix(shown width: CGFloat, outset: CGSize) -> CGFloat { width - outset.width }

    public static func advance(line origin: CGFloat, caret: CGFloat, width: CGFloat) -> CGFloat { min(width, max(0, origin + caret)) }

    public static func suffix(of size: CGSize, from prefix: CGFloat, outset: CGSize) -> CGRect {
        CGRect(x: prefix, y: -outset.height, width: size.width + outset.width - prefix, height: size.height + outset.height * 2)
    }
}
