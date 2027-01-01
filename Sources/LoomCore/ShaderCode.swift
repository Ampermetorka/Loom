import CLoomBridge
import LoomBridge
import Foundation

public struct LoomShaderInfo: Equatable {
    public var name: String
    public var kind: String
    public var argCount: Int
    public var colorArgs: [Int]
    public var source: String
    public var line: Int
    public var program: Value?
    package var isPortable = false

    public init(name: String, kind: String, argCount: Int, colorArgs: [Int], source: String, line: Int) {
        (self.name, self.kind, self.argCount, self.colorArgs, self.source, self.line) = (name, kind, argCount, colorArgs, source, line)
    }

    public var value: Value {
        var fields: [String: Value] = ["source": .string(source), "kind": .string(kind), "args": .int(argCount), "colors": .list(colorArgs.map { .int($0) }), "line": .int(line)]
        if let program { fields["program"] = program }
        return .record(fields)
    }

    public init?(name: String, value: Value) {
        guard case let .record(r) = value, let source = r["source"]?.text, let kind = r["kind"]?.text else { return nil }
        self.init(name: name, kind: kind, argCount: r["args"]?.asInt ?? 0, colorArgs: (r["colors"]?.asList ?? []).map { $0.asInt ?? 0 }, source: source, line: r["line"]?.asInt ?? 1)
        program = r["program"]
    }
}

public enum LoomShaderCode {
    public static let curated: Set<String> = ["identity", "grayscale", "tint", "shimmer", "wave", "pixellate", "mosaic", "ripple", "aurora", "meshGradient", "blob", "glow", "noise", "gradient", "atlas", "quad", "scatter"]
    public static let scattered: Set<String> = ["scatter"]

    public static func portable(_ info: LoomShaderInfo) -> LoomShaderInfo? {
        guard info.program != nil else { return nil }
        var shown = info
        shown.isPortable = true
        guard let bytes = try? metal([shown], file: "", build: false), bytes.count > empty.count else { return nil }
        return shown
    }

    public static func shaders(in meta: LoomRecord) -> [LoomShaderInfo] {
        guard case let .record(r)? = meta["shaders"] else { return [] }
        return r.keys.sorted().compactMap { name in
            r[name].flatMap { LoomShaderInfo(name: name, value: $0) }
        }
    }

    package static func metal(_ shaders: [LoomShaderInfo], file: String, build: Bool) throws -> [UInt8] {
        let blocks = shaders.map {
            $0.isPortable
                ? Value.list([.int($0.line), .string($0.name), .string($0.kind), $0.program ?? .null])
                : Value.list([.int($0.line), .string($0.source)])
        }
        let input = LoomRustPacket(.list([.string(file), .list(blocks)])).bytes
        return try loom_shader_source(build ? 1 : 0, input, input.count).bytes()
    }

    public static func program(_ shaders: [LoomShaderInfo], file: String = "screen.loom") -> String {
        guard let bytes = try? metal(shaders, file: file, build: false) else { return "" }
        return String(decoding: bytes, as: UTF8.self)
    }

    public static func firstError(_ log: String, file: String = "screen.loom") -> (line: Int, column: Int, message: String)? {
        let digits = { (s: Substring.UTF8View) in !s.isEmpty && s.allSatisfy { $0 >= 48 && $0 <= 57 } }; var at = log.startIndex
        while let hit = log.range(of: file.isEmpty ? ":" : file, options: .literal, range: at ..< log.endIndex) {
            at = hit.upperBound
            guard let rest = file.isEmpty ? log[at...] : log[at...].utf8.first == 58 ? log[log.utf8.index(after: at)...] : nil,
                  let c = rest.utf8.firstIndex(of: 58), let e = rest.range(of: ": error: ", options: .literal, range: rest.utf8.index(after: c) ..< rest.endIndex),
                  digits(rest[..<c].utf8), digits(rest[rest.utf8.index(after: c) ..< e.lowerBound].utf8) else { continue }
            return (Int(rest[..<c]) ?? 0, Int(rest[rest.utf8.index(after: c) ..< e.lowerBound]) ?? 0, String(decoding: rest[e.upperBound...].utf8.prefix { $0 != 10 }, as: UTF8.self))
        }
        return nil
    }

    private static let empty = (try? metal([], file: "screen.loom", build: false)) ?? []
    public static let header = String(decoding: empty.dropLast(), as: UTF8.self)
}
