import Foundation

struct LoomHostedDocumentCycle {
    struct Pass: Equatable {
        let laysOut: Bool
        let renders: Bool
    }

    private(set) var isCommitted = false
    private(set) var isScheduled = false
    private(set) var isUpdating = false
    private(set) var intrinsicSize = CGSize.zero
    private var laidOutSize: CGSize?
    private var measuredWidth: CGFloat?

    static func fitted(_ size: CGSize) -> CGSize {
        CGSize(width: size.width.isFinite ? ceil(size.width) : 0, height: size.height.isFinite ? ceil(size.height) : 0)
    }

    mutating func schedule() -> Bool {
        guard !isScheduled else { return false }
        isScheduled = true
        return isCommitted && !isUpdating
    }

    func needsUpdate(for size: CGSize, sizesToFit: Bool) -> Bool {
        !isUpdating && !sizesToFit && isCommitted && laidOutSize != size
    }

    mutating func begin(force: Bool) -> Bool {
        isUpdating = true
        isScheduled = false
        return force || !isCommitted
    }

    mutating func measures(width: CGFloat?, changed: Bool) -> Bool {
        defer { measuredWidth = width }
        return changed || measuredWidth != width
    }

    mutating func pass(force: Bool, needsLayout: Bool, removes: Bool, size: CGSize, contentFrame: CGRect, animation: Double) -> Pass {
        let laysOut = force || needsLayout || laidOutSize != size || contentFrame != CGRect(origin: .zero, size: size)
        if laysOut { laidOutSize = size }
        return Pass(laysOut: laysOut, renders: laysOut || removes || animation > 0)
    }

    mutating func commit(measured: CGSize) -> Bool {
        isCommitted = true
        defer { intrinsicSize = measured }
        return intrinsicSize != measured
    }

    mutating func end() {
        isUpdating = false
    }
}
