import LoomSIMD

package final class P3HeightSamples {
    package static let patchSide = 32
    package private(set) var heights: [Float]
    package let columns: Int
    package let rows: Int
    let step: Float

    package init(_ heights: [Float], columns: Int, rows: Int, step: Float = 0) {
        guard columns >= 2, rows >= 2,
              columns <= (1 << 21) / rows, heights.count == columns * rows else {
            self.heights = []
            self.columns = 0
            self.rows = 0
            self.step = 0
            return
        }
        self.heights = heights.allSatisfy({ p3Valid($0) }) ? heights : heights.map { p3Valid($0) ? $0 : 0 }
        self.columns = columns
        self.rows = rows
        self.step = step >= 1e-6 && p3Valid(step) ? step : 0
    }

    package func setHeight(_ height: Float, at index: Int) {
        guard heights.indices.contains(index), p3Valid(height) else { return }
        heights[index] = height
    }

    @inline(__always) func elevation(_ h: Float) -> Float {
        step > 0 ? (h / step).rounded() * step : h
    }

    func heightRange(x: Range<Int>, z: Range<Int>) -> SIMD2<Float> {
        let heights = self.heights
        var lo = Float.infinity, hi = -Float.infinity
        for j in z.lowerBound...z.upperBound {
            let row = j * columns
            for i in x.lowerBound...x.upperBound {
                let h = elevation(heights[row + i])
                lo = min(lo, h)
                hi = max(hi, h)
            }
        }
        return SIMD2(lo, hi)
    }

    package func patchHeightRanges() -> [SIMD2<Float>] {
        var ranges: [SIMD2<Float>] = []
        for j in stride(from: 0, to: rows - 1, by: Self.patchSide) {
            for i in stride(from: 0, to: columns - 1, by: Self.patchSide) {
                ranges.append(heightRange(x: i..<min(i + Self.patchSide, columns - 1), z: j..<min(j + Self.patchSide, rows - 1)))
            }
        }
        return ranges
    }
}

struct P3HeightfieldPatch {
    let samples: P3HeightSamples
    let x: Range<Int>
    let z: Range<Int>
    let cell: V3
    var bounds = P3AABB(lower: .zero, upper: .zero)

    mutating func refit(_ range: SIMD2<Float>? = nil) {
        let heights = range ?? samples.heightRange(x: x, z: z)
        let a = V3(Float(x.lowerBound), heights.x, Float(z.lowerBound)) * cell
        let b = V3(Float(x.upperBound), heights.y, Float(z.upperBound)) * cell
        bounds = P3AABB(lower: vmin3(a, b), upper: vmax3(a, b))
    }

    func visit(_ box: P3AABB, translation: V3 = .zero, _ triangle: (V3, V3, V3, UInt32) -> Void) {
        let end = P3AABB(lower: box.lower + translation, upper: box.upper + translation)
        let sweep = box.union(end)
        guard bounds.overlaps(sweep) else { return }
        let a = box.lower / cell, b = box.upper / cell
        let dx = translation.x / cell.x, dz = translation.z / cell.z
        let x0 = min(a.x, b.x), x1 = max(a.x, b.x)
        let z0 = min(a.z, b.z), z1 = max(a.z, b.z)
        func cells(_ lo: Float, _ hi: Float, _ range: Range<Int>) -> Range<Int> {
            let first = max(Float(range.lowerBound), lo.rounded(.up) - 1)
            let last = min(Float(range.upperBound - 1), hi.rounded(.down))
            return first <= last ? Int(first)..<(Int(last) + 1) : 0..<0
        }
        let heights = samples.heights
        for j in cells(z0 + min(dz, 0), z1 + max(dz, 0), z) {
            var enter: Float = 0, exit: Float = 1
            if dz != 0 {
                let near = (Float(j) - z1) / dz
                let far = (Float(j + 1) - z0) / dz
                enter = max(0, min(near, far))
                exit = min(1, max(near, far))
            }
            for i in cells(x0 + min(dx * enter, dx * exit), x1 + max(dx * enter, dx * exit), x) {
                visitCell(i, j, heights, lowY: sweep.lower.y, highY: sweep.upper.y, triangle)
            }
        }
    }

