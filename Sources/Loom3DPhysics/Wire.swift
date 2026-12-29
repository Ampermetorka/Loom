import CLoomBridge
import LoomSIMD

enum P3WireOp {
    static let setProfiling: UInt8 = 0x03

    static let createBody: UInt8 = 0x10
    static let destroyBody: UInt8 = 0x11
    static let setMass: UInt8 = 0x12
    static let setTransform: UInt8 = 0x13
    static let setLinearVelocity: UInt8 = 0x14
    static let setAngularVelocity: UInt8 = 0x15
    static let applyLinearImpulse: UInt8 = 0x16
    static let applyAngularImpulse: UInt8 = 0x17
    static let applyForce: UInt8 = 0x18
    static let applyTorque: UInt8 = 0x19
    static let wake: UInt8 = 0x1A
    static let sleep: UInt8 = 0x1B

    static let addShape: UInt8 = 0x20
    static let addShapes: UInt8 = 0x21
    static let addHeightfieldPrepared: UInt8 = 0x22
    static let refitHeightfield: UInt8 = 0x23

    static let createJoint: UInt8 = 0x30
    static let destroyJoint: UInt8 = 0x31
    static let setMotorSpeed: UInt8 = 0x32

    static let particleColliders: UInt8 = 0x53
    static let hingeAngle: UInt8 = 0x54
    static let sliderTranslation: UInt8 = 0x55
    static let memoryReport: UInt8 = 0x56
    static let contactImpulse: UInt8 = 0x57

    static let sceneGround: UInt8 = 0x60
    static let sceneTower: UInt8 = 0x61
    static let scenePyramid: UInt8 = 0x62
    static let sceneSquarePyramid: UInt8 = 0x63
    static let sceneHeightfieldGround: UInt8 = 0x64
    static let sceneWalls: UInt8 = 0x65
    static let sceneMixed: UInt8 = 0x66
}

struct P3WireWriter {
    var bytes: [UInt8]

    init(capacity: Int = 256) {
        bytes = []
        bytes.reserveCapacity(capacity)
    }

    @inline(__always) mutating func resetForBatch() {
        bytes.removeAll(keepingCapacity: true)
        bytes.append(0)
        bytes.append(0)
        bytes.append(0)
        bytes.append(0)
    }

    @inline(__always) mutating func patchBatchCount(_ count: UInt32) {
        bytes[0] = UInt8(truncatingIfNeeded: count)
        bytes[1] = UInt8(truncatingIfNeeded: count >> 8)
        bytes[2] = UInt8(truncatingIfNeeded: count >> 16)
        bytes[3] = UInt8(truncatingIfNeeded: count >> 24)
    }

    @inline(__always) mutating func u8(_ v: UInt8) {
        bytes.append(v)
    }

    @inline(__always) mutating func bool(_ v: Bool) {
        bytes.append(v ? 1 : 0)
    }

    @inline(__always) mutating func u32(_ v: UInt32) {
        bytes.append(UInt8(truncatingIfNeeded: v))
        bytes.append(UInt8(truncatingIfNeeded: v >> 8))
        bytes.append(UInt8(truncatingIfNeeded: v >> 16))
        bytes.append(UInt8(truncatingIfNeeded: v >> 24))
    }

    @inline(__always) mutating func i32(_ v: Int32) {
        u32(UInt32(bitPattern: v))
    }

    @inline(__always) mutating func f32(_ v: Float) {
        u32(v.bitPattern)
    }

    @inline(__always) mutating func v3(_ v: V3) {
        f32(v.x)
        f32(v.y)
        f32(v.z)
    }

    @inline(__always) mutating func quat(_ q: Quat) {
        f32(q.vector.x)
        f32(q.vector.y)
        f32(q.vector.z)
        f32(q.vector.w)
    }

    @inline(__always) mutating func transform(_ xf: P3Transform) {
        v3(xf.p)
        quat(xf.q)
    }

    mutating func bodyDef(_ d: P3BodyDef) {
        u8(d.type.rawValue)
        v3(d.position)
        quat(d.rotation)
        v3(d.linearVelocity)
        v3(d.angularVelocity)
        f32(d.linearDamping)
        f32(d.angularDamping)
        f32(d.gravityScale)
        var flags: UInt8 = 0
        if d.bullet { flags |= 1 }
        if d.fixedRotation { flags |= 2 }
        if d.awake { flags |= 4 }
        if d.sleepEnabled { flags |= 8 }
        u8(flags)
        i32(d.userData)
    }

    mutating func shapeDef(_ d: P3ShapeDef) {
        f32(d.density)
        f32(d.friction)
        f32(d.restitution)
        var flags: UInt8 = 0
        if d.isSensor { flags |= 1 }
        if d.enableEvents { flags |= 2 }
        u8(flags)
        u32(d.category)
        u32(d.mask)
        v3(d.position)
        quat(d.rotation)
        i32(d.userData)
    }

    mutating func geometry(_ g: P3Geometry) {
        switch g {
        case let .sphere(radius):
            u8(0)
            f32(radius)
        case let .box(halfExtents):
            u8(1)
            v3(halfExtents)
        case let .capsule(halfHeight, radius):
            u8(2)
            f32(halfHeight)
            f32(radius)
        case let .hull(points):
            u8(3)
            u32(UInt32(points.count))
            for p in points { v3(p) }
        case let .mesh(vertices, indices):
            u8(4)
            u32(UInt32(vertices.count))
            for v in vertices { v3(v) }
            u32(UInt32(indices.count))
            for i in indices { i32(i) }
        case let .heightfield(heights, rows, columns, cellSize):
            u8(5)
            u32(UInt32(max(0, rows)))
            u32(UInt32(max(0, columns)))
            v3(cellSize)
            u32(UInt32(heights.count))
            for h in heights { f32(h) }
        }
    }

