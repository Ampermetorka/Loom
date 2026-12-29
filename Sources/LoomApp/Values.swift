import Foundation
import LoomCore

public typealias DocumentID = String
public typealias RowID = String

public enum Value: Equatable, Sendable {
    case null, bool(Bool), int(Int64), double(Double), string(String), bytes(Data), list([Value]), record([String: Value])

    private static let binary = "\u{0}bytes"

    package init(_ value: LoomCore.Value) {
        switch value {
        case .null: self = .null
        case let .bool(v): self = .bool(v)
        case let .int(v): self = .int(Int64(v))
        case let .double(v): self = .double(v)
        case let .string(v): self = .string(v)
        case let .spans(v): self.init(v.asValueList())
        case let .list(v): self = .list(v.map(Self.init))
        case let .record(v):
            if v.count == 1, case let .string(encoded)? = v[Self.binary], let data = Data(base64Encoded: encoded) {
                self = .bytes(data)
            } else {
                let pairs = v.map { ($0.hasPrefix("\0\0") ? String($0.dropFirst()) : $0, Self($1)) }
                let decoded = Dictionary(pairs, uniquingKeysWith: { first, _ in first })
                self = .record(decoded.count == v.count ? decoded : Dictionary(uniqueKeysWithValues: v.map { ($0, Self($1)) }))
            }
        }
    }

    package var core: LoomCore.Value {
        switch self {
        case .null: return .null
        case let .bool(v): return .bool(v)
        case let .int(v): return .int(Int(v))
        case let .double(v): return .double(v)
        case let .string(v): return .string(v)
        case let .bytes(v): return .record([Self.binary: .string(v.base64EncodedString())])
        case let .list(v): return .list(v.map(\.core))
        case let .record(v): return .record(Dictionary(uniqueKeysWithValues: v.map { ($0.hasPrefix("\0") ? "\0" + $0 : $0, $1.core) }))
        }
    }

    func checked(_ operation: PageFailure.Operation) throws -> LoomCore.Value {
        var bytes = LoomRuntimeLimits.stateBytes
        func check(_ value: Value, depth: Int) throws {
            bytes -= 32
            guard depth <= LoomRuntimeLimits.valueDepth, bytes >= 0 else { throw PageFailure(.resourceLimit, operation) }
            switch value {
            case let .double(v) where !v.isFinite: throw PageFailure(.invalid, operation)
            case let .int(v) where Int(exactly: v) == nil: throw PageFailure(.invalid, operation)
            case let .string(v):
                guard v.utf8.count <= LoomRuntimeLimits.stringBytes else { throw PageFailure(.resourceLimit, operation) }
                bytes -= v.utf8.count
            case let .bytes(v):
                guard v.count <= LoomRuntimeLimits.stringBytes * 3 / 4 else { throw PageFailure(.resourceLimit, operation) }
                bytes -= (v.count + 2) / 3 * 4
            case let .record(fields):
                for (key, v) in fields {
                    try check(.string(key), depth: depth)
                    try check(v, depth: depth + 1)
                }
            case let .list(items): for v in items { try check(v, depth: depth + 1) }
            default: break
            }
            if bytes < 0 { throw PageFailure(.resourceLimit, operation) }
        }
        try check(self, depth: 0)
        return core
    }
}

public struct Row: Sendable {
    public let key: RowID
    public let value: Value
    public init(key: RowID, value: Value) { self.key = key; self.value = value }
}

public struct Environment: Sendable {
    public enum Direction: Sendable { case leftToRight, rightToLeft }
    public let palette: [String: UInt32]
    public let language: String
    public let direction: Direction
    public let typeScale: Double
    public let reducedMotion: Bool

    public init(palette: [String: UInt32] = [:], language: String = "", direction: Direction = .leftToRight, typeScale: Double = 1, reducedMotion: Bool = false) {
        self.palette = palette
        self.language = language
        self.direction = direction
        self.typeScale = typeScale
        self.reducedMotion = reducedMotion
    }

    func validate(_ operation: PageFailure.Operation) throws {
        guard typeScale.isFinite, typeScale > 0, typeScale <= 8, language.utf8.count <= 128,
              palette.count <= 4096, palette.keys.allSatisfy({ !$0.isEmpty && $0.utf8.count <= 256 }) else { throw PageFailure(.invalid, operation) }
    }
}

public struct MediaRequest: Sendable {
    public enum Format: Sendable { case premultipliedBGRA8 }
    public let width, height: Int
    public let format: Format
    public let version: UInt64
    public let samples: Range<Int>?
    package init(width: Int, height: Int, version: UInt64, samples: Range<Int>? = nil) {
        self.width = width; self.height = height; self.version = version
        self.samples = samples; self.format = .premultipliedBGRA8
    }
}

public struct Media: Sendable {
    public let width, height, stride: Int
    public let format: MediaRequest.Format
    public let version: UInt64
    public let pixels: Data
    public init(width: Int, height: Int, stride: Int, format: MediaRequest.Format, version: UInt64, pixels: Data) {
        self.width = width; self.height = height; self.stride = stride
        self.format = format; self.version = version; self.pixels = pixels
    }
}
