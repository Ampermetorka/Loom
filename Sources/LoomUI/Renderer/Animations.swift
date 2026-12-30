import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

protocol Blended: Equatable {
    func blended(_ to: Self, _ t: Double) -> Self
}

extension Double: Blended {
    func blended(_ to: Double, _ t: Double) -> Double { self + (to - self) * t }
}

extension CGPoint: Blended {
    func blended(_ to: CGPoint, _ t: Double) -> CGPoint { CGPoint(x: Double(x).blended(Double(to.x), t), y: Double(y).blended(Double(to.y), t)) }
}

extension CGSize: Blended {
    func blended(_ to: CGSize, _ t: Double) -> CGSize {
        CGSize(width: max(0, Double(width).blended(Double(to.width), t)), height: max(0, Double(height).blended(Double(to.height), t)))
    }
}

extension Array: Blended where Element: Blended {
    func blended(_ to: [Element], _ t: Double) -> [Element] { zip(self, to).map { $0.blended($1, t) } }
}

extension Insets: Blended {
    func blended(_ to: Insets, _ t: Double) -> Insets {
        func side(_ from: CGFloat, _ to: CGFloat) -> CGFloat { max(0, CGFloat(Double(from).blended(Double(to), t))) }
        return Insets(top: side(top, to.top), leading: side(leading, to.leading), bottom: side(bottom, to.bottom), trailing: side(trailing, to.trailing))
    }
}

extension Radii: Blended {
    func blended(_ to: Radii, _ t: Double) -> Radii {
        var out = Radii()
        out.tl = max(0, tl.blended(to.tl, t))
        out.tr = max(0, tr.blended(to.tr, t))
        out.br = max(0, br.blended(to.br, t))
        out.bl = max(0, bl.blended(to.bl, t))
        return out
    }
}

extension StrokeTrim: Blended {
    func blended(_ to: StrokeTrim, _ t: Double) -> StrokeTrim { StrokeTrim(start: start.blended(to.start, t), end: end.blended(to.end, t)) }
}

extension LoomRotation3D: Blended {
    func blended(_ to: LoomRotation3D, _ t: Double) -> LoomRotation3D {
        var out = to
        for axis in 0..<3 {
            out.degrees[axis] = to.degrees[axis] - (to.degrees[axis] - degrees[axis]).remainder(dividingBy: 360) * (1 - t)
        }
        out.depth = (isZero ? to.depth : depth).blended(to.isZero ? depth : to.depth, t)
        return out
    }
}

struct Turn: Blended {
    var sx = 1.0, sy = 1.0, angle = 0.0, x = 0.0, y = 0.0
    var spin = LoomRotation3D()
    var matrix: LoomTransform3D?
    let anchor: CGPoint

    init(_ e: Element) {
        let s = e.style
        sx = Double(s.scale * s.scaleX) * (s.flipsForRightToLeft ? -1 : 1)
        sy = Double(s.scale * s.scaleY)
        angle = Double(s.rotation)
        x = Double(s.offsetX)
        y = Double(s.offsetY)
        if !s.rotation3D.isNull, let rotation = LoomRotation3D(s.rotation3D) { spin = rotation }
        if !s.transform.isNull { matrix = LoomTransform3D(e) }
        anchor = s.transformAnchor
    }

    init(_ card: LoomChildSwap.Card) {
        (sx, sy) = (card.scale, card.scale)
        (spin.degrees.y, spin.depth) = (card.degrees, -1 / LoomChildSwap.perspective)
        anchor = CGPoint(x: 0.5, y: 0.5)
    }

    func blended(_ to: Turn, _ t: Double) -> Turn {
        var out = to
        out.sx = sx.blended(to.sx, t)
        out.sy = sy.blended(to.sy, t)
        out.angle = angle + (to.angle - angle).remainder(dividingBy: 360) * t
        out.x = x.blended(to.x, t)
        out.y = y.blended(to.y, t)
        if spin != to.spin { out.spin = spin.blended(to.spin, t) }
        if matrix != nil || to.matrix != nil { out.matrix = (matrix ?? .identity).interpolated(to: to.matrix ?? .identity, by: CGFloat(t)) }
        return out
    }

    var facesAway: Bool { matrix?.turned(by: spin).facesAway ?? (!spin.isZero && spin.transform.facesAway) }

