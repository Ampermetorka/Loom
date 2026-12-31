import CLoomBridge

public enum LoomFieldCommand: UInt8, Equatable {
    case cancel = 1, deleteBackward, submit

    package static func read(_ selector: String) -> (command: Self?, key: String?) {
        let field = loom_field_key(selector, selector.utf8.count)
        return (Self(rawValue: field.command), field.key.map { String(cString: $0) })
    }
}
