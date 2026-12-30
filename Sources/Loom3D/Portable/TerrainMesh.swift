import CLoomBridge
import LoomBridge
import LoomSIMD

struct TerrainTile {
    let grid: TerrainGrid
    let x: Range<Int>
    let z: Range<Int>
    private let chunk: UInt32

    init(_ grid: TerrainGrid, chunk: Int) {
        self.grid = grid
        self.chunk = UInt32(chunk)
        let side = TerrainGrid.chunkSide
        let left = (chunk % grid.chunksX) * side, back = (chunk / grid.chunksX) * side
        x = left..<min(left + side, grid.width)
        z = back..<min(back + side, grid.depth)
    }

    func height(_ i: Int, _ j: Int) -> Float {
        grid.sample(min(max(i, 0), grid.width), min(max(j, 0), grid.depth))
    }

    func mesh() -> MeshData {
        Self.entries(grid, [Int(chunk)], heights: grid.samples!.heights, packed: false).first?.entry.data ?? MeshData()
    }

    static let stripIndices: [UInt16] = {
        let side = TerrainGrid.chunkSide
        var indices = [UInt16](repeating: 0, count: (side / 8) * side * 19)
        return loom_terrain_strip_indices(&indices, indices.count) == LOOM_BRIDGE_DONE ? indices : []
    }()

    static let quadIndices: [UInt16] = {
        let side = TerrainGrid.chunkSide
        var indices = [UInt16](repeating: 0, count: side * side * 5 * 6)
        return loom_terrain_quad_indices(&indices, indices.count) == LOOM_BRIDGE_DONE ? indices : []
    }()

    var fullSmooth: Bool {
        !grid.blocks && x.count == TerrainGrid.chunkSide && z.count == TerrainGrid.chunkSide
    }

    private static func packedWordCount(_ width: Int, _ depth: Int) -> Int {
        width + depth + 5 * ((width * depth + 1) / 2)
    }

    static let smoothWordCount = packedWordCount(TerrainGrid.chunkSide + 1, TerrainGrid.chunkSide + 1)

    private static func packedEntry(_ metadata: LoomTerrainEntry) -> MeshEntry {
        MeshEntry(lo: F3(metadata.lo.0, metadata.lo.1, metadata.lo.2),
                  hi: F3(metadata.hi.0, metadata.hi.1, metadata.hi.2), triangles: Int(metadata.triangles))
    }

    func blockEntry() -> MeshEntry {
        Self.entries(grid, [Int(chunk)], heights: grid.samples!.heights).first?.entry ?? MeshEntry(MeshData())
    }

    func appendSmooth(to words: inout [UInt32]) -> MeshEntry {
        let heights = grid.samples!.heights
        let count = Self.packedWordCount(x.count + 1, z.count + 1)
        var result = [UInt32](repeating: 0, count: count), entry = LoomTerrainEntry()
        guard loom_terrain_smooth_page(grid.bridgeGrid, grid.bridgeStops, grid.bridgeStops.count, [chunk], 1,
                                       heights, heights.count, &result, count, &entry) == LOOM_BRIDGE_DONE else {
            return MeshEntry(MeshData())
        }
        words.append(contentsOf: result)
        return Self.packedEntry(entry)
    }

    static func smoothPage(_ grid: TerrainGrid, _ indices: [Int], heights: [Float],
                           base: TerrainBaseVertices? = nil, offsets: [UInt32] = [], original: [Float] = [])
        -> [(index: Int, entry: MeshEntry)] {
        guard !indices.isEmpty else { return [] }
        var entries = [LoomTerrainEntry](repeating: .init(), count: indices.count)
        var words: [UInt32]?
        var edited = false
        if base != nil && offsets.count == indices.count {
            let sources = zip(indices, offsets).map { LoomTerrainSource(chunk: UInt32($0.0), offset: $0.1) }
            let result = loom_terrain_edited_page(grid.bridgeGrid, grid.bridgeStops, grid.bridgeStops.count, sources,
                sources.count, heights, heights.count, original, original.count, &entries)
            words = try? result.data.numbers()
            edited = result.edited
        }
        if words == nil {
            let count = indices.count * smoothWordCount
            var packed = [UInt32](repeating: 0, count: count)
            guard loom_terrain_smooth_page(grid.bridgeGrid, grid.bridgeStops, grid.bridgeStops.count,
                    indices.map(UInt32.init), indices.count, heights, heights.count, &packed, count, &entries) == LOOM_BRIDGE_DONE else {
                guard indices.count > 1 else { return [] }
                return indices.enumerated().flatMap { slot, index in
                    smoothPage(grid, [index], heights: heights, base: base,
                               offsets: offsets.count == indices.count ? [offsets[slot]] : [], original: original)
                }
            }
            words = packed
            edited = false
        }
        guard let words else { return [] }
        let size = edited ? TerrainGrid.chunkSide + 2 : smoothWordCount
        guard edited || words.count == indices.count * size else { return [] }
        let page = MeshEntry(lo: .zero, hi: .zero, triangles: TerrainGrid.chunkSide * TerrainGrid.chunkSide * 2)
        page.geometry = .smoothPage
        page.terrainWords = words
        if edited { page.terrainBase = base }
        return zip(indices, entries).compactMap { index, metadata in
            guard Int(metadata.offset) <= words.count - size,
                  Int(metadata.length) >= size, Int(metadata.length) <= words.count - Int(metadata.offset) else { return nil }
            let entry = packedEntry(metadata)
            entry.vertexOffset = metadata.offset
            entry.terrainPage = page
            return (index, entry)
        }
    }

    static func entries(_ grid: TerrainGrid, _ indices: [Int], heights: [Float], packed: Bool = true)
        -> [(index: Int, entry: MeshEntry)] {
        guard !indices.isEmpty else { return [] }
        var metadata = [LoomTerrainEntry](repeating: .init(), count: indices.count)
        let result = loom_terrain_mesh_entries(grid.bridgeGrid, grid.bridgeStops, grid.bridgeStops.count,
            indices.map(UInt32.init), indices.count, heights, heights.count, packed, &metadata)
        guard let words = try? result.numbers() else {
            guard indices.count > 1 else { return [] }
            return indices.flatMap { entries(grid, [$0], heights: heights, packed: packed) }
        }
        return zip(indices, metadata).compactMap { index, item in
            let start = Int(item.offset), size = Int(item.length)
            guard start <= words.count, size <= words.count - start else { return nil }
            let payload = words[start..<(start + size)]
            let entry: MeshEntry
            if item.packed != 0 {
                entry = packedEntry(item)
                entry.geometry = .blockQuads
                entry.terrainWords = Array(payload)
            } else {
                entry = MeshEntry(MeshData.bridgeMesh(payload))
                entry.geometry = .terrain
            }
            return (index, entry)
        }
    }
}