    func pose(_ frame: CGRect) -> Affine {
        let place = Affine.translation(Double(frame.minX), Double(frame.minY))
        guard matrix != nil || sx != 1 || sy != 1 || angle != 0 || x != 0 || y != 0 || !spin.isZero else { return place }
        let w = Double(frame.width * anchor.x), h = Double(frame.height * anchor.y)
        var pose = Affine.translation(-w, -h)
        if let matrix {
            pose = pose.then(matrix.flat(spin, size: frame.size, anchor: anchor))
        } else if !spin.isZero {
            pose = pose.then(Affine(flat: spin.transform.flattened(around: CGPoint(x: frame.width * (0.5 - anchor.x), y: frame.height * (0.5 - anchor.y)))))
        }
        return pose.then(.rotation(angle * .pi / 180)).then(.scale(sx, sy)).then(.translation(w + x, h + y)).then(place)
    }

    var isDeep: Bool { matrix != nil || !spin.isZero }

    func whole(_ frame: CGRect) -> Homography? {
        guard isDeep, let tilted = Homography(tilted: matrix?.turned(by: spin) ?? spin.transform) else { return nil }
        let w = Double(frame.width * anchor.x), h = Double(frame.height * anchor.y)
        let rest = Affine.rotation(angle * .pi / 180).then(.scale(sx, sy)).then(.translation(w + x + Double(frame.minX), h + y + Double(frame.minY)))
        return Homography(.translation(-w, -h)).then(tilted).then(Homography(rest))
    }
}

struct Tone: Blended {
    var color: ColorRef?
    var ink: Ink?
    var state = false

    static func == (a: Tone, b: Tone) -> Bool { a.color == b.color }

    func blended(_ to: Tone, _ t: Double) -> Tone {
        let from = ink ?? to.ink?.opaque(0), end = to.ink ?? ink?.opaque(0)
        guard var from, var end else { return to }
        if from.a == 0 { from = end.opaque(0) }
        if end.a == 0 { end = from.opaque(0) }
        return Tone(color: to.color, ink: from.mixed(end, max(0, min(1, t))), state: to.state)
    }
}

private extension CGPoint {
    static func + (a: CGPoint, b: CGPoint) -> CGPoint { CGPoint(x: a.x + b.x, y: a.y + b.y) }
    static func - (a: CGPoint, b: CGPoint) -> CGPoint { CGPoint(x: a.x - b.x, y: a.y - b.y) }
    func isNear(_ p: CGPoint) -> Bool { abs(x - p.x) < 0.01 && abs(y - p.y) < 0.01 }
}

final class Pace {
    let curve: LoomCurve
    let start: Double
    private let played: LoomCurve
    private var latest: (time: Double, progress: Double)?

    init(_ curve: LoomCurve, from start: Double) {
        (self.curve, self.start) = (curve, start)
        var played = curve
        let playing = curve.playingDuration
        played.duration = playing < Double(Float.greatestFiniteMagnitude) ? playing : curve.duration
        self.played = played
    }

    func isOver(at time: Double, after tail: Double = 0) -> Bool { time - start >= played.delay + played.duration + tail }

    func progress(at time: Double) -> Double {
        if let latest, latest.time == time { return latest.progress }
        let progress = played.progress(at: time - start)
        latest = (time, progress)
        return progress
    }
}

struct Track<Value: Blended> {
    private(set) var target: Value
    private var start: (value: Value, pace: Pace)?

    init(_ value: Value) { target = value }

    func value(at time: Double) -> Value {
        guard let start else { return target }
        return start.value.blended(target, start.pace.progress(at: time))
    }

    mutating func aim(_ value: Value, _ curve: LoomCurve?, at time: Double, keeps: Bool = false, tail: Double = 0) -> Value {
        aim(value, pace: curve.map { Pace($0, from: time) }, at: time, keeps: keeps, tail: tail)
    }

    mutating func aim(_ value: Value, pace: @autoclosure () -> Pace?, at time: Double, keeps: Bool = false, tail: Double = 0) -> Value {
        if let start, start.pace.isOver(at: time, after: tail) { self.start = nil }
        if value != target { start = run(pace(), at: time, keeps: keeps) }
        target = value
        return self.value(at: time)
    }

    fileprivate func run(_ pace: Pace?, at time: Double, keeps: Bool) -> (value: Value, pace: Pace)? {
        pace.map { (value: value(at: time), pace: $0) } ?? (keeps ? start : nil)
    }

    var running: Bool { start != nil }

    func moves(at time: Double) -> Bool { start.map { !$0.pace.isOver(at: time) } ?? false }
}

extension Track where Value == CGPoint {
    mutating func carry(to point: CGPoint) {
        if let start {
            let value = CGPoint(x: start.value.x + point.x - target.x, y: start.value.y + point.y - target.y)
            self.start = (value, start.pace)
        }
        target = point
    }
}

final class PathMaskFrame {
    let path: PathFrame?
    let width: Double?
    let trim: StrokeTrim

    init(path: PathFrame?, width: Double?, trim: StrokeTrim) {
        self.path = path
        self.width = width
        self.trim = trim
    }
}

