import CLoomHost
import LoomCore

extension Screen {
    public func setSecretText(_ text: String?, for name: String) {
        guard !name.isEmpty, type.setSecret(text, for: name) else { return }
        holdsOldSecrets = true
        for known in type.secretTexts.values where known.name == name {
            known.element?.textLayout = nil
            (known.element?.renderObject as? Look)?.forgetText()
        }
        runtime.root.invalidateSubtreeLayout()
        requestHostFrame(260)
    }

    func forgetOldSecrets(placed: Bool = false) {
        guard holdsOldSecrets else { return }
        for known in type.secretTexts.values {
            guard let look = known.element?.renderObject as? Look, look.palette != type.looks else { continue }
            look.forgetText()
        }
        if placed && !runtime.hasPendingChanges { holdsOldSecrets = false }
    }
}
