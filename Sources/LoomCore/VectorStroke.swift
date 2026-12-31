public enum LoomStrokeCap: Int, Sendable {
    case butt, round, square

    public init(named name: String) {
        switch name {
        case "round": self = .round
        case "square": self = .square
        default: self = .butt
        }
    }

    public init(stored: Int, override name: String) {
        self = name.isEmpty ? LoomStrokeCap(rawValue: stored) ?? .butt : LoomStrokeCap(named: name)
    }
}

public enum LoomStrokeJoin: Int, Sendable {
    case miter, round, bevel

    public init(named name: String) {
        switch name {
        case "round": self = .round
        case "bevel": self = .bevel
        default: self = .miter
        }
    }

    public init(stored: Int, override name: String) {
        self = name.isEmpty ? LoomStrokeJoin(rawValue: stored) ?? .miter : LoomStrokeJoin(named: name)
    }
}

public struct LoomVectorLayerKey: Hashable {
}
