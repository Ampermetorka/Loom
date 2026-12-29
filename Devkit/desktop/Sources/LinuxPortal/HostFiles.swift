import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

final class HostFiles {
    private static let folders = dataFolders().joined(separator: "\n")

    static func dataFolders(_ environment: [String: String] = ProcessInfo.processInfo.environment, home: String = NSHomeDirectory()) -> [String] {
        let user = environment["XDG_DATA_HOME"] ?? ""
        let shared = (environment["XDG_DATA_DIRS"] ?? "").split(separator: ":").filter { $0.hasPrefix("/") }.map(String.init)
        return [user.hasPrefix("/") ? user : home + "/.local/share"] + (shared.isEmpty ? ["/usr/local/share", "/usr/share"] : shared)
    }

    static func answer(_ length: Int) -> [UInt8] {
        var bytes = [UInt8](repeating: 0, count: length)
        return loom_file_picture_copy(&bytes, length) ? bytes : []
    }

    static func mimeType(forFileName name: String) -> String? {
        let type = answer(loom_file_type(name, folders))
        return type.isEmpty ? nil : String(decoding: type, as: UTF8.self)
    }

    static func icons(named name: String) -> [LinuxThemeIcon] {
        let fields = answer(loom_file_icons(name, folders, NSHomeDirectory())).split(separator: 0).map { String(decoding: $0, as: UTF8.self) }
        return stride(from: 0, to: fields.count - 2, by: 3).compactMap { index in
            guard let low = Int(fields[index + 1]), let high = Int(fields[index + 2]) else { return nil }
            return LinuxThemeIcon(identifier: fields[index], pixels: low...high)
        }
    }

    static func picture(at path: String, pixels: Int) -> LinuxThumbnailPicture? {
        let picture = loom_file_picture(path, UInt32(clamping: pixels))
        let count = Int(picture.width) * Int(picture.height) * 4
        var bytes = [UInt8](repeating: 0, count: count + Int(picture.uri) + Int(picture.modified))
        guard count > 0, loom_file_picture_copy(&bytes, bytes.count) else { return nil }
        let text = { (range: Range<Int>) in range.isEmpty ? nil : String(decoding: bytes[range], as: UTF8.self) }
        let uri = count..<(count + Int(picture.uri))
        return PlatformImage(width: Int(picture.width), height: Int(picture.height), pixels: PlatformPixels(premultipliedRGBA: Data(bytes[..<count]))).map {
            LinuxThumbnailPicture(image: $0, uri: text(uri), modificationTime: text(uri.upperBound..<bytes.count))
        }
    }
}

final class HostThumbnails {
    private static let lock = NSLock()
    private static let waiting = HostReplies<Void>()

    static func create(_ request: LinuxThumbnailRequest, finished: @escaping () -> Void) -> PlatformObservation {
        create(
            uri: request.uri,
            mimeType: request.mimeType,
            flavor: request.flavor.rawValue,
            waiting: waiting,
            connect: { loom_thumbnails_connect { HostThumbnails.waiting.answer($0, ()) } },
            queue: { loom_thumbnails_queue($0, $1, $2, $3) },
            cancel: { loom_thumbnails_cancel($0) },
            finished: finished
        )
    }

    static func create(
        uri: String,
        mimeType: String,
        flavor: String,
        waiting: HostReplies<Void>,
        connect: () -> Bool,
        queue: (UInt32, String, String, String) -> Bool,
        cancel: @escaping (UInt32) -> Void,
        finished: @escaping () -> Void
    ) -> PlatformObservation {
        let id = lock.withLock { () -> UInt32? in
            guard connect() else { return nil }
            return waiting.add { finished() }
        }
        guard let id else {
            finished()
            return PlatformBlockObservation {}
        }
        if !queue(id, uri, mimeType, flavor) { waiting.answer(id, ()) }
        return PlatformBlockObservation {
            if waiting.remove(id) != nil { cancel(id) }
        }
    }
}

extension HostPortalBus: LinuxFileIconBus, LinuxThumbnailBus {
    public func mimeType(forFileName name: String) -> String? { HostFiles.mimeType(forFileName: name) }
    public func icons(named name: String) -> [LinuxThemeIcon] { HostFiles.icons(named: name) }
    public func loadIcon(_ icon: LinuxThemeIcon, pixels: Int) -> PlatformImage? { HostFiles.picture(at: icon.identifier, pixels: icon.identifier.hasSuffix(".svg") ? pixels : 1024)?.image }
    public func decodeThumbnail(at path: String, maximumPixels: Int) -> LinuxThumbnailPicture? { HostFiles.picture(at: path, pixels: maximumPixels) }
    public func createThumbnail(_ request: LinuxThumbnailRequest, finished: @escaping () -> Void) -> PlatformObservation { HostThumbnails.create(request, finished: finished) }
}
