import Foundation
import CLoomBridge
import LoomGeometry

public struct LoomRowMotionPlan {
    public var slides, resizes, follows: Bool
    public var fadeIn, fadeOut, clips: Set<AnyHashable>
    public var enterOffset: [AnyHashable: CGFloat]
    public var anchor: AnyHashable?

    public init(slides: Bool = false, resizes: Bool = false, fadeIn: Set<AnyHashable> = [], fadeOut: Set<AnyHashable> = [], enterOffset: [AnyHashable: CGFloat] = [:], follows: Bool = false, anchor: AnyHashable? = nil, clips: Set<AnyHashable> = []) {
        (self.slides, self.resizes, self.follows) = (slides, resizes, follows)
        (self.fadeIn, self.fadeOut, self.clips) = (fadeIn, fadeOut, clips)
        self.enterOffset = enterOffset
        self.anchor = anchor
    }

    public mutating func merge(_ other: LoomRowMotionPlan) {
        slides = slides || other.slides
        follows = follows || other.follows
        anchor = anchor ?? other.anchor
        resizes = resizes || other.resizes
        fadeIn.formUnion(other.fadeIn)
        fadeOut.formUnion(other.fadeOut)
        enterOffset.merge(other.enterOffset) { _, new in new }
        clips.formUnion(other.clips)
    }

    public var isEmpty: Bool { !slides && !resizes && fadeIn.isEmpty && fadeOut.isEmpty && enterOffset.isEmpty }

}

public struct LoomRowMotionPolicy {
    public let duration: Double
    public let curveName: String
    public let resizeTolerance: CGFloat
    public let entryDirectives: [Int]
    public let clippingDirectives: [Bool]

    public init(document: Document?) {
        duration = document?.meta["duration"]?.asDouble ?? 0.2
        curveName = Self.curveName(document?.meta["curve"]?.asString ?? "easeOut")
        resizeTolerance = CGFloat(document?.meta["resizeTolerance"]?.asDouble ?? 0.5)
        let entry = document?.state.first { $0.name == "entryDirectives" }?.initial.asList?.compactMap(\.asInt) ?? []
        entryDirectives = entry.count == 128 ? entry : [Int](repeating: 0, count: 128)
        let clipping = document?.state.first { $0.name == "clippingDirectives" }?.initial.asList?.map(\.isTruthy) ?? []
        clippingDirectives = clipping.count == 32 ? clipping : [Bool](repeating: false, count: 32)
    }

    private static func curveName(_ name: String) -> String {
        if name == "easeInOut" { return "easeInEaseOut" }
        return ["linear", "easeIn", "easeOut", "easeInEaseOut"].contains(name) ? name : "default"
    }

    private var travel = 0.0, last = LoomParsedCurve()
    public var slideCurve: String?
    package var preset: String { slideCurve ?? (curveName == "easeInEaseOut" ? "easeInOut" : curveName) }

    public mutating func resize(_ motion: Value, by delta: Double, remaining: Double) -> Value {
        guard delta != 0, case var .record(plan) = motion, let name = plan["curve"]?.asString else { return motion }
        last = loom_curve_continue(last, travel, remaining, delta + remaining)
        travel = delta + remaining
        if last.kind == 0 {
            let parsed = LoomParsedCurve.parse(.string(name))
            if parsed.timing != nil { last = parsed }
        } else { plan["curve"] = .string("cubic-bezier(\(last.a),\(last.b),\(last.c),\(last.d))") }
        slideCurve = plan["curve"]?.asString
        return .record(plan)
    }

    package func step(of id: AnyHashable, in plan: LoomRowMotionPlan, captured: LoomRowCapture?, target: CGRect, hosted: Bool, down: CGFloat,
                      held: CGFloat = 0, viewport: Bool = false, visible: Bool = true, parts: inout [LoomRowPart]) -> LoomRowTrack {
        var row = LoomRowTrack()
        row.previous = LoomControlRect(captured?.frame)
        row.target = LoomControlRect(target)
        row.offset = plan.enterOffset[id] ?? .nan
        row.tolerance = resizeTolerance
        row.down = down
        row.held = held
        row.slides = plan.slides
        row.resizes = plan.resizes
        row.hosted = hosted
        row.fadeIn = plan.fadeIn.contains(id)
        row.fadeOut = plan.fadeOut.contains(id)
        row.wasClipping = captured?.wasClipping == true
        row.clips = plan.clips.contains(id)
        row.inner = captured?.inner.isEmpty == false
        row.viewport = viewport
        row.visible = visible
        let answer = loom_layer_tracks(nil, 0, LoomLayerSurface(), nil, 0, &row, entryDirectives, clippingDirectives, &parts, parts.count)
        precondition(answer.state == LOOM_BRIDGE_DONE)
        return row
    }
}

package struct LoomRowKeepMargin {
    private var current: (original: CGFloat, raised: CGFloat)?
    private var generation = 0

    package init() {}

    package mutating func raise(_ keep: CGFloat, to height: CGFloat) -> CGFloat? {
        generation &+= 1
        guard keep < height else { return nil }
        let original = current.flatMap { $0.raised == keep ? $0.original : nil } ?? keep
        current = (original, height)
        return height
    }

    package mutating func scheduleRestore() -> Int? {
        guard current != nil else { return nil }
        generation &+= 1
        return generation
    }

    package mutating func finish(_ restore: Int, keep: CGFloat?) -> CGFloat? {
        guard restore == generation, let current else { return nil }
        self.current = nil
        return keep == current.raised ? current.original : nil
    }
}
