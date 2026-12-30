#if LOOM_PORTABLE
import Foundation
import LoomAudio
import LoomUI

extension Screen: LoomAudioHost {
    public var bounds: CGRect { CGRect(origin: .zero, size: size) }
    public var sounds: LoomAudioAssetSource? { hostingView?.sounds ?? ownSounds }

    func renderPageMedia(_ deliver: (Screen) -> Void) {
        deliver(self)
        for child in nested.values where child.drawsRustPage { child.renderPageMedia(deliver) }
        for layer in raised.values where layer.presented?.isForeground == false && !layer.screen.isDrawn(with: frameRoot ?? self) { deliver(layer.screen) }
    }
    public var loomIsVisible: Bool {
        guard let parent else { return RenderWindows.all.contains { $0.screen === self } }
        return parent.loomIsVisible && parent.nested.values.contains { $0 === self }
    }
}
#endif
