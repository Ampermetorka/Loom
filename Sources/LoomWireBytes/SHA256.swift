import CLoomBridge

package enum LoomWireSHA256 {
    package static let digestLength = 32

    package static func hmac(key: [UInt8], message: [UInt8]) -> [UInt8] {
        var output = [UInt8](repeating: 0, count: digestLength)
        let status = loom_wire_sha256_hmac(key, key.count, message, message.count, &output, output.count)
        precondition(status == LOOM_BRIDGE_DONE)
        return output
    }

    package static func digest<C: Collection>(_ message: C) -> [UInt8] where C.Element == UInt8 {
        let input = Array(message)
        var output = [UInt8](repeating: 0, count: digestLength)
        let status = loom_wire_sha256_digest(input, input.count, &output, output.count)
        precondition(status == LOOM_BRIDGE_DONE)
        return output
    }
}
