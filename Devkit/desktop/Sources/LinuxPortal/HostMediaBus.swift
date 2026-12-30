import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostMediaBus: MprisBus {
    public let supportsArtwork = true

    private static let lock = NSRecursiveLock()
    private static let calls = DispatchQueue(label: "loom.player")
    private static var buses: [UInt32: HostMediaBus] = [:]
    private static var stopped = false

    private let connection: UInt32
    private let observers = HostEventObservers<MprisEvent>()
    private weak var player: MprisMediaControls?
    private var cover: PlatformImage?

    init(connection: UInt32 = 0) { self.connection = connection }

    public static func connect() -> HostMediaBus? {
        lock.withLock {
            guard !stopped else { return nil }
            let connection = loom_player_connect({ HostMediaBus.bus($0)?.position ?? 0 }, { HostMediaBus.bus($0.connection)?.receive($0) })
            guard connection != 0 else { return nil }
            let bus = buses[connection] ?? HostMediaBus(connection: connection)
            buses[connection] = bus
            return bus
        }
    }

    static func shutdown() {
        calls.sync {
            let connections = lock.withLock {
                defer { (stopped, buses) = (true, [:]) }
                return Array(buses.keys)
            }
            connections.forEach(loom_player_withdraw)
        }
    }

    public func makeControls() -> MprisMediaControls {
        let controls = MprisMediaControls(bus: self)
        Self.lock.withLock { player = controls }
        return controls
    }

    public func observe(_ handler: @escaping (MprisEvent) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    public func export(_ player: MprisPlayer, reply: @escaping (Bool) -> Void) {
        export(player, artwork: nil, reply: reply)
    }

    public func export(_ player: MprisPlayer, artwork: PlatformImage?, reply: @escaping (Bool) -> Void) {
        onQueue { connection in
            let accepted = self.send(player, artwork, connection, loom_player_export)
            HostMainQueue.async { reply(accepted) }
        }
    }

    public func update(_ player: MprisPlayer, changed: Set<MprisProperty>) {
        update(player, artwork: nil, changed: changed)
    }

    public func update(_ player: MprisPlayer, artwork: PlatformImage?, changed: Set<MprisProperty>) {
        onQueue { _ = self.send(player, artwork, $0, loom_player_update) }
    }

    public func seeked(to position: Int64) { onQueue { loom_player_seeked($0, position) } }

    public func withdraw() {
        onQueue {
            self.cover = nil
            loom_player_withdraw($0)
        }
    }

    private static func bus(_ connection: UInt32) -> HostMediaBus? { lock.withLock { buses[connection] } }

    private var position: Int64 { Self.lock.withLock { player }?.position ?? 0 }

    private func onQueue(_ work: @escaping (UInt32) -> Void) {
        Self.calls.async { [connection] in work(Self.lock.withLock { Self.stopped } ? 0 : connection) }
    }

    private func send(_ player: MprisPlayer, _ artwork: PlatformImage?, _ connection: UInt32, _ call: @convention(c) (UInt32, LoomPlayerContent) -> Bool) -> Bool {
        let metadata = player.metadata, picture = picture(of: artwork)
        func post(_ artists: [LoomPlayerArtist]) -> Bool {
            if artists.count < metadata.artists.count {
                return metadata.artists[artists.count].withCString { post(artists + [LoomPlayerArtist(name: $0)]) }
            }
            return loom_player_post(call, connection, player.status.rawValue, metadata.trackID, metadata.title, artists, artists.count,
                                    picture.fresh, picture.width, picture.height, picture.pixels, picture.pixels.count,
                                    player.rate, metadata.length ?? -1, player.canGoNext, player.canGoPrevious, player.canSeek)
        }
        let accepted = post([])
        if !accepted { cover = nil }
        return accepted
    }

    func picture(of artwork: PlatformImage?) -> (fresh: Bool, width: UInt32, height: UInt32, pixels: [UInt8]) {
        guard artwork != cover else { return (false, 0, 0, []) }
        cover = artwork
        guard let artwork, let (width, height, pixels) = Self.pixels(artwork) else { return (true, 0, 0, []) }
        return (true, UInt32(width), UInt32(height), [UInt8](pixels.premultipliedRGBA))
    }

    private static func pixels(_ image: PlatformImage) -> (Int, Int, PlatformPixels)? {
        let width = image.width, height = image.height, side = max(width, height)
        guard width > 0, height > 0, side <= 4096, width <= 4 * 1024 * 1024 / height,
              let pixels = image.pixels, pixels.premultipliedRGBA.count == width * height * 4 else { return nil }
        guard side > 512 else { return (width, height, pixels) }
        let smallWidth = max(1, (width * 512 + side / 2) / side), smallHeight = max(1, (height * 512 + side / 2) / side)
        return PlatformImage(width: width, height: height, pixels: pixels)?.pixels(width: smallWidth, height: smallHeight).map { (smallWidth, smallHeight, $0) }
    }

    func receive(_ event: LoomPlayerEvent) {
        let event: MprisEvent = switch event.kind {
        case .play: .play
        case .pause: .pause
        case .playPause: .playPause
        case .stop: .stop
        case .next: .next
        case .previous: .previous
        case .seek: .seek(offset: event.value)
        case .setPosition: .setPosition(trackID: event.track.map { String(cString: $0) } ?? "", position: event.value)
        case .lost: .busLost
        }
        if event == .busLost { Self.lock.withLock { Self.buses[connection] = nil } }
        HostMainQueue.async { self.observers.notify(event) }
    }
}
