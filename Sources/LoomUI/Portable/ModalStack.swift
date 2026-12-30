import CLoomBridge
import Foundation

protocol ModalStackMember: AnyObject {
    associatedtype Window: AnyObject
    func member(in window: Window?, dims: Bool) -> LoomModalMember
}

struct ModalOrder<Modal> {
    let keys, top, dimmed: Modal?
    let blurs: [(modal: Modal, isShown: Bool)]
}

struct ModalStack<Modal: AnyObject> {
    private struct Entry {
        weak var modal: Modal?
    }

    private var entries: [Entry] = []

    var presented: [Modal] { entries.compactMap(\.modal) }

    mutating func push(_ modal: Modal) {
        entries.removeAll { $0.modal == nil }
        entries.append(Entry(modal: modal))
    }

    mutating func remove(_ modal: Modal) {
        entries.removeAll { $0.modal == nil || $0.modal === modal }
    }

    func contains(where matches: (Modal) -> Bool) -> Bool {
        entries.contains { $0.modal.map(matches) == true }
    }

    func last(where matches: (Modal) -> Bool) -> Modal? {
        entries.last { $0.modal.map(matches) == true }?.modal
    }
}

extension ModalStack where Modal: ModalStackMember {
    func order(in window: Modal.Window?, changing: Modal? = nil, closing: Bool = false) -> ModalOrder<Modal> {
        let modals = presented
        var members = modals.map { $0.member(in: window, dims: changing != nil) }
        let order = loom_modal_order(&members, members.count, modals.firstIndex { $0 === changing } ?? -1, closing)
        func modal(_ index: Int) -> Modal? { index < 0 ? nil : modals[index] }
        return ModalOrder(keys: modal(order.keys), top: modal(order.top), dimmed: modal(order.dimmed),
                          blurs: members.indices.filter { members[$0].setsBlur }.map { (modals[$0], $0 == order.blur) })
    }
}

func modalInsertionAnchor<View>(
    isOverlay: Bool,
    subviews: () -> [View],
    isOverlayRoot: (View) -> Bool,
    isExternalOverlayRoot: (View) -> Bool,
    floatsAbove: @autoclosure () -> (View) -> Bool
) -> View? {
    guard !isOverlay else { return nil }
    return subviews().first { isOverlayRoot($0) || isExternalOverlayRoot($0) }
        ?? subviews().first(where: floatsAbove())
}

func modalsCoverNavigation<Modal: AnyObject>(_ presented: [Modal], inside own: Modal?, showsContent: (Modal) -> Bool, covers: (Modal) -> Bool) -> Bool {
    if let own, presented.last(where: showsContent) === own { return false }
    return presented.contains(where: covers)
}
