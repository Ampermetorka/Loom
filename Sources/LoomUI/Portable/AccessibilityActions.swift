import LoomCore

extension LoomRustSession {
    func commandTitle(_ command: (kind: UInt8, name: String)) -> String {
        guard command.kind == 5 || command.kind == 6 else { return command.name }
        return LoomAppText("VoiceOver.Common." + command.name, command.name).text { environment?.localized($0) }
    }
}