    @inline(__always) private func corners(_ i: Int, _ j: Int, _ heights: [Float]) -> (V3, V3, V3, V3) {
        let k = j * samples.columns + i
        let h0 = samples.elevation(heights[k]) * cell.y, h1 = samples.elevation(heights[k + 1]) * cell.y
        let h2 = samples.elevation(heights[k + samples.columns]) * cell.y, h3 = samples.elevation(heights[k + samples.columns + 1]) * cell.y
        let left = Float(i) * cell.x, right = Float(i + 1) * cell.x
        let back = Float(j) * cell.z, front = Float(j + 1) * cell.z
        return (V3(left, h0, back), V3(right, h1, back), V3(left, h2, front), V3(right, h3, front))
    }

    private func visitCell(_ i: Int, _ j: Int, _ heights: [Float], lowY: Float, highY: Float, _ triangle: (V3, V3, V3, UInt32) -> Void) {
        let (a, b, c, d) = corners(i, j, heights)
        let key = UInt32((j - z.lowerBound) * x.count + i - x.lowerBound) * 2
        let low = min(b.y, c.y), high = max(b.y, c.y)
        if max(a.y, high) >= lowY && min(a.y, low) <= highY {
            triangle(a, c, b, key)
        }
        if max(d.y, high) >= lowY && min(d.y, low) <= highY {
            triangle(b, c, d, key + 1)
        }
    }

    func meet(_ ray: P3TriangleRay, before limit: Double) -> (fraction: Double, normal: V3)? {
        let origin = ray.origin, direction = ray.direction
        var enter = 0.0, exit = limit
        @inline(__always) func clip(_ p: Double, _ d: Double, _ lower: Float, _ upper: Float) -> Bool {
            let lo = Double(lower), hi = Double(upper)
            if d == 0 { return p >= lo && p <= hi }
            let a = (lo - p) / d, b = (hi - p) / d
            enter = max(enter, min(a, b))
            exit = min(exit, max(a, b))
            return enter <= exit
        }
        guard clip(origin.x, direction.x, bounds.lower.x, bounds.upper.x),
              clip(origin.z, direction.z, bounds.lower.z, bounds.upper.z) else { return nil }
        func index(_ start: Double, _ size: Float, _ range: Range<Int>) -> Int {
            var lo = range.lowerBound, hi = range.upperBound
            while hi - lo > 1 {
                let mid = (lo + hi) / 2
                let boundary = Double(Float(mid) * size)
                if size > 0 ? start < boundary : start > boundary { hi = mid } else { lo = mid }
            }
            return lo
        }
        @inline(__always) func crossing(_ p: Double, _ d: Double, _ size: Float, _ index: Int, _ step: Int) -> Double {
            guard d != 0 else { return .infinity }
            let boundary = Float(index + (step > 0 ? 1 : 0)) * size
            return (Double(boundary) - p) / d
        }
        let heights = samples.heights
        var nearest: (fraction: Double, normal: V3)?
        @inline(__always) func test(_ a: V3, _ b: V3, _ c: V3, _ u: SIMD2<Double>, _ v: SIMD2<Double>, _ w: SIMD2<Double>) {
            guard ray.crosses(u, v, w), let found = ray.meet(a, b, c, before: nearest?.fraction ?? limit) else { return }
            nearest = found
            exit = min(exit, found.fraction)
        }
        var i = index(origin.x + direction.x * enter, cell.x, x), j = index(origin.z + direction.z * enter, cell.z, z)
        let stepX = direction.x * Double(cell.x) >= 0 ? 1 : -1
        let stepZ = direction.z * Double(cell.z) >= 0 ? 1 : -1
        var tx = crossing(origin.x, direction.x, cell.x, i, stepX), tz = crossing(origin.z, direction.z, cell.z, j, stepZ)
        while x.contains(i) && z.contains(j) {
            let (a, b, c, d) = corners(i, j, heights)
            let pa = ray.project(a), pb = ray.project(b), pc = ray.project(c), pd = ray.project(d)
            test(a, c, b, pa, pc, pb)
            test(b, c, d, pb, pc, pd)
            if min(tx, tz) >= exit { break }
            let nextX = tx <= tz, nextZ = tz <= tx
            if nextX {
                i += stepX
                tx = crossing(origin.x, direction.x, cell.x, i, stepX)
            }
            if nextZ {
                j += stepZ
                tz = crossing(origin.z, direction.z, cell.z, j, stepZ)
            }
        }
        return nearest
    }
}

extension P3Proxy {
    func bounds(in xf: P3Transform) -> P3AABB {
        var lo = xf.apply(vertex(0)), hi = lo
        for i in 1..<count {
            let p = xf.apply(vertex(i))
            lo = vmin3(lo, p)
            hi = vmax3(hi, p)
        }
        return P3AABB(lower: lo, upper: hi).inflated(radius)
    }
}
