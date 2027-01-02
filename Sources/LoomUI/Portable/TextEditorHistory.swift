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
    func record(_ range: NSRange, replacing removed: NSRange, in source: NSAttributedString, selection: NSRange)
    func removeAllActions()
    func removeActions(of editor: LoomTextEditor)
}

final class TextEditorUndoStack: TextEditorHistory {
    static let limit = 100
    private enum Phase { case editing, undoing, redoing }
    private enum Action { case run(() -> Void), edit(NSRange, NSAttributedString, NSRange) }
    private typealias Change = (owner: ObjectIdentifier?, action: Action)

    weak var editor: LoomTextEditor?
    private var past: [[Change]] = [], future: [[Change]] = [], open: [Change] = [], active: [Change] = []
    private var phase = Phase.editing, grouping = 0

    var groupingLevel: Int { grouping }
    var isApplying: Bool { phase != .editing }
    var canUndo: Bool { editor?.allowsHistoryChanges?() != false && (editor?.hasOpenGroup == true || !past.isEmpty) }
    var canRedo: Bool { editor?.allowsHistoryChanges?() != false && !future.isEmpty }

    func beginUndoGrouping() { grouping += 1 }
    func endUndoGrouping() { if grouping > 0 { grouping -= 1; if grouping == 0 { close() } } }
    func removeAllActions() { open = []; past = []; future = [] }
    func undo() { apply(undo: true) }
    func redo() { apply(undo: false) }

    func removeActions(of editor: LoomTextEditor) {
        let owner = ObjectIdentifier(editor.historyIdentity)
        let keep: ([Change]) -> [Change]? = { let rest = $0.filter { $0.owner != owner }; return rest.isEmpty ? nil : rest }
        open.removeAll { $0.owner == owner }; active.removeAll { $0.owner == owner }
        past = past.compactMap(keep); future = future.compactMap(keep)
    }

    func register(for editor: LoomTextEditor, _ action: @escaping (LoomTextEditor) -> Void) {
        register(owner: editor) { [weak editor, identity = editor.historyIdentity] in if let editor, editor.historyIdentity === identity { action(editor) } }
    }

    func register(owner: LoomTextEditor? = nil, _ action: @escaping () -> Void) {
        if let owner, owner.history !== self { owner.sharedHistories.insert(self) }
        add(owner: owner.map { ObjectIdentifier($0.historyIdentity) }, .run(action))
    }

    func record(_ range: NSRange, replacing removed: NSRange, in source: NSAttributedString, selection: NSRange) {
        guard let editor else { return }
        add(owner: ObjectIdentifier(editor.historyIdentity), .edit(range, removed.length == 0 ? NSAttributedString(string: "") : source.attributedSubstring(from: removed), selection))
    }

    private func add(owner: ObjectIdentifier?, _ action: Action) {
        open.append((owner, action))
        if phase == .editing { future = [] }
        if grouping == 0 { close() }
    }

    private func close() {
        guard !open.isEmpty else { return }
        if phase == .undoing { future.append(open) }
        else { past.append(open); if past.count > Self.limit { past.removeFirst() } }
        open = []
    }

    private func apply(undo: Bool) {
        guard editor?.allowsHistoryChanges?() != false, !isApplying else { return }
        editor?.breakUndoCoalescing()
        phase = undo ? .undoing : .redoing
        beginUndoGrouping()
        active = (undo ? past.popLast() : future.popLast()) ?? []
        while let change = active.popLast() {
            switch change.action {
            case let .run(perform): perform()
            case let .edit(range, text, selection): editor?.applyHistory(range: range, text: text, selection: selection)
            }
        }
        endUndoGrouping()
        phase = .editing
        editor?.onHistoryApplied?()
    }
}
