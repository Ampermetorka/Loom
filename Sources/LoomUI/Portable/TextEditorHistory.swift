import CLoomBridge
import Foundation
import LoomBridge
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
    func record(_ range: NSRange, replacing removed: NSRange, in source: NSAttributedString, selection: NSRange)
    func removeAllActions()
    func removeActions(of editor: LoomTextEditor)
}

final class TextEditorUndoStack: TextEditorHistory {
    static let limit = 100

    weak var editor: LoomTextEditor?

    private var id: UInt64 { state.stack }
    private var state = LoomHistoryState()
    private var actions: [UInt64: () -> Void] = [:]
    private var attributes: [UInt64: [NSAttributedString.Key: Any]] = [:]
    private var next: UInt64 = 0

    deinit { if id != 0 { _ = loom_bridge_free(id) } }

    var groupingLevel: Int { state.level }
    var isApplying: Bool { state.applying }
    var canUndo: Bool { editor?.allowsHistoryChanges?() != false && (editor?.openGroup != nil || state.undo) }
    var canRedo: Bool { editor?.allowsHistoryChanges?() != false && state.redo }

    func beginUndoGrouping() { update(loom_history_group(id, Self.limit, true)) }
    func endUndoGrouping() { update(loom_history_group(id, Self.limit, false)) }
    func removeAllActions() { update(loom_history_remove(id, 0)) }
    func removeActions(of editor: LoomTextEditor) { update(loom_history_remove(id, editor.historyOwner)) }

    func register(for editor: LoomTextEditor, _ action: @escaping (LoomTextEditor) -> Void) {
        register(owner: editor) { [weak editor, identity = editor.historyIdentity] in
            if let editor, editor.historyIdentity === identity { action(editor) }
        }
    }

    func register(owner: LoomTextEditor? = nil, _ action: @escaping () -> Void) {
        if let owner, owner.history !== self { owner.sharedHistories.insert(self) }
        next += 1
        actions[next] = action
        update(loom_history_add(id, Self.limit, owner?.historyOwner ?? 0, next, LoomHistoryEdit(), nil, 0, [], 0))
    }

    func record(_ range: NSRange, replacing removed: NSRange, in source: NSAttributedString, selection: NSRange) {
        guard let editor else { return }
        next += 1
        let action = next
        let edit = LoomHistoryEdit(start: range.location, inserted: range.length, anchor: selection.location, selected: selection.length)
        let string: String
        if removed.length == 0 { string = "" }
        else if let live = source as? NSMutableAttributedString { string = live.mutableString.substring(with: removed) }
        else { string = (source.string as NSString).substring(with: removed) }
        var sizes: [Int] = []
        var run = NSRange(location: removed.location, length: 0)
        while NSMaxRange(run) < NSMaxRange(removed) {
            let fields = source.attributes(at: NSMaxRange(run), effectiveRange: &run)
            if !sizes.isEmpty { next += 1 }
            if !fields.isEmpty { attributes[next] = fields }
            sizes.append(NSIntersectionRange(run, removed).length)
        }
        update(loom_history_add(id, Self.limit, editor.historyOwner, action, edit, string, string.utf8.count, sizes, sizes.count))
    }

    private func update(_ result: LoomHistoryState) {
        state = result
        guard result.discarded != 0 else { return }
        func release(_ key: UInt64) { actions[key] = nil; attributes[key] = nil }
        if result.released == 0 { release(result.discarded) }
        else if let bytes = try? LoomBridgeAnswer(id: result.discarded, length: result.released, state: LOOM_BRIDGE_DONE).bytes() {
            var reader = LoomRustReader(bytes)
            while let key = reader.integer(8) { release(key) }
        }
    }

    func undo() { apply(undo: true) }
    func redo() { apply(undo: false) }

    private func apply(undo: Bool) {
        guard editor?.allowsHistoryChanges?() != false, !isApplying else { return }
        editor?.breakUndoCoalescing()
        while true {
            let step = loom_history_next(id, undo)
            update(step)
            guard step.action != 0 else { break }
            if let perform = actions.removeValue(forKey: step.action) { perform(); continue }
            guard let bytes: [UInt8] = step.text == 0 ? [] : (try? LoomBridgeAnswer(id: step.text, length: step.bytes, state: LOOM_BRIDGE_DONE).bytes()) else { continue }
            var reader = LoomRustReader(bytes)
            let text = NSMutableAttributedString(string: reader.text() ?? "")
            while let range = reader.range(), let key = reader.integer(8) {
                if let fields = attributes.removeValue(forKey: key) { text.setAttributes(fields, range: range) }
            }
            let edit = step.edit
            editor?.applyHistory(range: NSRange(location: edit.start, length: edit.inserted), text: text, selection: NSRange(location: edit.anchor, length: edit.selected))
            if text.length > 0 { text.setAttributes(nil, range: NSRange(location: 0, length: text.length)) }
        }
        editor?.onHistoryApplied?()
    }
}
