import CLoomBridge
import Foundation

private extension LoomControlRect {
    init(_ frame: CGRect) {
        self.init(x: frame.origin.x, y: frame.origin.y, width: frame.size.width, height: frame.size.height)
    }

    var frame: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

package typealias ModalMotion = LoomModalMotion

extension LoomModalMotion {
    package typealias Spring = LoomModalSpring
    package typealias Springs = (position: Spring, width: Spring, height: Spring)

    package init(control: CGRect, modal: CGRect, opening: Bool, startingFrame: CGRect? = nil, springs: Springs) {
        self = loom_modal_motion(LoomControlRect(control), LoomControlRect(modal), opening, LoomControlRect(startingFrame ?? modal),
                                   springs.position, springs.width, springs.height)
    }

    package var modal: CGRect { target.frame }

    package func canRetarget(to modal: CGRect) -> Bool {
        loom_modal_can_retarget(self, LoomControlRect(modal))
    }

    package func retargeted(to modal: CGRect, at elapsed: Double, springs: Springs) -> ModalMotion {
        loom_modal_retarget(self, LoomControlRect(modal), elapsed, springs.position, springs.width, springs.height)
    }

    package func playback(durationScale: Double) -> LoomModalPlayback {
        loom_modal_playback(self, durationScale)
    }

    package static func elapsed(now: Double, beginTime: Double, durationScale: Double) -> Double {
        loom_modal_elapsed(now, beginTime, durationScale)
    }

    package func sample(at fraction: Double) -> (rect: CGRect, sizeFraction: CGFloat) {
        let sample = loom_modal_sample(self, fraction)
        return (sample.rect.frame, sample.fraction)
    }
}
