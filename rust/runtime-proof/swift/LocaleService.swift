import Foundation
import LoomCore
import LoomTools

private func argument(_ value: Value) throws -> Value {
    switch value {
    case let .string(s):
        let bytes = s.utf8.dropFirst()
        switch s.utf8.first {
        case 115: return .string(String(decoding: bytes, as: UTF8.self))
        case 105: if let n = Int(String(decoding: bytes, as: UTF8.self)) { return .int(n) }
        case 100: if let bits = UInt64(String(decoding: bytes, as: UTF8.self), radix: 16) { return .double(Double(bitPattern: bits)) }
        default: break
        }
    case let .list(items): return .list(try items.map(argument))
    case let .record(fields): return .record(try fields.dictionary.mapValues(argument))
    case .null, .bool: return value
    default: break
    }
    throw LoomToolError("invalid locale argument")
}

func serveLocale() throws {
    while let line = readLine() {
        guard case let .list(batch)? = LoomJSON.decodeUTF8(Data(line.utf8), maxBytes: 48 << 20, maxNodes: 262144, maxDepth: 48),
              batch.count <= 100000 else { throw LoomToolError("invalid locale batch") }
        var data = Data([6])
        for shift in stride(from: 0, to: 32, by: 8) { data.append(UInt8(truncatingIfNeeded: batch.count >> shift)) }
        for query in batch {
            guard case let .list(fields) = query, let number = fields.first?.asInt, let code = UInt8(exactly: number), fields.count <= 256 else {
                throw LoomToolError("invalid native query")
            }
            let arguments = try fields.dropFirst().map(argument)
            let row: [Value]
            if code == Builtin.symbolAvailable.rawValue {
                row = [.bool(arguments.first?.asString.map(LoomSymbolAvailability.isAvailable) ?? false)]
            } else if let answer = LoomFormatters.answer(code, arguments) {
                row = answer
            } else {
                throw LoomToolError("unsupported native query")
            }
            coreValue(.list(row), into: &data)
            guard data.count <= 16 << 20 else { throw LoomToolError("locale reply limit") }
        }
        packet(data, to: .standardOutput)
    }
}
