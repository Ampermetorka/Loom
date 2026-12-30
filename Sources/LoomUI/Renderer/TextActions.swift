import Foundation
import LoomCore

extension Screen {
    func textActionHit(at p: CGPoint) -> LoomTextActionHit? {
        guard runtime.document.uses(.onTextAction), let (e, local) = hit(p, { $0.kind == .text && !$0.style.disabled }), LoomTextActionRules.handler(of: e) != nil else { return nil }
        return type.hosted(e)?.hit(at: local, in: e)
    }
}
