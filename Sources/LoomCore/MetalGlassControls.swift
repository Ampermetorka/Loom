import CLoomBridge
import Foundation
import LoomGeometry

public enum MetalGlassSegmentedLayout {
    public static let fontSize = 13.0

    public static func isSize(_ name: String) -> Bool { controlSize(name: name, advances: []).height > 0 }

    public static func controlSize(name: String, advances: [Double]) -> CGSize {
        let bytes = Array(name.utf8)
        let size = loom_glass_segment_control(bytes, bytes.count, advances, advances.count)
        return CGSize(width: size.width, height: size.height)
    }
}

public enum MetalGlassSegmentedLens {
    public struct FrameGrid: Sendable, Equatable {
        public var origin: Double
        public var period: Double
        public var callbackWindow = 0.001
        public var startOffset = 0.0
        public var known: [Double] = []

        public init(origin: Double, period: Double) {
            self.origin = origin
            self.period = period
        }

        public var linkTimes: [Double] = []

        public private(set) var live = false

        public mutating func noteFrame(target: Double, timestamp: Double, period p: Double? = nil, limit: Int = 512) {
            if linkTimes.count != known.count {
                known = []
                linkTimes = []
            }
            live = true
            if let p, p > 0 {
                origin = target
                period = p
            }
            while let last = known.last, target <= last + 1e-6 {
                known.removeLast()
                linkTimes.removeLast()
            }
            known.append(target)
            linkTimes.append(timestamp)
            if known.count > limit {
                known.removeFirst(known.count - limit)
                linkTimes.removeFirst(linkTimes.count - limit)
            }
        }

        public func target(after t: Double, frames n: Int) -> Double {
            let j = ((t - callbackWindow - origin) / period).rounded(.up) + 1
            var t0 = origin + (j + Double(n)) * period
            if !known.isEmpty {
                let lo = known.prefixEnd { $0 < t0 }
                let predicted = t0
                for i in [lo - 1, lo] where i >= 0 && i < known.count && abs(known[i] - t0) < period / 2 { t0 = known[i] }
                if live, t0 == predicted, lo < known.count { t0 = known[lo] }
            }
            return t0 + startOffset
        }

        public func delivered(_ target: Double) -> Bool {
            guard live, let last = known.last else { return false }
            return target <= last + 1e-6
        }
    }
}

public enum MetalGlassTintRule {
    public static let lumaWeights: [Double] = [0.2126, 0.7152, 0.0722]
}
