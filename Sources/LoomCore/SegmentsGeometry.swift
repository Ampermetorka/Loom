import Foundation

public enum LoomSegmentsGeometry {
    public static func slot(at x: CGFloat, frames: [CGRect]) -> Int? { frames.firstIndex { x >= $0.minX && x < $0.maxX } }
}
