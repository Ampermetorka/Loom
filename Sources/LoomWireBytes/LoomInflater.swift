import CLoomBridge
import LoomBridge

public struct LoomInflater {
    public static func zlib(_ input: [UInt8], expected: Int) -> [UInt8]? {
        unpacked(input, expected, LOOM_WIRE_BYTES_ZLIB)
    }

    public static func raw(_ input: ArraySlice<UInt8>, expected: Int) -> [UInt8]? {
        unpacked(Array(input), expected, LOOM_WIRE_BYTES_DEFLATE)
    }
}

public struct LoomZstandard {
    public static func frames(_ input: ArraySlice<UInt8>, expected: Int) -> [UInt8]? {
        unpacked(Array(input), expected, LOOM_WIRE_BYTES_ZSTANDARD)
    }
}

private func unpacked(_ input: [UInt8], _ expected: Int, _ kind: UInt32) -> [UInt8]? {
    guard expected >= 0 else { return nil }
    guard expected <= input.count * 16 + 1 << 17 else {
        return try? loom_wire_bytes_unpack(kind, input, input.count, expected).bytes()
    }
    let room = Int(LOOM_WIRE_BYTES_ROOM)
    var output = [UInt8](repeating: 0, count: expected + room)
    guard loom_wire_bytes_unpack_into(kind, input, input.count, &output, output.count) == LOOM_BRIDGE_DONE else { return nil }
    output.removeLast(room)
    return output
}
