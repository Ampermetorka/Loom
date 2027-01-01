import CLoomBridge
import Foundation
import LoomBridge

public final class LoomVectorTable {
    public struct FormatError: Error, CustomStringConvertible {
        public let description: String
    }

    public enum Scaling: UInt8 {
        case vector = 0
        case raster = 1
    }

    public struct Entry {
        public var name: String
        public var vector: LoomVector
        public var scaling: Scaling

        public init(name: String, vector: LoomVector, scaling: Scaling = .vector) {
            self.name = name
            self.vector = vector
            self.scaling = scaling
        }
    }

    public static let maxEntries = 16_384
    public static let maxIconSetEntries = 512
    public static let maxIconSetBytes = 2 << 20

    private static let empty: [UInt8] = [0]

    private let bytes: [UInt8]
    private let entries: [String: (index: Int, start: Int, length: Int, scaling: Scaling)]
    private let limits: VectorLimits
    private let lock = NSLock()
    private var decoded: [Int: LoomVector] = [:]
    private var rejected: Set<Int> = []
    public let count: Int
    public let names: [String]

    public static let scalingAttribute = "data-loom-scaling"

    public static func scaling(ofSVG text: String) -> Scaling? {
        var scaling: UInt8 = 0
        guard loom_vector_scaling(text, text.utf8.count, &scaling) == LOOM_BRIDGE_DONE else { return nil }
        return Scaling(rawValue: scaling)
    }

    public static func isValidName(_ name: String) -> Bool { (1...128).contains(name.utf8.count) && name.utf8.allSatisfy { ($0 >= 48 && $0 <= 57) || ($0 >= 65 && $0 <= 90) || ($0 >= 97 && $0 <= 122) || $0 == 95 || $0 == 45 || $0 == 46 } }

    public static func encode(_ entries: [(name: String, vector: LoomVector)]) throws -> [UInt8] {
        try encode(entries.map { Entry(name: $0.name, vector: $0.vector) })
    }

    public static func encode(_ entries: [Entry]) throws -> [UInt8] {
        let maxBytes = 64 << 20
        guard entries.count <= maxEntries else { throw FormatError(description: "more than \(maxEntries) vectors") }
        var out = Array("LVT2".utf8), last: String?
        appendU32(&out, UInt32(entries.count))
        for entry in entries.sorted(by: { $0.name.utf8.lexicographicallyPrecedes($1.name.utf8) }) {
            guard isValidName(entry.name) else { throw FormatError(description: "bad vector name \(entry.name)") }
            guard entry.name != last else { throw FormatError(description: "duplicate vector name \(entry.name)") }
            last = entry.name
            let name = entry.name.utf8, body = entry.vector.encoded()
            guard 6 + name.count + body.count <= maxBytes - out.count else { throw FormatError(description: "table is larger than \(maxBytes) bytes") }
            out.append(UInt8(name.count))
            out.append(contentsOf: name)
            out.append(entry.scaling.rawValue)
            appendU32(&out, UInt32(body.count))
            out.append(contentsOf: body)
        }
        return out
    }

    public init(bytes: [UInt8], limits: VectorLimits = .app) throws {
        let answer = loom_vector_table_open(bytes.isEmpty ? Self.empty : bytes, bytes.count)
        guard answer.state == LOOM_BRIDGE_DONE else { throw FormatError(description: "not a vector table") }
        guard answer.reason == 0 else { throw FormatError(description: String(decoding: (try? LoomBridgeAnswer(id: answer.id, length: answer.length, state: answer.state).bytes()) ?? [], as: UTF8.self)) }
        var entries: [String: (index: Int, start: Int, length: Int, scaling: Scaling)] = [:]
        var names: [String] = [], at = 8
        entries.reserveCapacity(answer.length)
        names.reserveCapacity(answer.length)
        while at < bytes.count {
            let n = Int(bytes[at]); at += 1
            guard n + 5 <= bytes.count - at else { break }
            let start = n >= 3 && bytes[at] == 0xef && bytes[at + 1] == 0xbb && bytes[at + 2] == 0xbf ? at + 3 : at
            let name = String(decoding: bytes[start ..< at + n], as: UTF8.self)
            at += n
            let scaling = Scaling(rawValue: bytes[at]) ?? .vector
            at += 1
            let body = UInt32(bytes[at]) | UInt32(bytes[at + 1]) << 8 | UInt32(bytes[at + 2]) << 16 | UInt32(bytes[at + 3]) << 24
            guard let step = Int(exactly: body), step <= bytes.count - at - 4 else { break }
            at += 4
            entries[name] = (names.count, at, step, scaling)
            names.append(name)
            at += step
        }
        (self.bytes, self.entries, self.count, self.names, self.limits) = (bytes, entries, answer.length, names.sorted(), limits)
    }

    public func contains(_ name: String) -> Bool { entries[name] != nil }

    public func scaling(named name: String) -> Scaling? { entries[name]?.scaling }

    public func vector(named name: String) -> LoomVector? {
        guard let entry = entries[name] else { return nil }
        lock.lock()
        defer { lock.unlock() }
        if let hit = decoded[entry.index] { return hit }
        if rejected.contains(entry.index) { return nil }
        let end = entry.start + entry.length
        guard end <= bytes.count, let vector = try? LoomVector.decode(Array(bytes[entry.start ..< end]), limits: limits) else {
            rejected.insert(entry.index)
            return nil
        }
        decoded[entry.index] = vector
        return vector
    }

    private static func appendU32(_ out: inout [UInt8], _ value: UInt32) {
        out += [UInt8(value & 0xff), UInt8((value >> 8) & 0xff), UInt8((value >> 16) & 0xff), UInt8(value >> 24)]
    }
}
