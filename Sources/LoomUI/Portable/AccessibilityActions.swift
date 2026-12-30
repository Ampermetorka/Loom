import LoomCore

extension LoomAccessibilityHost {
    func localizedAction(_ key: String, _ fallback: String) -> String {
        LoomAppText(key, fallback).text { runtime.environment?.localized($0) }
    }
}
