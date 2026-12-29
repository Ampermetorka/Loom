import LoomBridge
import CLoomBridge
import LoomCore
import LoomSIMD

struct ParticlesSpec3D: Equatable {
    var at = F3.zero
    var area = F3(10, 4, 10)
    var velocityLow = F3.zero
    var velocityHigh = F3.zero
    var gravity = F3.zero
    var colorStart = F3(repeating: 1)
    var colorEnd = F3(repeating: 1)
    private(set) var letters = ParticleLetters.star
    private(set) var splashes = ParticleLetters.empty
    var life = SIMD2<Float>(2, 2)
    var cycle = SIMD2<Float>(0, 0)
    var size = SIMD2<Float>(0.12, 0.12)
    var spin = SIMD2<Float>(0, 0)
    var count = 0
    var splashCount = 0
    var wind: Float = 0
    var drag: Float = 0
    var wander: Float = 0
    var stretch: Float = 0
    var bounce: Float = 0
    var splashSize: Float = 0.12
    var splashLife: Float = 0.16
    var rings: Float = 0
    var farFade: Float = 0
    var seed: UInt32 = 1
    var lit = true
    var collide = false
    var followCamera = false
    var glyphs: [UInt8] {
        get { letters.bytes }
        set { letters = ParticleLetters(newValue) }
    }
    var splashGlyphs: [UInt8] {
        get { splashes.bytes }
        set { splashes = ParticleLetters(newValue) }
    }

    static let maxCount = 20000
    static let maxSystems = 48
    static let maxCandidates = 256

    static func budget(_ trust: LoomTrust) -> Int {
        loom_particle_budget(trust.rawValue)
    }

    init(_ value: Value?, codes: GlyphCodes3D = .ascii) {
        guard let value, case .record = value else { return }
        let bytes = LoomRustPacket(value).bytes
        let p = loom_particle_settings(bytes, bytes.count, codes.scalars, codes.scalars.count, codes.extended)
        (count, followCamera, at, area) = (p.count, p.followCamera, p.at.vector, p.area.vector)
        (velocityLow, velocityHigh, gravity) = (p.velocityLow.vector, p.velocityHigh.vector, p.gravity.vector)
        (wind, drag, wander) = (p.wind, p.drag, p.wander)
        life = SIMD2(p.life.0, p.life.1)
        cycle = SIMD2(p.cycle.0, p.cycle.1)
        size = SIMD2(p.size.0, p.size.1)
        (stretch, colorStart, colorEnd) = (p.stretch, p.colorStart.vector, p.colorEnd.vector)
        letters = ParticleLetters(codes.accept(p.glyphs))
        spin = SIMD2(p.spin.0, p.spin.1)
        (collide, bounce) = (p.collide, p.bounce)
        splashes = ParticleLetters((try? p.splashes.bytes()) ?? [])
        (splashCount, splashSize, splashLife) = (p.splashCount, p.splashSize, p.splashLife)
        (rings, farFade, lit, seed) = (p.rings, p.farFade, p.lit, p.seed)
    }

    var hasSplashes: Bool { collide && splashCount > 0 }

    func bounds(centre: F3, windSpeed: Float) -> (lo: F3, hi: F3) {
        if followCamera { return (centre - F3(repeating: 1000), centre + F3(repeating: 1000)) }
        let speed = max(simd_length(velocityLow), simd_length(velocityHigh)) + windSpeed * wind
        let reach = min(1000, speed * life.y + 0.5 * simd_length(gravity) * life.y * life.y + wander * life.y + max(size.x, size.y))
        let half = area * 0.5 + F3(repeating: reach)
        return (centre - half, centre + half)
    }
}

struct ParticleLetters: Equatable {
    static let star = ParticleLetters(Array("*".utf8))
    static let empty = ParticleLetters([])

    let count: Int
    let packed: SIMD4<UInt32>

    var bytes: [UInt8] {
        let glyphs = LoomPackedGlyphs(words: (packed.x, packed.y, packed.z, packed.w))
        return (try? loom_particle_letters(glyphs, count).bytes()) ?? []
    }

    init(_ bytes: [UInt8]) {
        count = bytes.count
        packed = ParticlesGPU.pack(bytes)
    }
}

struct ParticlesGPU {
    var box = F4.zero
    var boxSize = F4.zero
    var velocityLow = F4.zero
    var velocityHigh = F4.zero
    var accel = F4.zero
    var life = F4.zero
    var size = F4.zero
    var colorStart = F4.zero
    var colorEnd = F4.zero
    var spin = F4.zero
    var grid = F4.zero
    var wind = F4.zero
    var codes = SIMD4<UInt32>(repeating: 0)
    var splashCodes = SIMD4<UInt32>(repeating: 0)
    var counts = SIMD4<UInt32>(repeating: 0)

