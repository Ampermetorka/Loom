#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

final class HostFilePreviews: WindowsFilePreviewBus {
    #if os(Windows)
    private static let replies = HostReplies<Bool>()
    private static let nativeObservers: HostEventObservers<Bool> = HostEventObservers(
        start: {
            _ = loom_file_preview_observe { visible in
                WindowsPlatform.onMain { HostFilePreviews.nativeObservers.notify(visible) }
            }
        },
        stop: { loom_file_preview_stop() }
    )
    #endif

    private let showHandler: (UInt64, String, String, @escaping (Bool) -> Void) -> Void
    private let hideHandler: () -> Void
    private let observers: HostEventObservers<Bool>
    private let window: () -> UInt64

    init(window: @escaping () -> UInt64 = { 0 }) {
        self.window = window
        #if os(Windows)
        observers = Self.nativeObservers
        showHandler = { owner, path, title, reply in
            loom_file_preview_show(Self.replies.add(reply), owner, path, title) { id, shown in
                WindowsPlatform.onMain { HostFilePreviews.replies.answer(id, shown) }
            }
        }
        hideHandler = { loom_file_preview_hide() }
        #else
        observers = HostEventObservers()
        showHandler = { _, _, _, reply in reply(false) }
        hideHandler = {}
        #endif
    }

    init(
        show: @escaping (UInt64, String, String, @escaping (Bool) -> Void) -> Void,
        hide: @escaping () -> Void,
        start: @escaping (@escaping (Bool) -> Void) -> Void,
        stop: @escaping () -> Void,
        window: @escaping () -> UInt64 = { 0 }
    ) {
        var notify: ((Bool) -> Void)?
        let observers = HostEventObservers<Bool>(start: { start { notify?($0) } }, stop: stop)
        notify = { [weak observers] isVisible in observers?.notify(isVisible) }
        showHandler = show
        hideHandler = hide
        self.observers = observers
        self.window = window
    }

    func showPreview(path: String, title: String, reply: @escaping (Bool) -> Void) {
        showHandler(window(), path, title, reply)
    }

    func hidePreview() {
        hideHandler()
    }

    func observePreviewer(_ isVisible: @escaping (Bool) -> Void) -> PlatformObservation {
        observers.add(isVisible)
    }
}
#endif
