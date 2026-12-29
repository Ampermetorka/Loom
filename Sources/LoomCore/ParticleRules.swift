import CLoomBridge
import Foundation
import LoomBridge

public enum LoomParticles {
    public static let mostKeyframes = 64
    public static let minimumBurstDuration = 0.02

    public enum Shape: Equatable {
        case point, line, rectangle, circle, rectangles

        public init(named name: String?) {
            switch name {
            case "line": self = .line
            case "rectangle", "cuboid": self = .rectangle
            case "circle", "sphere": self = .circle
            case "rectangles": self = .rectangles
            default: self = .point
            }
        }
    }

    public static func field(_ value: Value, _ name: String) -> Value? {
        guard case let .record(fields) = value else { return nil }
        return fields[name]
    }

    fileprivate static func number(_ value: Value, _ name: String) -> Double? { field(value, name)?.asCoordinate.map { Double($0) } }

    public static func usesSpriteKit(_ e: Element) -> Bool {
        e.kind == .particles && (e.style.image.hasSuffix(".sks") || field(e.style.particles, "engine")?.text == "spritekit")
    }

    public static func isPlaying(_ value: Value) -> Bool { field(value, "playing")?.isTruthy ?? true }

    public static func duration(_ value: Value) -> Double? {
        guard let asked = field(value, "duration")?.asDouble else { return nil }
        let result = loom_particle_duration(asked)
        return result > 0 ? result : nil
    }

    public struct Area: Equatable {
        public let center: CGPoint
        public let size: CGSize

        package init(center: CGPoint, size: CGSize) {
            self.center = center
            self.size = size
        }
    }

    public static func area(_ value: Value, in size: CGSize) -> Area {
        func part(_ name: String) -> Double { number(value, name) ?? .nan }
        let area = loom_particle_area(Double(size.width), Double(size.height), part("x"), part("y"), part("width"), part("height"))
        return Area(center: CGPoint(x: area.x, y: area.y), size: CGSize(width: area.width, height: area.height))
    }

    public static func unplaced(_ value: Value) -> Value {
        guard case var .record(fields) = value else { return value }
        for placement in ["playing", "x", "y", "width", "height"] { fields[placement] = nil }
        return .record(fields)
    }

    public static func cells(_ value: Value) -> [Value] {
        guard case let .list(cells)? = field(value, "cells"), !cells.isEmpty else { return [value] }
        return cells
    }

    public static func rateScale<T: BinaryFloatingPoint>(live: T, limit: T) -> T { live > limit ? limit / live : 1 }

    public static func rateScale(_ cells: [LoomParticleCell], limit: Double, span: (LoomParticleCell) -> Double) -> Double {
        let rates = cells.map { LoomParticleRate(birth_rate: $0.birthRate, span: span($0)) }
        return loom_particle_cell_rate_scale(rates, rates.count, limit)
    }

    public static func configuredCells(_ value: Value, image: String, maxDuration: Double, maxParticles: Double, cellLimit: Int? = nil, maxLife: Double? = nil, burst: Double?, span: (LoomParticleCell) -> Double) -> [LoomParticleCell] {
        let raw = cells(value), items = raw.prefix(cellLimit ?? raw.count)
        guard !items.isEmpty else { return [] }
        var list = items.map { LoomParticleCell($0, defaults: value, image: image) }
        let input = list.map(\.rates)
        var clamped = [LoomParticleCellRates](repeating: LoomParticleCellRates(), count: input.count)
        guard loom_particle_clamp_cells(input, input.count, maxDuration, maxLife != nil, maxLife ?? 0, &clamped) == LOOM_BRIDGE_DONE else { return [] }
        for i in list.indices { list[i].rates = clamped[i] }
        let rate = rateScale(list, limit: maxParticles) { burst ?? span($0) }
        if rate < 1 { for i in list.indices { list[i].birthRate *= rate } }
        return list
    }

    public static func sampleSegment<T: BinaryFloatingPoint>(count: Int, at progress: T, time: (Int) -> T) -> (from: Int, to: Int, fraction: T)? {
        guard count > 0 else { return nil }
        if progress <= time(0) { return (0, 0, 0) }
        for i in 1 ..< count {
            let end = time(i)
            if progress <= end {
                let start = time(i - 1), span = end - start
                return (i - 1, i, span > 0 ? (progress - start) / span : 1)
            }
        }
        return (count - 1, count - 1, 0)
    }

