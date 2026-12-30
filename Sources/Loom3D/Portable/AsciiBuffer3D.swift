import LoomSIMD

struct AsciiNodeSets {
    static let defaults = F4(1, 0, 0, 1)
    static let capacity = 8
    private(set) var sets: [F4] = [AsciiNodeSets.defaults]
    private(set) var tints: [F4] = [.zero]

    private mutating func index(_ key: F4, tint: F4) -> UInt8 {
        guard key != Self.defaults || tint != .zero else { return 0 }
        for i in sets.indices where sets[i] == key && tints[i] == tint { return UInt8(i) }
        guard sets.count < Self.capacity else { return 0 }
        sets.append(key)
        tints.append(tint)
        return UInt8(sets.count - 1)
    }

    mutating func index(_ node: Node3D) -> UInt8 {
        let key = F4(node.asciiExposure, node.asciiFill, node.asciiEdges ? 0 : 1, node.asciiDetail)
        if key == Self.defaults && node.asciiTint.w == 0 { return 0 }
        return index(key, tint: node.asciiTint)
    }

    mutating func bits(_ key: F4, tint: F4 = .zero) -> UInt32 {
        let i = UInt32(index(key, tint: tint))
        return (i & 3) << 26 | (i >> 2) << 31
    }

    mutating func reset() {
        sets = [Self.defaults]
        tints = [.zero]
    }
}
