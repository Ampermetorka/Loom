import Foundation
import LoomCore

extension Screen: DocumentEventHost {
    public var documentEventTime: Double { clock.now }

    public func updateNow() {
        layoutChanges()
        requestHostFrame(178)
    }

    func scrollLive(on e: Element, precise: Bool) {
        if documentLiveScroll !== e || liveScrollIsGesture != precise {
            endLiveScroll()
            liveScrollIsGesture = precise
            documentLiveScroll = e
            liveScrolled(e, started: true)
        }
        cancelLiveEnd()
        cancelLiveEnd = clock.schedule(precise ? scrollRouter.gestureTimeout : Self.wheelRest) { [weak self] in self?.liveScrollRests = true }
    }

    func endLiveScroll() {
        cancelLiveEnd()
        liveScrollRests = false
        guard let e = documentLiveScroll else { return }
        documentLiveScroll = nil
        liveScrolled(e, started: false)
    }
}
