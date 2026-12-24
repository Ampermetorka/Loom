import Foundation
import LoomSIMD

public struct P3ShapeCastHit: Equatable {
    public var shape: Int32
    public var body: Int32
    public var point: V3
    public var normal: V3
    public var fraction: Float
}

public enum P3QueryShape {
    case sphere(radius: Float)
    case box(halfExtents: V3)
    case capsule(halfHeight: Float, radius: Float)

    fileprivate var isValid: Bool {
        switch self {
        case let .sphere(radius): return radius >= 0 && p3Valid(radius)
        case let .box(half): return half.x >= 0 && half.y >= 0 && half.z >= 0 && p3Valid(half)
        case let .capsule(halfHeight, radius): return halfHeight >= 0 && radius >= 0 && p3Valid(halfHeight) && p3Valid(radius)
        }
    }
}

struct P3TriangleRay {
    let origin: SIMD3<Double>
    let direction: SIMD3<Double>
    private let axis: Int

    init?(from start: V3, to end: V3) {
        origin = SIMD3<Double>(start)
        direction = SIMD3<Double>(end) - origin
        let side = abs(direction.x) > abs(direction.y) ? 0 : 1
        axis = abs(direction[side]) > abs(direction.z) ? side : 2
        guard direction[axis] != 0 else { return nil }
    }

    @inline(__always) func project(_ p: V3) -> SIMD2<Double> {
        let v = SIMD3<Double>(p) - origin, d = direction
        switch axis {
        case 0: return SIMD2(v.y * d.x - v.x * d.y, v.z * d.x - v.x * d.z)
        case 1: return SIMD2(v.z * d.y - v.y * d.z, v.x * d.y - v.y * d.x)
        default: return SIMD2(v.x * d.z - v.z * d.x, v.y * d.z - v.z * d.y)
        }
    }

    @inline(__always) func crosses(_ u: SIMD2<Double>, _ v: SIMD2<Double>, _ w: SIMD2<Double>) -> Bool {
        let ab = u.x * v.y - u.y * v.x
        let bc = v.x * w.y - v.y * w.x
        let ca = w.x * u.y - w.y * u.x
        return min(ab, bc, ca) >= 0 || max(ab, bc, ca) <= 0
    }

    func meet(_ a: V3, _ b: V3, _ c: V3, before limit: Double) -> (fraction: Double, normal: V3)? {
        let p = SIMD3<Double>(a)
        let n = simd_cross(SIMD3<Double>(b) - p, SIMD3<Double>(c) - p)
        let denominator = simd_dot(n, direction)
        guard denominator != 0 else { return nil }
        let t = simd_dot(n, p - origin) / denominator
        guard t >= 0, t < limit else { return nil }
        return (t, V3(simd_normalize(denominator > 0 ? -n : n)))
    }
}

