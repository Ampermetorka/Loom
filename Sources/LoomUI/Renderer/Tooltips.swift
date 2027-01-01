import Foundation
import LoomCore
import LoomUI

final class Tooltips {
    static let delay = 1.0
    static let duration = 10.0

    private let clock: Clock
    private var pageTip: (id: UInt64, text: String)?
    private weak var target: AnyObject?
    private(set) var pointer: CGPoint?
    private var point: CGPoint?
    private var cancel: (() -> Void)?
    private(set) var shown = false
    var isAimed: Bool { target != nil }

    init(_ clock: Clock) { self.clock = clock }

    func aim(at target: AnyObject?, _ p: CGPoint?, tip: (UInt64, String)? = nil) {
        let same = target === self.target && pageTip?.id == tip?.0, rests = p == pointer
        (pointer, pageTip) = (p, tip)
        if target != nil, same, rests || shown || cancel == nil { return }
        point = p
        let ready = shown
        dismiss()
        self.target = target
        guard target != nil else { return }
        if ready { return show() }
        cancel = clock.schedule(Self.delay) { [weak self] in self?.show() }
    }

    func dismiss() {
        cancel?()
        cancel = nil
        shown = false
    }

    private func show() {
        shown = true
        cancel = clock.schedule(Self.duration) { [weak self] in self?.dismiss() }
    }

    func current() -> (text: String, at: CGPoint)? {
        guard shown, let point else { return nil }
        if let pageTip, target != nil { return (pageTip.text, point) }
        return (target as? LoomHostTooltips).map { $0.text() }.flatMap { $0.isEmpty ? nil : ($0, point) }
    }
}
