public struct LoomValuePlan {
    private let expression: Int
    private let program: [UInt8]

    public init?(document: Document, input: String) {
        guard document.state.count == 1, document.state[0].name == input, document.sources.isEmpty,
              document.nodes.indices.contains(Int(document.root)) else { return nil }
        let root = document.nodes[Int(document.root)]
        guard root.kind == .vstack || root.kind == .hstack || root.kind == .zstack,
              let binding = root.children.first, document.nodes.indices.contains(Int(binding)) else { return nil }
        let node = document.nodes[Int(binding)]
        guard node.kind == .bind, case let .expr(index)? = node.prop(.items),
              document.exprs.indices.contains(Int(index)) else { return nil }
        expression = Int(index)
        program = Document.expressionBytes(document.exprs)
    }

    public func evaluate(_ input: Value, environment: LoomEnvironment? = nil) -> Value {
        var work = 0
        return VM.eval(program, index: expression, slots: [input], locals: [], env: environment, work: &work)
    }
}
