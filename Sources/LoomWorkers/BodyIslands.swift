@usableFromInline package struct BodyIslands {
    @usableFromInline var parents: ContiguousArray<Int32> = []

    @inlinable package init() {}

    @inlinable package var bytes: Int { parents.capacity * 4 }

    @inlinable package subscript(_ body: Int32) -> Int32 {
        @inline(__always) get { parents[Int(body)] }
        @inline(__always) set { parents[Int(body)] = newValue }
    }

    @inlinable package mutating func resize(_ bodies: Int) {
        if parents.count > bodies { parents.removeLast(parents.count - bodies) }
        else { parents.append(contentsOf: repeatElement(-1, count: bodies - parents.count)) }
    }

    @inlinable @inline(__always) package mutating func root(of body: Int32) -> Int32 {
        var root = self[body]
        if root == body { return body }
        while self[root] != root { root = self[root] }
        var i = body
        while self[i] != root {
            let next = self[i]
            self[i] = root
            i = next
        }
        return root
    }

    @inlinable @inline(__always) package mutating func join(_ a: Int32, _ b: Int32) {
        let first = root(of: a), second = root(of: b)
        if first != second { self[max(first, second)] = min(first, second) }
    }
}
