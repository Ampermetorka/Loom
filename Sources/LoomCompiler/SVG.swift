import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

public struct SVGError: Error, CustomStringConvertible {
    public let message: String
    public var description: String { "svg: \(message)" }
}

public enum LoomSVG {
    public static func compile(_ source: String, limits: VectorLimits = .app) throws -> (vector: LoomVector, warnings: [String]) {
        var steps = 0
        return try compile(source, limits: limits, steps: &steps)
    }

    static func compile(_ source: String, limits: VectorLimits, steps: inout Int) throws -> (vector: LoomVector, warnings: [String]) {
        let input = Array(source.utf8)
        let numbers = [limits.maxNodes, limits.maxPoints, limits.maxStops, limits.maxDepth, limits.maxGradients, limits.maxClips, limits.maxDash, limits.maxSourceBytes, limits.maxUseDepth].map { UInt64(clamping: $0) }
        let unreadable = SVGError(message: "the picture could not be read")
        guard let bytes = try? loom_svg_compile(input, input.count, numbers, numbers.count).bytes() else { throw unreadable }
        var reply = LoomRustReader(bytes)
        guard let status = reply.byte(), let measured = reply.integer(8) else { throw unreadable }
        steps += Int(clamping: measured)

        func text() throws -> String {
            guard let length = reply.integer(8), let count = Int(exactly: length),
                  let block = reply.take(count) else { throw unreadable }
            return String(decoding: block, as: UTF8.self)
        }

        guard status == 0 else { throw SVGError(message: try text()) }
        var at = 1 + 8 + 8
        func decode(_ limits: VectorLimits) throws -> (LoomVector, Int) {
            guard let length = reply.integer(8), let count = Int(exactly: length),
                  reply.slice(count) != nil else { throw unreadable }
            defer { at += count }
            return try LoomVector.decode(bytes, from: at, limits: limits, checked: false)
        }
        guard let (vector, end) = try? decode(limits), end == at,
              let warnings = reply.integer(8) else { throw unreadable }
        return (vector, try (0 ..< warnings).map { _ in try text() })
    }

    public static func fileResolver(base: URL) -> (String) -> String? {
        { name in
            guard !name.isEmpty, name.count <= 256, !name.hasPrefix("/"),
                  !name.contains(".."), !name.contains("\\"), !name.contains(":") else { return nil }
            return try? String(contentsOf: base.appendingPathComponent(name), encoding: .utf8)
        }
    }
}
