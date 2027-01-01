import Foundation
import LoomCore

extension LoomView {
    func endActionsOutsideAWindow() {
        DispatchQueue.main.async { [weak self, weak runtime] in
            if self?.window == nil { runtime?.endTimers() }
        }
        if runtime.trust < .app { runtime.cancelPendingAwaits() }
    }
}