struct Shown {
    var frame: CGRect
    var opacity: Double
    var turn: Turn
    var radii: Radii
    var fill: Tone
    var border: Double
    var edge: Tone
    var sides: [CGRect]?
    var shadow: LoomShadowPlan?
    var dividerInk: Ink?
    var gradientColors: [Ink]?
    var gradientStops: [Double]?
    var gradientAngle: Double?
    var blur: Double?
    var shadowOpacity: Double?
    var revealMask: LoomKeyframeMask?
    var rectMask: LoomKeyframeMask?
    var reveal: TextReveal?
    var pathFrame: PathFrame?
    var pathStroke: StrokeTrim?
    var dashPhase: Double?
    var strokeWidth: Double?
    var letters: LoomShownLetters?
    var pathMask: PathMaskFrame?

    var maskSpace: CGRect { CGRect(origin: .zero, size: frame.size) }
}

final class KeptLook {
    let shown: Shown

    init(_ shown: Shown) { self.shown = shown }
}

final class LaidLook {
    let rest: Animations.Rest
    let lead: CGPoint
    private let shown: Shown

    init(_ rest: Animations.Rest, _ lead: CGPoint, _ shown: Shown) { (self.rest, self.lead, self.shown) = (rest, lead, shown) }

    func moving(below lead: CGPoint) -> Moving { Moving(KeptLook(shown), shown.frame.offsetBy(dx: self.lead.x - lead.x, dy: self.lead.y - lead.y)) }
}

@dynamicMemberLookup
final class Moving {
    let frame: CGRect
    private let look: KeptLook

    init(_ look: KeptLook, _ frame: CGRect) { (self.look, self.frame) = (look, frame) }

    convenience init(_ shown: Shown) { self.init(KeptLook(shown), shown.frame) }

    var shown: Shown {
        var out = look.shown
        out.frame = frame
        return out
    }

    @inline(__always) subscript<Value>(dynamicMember path: KeyPath<Shown, Value>) -> Value { look.shown[keyPath: path] }
}

struct PathFrame: Blended {
    let content: VectorContent
    let node: VectorNode

    init?(_ data: String) {
        guard let content = Images.compilePath(data)?.content,
              let node = content.nodes.first(where: { !$0.group && $0.verbCount > 0 }) else { return nil }
        self.content = content
        self.node = node
    }

    private init(content: VectorContent, node: VectorNode) {
        self.content = content
        self.node = node
    }

    static func fit(_ box: CGRect, in size: CGSize) -> Affine {
        let t = LoomPathPlacement.fit(box, in: size)
        return Affine(a: Double(t.a), b: Double(t.b), c: Double(t.c), d: Double(t.d), tx: Double(t.tx), ty: Double(t.ty))
    }

    fileprivate func refitted(from old: PathFrame, to new: PathFrame, in size: CGSize) -> PathFrame {
        guard let from = old.content.box(old.node), let to = new.content.box(new.node), from != to,
              let back = Self.fit(to, in: size).inverse else { return self }
        let move = Self.fit(from, in: size).then(back)
        var result = content
        for i in stride(from: 0, to: result.points.count - 1, by: 2) {
            let point = move.apply(Double(result.points[i]), Double(result.points[i + 1]))
            result.points[i] = Float(point.x)
            result.points[i + 1] = Float(point.y)
        }
        return PathFrame(content: result, node: node)
    }

    func blended(_ to: PathFrame, _ t: Double) -> PathFrame {
        if t == 0 { return self }
        if t == 1 { return to }
        var result = content
        result.points = zip(content.points, to.content.points).map { a, b in
            Float(Double(a) + (Double(b) - Double(a)) * t)
        }
        return PathFrame(content: result, node: node)
    }
}

final class Animations {
    struct Rest: Equatable {
        let frame: CGRect, stamp: UInt32, palette: Int, pressed: Bool, hovered: Bool, rightToLeft: Bool, mirrored: Bool

        func looks(like other: Rest) -> Bool {
            stamp == other.stamp && frame.size == other.frame.size && palette == other.palette && pressed == other.pressed && hovered == other.hovered
                && rightToLeft == other.rightToLeft && mirrored == other.mirrored
        }
    }

    private(set) var lending = false
    private var left: [ObjectIdentifier: (element: Element, frame: CGRect)] = [:]

    func leave(_ e: Element, _ frame: CGRect) {
        if left[ObjectIdentifier(e)] == nil { left[ObjectIdentifier(e)] = (e, frame) }
        lending = true
    }

    func displaces(_ e: Element) -> Bool { lending && !left.isEmpty && left[ObjectIdentifier(e)] != nil }

    func forget(_ e: Element) {
        left[ObjectIdentifier(e)] = nil
        e.children.forEach(forget)
    }
}
