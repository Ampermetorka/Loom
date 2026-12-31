import CLoomBridge
import Foundation
import LoomCore

extension LoomTextEditor {
    func markRanges(_ requested: NSRange, inserting count: Int, selecting clause: NSRange) -> (NSRange, NSRange) {
        func bound(_ r: NSRange, _ n: Int) -> NSRange { let s = min(max(r.location, 0), n); return NSRange(location: s, length: min(max(r.length, 0), n - s)) }
        let old = requested.location == NSNotFound ? (markedRange.location == NSNotFound ? selection : markedRange) : bound(requested, length), sel = bound(clause, count)
        return (old, NSRange(location: old.location + sel.location, length: sel.length))
    }

    public func mark(_ text: String, selecting selectedRange: NSRange, replacing replacementRange: NSRange) {
        guard isEditable, allowsInputChanges?() != false else { return }
        let (range, clause) = markRanges(replacementRange, inserting: text.utf16.count, selecting: selectedRange)
        if text.isEmpty {
            if composition != nil {
                cancelComposition()
            } else if range.length > 0 {
                _ = edit(.other, replacing: range, with: NSAttributedString(string: ""), checks: true)
            }
            return
        }
        if composition == nil {
            breakUndoCoalescing()
            composition = Composition(text: attributedText, selection: selection, attributes: typingAttributes)
        } else if range != markedRange {
            composition?.singleRange = false
        }
        let marked = NSAttributedString(string: text, attributes: composition?.attributes ?? typingAttributes)
        mutateText { lines.replace(range, with: marked) }
        markedRange = NSRange(location: range.location, length: marked.length)
        (anchor, head) = (clause.location, NSMaxRange(clause))
        lines.clearUnderlines()
        lines.underline(markedRange, .marked)
        if clause.length > 0 { lines.underline(clause, .clause) }
        textDidChange()
        selectionDidChange()
    }

    public func unmark() {
        _ = commitMarkedText(forDeletion: false)
    }

    func commitMarkedText(forDeletion: Bool) -> Bool {
        guard composition != nil else { return true }
        let before = editState
        guard allowsInputChanges?() != false else { return false }
        if forDeletion, !isEditable || editState != before { return false }
        let accepted = finishComposition(committed: markedRange, forDeletion: forDeletion)
        guard composition == nil else { return false }
        discardInputMethodText()
        return accepted && (!forDeletion || isEditable)
    }

    func discardReplacedComposition() {
        guard compositionWasReplaced else { return }
        compositionWasReplaced = false
        guard composition == nil else { return }
        lines.clearUnderlines()
        discardInputMethodText()
    }

    func finishComposition(committed: NSRange?, forDeletion: Bool = false) -> Bool {
        guard let original = composition else { return false }
        composition = nil
        markedRange = NSRange(location: NSNotFound, length: 0)
        lines.clearUnderlines()
        let mark = original.singleRange ? committed.flatMap { $0.location == NSNotFound ? nil : $0 } : nil
        let old = Array(original.text.string.utf16), new = Array(lines.text.string.utf16), shorter = min(old.count, new.count)
        let before = mark.map { min($0.location, shorter) } ?? shorter
        let prefix = (0..<before).first { old[$0] != new[$0] } ?? before
        let after = min(mark.map { max(0, max(0, new.count - $0.location) - $0.length) } ?? shorter, shorter - prefix)
        let suffix = (0..<after).first { old[old.count - 1 - $0] != new[new.count - 1 - $0] } ?? after
        let removed = NSRange(prefix..<old.count - suffix), changed = NSRange(prefix..<new.count - suffix)
        let replaced = original.text.attributedSubstring(from: removed)
        let replacement = lines.text.attributedSubstring(from: changed)
        let hasChanges = !replaced.isEqual(to: replacement)
        if hasChanges, let shouldChangeText {
            let composed = (anchor, head)
            mutateText { lines.replace(changed, with: replaced) }
            anchor = original.selection.location
            head = NSMaxRange(original.selection)
            let before = editState
            let accepted = shouldChangeText(removed, replacement)
            if forDeletion, composition != nil { return false }
            let hostEdited = forDeletion && characterRevision != before.revision
            guard accepted, !hostEdited, !forDeletion || selection == before.selection else {
                if mark == nil && !hostEdited { mutateText { lines.setText(original.text) } }
                textDidChange()
                selectionDidChange()
                return false
            }
            mutateText { lines.replace(removed, with: replacement) }
            (anchor, head) = composed
        }
        let committedState = editState
        if hasChanges {
            breakUndoCoalescing()
            history.beginUndoGrouping()
            history.record(changed, replacing: removed, in: original.text, selection: original.selection)
            history.endUndoGrouping()
        }
        textDidChange()
        selectionDidChange()
        return editState == committedState
    }

