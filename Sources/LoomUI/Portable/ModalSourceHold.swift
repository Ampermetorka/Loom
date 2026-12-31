import Foundation
import LoomCore

protocol ModalHeldSource: AnyObject {
    var isHidden: Bool { get set }
    var heldOpacity: Float? { get set }
    var hostsVisualEffect: Bool { get }
}

private var heldSources = LoomWeakMap<AnyObject, (count: Int, restore: () -> Void)>()

extension LoomDocumentModal {
    static func hideSource(_ view: ModalHeldSource) -> () -> Void {
        if let held = heldSources[view] {
            heldSources[view] = (held.count + 1, held.restore)
        } else if view.hostsVisualEffect {
            heldSources[view] = (1, { [weak view, hidden = view.isHidden] in view?.isHidden = hidden })
            view.isHidden = true
        } else {
            heldSources[view] = (1, { [weak view, opacity = view.heldOpacity] in
                if let opacity { view?.heldOpacity = opacity }
            })
            view.heldOpacity = 0
        }
        weak var source = view
        return {
            guard let view = source, let held = heldSources[view] else { return }
            source = nil
            heldSources[view] = held.count == 1 ? nil : (held.count - 1, held.restore)
            if held.count == 1 { held.restore() }
        }
    }
}
