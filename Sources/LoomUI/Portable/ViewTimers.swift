import Foundation
import LoomCore

extension LoomPageView {
    func endActionsOutsideAWindow() {
        guard let runtime = rowSession else { return }
        DispatchQueue.main.async { [weak self, weak runtime] in
            if self?.window == nil { runtime?.endTimers() }
        }
        if runtime.trust < .app { runtime.cancelPendingAwaits() }
    }
}
