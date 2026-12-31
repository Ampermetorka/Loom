import Foundation
import LoomCore
import LoomCoreAnimation

#if LOOM_PORTABLE
public struct LoomStageCurve: RawRepresentable, Hashable {
    public static let linear = LoomStageCurve(rawValue: "linear")
    public static let easeIn = LoomStageCurve(rawValue: "easeIn")
    public static let easeOut = LoomStageCurve(rawValue: "easeOut")
    public static let easeInEaseOut = LoomStageCurve(rawValue: "easeInEaseOut")
    public static let spring = LoomStageCurve(rawValue: "spring")

    public let rawValue: String

    public init(rawValue: String) {
        self.rawValue = rawValue
    }
}

public struct LoomStageTiming: Hashable {
    package let kind: LoomAnimationTiming.Kind

    public init(name: LoomStageCurve) {
        kind = name.kind
    }

    public init(controlPoints x1: Float, _ y1: Float, _ x2: Float, _ y2: Float) {
        kind = .bezier(Double(x1), Double(y1), Double(x2), Double(y2))
    }
}

package extension LoomTiming {
    var function: LoomStageTiming {
        switch self {
        case let .named(name): return LoomStageTiming(name: LoomStageCurve(rawValue: name))
        case let .bezier(x1, y1, x2, y2): return LoomStageTiming(controlPoints: Float(x1), Float(y1), Float(x2), Float(y2))
        }
    }
}

typealias LoomStageTransaction = LoomLayerTransactions<LoomImmediateTransaction>
#else
import LoomCoreAnimationCA

public typealias LoomStageView = LoomCoreAnimationCA.LoomStageView
public typealias LoomStageCurve = CAMediaTimingFunctionName
public typealias LoomStageTiming = CAMediaTimingFunction
typealias LoomStageTransaction = LoomLayerTransactions<CATransaction>

extension CAMediaTimingFunction {
    var kind: LoomAnimationTiming.Kind {
        var first: [Float] = [0, 0], second: [Float] = [0, 0]
        getControlPoint(at: 1, values: &first)
        getControlPoint(at: 2, values: &second)
        return .bezier(Double(first[0]), Double(first[1]), Double(second[0]), Double(second[1]))
    }
}
#endif

extension LoomStageCurve {
    package var kind: LoomAnimationTiming.Kind {
        switch self {
        case .spring: return LoomSlideMotion.curve(over: 0).kind
        case .easeInEaseOut: return .timing("easeInOut")
        default: return .timing(rawValue)
        }
    }
}
