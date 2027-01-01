import CLoomBridge

package enum LoomSHA256 {
    package static let digestLength = 32

    package static func hmac(key: [UInt8], message: [UInt8]) -> [UInt8] {
        let sized = key.count > 64 ? digest(key) : key
        let block = sized + [UInt8](repeating: 0, count: 64 - sized.count)
        let inner = digest(block.map { $0 ^ 0x36 } + message)
        return digest(block.map { $0 ^ 0x5c } + inner)
    }

    package static func digest<C: Collection>(_ message: C) -> [UInt8] where C.Element == UInt8 {
        let input = Array(message)
        var output = [UInt8](repeating: 0, count: digestLength)
        let status = loom_wire_sha256_digest(input, input.count, &output, output.count)
        precondition(status == LOOM_BRIDGE_DONE)
        return output
    }
}