    static func pack(_ bytes: [UInt8]) -> SIMD4<UInt32> {
        let w = loom_particle_codes(bytes, bytes.count).words
        return SIMD4(w.0, w.1, w.2, w.3)
    }

    init() {}

    init(_ p: ParticlesSpec3D, count: Int, centre: F3, windVelocity: F3, heights: ParticleHeights3D?) {
        let span = p.followCamera ? max(p.area.x, p.area.z) : 0
        box = F4(centre, p.followCamera ? 1 : 0)
        boxSize = F4(p.area, span)
        velocityLow = F4(p.velocityLow, p.drag)
        velocityHigh = F4(p.velocityHigh, 0)
        accel = F4(p.gravity, p.wander)
        life = F4(p.life.x, p.life.y, p.cycle.x, p.cycle.y)
        size = F4(p.size.x, p.size.y, p.stretch, p.farFade)
        colorStart = F4(p.colorStart, p.lit ? 1 : 0)
        colorEnd = F4(p.colorEnd, p.bounce)
        spin = F4(p.spin.x, p.spin.y, p.splashSize, p.splashLife)
        grid = F4(heights?.origin.x ?? 0, heights?.origin.y ?? 0, heights?.cell ?? 1, p.collide && heights != nil ? 1 : 0)
        wind = F4(windVelocity * p.wind, 0)
        codes = p.letters.packed
        splashCodes = p.splashes.packed
        counts = SIMD4(UInt32(min(16, p.letters.count)), UInt32(count), UInt32(p.hasSplashes ? p.splashCount : 0) | UInt32(min(16, p.splashes.count)) << 8, p.seed)
    }
}

final class ParticleHeights3D {
    static let side = 48
    private static let coordinateLimit: Float = 1e15
    private(set) var origin = SIMD2<Float>.zero
    private(set) var cell: Float = 1
    private var lastUpdate: (center: SIMD2<Float>, time: Double)?
    private(set) var heights = [Float](repeating: 0, count: side * side)

    func update(scene: Scene3DModel, center: SIMD2<Float>, extent: Float) -> Bool {
        guard abs(center.x) <= Self.coordinateLimit, abs(center.y) <= Self.coordinateLimit,
              (0...Self.coordinateLimit).contains(extent), scene.time.isFinite else { return false }
        let size = max(0.05, extent * 2 / Float(Self.side))
        if let lastUpdate, simd_length(center - lastUpdate.center) <= size * 2, abs(size - cell) <= 1e-4,
           scene.time - lastUpdate.time <= 0.25, scene.time >= lastUpdate.time { return false }
        guard rebuild(scene: scene, center: center, cell: size) else { return false }
        lastUpdate = (center, scene.time)
        return true
    }

    @discardableResult
    func rebuild(scene: Scene3DModel, center: SIMD2<Float>, cell: Float) -> Bool {
        let side = Self.side
        guard abs(center.x) <= Self.coordinateLimit, abs(center.y) <= Self.coordinateLimit,
              cell > 0, cell <= Self.coordinateLimit else { return false }
        let origin = ((center - cell * Float(side) / 2) / cell).rounded(.down) * cell
        guard abs(origin.x) <= Self.coordinateLimit, abs(origin.y) <= Self.coordinateLimit else { return false }
        var samples = [Float](repeating: 0, count: side * side)
        if let terrain = scene.terrainNode(nil) {
            for row in 0..<side {
                let z = origin.y + (Float(row) + 0.5) * cell
                for column in 0..<side {
                    let x = origin.x + (Float(column) + 0.5) * cell
                    samples[row * side + column] = scene.terrainSurface(terrain, x: x, z: z)?.point.y ?? 0
                }
            }
        }
        var obstacles: [Float] = []
        for n in scene.nodes where n.hasBounds && n.shown && n.castShadow && (n.kind == .mesh || n.kind == .model || n.kind == .voxels) {
            if n.parent >= 0, scene.nodes[n.parent].kind == .terrain { continue }
            obstacles.append(contentsOf: [n.lo.x, n.lo.y, n.lo.z, n.hi.x, n.hi.y, n.hi.z])
        }
        let length = samples.count
        var output = [Float](repeating: 0, count: length)
        guard loom_particle_rebuild_grid(origin.x, origin.y, cell, obstacles, obstacles.count, samples, length, &output, length) == LOOM_BRIDGE_DONE else { return false }
        self.origin = origin
        self.cell = cell
        lastUpdate = nil
        heights = output
        return true
    }

    func height(_ x: Float, _ z: Float) -> Float {
        guard abs(x) <= Self.coordinateLimit, abs(z) <= Self.coordinateLimit else { return 0 }
        func index(_ offset: Float) -> Int { Int(min(Float(Self.side - 1), max(0, (offset / cell).rounded(.down)))) }
        return heights[index(z - origin.y) * Self.side + index(x - origin.x)]
    }
}
