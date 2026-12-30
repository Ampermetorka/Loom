#if LOOM_PORTABLE
import Foundation
import LoomAudio
import LoomCore
import LoomUI

extension Screen: LoomAudioHost {
    public var bounds: CGRect { CGRect(origin: .zero, size: size) }
    public var sounds: LoomAudioAssetSource? { hostingView?.sounds ?? ownSounds }
    public var spatialAudioSources: [LoomSpatialAudioSource] { scenes == nil ? [] : SoundScene(self).map { [$0] } ?? [] }
    public var audioPlugin: LoomAudioPlugin? { sound }

    func renderPageMedia(_ deliver: (Screen) -> Void) {
        sound?.didRender()
        deliver(self)
        for child in nested.values where child.drawsRustPage { child.renderPageMedia(deliver) }
        for layer in raised.values where layer.presented?.isForeground == false && !layer.screen.isDrawn(with: frameRoot ?? self) { deliver(layer.screen) }
    }
    public var loomIsVisible: Bool {
        guard let parent else { return RenderWindows.all.contains { $0.screen === self } }
        return parent.loomIsVisible && parent.nested.values.contains { $0 === self }
    }
}

private final class SoundScene: LoomSpatialAudioSource {
    private weak var screen: Screen?
    private var places: [ObjectIdentifier: SIMD3<Float>?] = [:], listener: LoomAudioListener?
    private(set) var spatialPaused = false
    var spatialIs3D: Bool { true }

    init?(_ screen: Screen) {
        self.screen = screen
        guard ask(nil) else { return nil }
    }

    private func ask(_ element: Element?) -> Bool {
        var known: [ObjectIdentifier: [Value]] = [:]
        guard let screen else { return false }
        let way = element.flatMap { screen.runtime.pagePath(to: $0, &known) }.map(Value.list)
        guard var answer = screen.hostedPage?.observe([.string("soundPlaces")] + [way].compactMap { $0 }), let paused = answer.byte(),
              let eye = answer.place(), let forward = answer.place(), let up = answer.place() else { return false }
        (listener, spatialPaused) = (LoomAudioListener(position: eye, forward: forward, up: up), paused != 0)
        guard let element else { return true }
        let isInside = way != nil && answer.byte() == 1
        places.updateValue(isInside ? answer.place() : nil, forKey: ObjectIdentifier(element))
        return true
    }

    func spatialContains(_ element: Element) -> Bool { spatialPosition(of: element) != nil }

    func spatialPosition(of element: Element) -> SIMD3<Float>? {
        places[ObjectIdentifier(element)] ?? (ask(element) ? places[ObjectIdentifier(element)] ?? nil : nil)
    }

    func spatialListener() -> LoomAudioListener? { listener }
}

private extension LoomRustReader {
    mutating func place() -> SIMD3<Float>? {
        guard let x = double(), let y = double(), let z = double() else { return nil }
        return SIMD3(Float(x), Float(y), Float(z))
    }
}
#endif