extension P3World {
    public func rayCastClosest(from p1: V3, to p2: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3RayHit? {
        guard p3Valid(p1), p3Valid(p2) else { return nil }
        let path = P3TreePath(from: p1, to: p2)
        let shapes = self.shapes, sims = self.sims
        var best: P3RayHit?, limit: Float = 1
        for pass in 0..<2 {
            let tree = pass == 0 ? staticTree : dynamicTree
            var i = tree.root
            while let s = tree.next(&i, crossing: path, before: limit) {
                guard shapes[s].flags & P3ShapeFlags.sensor == 0, shapes[s].category & mask != 0,
                      let hit = rayCastShape(s, shapes, sims, p1, p2, limit) else { continue }
                best = hit
                limit = hit.fraction
            }
        }
        return best
    }

    private func rayCastShape(_ s: Int32, _ shapes: P3Buffer<P3ShapeData>, _ sims: P3Buffer<P3BodySim>, _ p1: V3, _ p2: V3, _ maxF: Float) -> P3RayHit? {
        let sh = shapes[s]
        let xf = sims[sh.body].transform.mul(sh.local)
        let a = xf.invApply(p1), b = xf.invApply(p2)
        let d = b - a
        var bestT = maxF
        var bestN = V3.zero
        var hit = false
        func hitAt(_ t: Double, normal: V3) -> P3RayHit {
            let start = SIMD3<Double>(p1)
            let point = V3(start + t * (SIMD3<Double>(p2) - start))
            return P3RayHit(shape: s, body: sh.body, point: point, normal: rotate(xf.q, normal), fraction: Float(t))
        }
        switch sh.kind {
        case .sphere, .capsule:
            let origin = SIMD3<Double>(a), direction = SIMD3<Double>(b) - origin
            let radius = Double(sh.radius)
            var limit = Double(maxF)
            func intersect(_ offset: SIMD3<Double>, _ motion: SIMD3<Double>, side: Bool = false) {
                let lengthSquared = simd_length_squared(motion)
                guard lengthSquared > 0 else { return }
                let discriminant = radius * radius * lengthSquared - simd_length_squared(simd_cross(offset, motion))
                guard discriminant >= 0 else { return }
                let t = (-simd_dot(offset, motion) - discriminant.squareRoot()) / lengthSquared
                guard t >= 0, t < limit else { return }
                if side && abs(origin.y + t * direction.y) > Double(sh.halfHeight) { return }
                limit = t
                bestN = norm3(V3(offset + t * motion))
                hit = true
            }
            if sh.kind == .sphere {
                intersect(origin, direction)
            } else {
                let height = Double(sh.halfHeight)
                let axisPoint = SIMD3<Double>(0, min(height, max(-height, origin.y)), 0)
                guard simd_length_squared(origin - axisPoint) >= radius * radius else { return nil }
                intersect(origin - SIMD3(0, height, 0), direction)
                intersect(origin + SIMD3(0, height, 0), direction)
                intersect(SIMD3(origin.x, 0, origin.z), SIMD3(direction.x, 0, direction.z), side: true)
            }
            guard hit else { return nil }
            return hitAt(limit, normal: bestN)
        case .poly:
            let poly = polys[sh.poly]
            let planes = P3Rows(polyPlanes, from: poly.planeStart)
            var lower = -Float.infinity, upper = bestT
            var normal = V3.zero
            var inside = true
            for f in 0..<Int(poly.fCount) {
                let pl = planes[f]
                let n = V3(pl.x, pl.y, pl.z)
                let num = pl.w - dot3(n, a)
                let den = dot3(n, d)
                if den == 0 {
                    if num < 0 { inside = false; break }
                } else if den < 0 && num < lower * den {
                    lower = num / den
                    normal = n
                } else if den > 0 && num < upper * den {
                    upper = num / den
                }
                if upper < lower { inside = false; break }
            }
            if inside && lower >= 0 && upper > 0 && lower < bestT {
                bestT = lower
                bestN = normal
                hit = true
            }
        case .triangle:
            guard let ray = P3TriangleRay(from: a, to: b) else { return nil }
            let verts = P3Rows(polyVerts, from: polys[sh.poly].vStart)
            let v0 = verts[0], v1 = verts[1], v2 = verts[2]
            guard ray.crosses(ray.project(v0), ray.project(v1), ray.project(v2)),
                  let found = ray.meet(v0, v1, v2, before: Double(maxF)) else { return nil }
            return hitAt(found.fraction, normal: found.normal)
        case .heightfield:
            guard let ray = P3TriangleRay(from: a, to: b),
                  let found = heightfieldPatch(sh.poly)?.meet(ray, before: Double(maxF)) else { return nil }
            return hitAt(found.fraction, normal: found.normal)
        }
        guard hit else { return nil }
        let point = p1 + bestT * (p2 - p1)
        return P3RayHit(shape: s, body: sh.body, point: point, normal: rotate(xf.q, bestN), fraction: bestT)
    }

    func queryProxy(_ q: P3QueryShape) -> P3Proxy {
        switch q {
        case let .sphere(r): return P3Proxy(point: .zero, radius: max(0, r))
        case let .capsule(hh, r): return P3Proxy(segment: V3(0, hh, 0), V3(0, -hh, 0), radius: max(0, r))
        case let .box(h): return P3Proxy(box: h)
        }
    }

    public func overlap(_ shape: P3QueryShape, at xf: P3Transform, mask: UInt32 = 0xFFFF_FFFF, _ results: inout [Int32]) {
        results.removeAll(keepingCapacity: true)
        guard shape.isValid, p3Valid(xf.p), p3Valid(xf.q) else { return }
        let proxy = queryProxy(shape)
        let box = proxy.bounds(in: xf)
        let shapes = self.shapes, sims = self.sims
        @inline(__always) func visit(_ s: Int32) {
            guard shapes[s].category & mask != 0 else { return }
            let other = sims[shapes[s].body].transform.mul(shapes[s].local)
            var overlaps = false
            visitProxies(s, bounds: proxy.bounds(in: other.invMul(xf))) { target in
                guard !overlaps else { return }
                let out = p3Distance(proxy, target, xf.invMul(other))
                overlaps = out.overlap || out.distance <= 0
            }
            if overlaps { results.append(s) }
        }
        staticTree.visit(box) { visit($0) }
        dynamicTree.visit(box) { visit($0) }
        results.sort()
    }

    public func shapeCast(_ shape: P3QueryShape, from xf: P3Transform, translation: V3, mask: UInt32 = 0xFFFF_FFFF) -> P3ShapeCastHit? {
        shapeCast(shape, from: xf, translation: translation, mask: mask, ignoringSeparatingInitialHits: false)
    }

    package func shapeCast(_ shape: P3QueryShape, from xf: P3Transform, translation: V3, mask: UInt32, ignoringSeparatingInitialHits: Bool, ignoring body: Int32 = -1) -> P3ShapeCastHit? {
        guard p3Valid(translation), p3Valid(xf.p), p3Valid(xf.q), shape.isValid else { return nil }
        let proxy = queryProxy(shape)
        let start = proxy.bounds(in: xf)
        let box = start.union(P3AABB(lower: start.lower + translation, upper: start.upper + translation))
        var best: P3ShapeCastHit?
        let len = len3(translation)
        guard len > 1e-9 else { return nil }
        let shapes = self.shapes, sims = self.sims
        @inline(__always) func visit(_ s: Int32) {
            guard shapes[s].fat.overlaps(box), shapes[s].body != body, shapes[s].category & mask != 0, shapes[s].flags & P3ShapeFlags.sensor == 0 else { return }
            let other = sims[shapes[s].body].transform.mul(shapes[s].local)
            visitProxies(s, bounds: proxy.bounds(in: other.invMul(xf)).inflated(p3LinearSlop),
                         translation: invRotate(other.q, translation)) { otherProxy in
                var t: Float = 0
                let limit = best?.fraction ?? 1
                for _ in 0..<30 {
                    let cur = P3Transform(p: xf.p + translation * t, q: xf.q)
                    let out = p3Distance(proxy, otherProxy, cur.invMul(other))
                    if out.overlap || out.distance <= p3LinearSlop {
                        if t <= limit {
                            let n = rotate(cur.q, out.normal)
                            if t == 0 && ignoringSeparatingInitialHits && dot3(translation, n) <= 1e-5 * len { return }
                            best = P3ShapeCastHit(shape: s, body: shapes[s].body, point: cur.apply(out.pointB), normal: -n, fraction: t)
                        }
                        return
                    }
                    let n = rotate(cur.q, out.normal)
                    let approach = dot3(translation, n)
                    if approach <= 1e-9 { return }
                    t += (out.distance - 0.5 * p3LinearSlop) / approach
                    if t > limit { return }
                }
            }
        }
        let middle = start.center, reach = simd_max(simd_abs(box.lower), simd_abs(box.upper))
        let margin = p3AABBMargin + 8 * .ulpOfOne * max(reach.x, reach.y, reach.z)
        let path = P3TreePath(from: middle, to: middle + translation, extents: start.inflated(margin).extents)
        for pass in 0..<2 {
            let tree = pass == 0 ? staticTree : dynamicTree
            var i = tree.root
            while let s = tree.next(&i, crossing: path, before: best?.fraction ?? 1) { visit(s) }
        }
        return best
    }
}

extension P3World {
    public func bodyOwningShape(_ shape: Int32) -> Int32 { shapeBody(shape) }

    public func particleColliders(limit: Int, includeSensors: Bool = false)
        -> [(pose: P3Transform, half: V3, radius: Float, category: UInt32, mask: UInt32, sensor: Bool, body: Int32)] {
        guard limit > 0 else { return [] }
        var output: [(P3Transform, V3, Float, UInt32, UInt32, Bool, Int32)] = []
        for i in 0..<shapes.count {
            let shape = shapes[i]
            guard shape.flags & P3ShapeFlags.alive != 0, shape.mask != 0 else { continue }
            let sensor = shape.flags & P3ShapeFlags.sensor != 0
            if sensor && !includeSensors { continue }
            var pose = shapeTransform(Int32(i), sims[shape.body].transform)
            var radius: Float = 0
            let half: V3
            switch shape.kind {
            case .sphere, .capsule:
                half = V3(0, shape.halfHeight, 0)
                radius = shape.radius
            case .poly, .triangle, .heightfield:
                let box = localBounds(kind: shape.kind, poly: shape.poly)
                pose.p = pose.apply(box.center)
                half = box.extents
            }
            output.append((pose, half, radius, shape.category, shape.mask, sensor, shape.body))
            if output.count >= limit { break }
        }
        return output
    }
}
