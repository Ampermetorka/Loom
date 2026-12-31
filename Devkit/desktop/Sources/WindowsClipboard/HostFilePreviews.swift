#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostFilePreviews: PlatformFilePreviews {
    private static let ends = HostReplies<Bool>()
    private let workspace: PlatformWorkspace
    private let window: () -> UInt64

    init(workspace: PlatformWorkspace, window: @escaping () -> UInt64) { (self.workspace, self.window) = (workspace, window) }

    func show(_ preview: @escaping () -> PlatformFilePreview?) {
        WindowsPlatform.onMain { [workspace, window] in
            guard let preview = preview() else { return }
            let id = Self.ends.add { isRefused in isRefused ? preview.showInFolder(workspace) : preview.closed() }
            loom_file_preview_show(id, window(), preview.file.absoluteString, preview.title.replacingOccurrences(of: "\0", with: "", options: .literal)) { id, isRefused in
                WindowsPlatform.onMain { HostFilePreviews.ends.answer(id, isRefused) }
            }
        }
    }

    func hide() { WindowsPlatform.onMain { loom_file_preview_hide() } }
}
#endif