    func cancelComposition() {
        guard let original = composition else { return }
        composition = nil
        markedRange = NSRange(location: NSNotFound, length: 0)
        lines.clearUnderlines()
        mutateText { lines.setText(original.text) }
        anchor = original.selection.location
        head = NSMaxRange(original.selection)
        textDidChange()
        selectionDidChange()
    }

    func processEdit(range: NSRange, delta: Int, characters charactersChanged: Bool, attributes: Bool, report: () -> Void = {}) {
        if charactersChanged {
            characterRevision += 1
            if ownedStorageEdits == 0 || draggedRange != nil || pendingDrag != nil { followEdit(range, delta: delta) }
        }
        if ownedStorageEdits == 0 { refreshExternalEdit() }
        if charactersChanged || attributes { alignParagraphs(around: range) }
        report()
        guard charactersChanged else { return }
        let checks = isContinuousSpellCheckingEnabled || isGrammarCheckingEnabled || lines.hasFlags
        if checks {
            lines.hasFlags = loom_checking_record(lines.session, false, true, range.checking, delta, length)
        } else if length == 0, let id = lines.editor?.id {
            lines.hasFlags = loom_checking_record(id, false, false, range.checking, delta, 0)
        }
    }

    private func followEdit(_ range: NSRange, delta: Int) {
        let none = NSRange(location: NSNotFound, length: 0)
        let positions = LoomEditorPositions(anchor: anchor, head: head, caret: dropCaretIndex ?? -1, press: pendingDrag?.index ?? 0,
                                           marked: markedRange.checking, saved: (composition?.selection ?? none).checking,
                                           dragged: (draggedRange ?? none).checking, pending: (pendingDrag?.range ?? none).checking, replacement: range.checking)
        let next = loom_editor_follow(positions, delta, length, composition?.text.length ?? -1, ownedStorageEdits == 0)
        if draggedRange != nil {
            draggedRange = next.dragged.location == NSNotFound ? nil : NSRange(next.dragged)
            if draggedRange == nil { endDrag() }
        }
        if let pending = pendingDrag {
            pendingDrag = next.pending.location == NSNotFound ? nil : (pending.event, NSRange(next.pending), next.press)
        }
        guard ownedStorageEdits == 0 else { return }
        breakUndoCoalescing()
        history.removeActions(of: self)
        (anchor, head) = (next.anchor, next.head)
        if let original = composition {
            markedRange = NSRange(next.marked)
            if markedRange.location == NSNotFound {
                composition = nil
                compositionWasReplaced = true
            } else {
                let text = NSMutableAttributedString(attributedString: original.text)
                text.replaceExactly(in: NSRange(next.replacement), with: lines.text.attributedSubstring(from: range))
                composition?.text = text
                composition?.selection = NSRange(next.saved)
            }
        }
        if dropCaretIndex != nil { dropCaretIndex = next.caret }
        upstreamIndex = nil
        verticalGoal = nil
    }

    private func refreshExternalEdit() {
        paintIsCurrent = false
        needsFullRedraw = true
        guard !externalRefreshPending else { return }
        externalRefreshPending = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.externalRefreshPending = false
            self.discardReplacedComposition()
            self.reportAttachmentFrames()
            self.refresh()
        }
    }

    func alignParagraphs(around range: NSRange) {
        guard alignsParagraphsByWritingDirection else { return }
        mutateText { lines.alignParagraphs(around: range, interfaceRightToLeft: interfaceRightToLeft) }
    }

    func applyInterfaceAlignment() {
        guard alignsParagraphsByWritingDirection else { return }
        typingAttributes = lines.aligned(typingAttributes, toRight: interfaceRightToLeft)
        defaultAttributes = lines.aligned(defaultAttributes, toRight: interfaceRightToLeft)
        alignParagraphs(around: NSRange(location: 0, length: length))
        refresh()
    }
}
