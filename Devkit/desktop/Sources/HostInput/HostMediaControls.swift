#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import PlatformServices

public final class HostMediaControls: PlatformMediaControls {
    private static let lock = NSRecursiveLock()
    private static var controls: [UInt32: HostMediaControls] = [:]

    private let connection: UInt32
    private let deliver: (@escaping () -> Void) -> Void
    private let handlers = PlatformMediaCommandHandlers()
    private var cover: PlatformImage?

    package init(connection: UInt32 = 0, deliver: @escaping (@escaping () -> Void) -> Void) { (self.connection, self.deliver) = (connection, deliver) }

    public static func connect(deliver: @escaping (@escaping () -> Void) -> Void) -> HostMediaControls? {
        lock.withLock {
            let connection = loom_player_connect { event in
                HostMediaControls.lock.withLock { HostMediaControls.controls[event.connection] }?.receive(event)
            }
            guard connection != 0 else { return nil }
            let item = controls[connection] ?? HostMediaControls(connection: connection, deliver: deliver)
            controls[connection] = item
            return item
        }
    }

    package static func shutdown() {
        loom_player_withdraw(UInt32.max)
        lock.withLock { controls = [:] }
    }

    public func publish(_ item: PlatformNowPlaying?) {
        guard let item else {
            Self.lock.withLock { cover = nil }
            if connection != 0 { loom_player_withdraw(connection) }
            return
        }
        let picture: (fresh: Bool, width: UInt32, height: UInt32, pixels: [UInt8]) = Self.lock.withLock {
            guard item.artwork != cover else { return (false, 0, 0, []) }
            cover = item.artwork
            guard let artwork = item.artwork, artwork.width > 0, artwork.height > 0, max(artwork.width, artwork.height) <= 4096,
                  artwork.width <= 4 * 1024 * 1024 / artwork.height, let pixels = artwork.pixels?.premultipliedRGBA else { return (true, 0, 0, []) }
            return (true, UInt32(artwork.width), UInt32(artwork.height), [UInt8](pixels))
        }
        guard connection != 0 else { return }
        let title = [UInt8](item.title.utf8)
        let artist = item.artist.map { [UInt8]($0.utf8) } ?? []
        let identity: [UInt8] = item.trackIdentity.map {
            let u = $0.uuid
            return [u.0, u.1, u.2, u.3, u.4, u.5, u.6, u.7, u.8, u.9, u.10, u.11, u.12, u.13, u.14, u.15]
        } ?? []
        let kind: LoomPlayerKind = item.kind == .video ? .video : .audio
        let state: LoomPlayerState = switch item.state {
        case .playing: .playing
        case .paused: .paused
        case .stopped: .stopped
        }
        _ = loom_player_post(connection, title, title.count, item.artist != nil, artist, artist.count, kind, state,
                             item.duration, item.elapsed, item.rate, item.trackIdentity != nil, identity, identity.count,
                             picture.fresh, picture.width, picture.height, picture.pixels, picture.pixels.count)
    }

    public func setAvailable(_ commands: PlatformMediaCommands) {
        guard connection != 0 else { return }
        _ = loom_player_set_available(connection, commands.contains(.nextTrack), commands.contains(.previousTrack), commands.contains(.seek))
    }

    public func observeCommands(_ handler: @escaping (PlatformMediaCommand) -> Bool) -> PlatformObservation { handlers.add(handler) }

    package func receive(_ event: LoomPlayerEvent) {
        if event.kind == .lost {
            Self.lock.withLock {
                cover = nil
                Self.controls[connection] = nil
            }
            return
        }
        let command: PlatformMediaCommand? = switch event.kind {
        case .play: .play
        case .pause: .pause
        case .togglePlayPause: .togglePlayPause
        case .nextTrack: .nextTrack
        case .previousTrack: .previousTrack
        case .seek: .seek(event.seconds)
        case .lost: nil
        }
        if let command { deliver { _ = self.handlers.send(command) } }
    }
}
#endif
