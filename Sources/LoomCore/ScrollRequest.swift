import CLoomBridge
import LoomGeometry

public struct LoomScrollRequest: Equatable, Sendable {
    public enum Target: Equatable, Sendable {
        case anchor(String, offset: CGFloat), reveal(gap: CGFloat), offset(CGFloat, duration: Double? = nil), by(CGFloat)
    }

    public let id: String, target: Target, animated: Bool

    public init(id: String, target: Target, animated: Bool) {
        (self.id, self.target, self.animated) = (id, target, animated)
    }

    package func enqueue<Result>(_ jump: (String, UInt8, String, CGFloat, Bool, Double) -> Result) -> Result {
        switch target {
        case let .anchor(name, offset): jump(id, 0, name, offset, animated, .nan)
        case let .reveal(gap): jump(id, 1, "", gap, animated, .nan)
        case let .offset(y, duration): jump(id, 2, "", y, animated, duration ?? .nan)
        case let .by(dy): jump(id, 3, "", dy, animated, .nan)
        }
    }

    public static let actions: [String: ([Value]) -> LoomScrollRequest?] = [
        "scroll.to": parseScrollTo,
        "scroll.by": { parse($0) { number($0).map(Target.by) } },
        "scroll.toOffset": { args in parse(args) { number($0).map { .offset($0, duration: args.dropFirst(3).first?.asDouble) } } },
        "scroll.reveal": { parse($0) { .reveal(gap: number($0) ?? 0) } }
    ]

    private static func number(_ value: Value?) -> CGFloat? { value?.asDouble.flatMap { $0.isFinite ? CGFloat($0) : nil } }
    private static func parse(_ args: [Value], target: (Value?) -> Target?) -> LoomScrollRequest? {
        guard let id = args.first?.asString, let aim = target(args.dropFirst().first) else { return nil }
        return .init(id: id, target: aim, animated: args.dropFirst(2).first?.isTruthy ?? true)
    }
    public static func parseScrollTo(_ args: [Value]) -> LoomScrollRequest? {
        parse(args) { .anchor($0?.asString ?? "", offset: number(args.dropFirst(3).first) ?? 0) }
    }
}

extension LoomControlRect {
    package init(_ rect: CGRect) { self.init(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height) }
}
