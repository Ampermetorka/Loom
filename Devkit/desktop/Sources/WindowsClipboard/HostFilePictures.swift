#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

func shellImage(_ picture: LoomShellPicture, scale: CGFloat = 1) -> PlatformImage? {
    let count = Int(picture.width) * Int(picture.height) * 4
    var bytes = [UInt8](repeating: 0, count: count)
    guard count > 0, loom_copy_picture(&bytes, count) else { return nil }
    return PlatformImage(width: Int(picture.width), height: Int(picture.height), scale: scale, pixels: PlatformPixels(premultipliedRGBA: Data(bytes)))
}

final class HostFileThumbnails: DesktopWorkspace {
    private static let replies = HostReplies<PlatformImage?>()

    override func thumbnail(for url: URL, size: CGSize, scale: CGFloat, completion: @escaping (PlatformImage?) -> Void) {
        let id = Self.replies.add { [deliver] picture in deliver { completion(picture) } }
        loom_thumbnail_start(id, url.absoluteString, Double(size.width), Double(size.height), Double(scale)) { id, picture, scale in
            HostFileThumbnails.replies.answer(id, shellImage(picture, scale: CGFloat(scale)))
        }
    }
}
#endif
