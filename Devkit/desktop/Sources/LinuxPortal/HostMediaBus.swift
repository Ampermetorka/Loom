import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostMediaBus: MprisBus {
    private static let lock = NSRecursiveLock()
    private static let calls = DispatchQueue(label: "loom.player")
    private static var buses: [UInt32: HostMediaBus] = [:]
    private static var stopped = false

    private let connection: UInt32
    private let observers = HostEventObservers<MprisEvent>()
    private weak var player: MprisMediaControls?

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
        onQueue { connection in
            let accepted = Self.send(player, connection, loom_player_export)
            HostMainQueue.async { reply(accepted) }
        }
    }

    public func update(_ player: MprisPlayer, changed: Set<MprisProperty>) {
        onQueue { _ = Self.send(player, $0, loom_player_update) }
    }

    public func seeked(to position: Int64) { onQueue { loom_player_seeked($0, position) } }

    public func withdraw() { onQueue { loom_player_withdraw($0) } }

    private static func bus(_ connection: UInt32) -> HostMediaBus? { lock.withLock { buses[connection] } }

    private var position: Int64 { Self.lock.withLock { player }?.position ?? 0 }

    private func onQueue(_ work: @escaping (UInt32) -> Void) {
        Self.calls.async { [connection] in work(Self.lock.withLock { Self.stopped } ? 0 : connection) }
    }

    private static func send(_ player: MprisPlayer, _ connection: UInt32, _ call: @convention(c) (UInt32, LoomPlayerContent) -> Bool) -> Bool {
        let metadata = player.metadata
        func post(_ artists: [LoomPlayerArtist]) -> Bool {
            if artists.count < metadata.artists.count {
                return metadata.artists[artists.count].withCString { post(artists + [LoomPlayerArtist(name: $0)]) }
            }
            return loom_player_post(call, connection, player.status.rawValue, metadata.trackID, metadata.title, artists, artists.count,
                                    player.rate, metadata.length ?? -1, player.canGoNext, player.canGoPrevious, player.canSeek)
        }
        return post([])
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
