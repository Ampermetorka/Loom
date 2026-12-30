import CLoomBridge
import LoomBridge
import LoomSIMD
import LoomUI

public protocol LoomAudioDevice: AnyObject {
    var isRendering: Bool { get }
    func start() -> Bool
    func pause()
}

public final class LoomAudioMixer: LoomAudioDriver {
    public static var makeDevice: ((LoomAudioMixer) -> LoomAudioDevice?)?

    let offline: Bool
    var reconfigured: (() -> Void)?
    var resumed: (() -> Void)?
    private(set) var isRunning = false
    private(set) var rendered: [Float] = []
    private var device: LoomAudioDevice?
    private(set) var sweeping: (() -> Void)?
    private let kept = try? LoomBridgeObject(loom_mixer_new())

    init(offline: Bool) { self.offline = offline }

    deinit { sweeping?() }

    var failed: Bool { kept == nil }
    fileprivate var id: UInt64 { kept?.id ?? 0 }

    func makeGraph() -> LoomAudioGraph { LoomAudioMixerGraph(self) }

    func start() -> Bool {
        if !offline {
            if device == nil { device = Self.makeDevice?(self) }
            if !isRunning { send(LOOM_MIXER_INTERRUPT) }
            guard device?.start() == true else { return false }
        }
        isRunning = true
        return true
    }

    func pause() {
        isRunning = false
        device?.pause()
    }

    func stop() {
        pause()
        device = nil
    }

    func isRendering() -> Bool { isRunning && (offline || device?.isRendering == true) }

    func renderOffline(_ frames: Int) -> Int? {
        if rendered.count != frames * 2 { rendered = [Float](repeating: 0, count: frames * 2) }
        render(into: &rendered)
        _ = loom_mixer_sweep(id, 0)
        return frames
    }

    public func deviceLost() {
        isRunning = false
        device = nil
        reconfigured?()
    }

    public func render(into output: inout [Float]) {
        _ = loom_mixer_render(id, &output, output.count)
    }

    fileprivate func send(_ order: UInt32, _ target: UInt64 = 0, _ values: Float...) {
        _ = loom_mixer_send(id, order, target, values, values.count)
    }

    fileprivate func sweepLater() {
        guard !offline, sweeping == nil else { return }
        sweeping = LoomAudioTimers.shared.schedule(after: 0.25) { [weak self] in
            guard let self else { return }
            self.sweeping = nil
            if loom_mixer_sweep(self.id, self.isRendering() ? 0 : 1) { self.sweepLater() }
        }
    }
}

private final class LoomAudioMixerGraph: LoomAudioGraph {
    private let mixer: LoomAudioMixer
    private let id: UInt64
    private var players: [LoomAudioMixerPlayer] = []
    private var isAttached = false

    init(_ mixer: LoomAudioMixer) {
        self.mixer = mixer
        id = loom_mixer_add_graph(mixer.id)
    }

    deinit { if !isAttached { mixer.send(LOOM_MIXER_REMOVE, id) } }

    func attach() {
        isAttached = true
        mixer.send(LOOM_MIXER_ATTACH, id)
    }

    func detach() {
        isAttached = false
        mixer.send(LOOM_MIXER_DETACH, id)
        for player in players { player.isAttached = false }
        players.removeAll()
        mixer.sweepLater()
    }

    func setVolumes(master: Float, effects: Float, music: Float) { mixer.send(LOOM_MIXER_VOLUMES, id, master, effects, music) }

    func setDistance(maximum: Float, rolloff: Float) { mixer.send(LOOM_MIXER_DISTANCE, id, maximum, rolloff) }

    func setListener(_ listener: LoomAudioListener) {
        let (place, forward, up) = (listener.position, listener.forward, listener.up)
        mixer.send(LOOM_MIXER_LISTENER, id, place.x, place.y, place.z, forward.x, forward.y, forward.z, up.x, up.y, up.z)
    }

    func makePlayer(_ kind: LoomAudioVoiceKind) -> LoomAudioPlayer {
        let player = LoomAudioMixerPlayer(kind, mixer, graph: id)
        players.append(player)
        return player
    }
}

private final class LoomAudioMixerPlayer: LoomAudioPlayer {
    private let kind: LoomAudioVoiceKind
    private let mixer: LoomAudioMixer
    private let id: UInt64
    private var clip: LoomBridgeObject?
    fileprivate(set) var isAttached = true
    private(set) var isPlaying = false
    var volume: Float = 1 { didSet { mixer.send(LOOM_MIXER_VOLUME, id, volume) } }
    var pan: Float = 0 { didSet { mixer.send(LOOM_MIXER_PAN, id, pan) } }
    var rate: Float = 1 { didSet { mixer.send(LOOM_MIXER_RATE, id, rate) } }
    var position = SIMD3<Float>.zero { didSet { mixer.send(LOOM_MIXER_POSITION, id, position.x, position.y, position.z) } }

    var usesHRTF = false {
        didSet {
            if kind != .spatial { usesHRTF = false }
            if usesHRTF != oldValue { mixer.send(LOOM_MIXER_BINAURAL, id, usesHRTF ? 1 : 0) }
        }
    }

    init(_ kind: LoomAudioVoiceKind, _ mixer: LoomAudioMixer, graph: UInt64) {
        (self.kind, self.mixer) = (kind, mixer)
        let number: UInt32
        switch kind {
        case .stereo: number = LOOM_MIXER_STEREO
        case .spatial: number = LOOM_MIXER_SPATIAL
        case .music: number = LOOM_MIXER_MUSIC
        }
        id = loom_mixer_add_player(mixer.id, graph, number)
    }

    func load(_ clip: LoomAudioClip, loop: Bool, from offset: Double) {
        guard let next = clip.mixed() else { return stop() }
        withExtendedLifetime(next) { _ = loom_mixer_load(mixer.id, id, next.id, loop ? 1 : 0, offset) }
        leave(for: next)
    }

    func play() {
        mixer.send(LOOM_MIXER_PLAY, id)
        isPlaying = true
    }

    func pause() {
        mixer.send(LOOM_MIXER_PAUSE, id)
        leave(for: clip)
    }

    func stop() {
        mixer.send(LOOM_MIXER_STOP, id)
        leave(for: nil)
    }

    func service() {}

    private func leave(for next: LoomBridgeObject?) {
        if clip != nil { mixer.sweepLater() }
        (clip, isPlaying) = (next, false)
    }
}

#if LOOM_PORTABLE
extension LoomAudioEngine {
    public convenience init(offline: Bool) {
        self.init(offline: offline, driver: LoomAudioMixer(offline: offline))
    }
}

extension LoomAudio {
    static func registerViews() {}
    static func watchMemoryPressure() {}
}
#endif
