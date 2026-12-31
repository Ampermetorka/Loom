public struct VectorShadow: Hashable {
    public var dx: Float = 0
    public var dy: Float = 0
    public var blur: Float = 0
    public var color: UInt32 = 0x0000_00ff
    public var isInner = false
    public var isSolid = false
    public var isCutOut = false

    public init() {}

    var kind: Int { (isInner ? 1 : 0) + (isSolid ? 2 : 0) + (isCutOut ? 4 : 0) }
}

public struct VectorEffect: Hashable {
    public var blur: Float = 0
    public var isLinear = false
    public var drawsSource = true
    public var shadows: [VectorShadow] = []

    public init() {}

    var kind: Int { (isLinear ? 1 : 0) + (drawsSource ? 2 : 0) }
}
