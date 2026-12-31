import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
struct LoomStripWheel<Event: LoomInputEvent> {
    private(set) var buffered: [Event] = []
    weak var replaying: Event?
    private weak var strip: Element?
    private var router: LoomBridgeObject?, latched = false
    mutating func target(of event: Event, releasing released: inout [Event], strip find: () -> Element?) -> Element? {
        if router == nil { router = try? LoomBridgeObject(loom_horizontal_open()) }
        guard let id = router?.id else { return nil }
        let p = UInt64(event.eventPhase.rawValue), m = UInt64(event.eventMomentum.rawValue)
        let e = !latched || (p == 0 && m == 0) || !event.eventPhase.isDisjoint(with: [.began, .mayBegin]) ? find() : strip
        let r = loom_horizontal_turn(id, .init(x: event.scrollingDeltaX, y: event.scrollingDeltaY, offset: Double(e?.scrollPosition ?? 0), limit: Double(e?.furthestScrollOffset ?? 0),
            phase: p, momentum: m, precise: event.hasPreciseScrollingDeltas, replayed: event === replaying, present: e != nil, rendered: e?.rendered ?? false, horizontal: e?.style.stripWheel ?? false,
            passes: e?.style.stripPassesWheel ?? false, rtl: e?.rightToLeft ?? false, pager: e?.isPager ?? false))
        if r.reset { released = r.release ? buffered : [] }
        if r.clear { buffered.removeAll() }
        if r.hold { buffered.append(event) }
        (strip, latched) = (r.keep ? e : nil, r.latched)
        return r.target ? e : nil
    }
}
