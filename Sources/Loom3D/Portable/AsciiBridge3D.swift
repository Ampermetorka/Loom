import CLoomBridge
import LoomBridge
import LoomSIMD

private extension AsciiGlyphSet {
    var counts: UInt32 {
        UInt32(ramp.count) | UInt32(water.count) << 8 | UInt32(grass.count) << 16 | UInt32(stars.count) << 24
    }
}

enum AsciiCells3D {
    static let samplesX = 6
    static let samplesY = 8
}

extension AsciiInput3D {
    func uniforms(_ glyphs: AsciiGlyphSet, target: SIMD2<Int>) -> [F4] {
        let c = config
        let style: UInt32 = (c.edges ? 1 : 0) | (c.animate ? 2 : 0) | (c.crisp ? 4 : 0)
        let colors: UInt32 = (c.background == nil ? 0 : 8) | (c.horizon == nil ? 0 : 16) | (c.fogColor == nil ? 0 : 32)
        let ranges: UInt32 = (c.outlineColor == nil ? 0 : 64) | (c.fog == nil ? 0 : 128) | (c.aerialRange == nil ? 0 : 256)
        var words: [UInt32] = []
        words.reserveCapacity(154)
        for n in [width, height, cols, rows, cellWidth, cellHeight, fineLevel, target.x, target.y] {
            guard let word = UInt32(exactly: n) else { return [] }
            words.append(word)
        }
        words.append(contentsOf: [glyphs.counts, style | colors | ranges, UInt32(clamping: c.levels), background, fogColor,
                                  c.background ?? 0, c.horizon ?? 0, c.fogColor ?? 0, c.outlineColor ?? 0])
        let near: Float = c.fog?.x ?? 0, far: Float = c.fog?.y ?? 0
        let aerialNear: Float = c.aerialRange?.x ?? 0, aerialFar: Float = c.aerialRange?.y ?? 0
        let numbers: [Float] = [time, c.vignette, c.stars, c.hueShift, c.shade, c.exposure, c.edgeThreshold, c.glow, c.quiet,
                                c.outline, c.focus, c.groundDim, c.aerial, near, far, aerialNear, aerialFar]
        for v in numbers { words.append(v.bitPattern) }
        let vectors = [sets, tints, fineRects]
        for group in vectors { words.append(UInt32(min(group.count, 8))) }
        for group in vectors {
            for v in group.prefix(8) { for part in 0..<4 { words.append(v[part].bitPattern) } }
        }
        words.append(contentsOf: c.palette.prefix(Ascii3DConfig.maxPalette))
        var block = [F4](repeating: .zero, count: 55)
        return loom_ascii_3d_render(words, words.count, &block, block.count * 4) ? block : []
    }
}
