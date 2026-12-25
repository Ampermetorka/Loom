@usableFromInline package struct ContactColoring {
    @inlinable package static var overflow: Int { 24 }
    @inlinable static var shared: Int { 20 }
    @inlinable static var lanes: Int { 4 }

    @usableFromInline package var slots: ContiguousArray<Int32> = []
    @usableFromInline let mostPoints: Int
    @usableFromInline var taken: ContiguousArray<UInt32> = []
    @usableFromInline var counts: ContiguousArray<Int32> = []
    @usableFromInline var starts: ContiguousArray<Int32> = []
    @usableFromInline var spans: ContiguousArray<Int32> = []

    @inlinable package init(mostPoints: Int) { self.mostPoints = mostPoints }

    @inlinable package var bytes: Int { (slots.capacity + taken.capacity + counts.capacity + starts.capacity + spans.capacity) * 4 }

    @inlinable package mutating func begin(bodies: Int) {
        taken.removeAll(keepingCapacity: true)
        taken.append(contentsOf: repeatElement(0, count: bodies))
        counts.removeAll(keepingCapacity: true)
        counts.append(contentsOf: repeatElement(0, count: (Self.overflow + 1) * mostPoints))
    }

    @inlinable @inline(__always) package mutating func pick(_ a: Int, _ b: Int, dynamicA: Bool, dynamicB: Bool) -> Int {
        if dynamicA && dynamicB {
            let free = ~(taken[a] | taken[b]) & ((1 << Self.shared) - 1)
            if free == 0 { return Self.overflow }
            let color = free.trailingZeroBitCount
            taken[a] |= 1 << color
            taken[b] |= 1 << color
            return color
        }
        guard dynamicA || dynamicB else { return Self.overflow }
        let body = dynamicA ? a : b
        let free = ~taken[body] & ((1 << Self.overflow) - 2)
        if free == 0 { return Self.overflow }
        let color = free.trailingZeroBitCount
        taken[body] |= 1 << color
        return color
    }

    @inlinable @inline(__always) package mutating func count(_ color: Int, points: Int) -> UInt8 {
        let key = color * mostPoints + points - 1
        counts[key] += 1
        return UInt8(key)
    }

    @inlinable package mutating func layOut() -> (bundles: Int, points: Int) {
        starts.removeAll(keepingCapacity: true)
        spans.removeAll(keepingCapacity: true)
        var points = 0
        for key in counts.indices {
            starts.append(Int32(spans.count))
            let n = Int(counts[key]), each = key % mostPoints + 1
            for _ in 0..<(key / mostPoints == Self.overflow ? n : (n + Self.lanes - 1) / Self.lanes) {
                spans.append(Int32(points << 3 | each))
                points += each
            }
            counts[key] = 0
        }
        starts.append(Int32(spans.count))
        slots.removeAll(keepingCapacity: true)
        slots.append(contentsOf: repeatElement(-1, count: spans.count * Self.lanes))
        return (spans.count, points)
    }

    @inlinable @inline(__always) package mutating func place(_ contact: Int32, _ color: UInt8) {
        let key = Int(color), n = Int(counts[key]), first = Int(starts[key])
        counts[key] += 1
        slots[key / mostPoints == Self.overflow ? (first + n) * Self.lanes : first * Self.lanes + n] = contact
    }

    @inlinable @inline(__always) package func span(_ bundle: Int) -> (point: Int, count: Int) {
        let span = Int(spans[bundle])
        return (span >> 3, span & 7)
    }

    @inlinable @inline(__always) func bundles(of color: Int) -> Range<Int> {
        Int(starts[color * mostPoints])..<Int(starts[(color + 1) * mostPoints])
    }
}

extension StageRunner {
    @inlinable @inline(__always) package mutating func colors(_ coloring: ContactColoring, blocksPerWorker: Int, _ serialFirst: () -> Void, _ body: (Int) -> Void) {
        let overflow = coloring.bundles(of: ContactColoring.overflow)
        serial {
            serialFirst()
            for k in overflow { body(k) }
        }
        if workers == 1 {
            for k in 0..<overflow.lowerBound { body(k) }
            return
        }
        for color in 0..<ContactColoring.overflow {
            let own = coloring.bundles(of: color)
            guard !own.isEmpty else { continue }
            let blocks = workers * blocksPerWorker
            parallel(own.count, block: max(4, (own.count + blocks - 1) / blocks)) { a, b in
                for k in (own.lowerBound + a)..<(own.lowerBound + b) { body(k) }
            }
        }
    }
}

@inlinable @inline(__always) package func transpose(_ r0: SIMD4<Float>, _ r1: SIMD4<Float>, _ r2: SIMD4<Float>, _ r3: SIMD4<Float>) -> (SIMD4<Float>, SIMD4<Float>, SIMD4<Float>, SIMD4<Float>) {
    let t0 = SIMD4(lowHalf: r0.lowHalf, highHalf: r1.lowHalf)
    let t1 = SIMD4(lowHalf: r2.lowHalf, highHalf: r3.lowHalf)
    let t2 = SIMD4(lowHalf: r0.highHalf, highHalf: r1.highHalf)
    let t3 = SIMD4(lowHalf: r2.highHalf, highHalf: r3.highHalf)
    return (SIMD4(lowHalf: t0.evenHalf, highHalf: t1.evenHalf), SIMD4(lowHalf: t0.oddHalf, highHalf: t1.oddHalf),
            SIMD4(lowHalf: t2.evenHalf, highHalf: t3.evenHalf), SIMD4(lowHalf: t2.oddHalf, highHalf: t3.oddHalf))
}
