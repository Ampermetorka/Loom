import LoomCore

public struct LoomFixtureStep {
    public let name: String
    public let line: Int
    public let arguments: [Argument]

    public struct Argument {
        public let label: String?
        public let expression: LoomFixtureExpression
    }
}

public struct LoomFixtureBlock {
    public let name: String
    public let line: Int
    public let steps: [LoomFixtureStep]
}

public struct LoomFixtureError: Error, CustomStringConvertible {
    public let message: String

    public init(_ message: String) {
        self.message = message
    }

    public var description: String { message }
}

public struct LoomFixtureExpression {
    let input: [String: Any]
    public let source: String
}
