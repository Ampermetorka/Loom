import Foundation
import LoomCore

extension LoomDocumentModal {
    public typealias KeyResult = KeyHandlerResult

    public struct Traits {
        public var handlesEvents = true
        public var handlesAllEvents = true
        public var redirectsMouse = false
        public var closable = true
        public var fullScreen = false
        public var contentBelow = false
        public var dynamicSize = false
        public var placed = false
        public var visualEffect = false
        public var accepts = false
        public var cancels = false
        public var focus: Bool? = true

        public init() {}
    }

    static let planner = LoomTokenPlan(LoomPlans.modal)

    public static func installLayoutTokens(_ tokens: [String: Int]) { planner.install(tokens) }
    public static var metrics: LoomRecord { planner.metrics }
    static func styled(_ name: String, _ arguments: [Value]) -> LoomRecord { planner.evaluate(name, arguments, styled: true) }

    public static func requested(_ size: CGSize) -> Value {
        .list([.double(size.width), .double(size.height)])
    }

    static func rectValue(_ rect: CGRect) -> Value {
        .list([.double(Double(rect.minX)), .double(Double(rect.minY)), .double(Double(rect.width)), .double(Double(rect.height))])
    }

    static func flight(_ from: CGRect, _ to: CGRect) -> [Value] {
        [styled("exitSheet", [rectValue(from), rectValue(to)])["body"]!]
    }

    static func dimDuration(closing: Bool, animated: Bool) -> Value {
        (animated ? metrics[closing ? "dismiss" : "fade"] : nil) ?? .int(0)
    }

}
