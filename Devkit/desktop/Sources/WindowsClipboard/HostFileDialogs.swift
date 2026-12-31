#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows
import ucrt

final class HostFileDialogs: OpenPanelPhotoPicker {
    static let replies = HostReplies<(UInt32, String)>()
    let choosesFoldersWithFiles = false
    private let panels: DesktopFilePanelRegistry
    private let window: () -> UInt64

    init(window: @escaping () -> UInt64 = { 0 }, deliver: @escaping (@escaping () -> Void) -> Void = WindowsPlatform.onMain) {
        self.window = window
        panels = DesktopFilePanelRegistry(deliver: deliver, observeParentClose: { ($0 as? WindowsParentWindow)?.observeClose($1) })
    }

    func isOpen(over window: AnyObject) -> Bool { panels.isOpen(over: window) }
    func mimeType(forExtension ext: String) -> String? { lookup(ext, isExtension: true) }
    func filenameExtension(forMIMEType type: String) -> String? { lookup(type, isExtension: false) }

    func open(_ request: PlatformOpenPanelRequest, host: PlatformPanelHost, willPresent: ((PlatformPanel) -> Void)?,
              completion: @escaping (PlatformPanelResult<[URL]>) -> Void) -> PlatformPanel {
        panels.present(host: host, willPresent: willPresent, completion: completion) { panel in
            show(save: false, over: host, title: request.message, button: request.prompt, folder: request.directoryURL, name: "",
                 extensions: request.allowedFileExtensions, types: request.allowedContentTypeIdentifiers ?? [],
                 files: request.canChooseFiles, folders: request.canChooseDirectories, multiple: request.allowsMultipleSelection, panel: panel) { $0 }
        }
    }

    func save(_ request: PlatformSavePanelRequest, host: PlatformPanelHost, willPresent: ((PlatformPanel) -> Void)?,
              completion: @escaping (PlatformPanelResult<URL>) -> Void) -> PlatformPanel {
        panels.present(host: host, willPresent: willPresent, completion: completion) { panel in
            show(save: true, over: host, title: request.message, button: request.prompt, folder: request.directoryURL,
                 name: request.nameFieldStringValue, extensions: request.allowedFileExtensions, panel: panel) { $0.first }
        }
    }

    private func show<Value>(save: Bool, over host: PlatformPanelHost, title: String?, button: String?, folder: URL?, name: String,
                             extensions: [String]?, types: [String] = [], files: Bool = true, folders: Bool = false,
                             multiple: Bool = false, panel: DesktopFilePanel<Value>,
                             value: @escaping ([URL]) -> Value?) {
        let parent: WindowsParentWindow? = if case let .sheet(window) = host { window as? WindowsParentWindow } else { nil }
        let handle = parent?.windowHandle ?? 0
        let id = Self.replies.add { kind, text in
            switch kind {
            case 1:
                let urls = text.split(separator: "\n").compactMap { URL(string: String($0)) }
                panel.complete(value(urls).map { .chosen($0) } ?? .failed)
            case 2: panel.complete(.cancelled)
            default: panel.complete(.failed)
            }
        }
        func label(_ text: String?) -> String { text.flatMap { $0.utf8.contains(0) ? nil : $0 } ?? "" }
        func list(_ values: [String]) -> String {
            values.map { $0.utf8.contains { $0 == 0 || $0 == 10 } ? "\r" : $0 }.joined(separator: "\n")
        }
        let started = list(extensions ?? []).withCString { allowed in
            loom_dialog_show(id, save, handle == 0 ? window() : handle, files, folders, multiple,
                             label(title), label(button), folder?.absoluteString ?? "", name.replacingOccurrences(of: "\0", with: "_", options: .literal),
                             extensions == nil ? nil : allowed, list(types)) { id, kind, text in
                HostFileDialogs.replies.answer(id, (kind, String(cString: text)))
            }
        }
        if started {
            panel.setCancelHandler { loom_dialog_cancel(id) }
        } else {
            Self.replies.answer(id, (3, ""))
        }
    }

    private func lookup(_ text: String, isExtension: Bool) -> String? {
        guard !text.utf8.contains(0), let value = loom_file_association(text, isExtension, { ucrt._strdup($0) }) else { return nil }
        defer { ucrt.free(value) }
        return String(cString: value)
    }
}
#endif
