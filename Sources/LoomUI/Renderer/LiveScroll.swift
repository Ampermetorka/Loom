import CLoomHost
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
        let seconds = precise ? scrollRouter.gestureTimeout : Self.wheelRest
        guard !clockHoldsTimers else {
            cancelLiveEnd = clock.schedule(seconds) { [weak self] in self?.liveScrollRests = true }
            return
        }
        let end = DispatchWorkItem { [weak self] in
            guard let self else { return }
            RenderWindows.holding(frameRoot ?? self).perform { self.endLiveScroll() }
        }
        DispatchQueue.global().asyncAfter(deadline: .now() + seconds) {
            guard !end.isCancelled else { return }
            DispatchQueue.main.async(execute: end)
            loom_host_signal()
        }
        cancelLiveEnd = { end.cancel() }
    }

    func endLiveScroll() {
        cancelLiveEnd()
        liveScrollRests = false
        guard let e = documentLiveScroll else { return }
        documentLiveScroll = nil
        liveScrolled(e, started: false)
    }
}
