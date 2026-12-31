import Foundation

extension Screen {
    public func wantShake(_ id: String, whole: Bool, silent: Bool) {
        wantedShakes.removeAll { $0.id == id }
        wantedShakes.append((id, whole, silent))
        requestHostFrame(266)
    }
}
