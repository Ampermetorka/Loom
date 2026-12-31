import Foundation

struct LoomStageUpdate {
    var from = 0.0, to = 0.0, duration = 0.0, offset = 0.0, accepted = false, run = false, stop = false

    init(from model: Double, to target: Double, layer: Bool = true, running: Bool, shown: @autoclosure () -> Double?, duration: TimeInterval, animated: Bool, fade: Bool = false) {
        guard target.isFinite, !fade || layer else { return }
        let to = fade ? Double(min(1, max(0, Float(target)))) : target, from = running && layer ? shown() ?? model : model
        let timed = animated && duration.isFinite && duration > 0
        (self.from, self.to, self.duration) = (from, to, duration)
        if layer && timed && from.isFinite && from != to { (offset, accepted, run) = (from - to, true, true) }
        else { stop = layer && running && (!timed || to != model); accepted = !fade || stop || !animated || Float(model) != Float(to) }
    }
}
