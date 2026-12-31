import Foundation
import LoomCore
@_exported import struct LoomCore.Document
@_exported import struct LoomCore.LoomCall
@_exported import protocol LoomCore.LoomEnvironment
@_exported import class LoomCore.LoomLibraries
@_exported import enum LoomCore.LoomTrust
@_exported import struct LoomCore.Node
public typealias DocumentID = String
public typealias Rules = LoomCore.LoomRules
public typealias RowID = String
public typealias Value = LoomCore.Value
public typealias LoomJSON = LoomCore.LoomJSON
public typealias LoomRecord = LoomCore.LoomRecord
public typealias LoomShape = LoomCore.LoomShape
public typealias LoomShapeBuilder = LoomCore.LoomShapeBuilder
public typealias LoomRecordFields = LoomCore.LoomRecordFields
public typealias LoomRecordLiteral = LoomCore.LoomRecordLiteral

extension Value {
    func checked(_ operation: PageFailure.Operation) throws {
        var remaining = LoomRuntimeLimits.stateBytes
        try check(operation, remaining: &remaining, depth: 0)
    }

    static func checkFields(_ fields: [String: Value], _ operation: PageFailure.Operation) throws {
        var remaining = LoomRuntimeLimits.stateBytes - 32
        try checkFields(fields, operation, remaining: &remaining, depth: 0)
    }

    private static func checkFields(_ fields: some Sequence<(key: String, value: Value)>, _ operation: PageFailure.Operation, remaining: inout Int, depth: Int) throws {
        for (key, value) in fields {
            try Value.string(key).check(operation, remaining: &remaining, depth: depth)
            try value.check(operation, remaining: &remaining, depth: depth + 1)
        }
    }

    private func check(_ operation: PageFailure.Operation, remaining: inout Int, depth: Int) throws {
        remaining -= 32
        guard depth <= LoomRuntimeLimits.valueDepth, remaining >= 0 else { throw PageFailure(.resourceLimit, operation) }
        switch self {
        case let .double(value) where !value.isFinite: throw PageFailure(.invalid, operation)
        case let .string(value):
            guard value.utf8.count <= LoomRuntimeLimits.stringBytes else { throw PageFailure(.resourceLimit, operation) }
            remaining -= value.utf8.count
        case let .spans(spans):
            try Value.string(spans.string).check(operation, remaining: &remaining, depth: depth)
            if !spans.isPlain {
                for run in spans.rich.runs {
                    let attributes = run.attributeBytes
                    guard attributes <= LoomRuntimeLimits.stringBytes else { throw PageFailure(.resourceLimit, operation) }
                    remaining -= 32 + attributes
                    guard remaining >= 0 else { throw PageFailure(.resourceLimit, operation) }
                }
            }
        case let .record(fields): try Self.checkFields(fields, operation, remaining: &remaining, depth: depth)
        case let .list(items):
            for value in items { try value.check(operation, remaining: &remaining, depth: depth + 1) }
        default: break
        }
        if remaining < 0 { throw PageFailure(.resourceLimit, operation) }
    }
}

public typealias Row = LoomCore.LoomListOp

extension Row {
    public init(key: RowID, value: Value) { self = .keyed(key, value) }

    public var key: RowID {
        switch self {
        case let .keyed(key, _): return key
        case let .insert(_, .record(fields)): return fields["id"]?.text ?? ""
        case .insert: return ""
        case let .update(key, _, _), let .patch(key, _, _), let .move(key, _, _), let .remove(key, _): return key.text
        }
    }

    public var value: Value {
        switch self {
        case let .keyed(_, value), let .insert(_, value), let .update(_, value, _): return value
        case let .patch(_, fields, _): return .record(fields)
        case .move, .remove: return .null
        }
    }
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
    package let scale: CGFloat
    package init(width: Int, height: Int, scale: CGFloat, version: UInt64, samples: Range<Int>? = nil) {
        self.width = width; self.height = height; self.version = version
        self.scale = scale; self.samples = samples; self.format = .premultipliedBGRA8
    }
}

public struct Media: Sendable {
    public let width, height, stride: Int
    public let format: MediaRequest.Format
    public let version: UInt64
    public let pixels: Data
    #if canImport(CoreGraphics)
    package private(set) var decoded: LoomPixelImage?
    package init(decoded: LoomPixelImage, version: UInt64) {
        self.init(width: decoded.width, height: decoded.height, stride: decoded.bytesPerRow, format: .premultipliedBGRA8, version: version, pixels: Data())
        self.decoded = decoded
    }
    #endif
    func fits(_ spec: MediaRequest) -> Bool {
        guard format == spec.format, width > 0, height > 0, width <= LoomRuntimeLimits.bitmapPixels / height else { return false }
        #if canImport(CoreGraphics)
        if decoded != nil { return stride > 0 && stride <= 4 * LoomRuntimeLimits.bitmapPixels / height }
        #endif
        return width <= spec.width && height <= spec.height && stride >= width * 4 &&
            pixels.count <= 4 * LoomRuntimeLimits.bitmapPixels && stride <= pixels.count / height && stride * height == pixels.count
    }
    public init(width: Int, height: Int, stride: Int, format: MediaRequest.Format, version: UInt64, pixels: Data) {
        self.width = width; self.height = height; self.stride = stride
        self.format = format; self.version = version; self.pixels = pixels
    }
}
