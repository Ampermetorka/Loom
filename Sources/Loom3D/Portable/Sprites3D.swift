import LoomCore
import LoomSIMD

struct Sprites3D {
    static let maxPerScene = 8

    let name: String
    let place: String
    let count: Int
    let front: Bool
    private(set) var args: [SIMD4<Float>]
    private(set) var shown: [SIMD4<Float>]
    private var from: [SIMD4<Float>] = []
    private var start: Double = -1
    private var duration: Double = 0
    private var curve: LoomCurve?

    init?(_ value: Value?, trust: LoomTrust) {
        guard case let .record(r)? = value, let name = r["name"]?.asString, let place = r["place"]?.asString,
              !name.isEmpty, !place.isEmpty, name.utf8.count <= 200, place.utf8.count <= 200,
              let count = r["instances"]?.asDouble, count.isFinite else { return nil }
        let cap = trust == .app ? LoomShaderCode.maxAppInstances : LoomShaderCode.maxInstances
        self.name = name
        self.place = place
        self.count = Int(max(0, min(Double(cap), count)))
        front = r["depth"]?.asString != "back"
        args = Self.packed(r["args"])
        shown = args
    }

    static func packed(_ value: Value?) -> [SIMD4<Float>] {
        var out = arguments(Array((value?.asList ?? []).prefix(8)))
        while out.count < 8 { out.append(.zero) }
        return out
    }

    private static func arguments(_ values: [Value]) -> [SIMD4<Float>] {
        func number(_ v: Value) -> Float { Float(max(-1e6, min(1e6, v.asDouble ?? 0))) }
        return values.prefix(8).map { value in
            switch value {
            case .int, .double, .bool: return SIMD4(number(value), 0, 0, 0)
            case let .list(items):
                var out = SIMD4<Float>(0, 0, 0, 0)
                for (i, item) in items.prefix(4).enumerated() { out[i] = number(item) }
                return out
            case .string:
                let c = SceneColor3D.packed(value, 0)
                return SIMD4(Float(c & 255), Float((c >> 8) & 255), Float((c >> 16) & 255), Float(c >> 24)) / 255
            default: return SIMD4(0, 0, 0, 0)
            }
        }
    }

    func draws(like other: Sprites3D) -> Bool {
        name == other.name && place == other.place && count == other.count && front == other.front
    }

    mutating func retarget(_ next: [SIMD4<Float>], at time: Double, curve: LoomCurve?, duration: Double) {
        guard next != args else { return }
        if duration > 0 {
            from = shown
            start = time
            self.curve = curve
            self.duration = curve.map { $0.delay + $0.duration } ?? min(duration, 10)
        } else {
            start = -1
            shown = next
        }
        args = next
    }

    mutating func step(at time: Double) -> Bool {
        guard start >= 0 else { return false }
        let elapsed = time - start
        guard duration > 0, elapsed < duration else {
            start = -1
            shown = args
            return false
        }
        let k = curve.map { Float($0.progress(at: elapsed)) } ?? Scene3DModel.ease(elapsed / duration)
        for i in shown.indices { shown[i] = from[i] + (args[i] - from[i]) * k }
        return true
    }

    var packedArgs: [Float] {
        var out = [Float]()
        out.reserveCapacity(32)
        for v in shown { out += [v.x, v.y, v.z, v.w] }
        return out
    }
}
