import CLoomBridge
import Foundation
import LoomCore

extension LoomTextEditor {
    public func select(_ range: NSRange) {
        unmark()
        setSelection(clamp(range), user: true)
    }

    public var caretIsUpstream: Bool { isUpstream(at: head) && lines.places(NSRange(location: head, length: 0), upstream: true).isSoftStart }

    private func isUpstream(at index: Int) -> Bool { upstreamIndex == index && head == index }

    var pose: LoomEditorPose {
        .init(anchor: anchor, head: head, isUpstream: isUpstream(at: head), hasGoal: verticalGoal != nil,
              x: TextEditorPacket.finite(verticalGoal?.x ?? 0), y: TextEditorPacket.finite(verticalGoal?.y ?? 0))
    }

    func movement(for name: String) -> LoomEditorPose? {
        let height = view.map { $0.bounds.intersection($0.visibleRect).height } ?? viewport?.height ?? 0
        return lines.target(name, from: pose, height: height)
    }

    func move(to pose: LoomEditorPose) {
        let current = selection
        upstreamIndex = pose.isUpstream ? pose.head : nil
        (anchor, head) = (pose.anchor, pose.head)
        finishSelection(from: current, user: true)
        verticalGoal = pose.hasGoal ? CGPoint(x: pose.x, y: pose.y) : nil
    }

    func moveHead(to index: Int, extending: Bool, upstream: Bool = false) {
        let head = min(max(0, index), length)
        move(to: .init(anchor: extending ? anchor : head, head: head, isUpstream: upstream, hasGoal: false, x: 0, y: 0))
    }

    func setSelection(_ range: NSRange, user: Bool) {
        upstreamIndex = nil
        let current = selection
        anchor = range.location
        head = NSMaxRange(range)
        finishSelection(from: current, user: user)
    }

    private func finishSelection(from current: NSRange, user: Bool) {
        if user { applySelectionFilter(from: current) }
        verticalGoal = nil
        if user {
            breakUndoCoalescing()
            updateTypingAttributes()
        }
        selectionDidChange()
    }

    func applySelectionFilter(from current: NSRange) {
        guard let selectionFilter, composition == nil else { return }
        let proposed = selection
        let filtered = clamp(selectionFilter(proposed, current))
        guard filtered != proposed else { return }
        let reversed = head < anchor
        anchor = reversed ? NSMaxRange(filtered) : filtered.location
        head = reversed ? filtered.location : NSMaxRange(filtered)
    }

    func paragraphRange(at index: Int) -> NSRange {
        let text = characters
        guard text.length > 0 else { return NSRange(location: 0, length: 0) }
        return text.paragraphRange(for: NSRange(location: min(index, text.length), length: 0))
    }

    func wordRange(at index: Int) -> NSRange {
        guard length > 0 else { return NSRange(location: 0, length: 0) }
        return lines.word(at: min(index, length - 1))
    }

    private func shown(_ rect: CGRect) -> CGRect { rect.offsetBy(dx: textInset.width, dy: textOriginY) }

    public func caretRect(at index: Int) -> CGRect {
        shown(lines.caret(at: min(max(0, index), length), upstream: isUpstream(at: index)))
    }

    func hit(_ point: CGPoint) -> LoomEditorHit { lines.hit(CGPoint(x: point.x - textInset.width, y: point.y - textOriginY)) }

    public func index(at point: CGPoint) -> Int { hit(point).index }

    public func rect(for proposedRange: NSRange) -> (rect: CGRect, range: NSRange)? {
        guard proposedRange.location != NSNotFound else { return nil }
        let range = clamp(proposedRange)
        if range.length == 0 { return (caretRect(at: range.location), range) }
        guard let first = lines.places(range).segments.first else {
            return (caretRect(at: range.location), NSRange(location: range.location, length: 0))
        }
        return (shown(first.box), NSIntersectionRange(first.range, range))
    }

    func accessibilityLines() -> [NSRange] {
        var ranges = lines.rows.map(\.row)
        if ranges.isEmpty || lines.endsWithBreak { ranges.append(NSRange(location: length, length: 0)) }
        return ranges
    }

    public func accessibilityRange(at point: CGPoint) -> NSRange {
        guard length > 0 else { return NSRange(location: 0, length: 0) }
        return characters.rangeOfComposedCharacterSequence(at: min(index(at: point), length - 1))
    }

    public func accessibilityRect(for range: NSRange) -> CGRect {
        let clamped = clamp(range)
        let union = lines.places(clamped).segments.reduce(CGRect.null) { $0.union($1.box) }
        return union.isNull ? caretRect(at: clamped.location) : shown(union)
    }

    func selectionRects() -> [CGRect] { selection.length > 0 ? lines.places(selection).bands.map(shown) : [] }

    func pointInSelection(_ point: CGPoint) -> Bool { selectionRects().contains { $0.contains(point) } }
}