    public static func keyframes(_ value: Value, color: (ColorRef?) -> (red: Double, green: Double, blue: Double, alpha: Double)) -> [LoomParticleColorKeyframe] {
        guard case let .list(items)? = field(value, "colors"), !items.isEmpty, items.count <= mostKeyframes else { return [] }
        let times: [Value]?
        if case let .list(given)? = field(value, "times"), given.count == items.count { times = given } else { times = nil }
        let input = items.enumerated().map { i, item in
            let c = color(ColorRef(item))
            return LoomParticleKeyframe(time: Double(times?[i].asCoordinate ?? 0), red: c.red, green: c.green, blue: c.blue, alpha: c.alpha)
        }
        var output = [LoomParticleKeyframe](repeating: LoomParticleKeyframe(), count: input.count)
        guard loom_particle_keyframes(input, input.count, times != nil, &output) == LOOM_BRIDGE_DONE else { return [] }
        return output.map(LoomParticleColorKeyframe.init)
    }

    package static func fade(_ frames: [LoomParticleColorKeyframe], lifetime: Double) -> (start: LoomParticleColorKeyframe, speed: LoomParticleColorKeyframe?)? {
        guard !frames.isEmpty else { return nil }
        let input = frames.map(\.native)
        let result = loom_particle_fade(input, input.count, lifetime)
        guard result.found else { return nil }
        return (LoomParticleColorKeyframe(result.start), result.has_speed ? LoomParticleColorKeyframe(result.speed) : nil)
    }
}

public struct LoomParticleColorKeyframe: Equatable {
    public var time: Double
    public var red: Double
    public var green: Double
    public var blue: Double
    public var alpha: Double
}

extension LoomParticleColorKeyframe {
    fileprivate init(_ frame: LoomParticleKeyframe) {
        self.init(time: frame.time, red: frame.red, green: frame.green, blue: frame.blue, alpha: frame.alpha)
    }

    fileprivate var native: LoomParticleKeyframe {
        LoomParticleKeyframe(time: time, red: red, green: green, blue: blue, alpha: alpha)
    }
}

public struct LoomParticleCell: Equatable {
    public var birthRate: Double
    public var lifetime: Double
    public var lifetimeRange: Double
    public let velocity: Double
    public let velocityRange: Double
    public let direction: Double
    public let emissionRange: Double
    public let spin: Double
    public let spinRange: Double
    public let scale: Double
    public let scaleRange: Double
    public let scaleSpeed: Double
    public let alphaSpeed: Double
    public let alphaRange: Double
    public let colorRange: Double
    public let xAcceleration: Double
    public let yAcceleration: Double
    public let size: Double
    public let image: String

    public init(_ value: Value, defaults: Value = .null, image: String) {
        func number(_ name: String, _ fallback: Double) -> Double { LoomParticles.number(value, name) ?? LoomParticles.number(defaults, name) ?? fallback }
        func radians(_ name: String, _ fallback: Double) -> Double { loom_particle_radians(number(name, fallback)) }
        birthRate = number("birthRate", 10)
        lifetime = number("lifetime", 2)
        lifetimeRange = number("lifetimeRange", 0)
        velocity = number("velocity", 40)
        velocityRange = number("velocityRange", 0)
        direction = radians("direction", -90)
        emissionRange = radians("emissionRange", 0)
        spin = radians("spin", 0)
        spinRange = radians("spinRange", 0)
        scale = number("scale", 1)
        scaleRange = number("scaleRange", 0)
        scaleSpeed = number("scaleSpeed", 0)
        alphaSpeed = number("alphaSpeed", 0)
        alphaRange = number("alphaRange", 0)
        colorRange = number("colorRange", 0)
        xAcceleration = number("xAcceleration", 0)
        yAcceleration = number("yAcceleration", 0)
        size = number("size", 8)
        self.image = (LoomParticles.field(value, "image") ?? LoomParticles.field(defaults, "image"))?.text ?? image
    }

    public static func color(_ value: Value, defaults: Value = .null) -> ColorRef? {
        (LoomParticles.field(value, "color") ?? LoomParticles.field(defaults, "color")).flatMap { ColorRef($0) }
    }

    fileprivate var rates: LoomParticleCellRates {
        get { LoomParticleCellRates(birth_rate: birthRate, lifetime: lifetime, lifetime_range: lifetimeRange) }
        set {
            birthRate = newValue.birth_rate
            lifetime = newValue.lifetime
            lifetimeRange = newValue.lifetime_range
        }
    }
}
