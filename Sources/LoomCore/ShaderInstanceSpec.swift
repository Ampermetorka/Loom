public struct LoomShaderInstanceSpec: Equatable, Sendable {
    public static let fieldCount = 11
    public static let floatsPerInstance = 20
    public static let defaults: [Float] = [0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]

    public var key: String?
    public var values: [Float]
    public var cell: Int
    public var glyph: String?

    public init(values: [Float], cell: Int = 0, glyph: String? = nil, key: String? = nil) {
        self.values = values
        self.cell = cell
        self.glyph = glyph
        self.key = key
    }
}
