import Foundation

public struct LoomTextStreamPlan {
    public static let edgeWidth: CGFloat = 26
    public static let fadeOut = 0.12
    public static let fadeIn = 0.06
    private static let leaving = LoomCurve(kind: .timing("easeOut"), duration: fadeOut, delay: 0)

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
    public var curve: LoomCurve { LoomCurve(kind: .bezier(0.3, 0.1, 0.4, 1), duration: duration, delay: wait) }

    public static func visiblePrefix(shown width: CGFloat, outset: CGSize) -> CGFloat { width - outset.width }

    public static func advance(line origin: CGFloat, caret: CGFloat, width: CGFloat) -> CGFloat { min(width, max(0, origin + caret)) }

    public static func suffix(of size: CGSize, from prefix: CGFloat, outset: CGSize) -> CGRect {
        CGRect(x: prefix, y: -outset.height, width: size.width + outset.width - prefix, height: size.height + outset.height * 2)
    }

    public static func outgoing(at elapsed: Double) -> Double { 1 - leaving.progress(at: elapsed) }

    public func isRunning(at elapsed: Double) -> Bool { elapsed < wait + duration }

    public func visiblePrefix(at elapsed: Double) -> CGFloat { start + (end - start) * CGFloat(curve.progress(at: elapsed)) }

    public func opacity(at x: CGFloat, elapsed: Double) -> Double {
        let passed = Double((x - visiblePrefix(at: elapsed)) / Self.edgeWidth)
        guard passed > 0 else { return 1 }
        return max(0, 1 - passed) * (interrupted ? 1 : min(1, max(0, (elapsed - wait) / Self.fadeIn)))
    }
}
