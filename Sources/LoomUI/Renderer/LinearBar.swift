import Foundation
import LoomCore

final class LinearBar {
    private var run = LoomLinearPlayback()
    private var glide: LoomLinearGlide?
    private var end: LoomLinearParts?
    private var link: ElementLink?
    private var turn = 0
    private var stamp: UInt32?
    private(set) var geometry = LoomLinearGeometry()
    private var playback: LoomLinearOptions.Playback?
    private(set) var shown: LoomLinearParts?
    private(set) var wait: Double?

    func show(_ e: Element, scrubbed: Double?, in bounds: CGRect, scale: CGFloat, visible: Bool, curve: LoomCurve?, turn: Int, at time: Double, media: Double, size: (String) -> CGSize?) -> LoomLinearParts {
        if stamp != e.styleStamp {
            stamp = e.styleStamp
            geometry = LoomSeekBar.geometry(e)
            playback = LoomLinearOptions.playback(e.style.playback)
        }
        let value = scrubbed.map { CGFloat($0) } ?? LoomSliderLayout.fraction(of: e.style), picture = geometry.options.scrubber, knob = picture.isEmpty ? nil : size(picture)
        func layout(_ size: CGSize) -> LoomLinearParts { geometry.parts(at: value, in: CGRect(origin: .zero, size: size), scale: scale, scrubber: knob) }
        if scrubbed != nil || link !== e.link || turn > self.turn + 1 { (glide, shown) = (nil, nil) }
        (link, self.turn, wait) = (scrubbed == nil ? e.link : nil, turn, nil)
        var parts = layout(bounds.size)
        if let playback, scrubbed == nil {
            _ = run.apply(playback, at: media, width: 0, scrubber: .zero, attached: run.isRunning(at: media))
            parts = parts.played(CGFloat(run.fraction(at: media)))
            parts.progress.size.width = LoomLinearGeometry.floor(parts.progress.width, scale)
            if visible { wait = run.wait(at: media, steps: Double(parts.container.width * scale)) }
            (glide, end) = (nil, nil)
        } else {
            run = LoomLinearPlayback()
            let next = bounds.size == e.layerFrame.size ? parts : layout(e.layerFrame.size)
            if end != next {
                glide = LoomLinearGlide(from: shown.map { glide?.place($0, at: time) ?? $0 }, to: next, curve: curve, at: time)
                end = next
            }
            if glide?.isOver(at: time) == true { glide = nil }
            if let glide {
                parts = glide.place(parts, at: time)
                parts.progress.size.width = LoomLinearGeometry.floor(parts.progress.width, scale)
                if visible { wait = 1.0 / 60 }
            }
        }
        shown = parts
        return parts
    }
}
