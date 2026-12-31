#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformWindows

final class HostFileDialogs: WindowsFileDialogDriver {
    private final class Session: WindowsFileDialogSession {
        private let id: UInt32
        init(_ id: UInt32) { self.id = id }
        func cancel() { loom_dialog_cancel(id) }
    }

    static let replies = HostReplies<WindowsFileDialogResponse>()
    private let window: () -> UInt64

    init(window: @escaping () -> UInt64 = { 0 }) { self.window = window }

    func present(_ request: WindowsFileDialogRequest, completion: @escaping (WindowsFileDialogResponse) -> Void) -> WindowsFileDialogSession? {
        let id = Self.replies.add(completion)
        let filters = request.filters.flatMap { [$0.name, $0.pattern] }.joined(separator: "\n")
        let started = loom_dialog_show(id, request.mode == .save, request.ownerWindowHandle ?? window(), request.options.rawValue, request.title ?? "",
                                       request.okButtonLabel ?? "", request.initialDirectory ?? "", request.fileName ?? "",
                                       request.defaultExtension ?? "", filters) { id, kind, text in
            let response: WindowsFileDialogResponse
            switch kind {
            case 1: response = .chosen(String(cString: text).split(separator: "\n").map(String.init))
            case 2: response = .cancelled
            default: response = .failed
            }
            HostFileDialogs.replies.answer(id, response)
        }
        if !started { Self.replies.remove(id) }
        return started ? Session(id) : nil
    }
}
#endif
