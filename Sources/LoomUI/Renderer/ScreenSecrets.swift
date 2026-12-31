import LoomCore

extension Screen {
    public func setSecretText(_ text: String?, for name: String) {
        guard !name.isEmpty, type.setSecret(text, for: name) else { return }
        holdsOldSecrets = true
        runtime.invalidateAllLayout()
        requestHostFrame(260)
    }
}
