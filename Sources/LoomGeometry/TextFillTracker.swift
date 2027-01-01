import Foundation

public struct LoomTextFillTracker: Sendable {
    public static let trackedLimit = 128
    private var painted: [CGRect]?

    public init(onEmptyCanvas: Bool = false) {
        painted = onEmptyCanvas ? [] : nil
    }

    public var isTracking: Bool { painted != nil }

    public mutating func takeEmpty(_ rect: CGRect) -> Bool {
        guard let known = painted, known.count < Self.trackedLimit else {
            painted = nil
            return false
        }
        painted?.append(rect)
        return !known.contains { Self.intersects($0, rect) }
    }

    public mutating func note(_ rect: CGRect) {
        _ = takeEmpty(rect)
    }

    public static func intersects(_ a: CGRect, _ b: CGRect) -> Bool {
        guard !a.isEmpty, !b.isEmpty else { return false }
        return a.maxX > b.minX && b.maxX > a.minX && a.maxY > b.minY && b.maxY > a.minY
    }
}
