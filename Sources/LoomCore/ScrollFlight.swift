import CLoomBridge
import Foundation

package extension LoomRustSession {
    func ownsScroll(_ scroll: Element) -> Bool {
        guard let id = scroll.scrollInstance else { return false }
        if let page = scroll.hostedScrollPage { return handle?.id == page }
        return projectedElement(instance: id) === scroll
    }

    func scrollOrder(_ scroll: Element, from old: CGFloat, presented: CGFloat, to target: CGFloat, animated: Bool, duration: Double, timing: LoomTiming?, reduced: Bool = false, relative: Bool = false, row: LoomHeldRow? = nil, layer: Bool = false) -> LoomScrollDecision {
        guard let handle, let owner = scroll.scrollInstance, ownsScroll(scroll) else { return LoomScrollDecision() }
        var order = LoomScrollOrder()
        (order.page, order.owner, order.old, order.presented, order.target) = (handle.id, owner, old, presented, target)
        (order.viewport, order.limit, order.over) = (scroll.frame.height, scroll.maxScrollOffset, row == nil ? scroll.overscrollY : 0)
        (order.animated, order.duration, order.reduced, order.relative, order.layer) = (animated, duration, reduced, relative, layer)
        if let timing {
            let curve = LoomTimingCurve(timing)
            (order.timed, order.x1, order.y1, order.x2, order.y2) = (true, curve.x1, curve.y1, curve.x2, curve.y2)
        }
        let key = row.map { LoomRustPacket($0.key).bytes } ?? []
        order.rowOffset = Double(row?.offset ?? 0)
        return loom_scroll_decision(order, key, key.count)
    }

    var pageTime: Double { windowClock?.now() ?? LoomHostClock.now }

    func scrollFlight(_ scroll: Element) -> (shown: CGFloat, goal: CGFloat, remaining: Double)? {
        guard ownsScroll(scroll), let id = scroll.scrollInstance, var place = handle?.observe([.string("scrollOffsets"), .int(Int(truncatingIfNeeded: id))]),
              place.double() != nil, let shown = place.double(), let goal = place.double(), let end = place.double() else { return nil }
        return (CGFloat(shown), CGFloat(goal), max(0, end - pageTime))
    }
}

package protocol LoomScrollSurface: AnyObject { func advanceScroll(at time: Double) -> Bool }

package final class LoomScrollReplies {
    package final class Entry {
        package weak var scroll: Element?
        package let ticket: LoomScrollTicket
        fileprivate(set) package var landed: Bool?
        fileprivate var callbacks: [(Bool) -> Void] = []

        fileprivate init(_ scroll: Element, _ ticket: LoomScrollTicket) { (self.scroll, self.ticket) = (scroll, ticket) }

        fileprivate func matches(_ number: UInt64, on page: UInt64?) -> Bool { ticket.number == number && ticket.page == page }
        package func finish(_ landed: Bool) {
            let pending = callbacks
            callbacks.removeAll()
            for reply in pending { reply(landed) }
        }
    }

    package init() {}
    package private(set) var entries: [Entry] = []
    package func entry(_ element: Element) -> Entry? { entries.first { $0.scroll === element } }

    package func listen(_ element: Element, _ ticket: LoomScrollTicket, _ reply: ((Bool) -> Void)?) -> Entry {
        let entry = Entry(element, ticket)
        if let reply { entry.callbacks.append(reply) }
        entries.append(entry)
        return entry
    }

    package func join(_ ticket: LoomScrollTicket, _ reply: ((Bool) -> Void)?) {
        guard let reply else { return }
        guard let entry = entries.first(where: { $0.matches(ticket.number, on: ticket.page) }) else { return reply(false) }
        entry.callbacks.append(reply)
    }

    package func take(_ ticket: LoomScrollTicket) -> Entry? {
        guard ticket.number != 0, let index = entries.firstIndex(where: { $0.matches(ticket.number, on: ticket.page) }) else { return nil }
        return entries.remove(at: index)
    }

    package func end(_ number: UInt64, on page: UInt64?, landed: Bool) -> Bool {
        guard let entry = entries.first(where: { $0.matches(number, on: page) }) else { return false }
        entry.landed = landed
        return true
    }

    package func finish(landed: Bool) {
        for entry in entries where entry.landed == landed { take(entry.ticket)?.finish(landed) }
    }

    package func detach() -> [Entry] {
        defer { entries.removeAll() }
        return entries
    }
}
