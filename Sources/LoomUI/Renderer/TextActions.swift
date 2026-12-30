import Foundation
import LoomCore

extension Screen {
    func textActions(of e: Element) -> [(label: String, hit: LoomTextActionHit)] {
        guard let hosted = type.hosted(e), LoomTextActionRules.handler(of: e) != nil else { return [] }
        return hosted.actions.indices.compactMap { index in
            let label = hosted.actions[index].label(), frame = hosted.actions[index].frames.reduce(CGRect.null) { $0.union($1) }
            return label.isEmpty || frame.isNull ? nil : (label, hosted.hit(index, in: e, frame: frame))
        }
    }

    func textActionHit(at p: CGPoint) -> LoomTextActionHit? {
        guard runtime.document.uses(.onTextAction), let (e, local) = hit(p, { $0.kind == .text && !$0.style.disabled }), LoomTextActionRules.handler(of: e) != nil else { return nil }
        return type.hosted(e)?.hit(at: local, in: e)
    }

    func perform(_ action: Access.Action, on hit: LoomTextActionHit, of e: Element) {
        guard let now = textActions(of: e).first(where: { $0.hit.isSame(as: hit) })?.hit else { return }
        if action == .reveal { return reveal(e, now.frame) }
        guard action == .press || action == .menu, !e.style.disabled, hostShows(e) else { return }
        menuPoint = layer(e).apply(CGPoint(x: now.frame.midX, y: now.frame.midY))
        now.perform(action == .press ? "tap" : "menu", in: runtime, directInput: action == .press)
    }
}
