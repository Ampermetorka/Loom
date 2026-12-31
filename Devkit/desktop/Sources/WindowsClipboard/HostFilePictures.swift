#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

private func image(_ picture: LoomShellPicture, scale: CGFloat = 1) -> PlatformImage? {
    let count = Int(picture.width) * Int(picture.height) * 4
    var bytes = [UInt8](repeating: 0, count: count)
    guard count > 0, loom_copy_picture(&bytes, count) else { return nil }
    return PlatformImage(width: Int(picture.width), height: Int(picture.height), scale: scale, pixels: PlatformPixels(premultipliedRGBA: Data(bytes)))
}

final class HostFileIcons: WindowsFileIconShell {
    private let system = WindowsWorkspace.systemFileIcons()

    func isLocalDirectory(at path: String) -> Bool? { system?.isLocalDirectory(at: path) }

    func systemIconIndex(for item: WindowsIconItem) -> Int32? { system?.systemIconIndex(for: item) }

    func association(forExtension ext: String) -> WindowsIconAssociation? { system?.association(forExtension: ext) }

    func defaultIcon(forProgID id: String) -> String? { system?.defaultIcon(forProgID: id) }

    func expandEnvironmentStrings(_ path: String) -> String? { system?.expandEnvironmentStrings(path) }

    func rasters(for source: WindowsIconSource, list: WindowsIconList) -> [PlatformImage] {
        guard case let .systemIndex(index) = source, list.rawValue > 32 else { return system?.rasters(for: source, list: list) ?? [] }
        return image(loom_file_icon_picture(index, UInt32(list.rawValue))).map { [$0] } ?? []
    }
}

final class HostFileThumbnails: DesktopWorkspace {
    private static let replies = HostReplies<PlatformImage?>()

    override func thumbnail(for url: URL, size: CGSize, scale: CGFloat, completion: @escaping (PlatformImage?) -> Void) {
        let id = Self.replies.add { [deliver] picture in deliver { completion(picture) } }
        loom_thumbnail_start(id, url.absoluteString, Double(size.width), Double(size.height), Double(scale)) { id, picture, scale in
            HostFileThumbnails.replies.answer(id, image(picture, scale: CGFloat(scale)))
        }
    }
}
#endif