    mutating func jointDef(_ d: P3JointDef) {
        u8(d.type.rawValue)
        i32(d.bodyA)
        i32(d.bodyB)
        var flags: UInt8 = 0
        if d.worldAnchor != nil { flags |= 1 }
        if d.worldAnchorB != nil { flags |= 2 }
        if d.worldAxis != nil { flags |= 4 }
        if d.collideConnected { flags |= 8 }
        if d.enableLimit { flags |= 16 }
        if d.enableMotor { flags |= 32 }
        if d.enableSpring { flags |= 64 }
        u8(flags)
        if let a = d.worldAnchor { v3(a) }
        if let b = d.worldAnchorB { v3(b) }
        if let ax = d.worldAxis { v3(ax) }
        v3(d.localAnchorA)
        v3(d.localAnchorB)
        v3(d.localAxisA)
        f32(d.lower)
        f32(d.upper)
        f32(d.motorSpeed)
        f32(d.maxMotorForce)
        f32(d.hertz)
        f32(d.dampingRatio)
        f32(d.length)
    }
}

struct P3WireReader {
    let bytes: [UInt8]
    var pos: Int
    let end: Int

    init(_ bytes: [UInt8], start: Int = 0, end: Int? = nil) {
        self.bytes = bytes
        self.pos = start
        self.end = min(end ?? bytes.count, bytes.count)
    }

    @inline(__always) mutating func u8() -> UInt8 {
        guard pos < end else { return 0 }
        let v = bytes[pos]
        pos += 1
        return v
    }

    @inline(__always) mutating func bool() -> Bool {
        u8() != 0
    }

    @inline(__always) mutating func u32() -> UInt32 {
        guard pos + 4 <= end else { pos = end; return 0 }
        let value = p3ReadU32(bytes, at: pos)
        pos += 4
        return value
    }

    @inline(__always) mutating func i32() -> Int32 {
        Int32(bitPattern: u32())
    }

    @inline(__always) mutating func u64() -> UInt64 {
        let lo = UInt64(u32())
        let hi = UInt64(u32())
        return lo | (hi << 32)
    }

    @inline(__always) mutating func f32() -> Float {
        Float(bitPattern: u32())
    }

    @inline(__always) mutating func v3() -> V3 {
        V3(f32(), f32(), f32())
    }

    @inline(__always) mutating func f4() -> SIMD4<Float> {
        SIMD4(f32(), f32(), f32(), f32())
    }

    @inline(__always) mutating func quat() -> Quat {
        Quat(vector: f4())
    }

    @inline(__always) mutating func transform() -> P3Transform {
        P3Transform(p: v3(), q: quat())
    }

    mutating func optionalString() -> String? {
        let n = Int(u32())
        guard n > 0, pos + n <= end else { return nil }
        let s = String(decoding: bytes[pos..<(pos + n)], as: UTF8.self)
        pos += n
        return s
    }

    mutating func contactEvent() -> P3ContactEvent {
        P3ContactEvent(shapeA: i32(), shapeB: i32(), bodyA: i32(), bodyB: i32(), point: v3(), normal: v3(), speed: f32())
    }

}

@inline(__always) func p3ReadU32(_ bytes: [UInt8], at offset: Int) -> UInt32 {
    let b0 = UInt32(bytes[offset])
    let b1 = UInt32(bytes[offset + 1]) << 8
    let b2 = UInt32(bytes[offset + 2]) << 16
    let b3 = UInt32(bytes[offset + 3]) << 24
    return b0 | b1 | b2 | b3
}

@inline(__always) func p3ReadI32(_ bytes: [UInt8], at offset: Int) -> Int32 {
    Int32(bitPattern: p3ReadU32(bytes, at: offset))
}

@inline(__always) func p3ReadF32(_ bytes: [UInt8], at offset: Int) -> Float {
    Float(bitPattern: p3ReadU32(bytes, at: offset))
}

@inline(__always) func p3ReadV3(_ bytes: [UInt8], at offset: Int) -> V3 {
    V3(p3ReadF32(bytes, at: offset), p3ReadF32(bytes, at: offset + 4), p3ReadF32(bytes, at: offset + 8))
}

@inline(__always) func p3ReadQuat(_ bytes: [UInt8], at offset: Int) -> Quat {
    Quat(vector: SIMD4(p3ReadF32(bytes, at: offset), p3ReadF32(bytes, at: offset + 4), p3ReadF32(bytes, at: offset + 8), p3ReadF32(bytes, at: offset + 12)))
}

enum P3FFI {
    static func worldExec(_ handle: UInt64, input: [UInt8], out: inout [UInt8]) -> Int {
        let length = loom_physics_world_update(handle, input, input.count, &out, out.count)
        return finish(handle, length, &out)
    }

    static func finish(_ handle: UInt64, _ expected: Int, _ out: inout [UInt8]) -> Int {
        var length = expected
        guard length > out.count else { return length }
        let needed = max(length, out.count * 2)
        out.append(contentsOf: repeatElement(0, count: needed - out.count))
        let rc = loom_physics_world_read_out(handle, &out, out.count, &length)
        return rc == Int32(LOOM_PHYSICS_OK) ? length : 0
    }
}
