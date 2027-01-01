public struct LoomMenuKeyPress {
    public let key: String?
    package let characters: String, command: Bool
    public let isRepeat: Bool
    package let returnKey: LoomMenuNavigation.ReturnKey?, shortcut: String?

    package init(key: String?, characters: String, command: Bool, isRepeat: Bool, returnKey: LoomMenuNavigation.ReturnKey?, shortcut: String?) {
        (self.key, self.characters, self.command, self.isRepeat, self.returnKey, self.shortcut) = (key, characters, command, isRepeat, returnKey, shortcut)
    }
}
