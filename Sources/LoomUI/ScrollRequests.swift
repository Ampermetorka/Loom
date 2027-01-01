import Foundation
import LoomCore
import LoomGeometry

extension LoomScrollRequest {
    static let installed: Void = {
        for (name, parse) in actions {
            LoomStandardLibrary.pluginActions[name] = { args, call in
                guard let request = parse(args) else { return }
                #if os(macOS)
                    if let page = call.origin as? LoomMacPageView { return page.requestScroll(request) }
                #endif
                (call.origin as? LoomView)?.requestScroll(request)
            }
        }
    }()
}

extension LoomView {
    func requestScroll(_ request: LoomScrollRequest) { scrollRequests.append(request); loomRuntimeNeedsFlush(runtime) }

    func performScrollRequests() {
        guard !scrollRequests.isEmpty else { return }
        let requests = scrollRequests; scrollRequests.removeAll()
        guard let page = rustPage, page.isLive else {
            return withSwiftScrollSync { updateNow(); requests.forEach(performScroll) }
        }
        updateNow()
        for request in requests where !page.enqueue(request) { withSwiftScrollSync { performScroll(request) } }
        page.sync(.scroll)
        page.flushPendingSync()
    }

    private func performScroll(_ request: LoomScrollRequest) {
        guard request.resolveTarget(in: runtime, find: { element(id: $0) }, onRealized: { _ in updateNow() }) != nil,
              let destination = request.destination(in: runtime) else { return }
        scrollAxis(destination.scroll, to: destination.offset, animated: request.animated)
        if destination.sticksToBottom { destination.scroll.sticksToBottom = true }
    }

    func scrollAxis(_ scroll: Element, to offset: CGFloat, animated: Bool) {
        if scroll.kind == .hscroll {
            let current = scroll.scrollPosition, target = scroll.clampedScrollOffset(offset)
            if !rustScrollSurface, !scroll.isPager, animated, target != current { scroll.revealAnimationFrom = visualScrollOffset(of: scroll).x }
            self.scroll(scroll, byX: target - current)
        } else { self.scroll(scroll, toOffset: offset, animated: animated) }
    }
}
