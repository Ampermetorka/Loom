import CLoomBridge
import Foundation
import LoomCore

protocol TextEditorHistory: AnyObject {
    var editor: LoomTextEditor? { get set }
    var canUndo: Bool { get }
    var canRedo: Bool { get }
    var groupingLevel: Int { get }
    func beginUndoGrouping()
    func endUndoGrouping()
    func undo()
    func redo()
    func register(for editor: LoomTextEditor, _ action: @escaping (LoomTextEditor) -> Void)
    func removeAllActions()
    func removeActions(of editor: LoomTextEditor)
}

final class TextEditorUndoStack: TextEditorHistory {
    static let limit = 100

    weak var editor: LoomTextEditor?

    private let id = loom_history_new(limit)
    private var state = LoomHistoryState()
    private var actions: [UInt64: (identity: NSObject?, apply: () -> Void)] = [:]
    private var next: UInt64 = 0

    deinit { _ = loom_bridge_free(id) }

    var groupingLevel: Int { state.level }
    var isApplying: Bool { state.applying }
    var canUndo: Bool { editor?.allowsHistoryChanges?() != false && (editor?.openGroup != nil || state.undo) }
    var canRedo: Bool { editor?.allowsHistoryChanges?() != false && state.redo }

    func beginUndoGrouping() { update(loom_history_group(id, true)) }
    func endUndoGrouping() { update(loom_history_group(id, false)) }
    func removeAllActions() { update(loom_history_remove(id, 0)) }
    func removeActions(of editor: LoomTextEditor) { update(loom_history_remove(id, editor.historyOwner)) }

    func register(for editor: LoomTextEditor, _ action: @escaping (LoomTextEditor) -> Void) {
        register(owner: editor) { [weak editor] in if let editor { action(editor) } }
    }

    func register(owner: LoomTextEditor? = nil, _ action: @escaping () -> Void) {
        if let owner, owner.history !== self { owner.sharedHistories.insert(self) }
        next += 1
        actions[next] = (owner?.historyIdentity, action)
        update(loom_history_add(id, owner?.historyOwner ?? 0, next))
    }

    private func update(_ result: LoomHistoryState) {
        state = result
        var discarded = result.discarded
        while discarded != 0 {
            actions.removeValue(forKey: discarded)
            discarded = loom_history_discarded(id)
        }
    }

    func undo() { apply(undo: true) }
    func redo() { apply(undo: false) }

    private func apply(undo: Bool) {
        guard editor?.allowsHistoryChanges?() != false, !isApplying else { return }
        editor?.closeUndoGroup()
        var step = loom_history_start(id, undo)
        update(step)
        while step.action != 0 {
            actions.removeValue(forKey: step.action)?.apply()
            step = loom_history_next(id)
            update(step)
        }
        editor?.onHistoryApplied?()
    }
}
