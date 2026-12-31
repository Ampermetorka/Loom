public enum LoomFieldCommand: UInt8, Equatable {
    case cancel = 1, deleteBackward, submit

    private static let commands: [String: Self] = ["cancelOperation:": .cancel, "deleteBackward:": .deleteBackward, "insertNewline:": .submit]
    private static let keys = [
        "moveUp:": "up", "moveDown:": "down", "insertTab:": "tab", "insertBacktab:": "tab",
        "scrollPageUp:": "pageUp", "pageUp:": "pageUp", "scrollPageDown:": "pageDown", "pageDown:": "pageDown",
        "cancelOperation:": "escape",
    ]

    package static func read(_ selector: String) -> (command: Self?, key: String?) {
        (commands[selector], keys[selector])
    }
}
