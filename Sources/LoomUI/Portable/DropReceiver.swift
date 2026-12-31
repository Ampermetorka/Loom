import Foundation
import LoomCore

protocol LoomDropReceiver: AnyObject {
    associatedtype Drag
    associatedtype Operation: OptionSet

    static var dropCopy: Operation { get }
    var carriedDrop: LoomDropContents? { get set }
    var hasDropInput: Bool { get }

    func pageDrop(_ contents: LoomDropContents, phase: String, drag: Drag?) -> Bool
    func dropContents(_ drag: Drag) -> LoomDropContents
    func inputDropOperation(_ drag: Drag) -> Operation?
    func performInputDrop(_ drag: Drag) -> Bool?
    func endInputDrop()
}

extension LoomDropReceiver {
    func dropEntered(_ drag: Drag) -> Operation {
        if let operation = inputDropOperation(drag) { return operation }
        endPageDrop()
        carriedDrop = dropContents(drag)
        return hoverDrop(drag)
    }

    func dropMoved(_ drag: Drag) -> Operation {
        inputDropOperation(drag) ?? hoverDrop(drag)
    }

    func dropEnded() {
        endInputDrop()
        endPageDrop()
    }

    func dropPrepared(_ drag: Drag) -> Bool {
        return carriedDrop != nil || hasDropInput
    }

    func dropPerformed(_ drag: Drag) -> Bool {
        if let handled = performInputDrop(drag) {
            endInputDrop()
            return handled
        }
        guard let contents = carriedDrop else { return false }
        let taken = pageDrop(contents, phase: "land", drag: drag)
        endPageDrop()
        return taken
    }

    private func hoverDrop(_ drag: Drag) -> Operation {
        guard let contents = carriedDrop else { return [] }
        return pageDrop(contents, phase: "over", drag: drag) ? Self.dropCopy : []
    }

    private func endPageDrop() {
        guard let contents = carriedDrop else { return }
        carriedDrop = nil
        _ = pageDrop(contents, phase: "leave", drag: nil)
    }
}
